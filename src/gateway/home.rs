//! Finds the profile home: the folder with the settings of one Hermes profile.

use std::{
    env,
    fs::{self, DirBuilder},
    io,
    os::unix::fs::{DirBuilderExt, MetadataExt},
    path::{Path, PathBuf},
    process::Command,
};

use super::ids::ProfileId;

const DEFAULT_PROFILE: &str = "default";
const ONLY_OWNER: u32 = 0o700;
const WRITABLE_BY_OTHERS: u32 = 0o002;
const WRITABLE_BY_GROUP: u32 = 0o020;

/// Where the command line and the environment say that the profile is.
pub(crate) struct HomeSources {
    /// The value of `--profile`.
    pub(super) profile: Option<String>,
    /// The value of `HERMES_HOME`.
    pub(super) hermes_home: Option<PathBuf>,
    /// The home folder of the user.
    pub(super) user_home: Option<PathBuf>,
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
        let folder = fs::metadata(&path).map_err(unusable)?;
        if folder.uid() != rustix::process::getuid().as_raw()
            || folder.mode() & WRITABLE_BY_OTHERS != 0
            || (folder.mode() & WRITABLE_BY_GROUP != 0
                && (may_have_access_acl(&path)
                    || !matches!(
                        owner_has_private_group(folder.uid(), folder.gid()),
                        Ok(true)
                    )))
        {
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

#[cfg(target_os = "linux")]
fn may_have_access_acl(path: &Path) -> bool {
    !matches!(
        rustix::fs::getxattr(path, "system.posix_acl_access", &mut [0_u8; 0]),
        Err(rustix::io::Errno::NODATA | rustix::io::Errno::NOTSUP)
    )
}

#[cfg(not(target_os = "linux"))]
fn may_have_access_acl(_: &Path) -> bool {
    false
}

fn owner_has_private_group(uid: u32, gid: u32) -> io::Result<bool> {
    Ok(private_group_from_records(
        uid,
        gid,
        &getent("passwd", Some(&uid.to_string()))?,
        &getent("group", Some(&gid.to_string()))?,
        &getent("passwd", None)?,
    ))
}

fn getent(database: &str, key: Option<&str>) -> io::Result<String> {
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

fn passwd_record(record: &str) -> Option<(&str, u32, u32)> {
    let fields: Vec<_> = record.split(':').collect();
    let [name, _, uid, gid, _, _, _] = fields.as_slice() else {
        return None;
    };
    if name.is_empty() {
        return None;
    }
    Some((name, uid.parse().ok()?, gid.parse().ok()?))
}

fn private_group_from_records(
    uid: u32,
    gid: u32,
    owner: &str,
    group: &str,
    accounts: &str,
) -> bool {
    let Some((name, owner_uid, primary_gid)) = passwd_record(owner.trim_end_matches('\n')) else {
        return false;
    };
    let fields: Vec<_> = group.trim_end_matches('\n').split(':').collect();
    let [group_name, _, group_gid, members] = fields.as_slice() else {
        return false;
    };
    owner_uid == uid
        && primary_gid == gid
        && group_gid.parse::<u32>() == Ok(gid)
        && *group_name == name
        && (members.is_empty() || members.split(',').all(|member| member == name))
        && !accounts.is_empty()
        && accounts.lines().all(|record| {
            matches!(passwd_record(record), Some((_, member_uid, primary_group))
                if primary_group != gid || member_uid == uid)
        })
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
    fn a_new_home_is_private_and_a_home_that_others_can_change_is_refused() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("new/home");
        let home = ProfileHome::open(sources(Some("default"), Some(&path))).unwrap();
        assert_eq!(
            fs::metadata(home.path()).unwrap().mode() & 0o777,
            ONLY_OWNER
        );

        fs::set_permissions(&path, Permissions::from_mode(0o777)).unwrap();
        let open = ProfileHome::open(sources(Some("default"), Some(&path)));
        assert!(matches!(open, Err(HomeError::NotPrivate(_))));
    }
}
