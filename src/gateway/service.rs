//! The gateway as a service of systemd, which `hermes gateway install` makes.

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};

use sha2::{Digest, Sha256};
use tokio::{process::Command, runtime::Handle, time::timeout};

use super::home;

const NAME: &str = "hermes-gateway";
const UNITS_OF_THE_SYSTEM: &str = "/etc/systemd/system";
const LONGEST_ANSWER: Duration = Duration::from_secs(10);

/// An installed service. Perhaps it does not run.
#[derive(Clone)]
pub(super) struct Service {
    name: String,
    is_of_the_system: bool,
}

impl Service {
    /// Finds the service of a home.
    pub(super) fn find(home: &Path, variable: impl Fn(&str) -> Option<String>) -> Option<Self> {
        let settings = variable("XDG_CONFIG_HOME").filter(|folder| !folder.trim().is_empty());
        let account = home::home_of(&rustix::process::getuid().as_raw().to_string());
        let settings = settings.map(PathBuf::from).or_else(|| {
            let named = ["HERMES_REAL_HOME", "HOME"].map(&variable);
            let user_home = user_home(home, named.into_iter().flatten(), account.clone())?;
            Some(user_home.join(".config"))
        })?;
        let units_of_the_user = settings.join("systemd/user");
        let units_of_the_system = PathBuf::from(UNITS_OF_THE_SYSTEM);
        let is_root = rustix::process::geteuid().is_root();
        let own_units = if is_root {
            &units_of_the_system
        } else {
            &units_of_the_user
        };
        let invoker = variable("SUDO_USER").filter(|_| is_root);
        let default_homes: Vec<_> = [
            account.or_else(env::home_dir),
            invoker.and_then(|user| home::home_of(user.trim())),
        ]
        .into_iter()
        .flatten()
        .map(|folder| folder.join(".hermes"))
        .collect();
        let short_unit = own_units.join(format!("{NAME}.service"));
        let name = name_for(home, &default_homes, &short_unit);
        [(units_of_the_user, false), (units_of_the_system, true)]
            .into_iter()
            .find(|(units, _)| units.join(format!("{name}.service")).exists())
            .map(|(_, is_of_the_system)| Self {
                name,
                is_of_the_system,
            })
    }

    /// Asks systemd. The caller is on a thread that may block.
    pub(super) fn is_running(&self) -> bool {
        let mut command = Command::new("systemctl");
        if !self.is_of_the_system {
            command.arg("--user");
            let folder = format!("/run/user/{}", rustix::process::getuid().as_raw());
            // A shell without a desktop does not have it.
            if env::var_os("XDG_RUNTIME_DIR").is_none() && Path::new(&folder).exists() {
                command.env("XDG_RUNTIME_DIR", folder);
            }
        }
        command.args(["is-active", &self.name]);
        command.stdin(Stdio::null()).kill_on_drop(true);
        let answer =
            Handle::current().block_on(async { timeout(LONGEST_ANSWER, command.output()).await });
        matches!(answer, Ok(Ok(answer)) if answer.stdout.trim_ascii() == b"active")
    }

    /// The text for a person who starts a second gateway. It is from Hermes (MIT, see
    /// test-kit/HERMES-LICENSE). The caller adds the sign to the first line.
    pub(super) fn refusal(&self) -> String {
        let manager = if self.is_of_the_system {
            "system"
        } else {
            "user"
        };
        format!(
            "A gateway is already running under systemd ({manager}) for this profile.\n  \
             Starting another one from a shell leaves an orphan dispatcher that\n  \
             escapes the service, survives restarts, and writes to the same kanban\n  \
             DB concurrently — which can corrupt it. Restart the supervised gateway\n  \
             instead:\n\n    \
             hermes gateway restart\n\n  \
             Pass --force to start a foreground gateway anyway (not recommended\n  \
             while the service is running)."
        )
    }
}

fn real(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_owned())
}

