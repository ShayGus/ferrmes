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
        let settings = settings.map(PathBuf::from);
        let settings = settings.or_else(|| Some(env::home_dir()?.join(".config")))?;
        let units_of_the_user = settings.join("systemd/user");
        let units_of_the_system = PathBuf::from(UNITS_OF_THE_SYSTEM);
        let is_root = rustix::process::geteuid().is_root();
        let own_units = if is_root {
            &units_of_the_system
        } else {
            &units_of_the_user
        };
        let name = name_for(home, &own_units.join(format!("{NAME}.service")));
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

/// The name of the service of a home. The default home has the short name, and so has the home that the
/// unit with the short name uses.
fn name_for(home: &Path, short_unit: &Path) -> String {
    let real = |path: PathBuf| path.canonicalize().unwrap_or(path);
    let is_default = home::default_root().is_some_and(|root| real(root) == home);
    if is_default || home_of_unit(short_unit).is_some_and(|named| real(named) == home) {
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
        let variable = line.trim().strip_prefix("Environment=")?.trim_matches('"');
        variable.strip_prefix("HERMES_HOME=")
    })?;
    Some(value.trim_matches('"').into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_of_the_service_comes_from_the_home() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().canonicalize().unwrap();
        let unit = root.join("hermes-gateway.service");
        let ops = root.join("profiles/ops");
        fs::create_dir_all(&ops).unwrap();
        assert_eq!(name_for(&ops, &unit), "hermes-gateway-ops");
        let name = name_for(&root, &unit);
        assert_eq!(name.len(), "hermes-gateway-".len() + 8, "{name}");
        let text = format!(
            "[Service]\nEnvironment=\"PATH=/bin\"\nEnvironment=\"HERMES_HOME={}\"\n",
            root.display()
        );
        fs::write(&unit, text).unwrap();
        assert_eq!(name_for(&root, &unit), "hermes-gateway");
        assert_eq!(name_for(&ops, &unit), "hermes-gateway-ops");
    }
}
