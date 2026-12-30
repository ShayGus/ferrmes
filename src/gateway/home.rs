//! Finds the profile home: the folder with the settings of one Hermes profile.

use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::Command,
};

use super::{ids::ProfileId, privacy};

pub(super) const DEFAULT_PROFILE: &str = "default";

/// Where the command line and the environment say that the profile is.
#[derive(Clone)]
pub(crate) struct HomeSources {
    /// The value of `--profile`.
    pub(super) profile: Option<String>,
    /// The value of `HERMES_HOME`.
    pub(super) hermes_home: Option<PathBuf>,
    /// The home folder of the user.
    pub(super) user_home: Option<PathBuf>,
}

impl HomeSources {
    /// Resolve the same profile for interactive setup without creating a directory
    /// before the command has checked that its input is a terminal.
    pub(crate) async fn setup_path(self) -> Result<PathBuf, String> {
        tokio::task::spawn_blocking(move || self.setup_path_sync())
            .await
            .map_err(|error| error.to_string())?
    }

    fn setup_path_sync(self) -> Result<PathBuf, String> {
        let native = self.hermes_home.is_none();
        let home = self
            .hermes_home
            .or_else(|| self.user_home.map(ferrmes_channels::default_channel_home))
            .ok_or_else(|| HomeError::NoHome.to_string())?;
        let home = ferrmes_channels::profile_layout(home);
        let named = named_profile(&home);
        let explicit = self.profile.is_some();
        let requested = match self.profile {
            Some(name) => name,
            None if named.is_some() => return Ok(home),
            None => match active_profile(&home) {
                Ok(Some(name)) => name,
                _ => return Ok(home),
            },
        };
        let root = named.map_or(home.as_path(), |(root, _)| root);
        ferrmes_channels::select_profile(root, &requested, !explicit, || {
            if !native || !rustix::process::geteuid().is_root() {
                return None;
            }
            let user = env::var("SUDO_USER").ok()?;
            let user = user.trim();
            if user.is_empty() || user == "root" {
                return None;
            }
            Some(home_of(user)?.join(".hermes"))
        })
    }

    pub(crate) fn early_path(self, gateway: bool) -> Option<PathBuf> {
        if gateway {
            self.gateway_path()
        } else {
            self.setup_path_sync().ok()
        }
    }

    pub(super) fn gateway_path(&self) -> Option<PathBuf> {
        locate_profile(self.clone(), false)
            .ok()
            .map(|(path, _)| path)
    }

    /// The home of the profile that the command line names, as Hermes puts it into `HERMES_HOME`.
    pub(super) fn named_home(&self) -> Option<PathBuf> {
        self.profile.as_ref()?;
        self.gateway_path()
    }

    /// Reads the environment. A `HERMES_HOME` with only space in it is the same as none.
    pub(crate) fn from_env(profile: Option<String>) -> Self {
        let user_home = env::home_dir();
        let hermes_home = env::var_os("HERMES_HOME").and_then(|home| {
            let Some(text) = home.to_str() else {
                return Some(home.into());
            };
            let text = Some(text.trim()).filter(|text| !text.is_empty())?;
            let variable = |name: &str| env::var(name).ok();
            Some(expand(text, user_home.as_deref(), variable))
        });
        Self {
            profile,
            hermes_home,
            user_home,
        }
    }
}

/// Replaces `$NAME` and `${NAME}`, and then a `~` or `~user` at the start.
///
/// Not every shell does this, for example when the value has quotes. As in Python, a name that
/// nobody knows stays as it is.
pub(super) fn expand(
    path: &str,
    user_home: Option<&Path>,
    variable: impl Fn(&str) -> Option<String>,
) -> PathBuf {
    let mut expanded = String::with_capacity(path.len());
    let mut rest = path;
    while let Some(start) = rest.find('$') {
        let (before, found) = rest.split_at(start);
        let in_braces = found
            .strip_prefix("${")
            .and_then(|name| name.split_once('}'));
        let (name, after) = in_braces.unwrap_or_else(|| {
            let name = &found[1..];
            let is_end = |sign: char| !sign.is_ascii_alphanumeric() && sign != '_';
            name.split_at(name.find(is_end).unwrap_or(name.len()))
        });
        expanded.push_str(before);
        match variable(name) {
            Some(value) => expanded.push_str(&value),
            None => expanded.push_str(&found[..found.len() - after.len()]),
        }
        rest = after;
    }
    expanded.push_str(rest);

    let home = expanded.strip_prefix('~').and_then(|after| {
        let (user, folder) = after.split_at(after.find('/').unwrap_or(after.len()));
        let home = if user.is_empty() {
            user_home?.to_owned()
        } else {
            home_of(user)?
        };
        Some(home.join(folder.trim_start_matches('/')))
    });
    home.unwrap_or_else(|| expanded.into())
}