/// The home folder of the user. The environment can name the folder `home` of a profile, which Hermes makes for
/// the programs that it starts. systemd does not look there.
fn user_home(
    home: &Path,
    named: impl Iterator<Item = String>,
    account: Option<PathBuf>,
) -> Option<PathBuf> {
    let for_programs = home.join("home");
    named
        .map(|folder| folder.trim().to_owned())
        .filter(|folder| !folder.is_empty())
        .map(PathBuf::from)
        .chain(account)
        .find(|folder| real(folder) != for_programs)
}

/// The name of the service of a home. The default homes have the short name, and so has the home that the
/// unit with the short name uses. An account has one default home, whatever `HOME` says, because systemd
/// belongs to the account.
fn name_for(home: &Path, default_homes: &[PathBuf], short_unit: &Path) -> String {
    let is_default = default_homes.iter().any(|root| real(root) == home);
    if is_default || home_of_unit(short_unit).is_some_and(|named| real(&named) == home) {
        return NAME.to_owned();
    }
    let root = home::root_of(home);
    match home::profile_name(home) {
        name if home != root && name != home::DEFAULT_PROFILE => format!("{NAME}-{name}"),
        _ => {
            let digest = Sha256::digest(home.as_os_str().as_encoded_bytes());
            format!("{NAME}-{}", base16ct::lower::encode_string(&digest[..4]))
        }
    }
}

/// The `HERMES_HOME` in the file of a service.
fn home_of_unit(path: &Path) -> Option<PathBuf> {
    let unit = fs::read_to_string(path).ok()?;
    let value = unit.lines().find_map(|line| {
        let variable = line.trim().strip_prefix("Environment=")?.trim();
        let in_quotes = variable
            .strip_prefix('"')
            .and_then(|text| text.strip_suffix('"'));
        let variable = in_quotes.map_or_else(
            || variable.to_owned(),
            |text| {
                text.replace("\\\"", "\"")
                    .replace("\\\\", "\\")
                    .replace("%%", "%")
            },
        );
        Some(variable.strip_prefix("HERMES_HOME=")?.trim().to_owned())
    })?;
    let value = Some(value).filter(|value| !value.is_empty())?;
    // systemd knows no variables here.
    Some(home::expand(&value, env::home_dir().as_deref(), |_| None))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{iter, slice};

    #[test]
    fn the_name_of_the_service_comes_from_the_home() {
        let folder = tempfile::tempdir().unwrap();
        // Each letter that has a meaning for systemd.
        let root = folder.path().canonicalize().unwrap().join(r#"a "b" \c 5%"#);
        let unit = folder.path().join("hermes-gateway.service");
        let name_for = |home: &Path, unit: &Path| name_for(home, &[], unit);
        let ops = root.join("profiles/ops");
        fs::create_dir_all(&ops).unwrap();
        assert_eq!(name_for(&ops, &unit), "hermes-gateway-ops");
        let name = name_for(&root, &unit);
        assert_eq!(name.len(), "hermes-gateway-".len() + 8, "{name}");
        let parent = folder.path().canonicalize().unwrap();
        let text = format!(
            "[Service]\nEnvironment=\"PATH=/bin\"\nEnvironment=\"HERMES_HOME={}/{}\"\n",
            parent.display(),
            r#"a \"b\" \\c 5%%"#
        );
        fs::write(&unit, text).unwrap();
        assert_eq!(name_for(&root, &unit), "hermes-gateway");
        assert_eq!(name_for(&ops, &unit), "hermes-gateway-ops");
        assert_eq!(
            super::name_for(&ops, slice::from_ref(&ops), &unit),
            "hermes-gateway"
        );
    }

    /// The case of `test_user_unit_dir_ignores_profile_home` in Hermes.
    #[test]
    fn the_home_for_the_programs_of_a_profile_is_not_the_one_of_the_user() {
        let folder = tempfile::tempdir().unwrap();
        let home = folder.path().canonicalize().unwrap();
        let for_programs = home.join("home");
        fs::create_dir(&for_programs).unwrap();
        let named = |folder: &Path| iter::once(folder.display().to_string());
        let account = || Some(PathBuf::from("/account"));
        let found = user_home(&home, named(&for_programs), account());
        assert_eq!(found, account());
        let other = home.join("other");
        assert_eq!(user_home(&home, named(&other), account()), Some(other));
    }
}
