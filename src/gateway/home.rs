//! Finds the profile home: the folder with the settings of one Hermes profile.

use std::{
    env,
    fs::{self, DirBuilder},
    io,
    os::unix::fs::{DirBuilderExt, MetadataExt},
    path::{Path, PathBuf},
};

use super::{
    ids::ProfileId,
    rights::{ONLY_OWNER, Rights, getent, others_can_change},
};

const DEFAULT_PROFILE: &str = "default";

/// Where the command line and the environment say that the profile is.
pub(crate) struct HomeSources {
    /// The value of `--profile`.
    pub(super) profile: Option<String>,
    /// The value of `HERMES_HOME`.
    pub(super) hermes_home: Option<PathBuf>,
    /// The home folder of the user.
    pub(super) user_home: Option<PathBuf>,
    pub(super) rights: Rights,
}

impl HomeSources {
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
            rights: Rights::from_env(),
        }
    }
}

/// Replaces `$NAME` and `${NAME}`, and then a `~` or `~user` at the start.
///
/// Not every shell does this, for example when the value has quotes. As in Python, a name that
/// nobody knows stays as it is.
fn expand(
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

fn home_of(user: &str) -> Option<PathBuf> {
    let record = getent("passwd", Some(user)).ok()?;
    record.trim_end().split(':').nth(5).map(PathBuf::from)
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum HomeError {
    #[error("the user has no home folder, and HERMES_HOME is not set")]
    NoHome,
    #[error(
        "ferrmes can use only the default profile today, not `{0}` (from --profile or `hermes profile use`)"
    )]
    NamedProfile(String),
    #[error("cannot use the Hermes home {path}", path = .path.display())]
    Unusable { path: PathBuf, source: io::Error },
    #[error("the path of the Hermes home {path} is not Unicode text", path = .0.display())]
    NotUnicode(PathBuf),
    #[error("the Hermes home {path} must be a folder that belongs to this user and that other users cannot change", path = .0.display())]
    NotPrivate(PathBuf),
}

/// The home of the one profile that this gateway serves. It exists and belongs to this user.
#[derive(Clone, Debug)]
pub(super) struct ProfileHome {
    path: PathBuf,
    id: ProfileId,
    name: String,
}

impl ProfileHome {
    /// Finds the home in the same order as Hermes, and makes it when it does not exist.
    pub(super) fn open(sources: HomeSources) -> Result<Self, HomeError> {
        let rights = sources.rights.clone();
        let (path, name) = locate(sources)?;
        let unusable = |source| HomeError::Unusable {
            path: path.clone(),
            source,
        };
        DirBuilder::new()
            .recursive(true)
            .mode(ONLY_OWNER)
            .create(&path)
            .map_err(unusable)?;
        let path = path.canonicalize().map_err(unusable)?;
        rights.give_to(&path);
        let folder = fs::metadata(&path).map_err(unusable)?;
        if folder.uid() != rustix::process::getuid().as_raw() || others_can_change(&path, &folder) {
            return Err(HomeError::NotPrivate(path));
        }
        let Some(id) = path.to_str() else {
            return Err(HomeError::NotUnicode(path));
        };
        Ok(Self {
            id: id.to_owned().into(),
            path,
            name,
        })
    }

    pub(super) fn path(&self) -> &Path {
        &self.path
    }

    pub(super) fn id(&self) -> &ProfileId {
        &self.id
    }

    /// Whether Hermes made other profiles below this home.
    pub(super) fn has_named_profiles(&self) -> bool {
        fs::read_dir(self.path.join("profiles"))
            .is_ok_and(|entries| entries.flatten().any(|entry| entry.path().is_dir()))
    }

    pub(super) fn name(&self) -> &str {
        &self.name
    }
}

/// Returns the path of the home and the name of its profile.
fn locate(sources: HomeSources) -> Result<(PathBuf, String), HomeError> {
    let home = match (sources.hermes_home, sources.user_home) {
        (Some(home), _) => home,
        (None, Some(user)) => user.join(".hermes"),
        (None, None) => return Err(HomeError::NoHome),
    };
    let default = DEFAULT_PROFILE.to_owned();
    match (sources.profile, named_profile(&home)) {
        (Some(name), _) if name != DEFAULT_PROFILE => Err(HomeError::NamedProfile(name)),
        (Some(_), Some((root, _))) => Ok((root.to_owned(), default)),
        (None, Some((_, name))) => Ok((home.clone(), name.to_owned())),
        (Some(_), None) => Ok((home, default)),
        (None, None) => match active_profile(&home)? {
            Some(name) => Err(HomeError::NamedProfile(name)),
            None => Ok((home, default)),
        },
    }
}

/// Splits `<root>/profiles/<name>`.
fn named_profile(home: &Path) -> Option<(&Path, &str)> {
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
    use std::{fs::Permissions, os::unix::fs::PermissionsExt};

    fn sources(profile: Option<&str>, hermes_home: Option<&Path>) -> HomeSources {
        HomeSources {
            profile: profile.map(str::to_owned),
            hermes_home: hermes_home.map(Path::to_owned),
            user_home: Some(PathBuf::from("/home/user")),
            rights: Rights::default(),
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
    fn a_home_is_private_unless_the_settings_leave_it_open() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("new/home");
        let home = ProfileHome::open(sources(Some("default"), Some(&path))).unwrap();
        assert_eq!(
            fs::metadata(home.path()).unwrap().mode() & 0o777,
            ONLY_OWNER
        );

        let open_to_all = || fs::set_permissions(&path, Permissions::from_mode(0o777)).unwrap();
        open_to_all();
        let home = ProfileHome::open(sources(Some("default"), Some(&path))).unwrap();
        assert_eq!(
            fs::metadata(home.path()).unwrap().mode() & 0o777,
            ONLY_OWNER
        );

        open_to_all();
        fs::write(path.join(".managed"), "").unwrap();
        let open = ProfileHome::open(sources(Some("default"), Some(&path)));
        assert!(matches!(open, Err(HomeError::NotPrivate(_))));
    }
}