/// The home folder of an account, by its name or number.
pub(super) fn home_of(user: &str) -> Option<PathBuf> {
    let record = getent("passwd", Some(user)).ok()?;
    record.trim_end().split(':').nth(5).map(PathBuf::from)
}

/// Asks the system about its accounts.
pub(super) fn getent(database: &str, key: Option<&str>) -> io::Result<String> {
    let mut command = Command::new("getent");
    command.arg(database);
    command.args(key);
    let output = command.output()?;
    if !output.status.success() {
        return Err(io::Error::other("cannot query the system account database"));
    }
    String::from_utf8(output.stdout)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum HomeError {
    #[error("the user has no home folder, and HERMES_HOME is not set")]
    NoHome,
    #[error(
        "ferrmes can use only the default profile today, not `{0}` (from --profile or `hermes profile use`)"
    )]
    NamedProfile(String),
    #[error("cannot use the ferrmes home {path}", path = .path.display())]
    Unusable { path: PathBuf, source: io::Error },
    #[error("the path of the ferrmes home {path} is not Unicode text", path = .0.display())]
    NotUnicode(PathBuf),
}

/// The home of the one profile that this gateway serves. It exists.
#[derive(Clone, Debug)]
pub(super) struct ProfileHome {
    path: PathBuf,
    id: ProfileId,
    name: String,
    /// The path of the user is a link to the folder.
    is_link: bool,
}

impl ProfileHome {
    /// Finds the home in the same order as Hermes, and makes it when it does not exist.
    pub(super) fn open(sources: HomeSources) -> Result<Self, HomeError> {
        let (path, name) = locate(sources)?;
        let unusable = |source| HomeError::Unusable {
            path: path.clone(),
            source,
        };
        // A package manager makes the folder itself.
        if !privacy::is_managed(&path, |name| env::var(name).ok()) {
            fs::create_dir_all(&path).map_err(unusable)?;
        }
        let is_link = path.is_symlink();
        let path = path.canonicalize().map_err(unusable)?;
        let Some(id) = path.to_str() else {
            return Err(HomeError::NotUnicode(path));
        };
        Ok(Self {
            id: id.to_owned().into(),
            path,
            name,
            is_link,
        })
    }

    /// Closes the home and its log for other users. Behind a link, the rights are the choice of the person.
    pub(super) fn close(&self, variable: impl Fn(&str) -> Option<String>) {
        let log = self.path.join("logs");
        for folder in [&self.path, &log] {
            // A file with this name is not ours.
            if folder.is_dir() && !self.is_link && !folder.is_symlink() {
                privacy::close(&self.path, folder, &variable);
            }
        }
    }

    /// Another home that exists.
    pub(super) fn existing(path: &Path) -> Option<Self> {
        let path = path.canonicalize().ok()?;
        Some(Self {
            id: path.to_str()?.to_owned().into(),
            name: profile_name(&path).to_owned(),
            is_link: false,
            path,
        })
    }

    pub(super) fn path(&self) -> &Path {
        &self.path
    }

    pub(super) fn id(&self) -> &ProfileId {
        &self.id
    }

    pub(super) fn name(&self) -> &str {
        &self.name
    }
}

/// Returns the path of the home and the name of its profile.
fn locate(sources: HomeSources) -> Result<(PathBuf, String), HomeError> {
    locate_profile(sources, true)
}

fn locate_profile(
    sources: HomeSources,
    check_sticky: bool,
) -> Result<(PathBuf, String), HomeError> {
    let home = match (sources.hermes_home, sources.user_home) {
        (Some(home), _) => home,
        (None, Some(user)) => ferrmes_channels::default_channel_home(user),
        (None, None) => return Err(HomeError::NoHome),
    };
    let default = DEFAULT_PROFILE.to_owned();
    match (sources.profile, named_profile(&home)) {
        (Some(name), _) if name != DEFAULT_PROFILE => Err(HomeError::NamedProfile(name)),
        (Some(_), Some((root, _))) => Ok((root.to_owned(), default)),
        (None, Some((_, name))) => Ok((home.clone(), name.to_owned())),
        (None, None) if check_sticky => match active_profile(&home)? {
            Some(name) => Err(HomeError::NamedProfile(name)),
            None => Ok((home, default)),
        },
        (_, None) => Ok((home, default)),
    }
}

/// The name of the profile of any home on this computer.
pub(super) fn profile_name(home: &Path) -> &str {
    named_profile(home).map_or(DEFAULT_PROFILE, |(_, name)| name)
}

pub(crate) use ferrmes_storage::disk_space::root_of;

/// Splits `<root>/profiles/<name>`.
pub(super) fn named_profile(home: &Path) -> Option<(&Path, &str)> {
    let profiles = home
        .parent()
        .filter(|parent| parent.ends_with("profiles"))?;
    Some((profiles.parent()?, home.file_name()?.to_str()?))
}

/// The profile that the user chose with `hermes profile use`, if it is not the default one.
fn active_profile(root: &Path) -> Result<Option<String>, HomeError> {
    let path = root.join("active_profile");
    match fs::read_to_string(&path) {
        Ok(text) => {
            let name = text.trim_start_matches('\u{feff}').trim();
            Ok((!name.is_empty() && name != DEFAULT_PROFILE).then(|| name.to_owned()))
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(HomeError::Unusable { path, source }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sources(profile: Option<&str>, hermes_home: Option<&Path>) -> HomeSources {
        HomeSources {
            profile: profile.map(str::to_owned),
            hermes_home: hermes_home.map(Path::to_owned),
            user_home: Some(PathBuf::from("/home/user")),
        }
    }

    #[test]
    fn the_home_comes_from_the_environment_or_from_the_user() {
        let (path, name) =
            locate(sources(Some("default"), Some(Path::new("/data/hermes")))).unwrap();
        assert_eq!(
            (path.as_path(), name.as_str()),
            (Path::new("/data/hermes"), "default")
        );
        let (path, name) = locate(sources(Some("default"), None)).unwrap();
        assert_eq!(
            (path.as_path(), name.as_str()),
            (Path::new("/home/user/.hermes"), "default")
        );
    }

    #[test]
    fn a_home_with_a_tilde_or_a_variable_is_expanded_as_in_python() {
        let variable = |name: &str| match name {
            "DATA" => Some("/data".to_owned()),
            "TILDE" => Some("~/x".to_owned()),
            _ => None,
        };
        for (path, expected) in [
            // The cases of `test_startup_fast_guards.py` and `test_process_hermes_home_expansion.py`.
            ("~/.x", "/home/user/.x"),
            ("/abs", "/abs"),
            ("~", "/home/user"),
            ("$DATA/hermes", "/data/hermes"),
            ("${DATA}/hermes", "/data/hermes"),
            ("$TILDE", "/home/user/x"),
            ("/a/~", "/a/~"),
            ("$UNKNOWN/${UNKNOWN}/$", "$UNKNOWN/${UNKNOWN}/$"),
            ("~no-such-user/x", "~no-such-user/x"),
        ] {
            let expanded = expand(path, Some(Path::new("/home/user")), variable);
            assert_eq!(expanded, Path::new(expected), "{path}");
        }
        #[cfg(target_os = "linux")]
        assert_eq!(expand("~root", None, variable), Path::new("/root"));
    }

    #[test]
    fn a_home_in_the_profiles_folder_is_a_named_profile_until_the_default_one_is_asked_for() {
        let work = Path::new("/data/hermes/profiles/work");
        let (path, name) = locate(sources(None, Some(work))).unwrap();
        assert_eq!((path.as_path(), name.as_str()), (work, "work"));
        let (path, name) = locate(sources(Some("default"), Some(work))).unwrap();
        assert_eq!(
            (path.as_path(), name.as_str()),
            (Path::new("/data/hermes"), "default")
        );
    }

    #[test]
    fn a_profile_that_is_not_ported_is_refused_and_not_replaced_by_the_default_one() {
        let root = tempfile::tempdir().unwrap();
        let asked = locate(sources(Some("work"), Some(root.path())));
        assert!(matches!(asked, Err(HomeError::NamedProfile(name)) if name == "work"));

        fs::write(root.path().join("active_profile"), "work\n").unwrap();
        let chosen = locate(sources(None, Some(root.path())));
        assert!(matches!(chosen, Err(HomeError::NamedProfile(name)) if name == "work"));
        assert!(locate(sources(Some("default"), Some(root.path()))).is_ok());
    }

    #[test]
    fn a_new_home_is_made_with_the_folders_above_it() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("new/home");
        let home = ProfileHome::open(sources(Some("default"), Some(&path))).unwrap();
        assert_eq!(home.path(), path.canonicalize().unwrap());
    }

    /// `_ensure_directory` in Hermes refuses such a file before it changes any rights.
    #[test]
    fn a_file_with_the_name_of_the_log_folder_keeps_its_rights() {
        use std::os::unix::fs::PermissionsExt;

        let folder = tempfile::tempdir().unwrap();
        let home = ProfileHome::existing(folder.path()).unwrap();
        let log = home.path().join("logs");
        fs::write(&log, "").unwrap();
        fs::set_permissions(&log, fs::Permissions::from_mode(0o600)).unwrap();
        home.close(|name| (name == "HERMES_HOME_MODE").then(|| "0755".to_owned()));
        let mode_of = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode_of(home.path()), 0o755);
        assert_eq!(mode_of(&log), 0o600);
    }
}
