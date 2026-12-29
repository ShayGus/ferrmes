//! The homes of Hermes and of the user, as the process sees them.
//!
//! Ported from Hermes Agent v1.0.8 `hermes_constants.py` and `hermes_platform/host/runtime.py`
//! (MIT, see `test-kit/HERMES-LICENSE`).

use std::path::Path;
use std::{fs, io};

use ferrmes_redact::python::{is_space, lines};

use crate::detection::OsFamily;
use crate::python_path::{
    basename, clean, dirname, expanduser, expandvars, isabs, join, normpath, process_home,
    realpath, user_home,
};

const CONTAINER_MARKERS: &[&str] = &[
    "docker",
    "podman",
    "/lxc/",
    "kubepods",
    "containerd",
    "crio",
];
const CONTAINER_MOUNT_MARKERS: &[&str] = &["kubepods", "containerd", "crio"];

/// The variable without white space around it. It is empty when it is not set.
fn variable(name: &str) -> String {
    std::env::var(name)
        .unwrap_or_default()
        .trim_matches(is_space)
        .to_owned()
}

pub(crate) fn process_cwd() -> String {
    std::env::current_dir().map_or_default(|cwd| cwd.to_string_lossy().into_owned())
}

fn expand(home: &str) -> String {
    let home = expandvars(home, |name| std::env::var(name).ok());
    clean(
        &expanduser(&home, &process_home(), OsFamily::current()),
        OsFamily::current(),
    )
}

fn platform_default() -> String {
    let os_family = OsFamily::current();
    let suffix = std::env::var("HERMES_DATA_DIR_SUFFIX").unwrap_or_default();
    if os_family != OsFamily::Windows {
        return join(&process_home(), &format!(".hermes{suffix}"), os_family);
    }
    let mut base = variable("LOCALAPPDATA");
    if base.is_empty() {
        base = join(&process_home(), r"AppData\Local", os_family);
    }
    join(&base, &format!("hermes{suffix}"), os_family)
}

/// `get_process_hermes_home`
pub(crate) fn hermes_home() -> String {
    match variable("HERMES_HOME") {
        home if home.is_empty() => platform_default(),
        home => expand(&home),
    }
}

/// `get_default_hermes_root`: the home that the profiles are in.
pub(crate) fn hermes_root() -> String {
    let os_family = OsFamily::current();
    let native = platform_default();
    let home = variable("HERMES_HOME");
    if home.is_empty() {
        return native;
    }
    let home = expand(&home);
    let real = |path: &str| realpath(path, &process_cwd(), os_family);
    if is_in(&real(&home), &real(&native), os_family) {
        return native;
    }
    let spelled = apply_pardir(&home, os_family);
    let parent = dirname(&spelled, os_family);
    if basename(parent, os_family) == "profiles" {
        dirname(parent, os_family).to_owned()
    } else {
        home
    }
}

/// `PurePath.is_relative_to`, for two paths without `..`.
pub(crate) fn is_in(path: &str, folder: &str, os_family: OsFamily) -> bool {
    let key = |path: &str| match os_family {
        OsFamily::Windows => path.to_lowercase(),
        OsFamily::Linux | OsFamily::Darwin => path.to_owned(),
    };
    let (path, folder) = (key(path), key(folder));
    let separator = if os_family == OsFamily::Windows {
        '\\'
    } else {
        '/'
    };
    path == folder
        || path
            .strip_prefix(folder.trim_end_matches(separator))
            .is_some_and(|rest| rest.starts_with(separator))
}

/// The path with each `..` applied as the system does it: after a link, it leaves the target of the link.
fn apply_pardir(path: &str, os_family: OsFamily) -> String {
    if !path.split(['/', '\\']).any(|name| name == "..") {
        return path.to_owned();
    }
    if os_family == OsFamily::Windows {
        return normpath(path, os_family);
    }
    let cwd = process_cwd();
    let mut applied = "/".to_owned();
    for name in join(&cwd, path, os_family).split('/') {
        match name {
            "" | "." => {}
            ".." => {
                if Path::new(&applied).is_symlink() {
                    applied = realpath(&applied, &cwd, os_family);
                }
                applied.truncate(dirname(&applied, os_family).len());
            }
            name => applied = join(&applied, name, os_family),
        }
    }
    applied
}

/// `named_profile_home`: `<root>/profiles/<name>`, when the path is that home or below it.
pub(crate) fn named_profile_home<'p>(
    path: &'p str,
    hermes_root: &str,
    os_family: OsFamily,
) -> Option<&'p str> {
    let mut home = path;
    loop {
        let parent = dirname(home, os_family);
        let name = basename(home, os_family);
        if basename(parent, os_family) == "profiles"
            && !name.starts_with('.')
            && holds_profiles(parent, hermes_root, os_family)
        {
            return Some(home);
        }
        if name == ".hermes" || parent == home {
            return None;
        }
        home = parent;
    }
}

fn holds_profiles(profiles: &str, hermes_root: &str, os_family: OsFamily) -> bool {
    let root = dirname(profiles, os_family);
    let cwd = process_cwd();
    basename(root, os_family) == ".hermes"
        || ["config.yaml", ".env", "state.db"]
            .iter()
            .any(|marker| Path::new(root).join(marker).exists())
        || Path::new(profiles).join(".deleted").is_dir()
        || realpath(root, &cwd, os_family) == realpath(hermes_root, &cwd, os_family)
}

/// `mkdir_under_hermes_home`: a program that still knows a deleted profile must not bring its home back.
pub(crate) fn make_dir(folder: &Path) -> io::Result<()> {
    let os_family = OsFamily::current();
    let path = apply_pardir(&folder.to_string_lossy(), os_family);
    if let Some(home) = named_profile_home(&path, &hermes_root(), os_family) {
        let deleted = Path::new(dirname(home, os_family))
            .join(".deleted")
            .join(basename(home, os_family));
        if deleted.exists() || !Path::new(home).exists() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("the profile of {home} does not exist"),
            ));
        }
    }
    fs::create_dir_all(folder)
}

/// `_profile_home_path`: `{HERMES_HOME}/home`, when that folder exists.
fn profile_home() -> Option<String> {
    let hermes_home = std::env::var("HERMES_HOME")
        .ok()
        .filter(|home| !home.is_empty())?;
    let home = join(&expand(&hermes_home), "home", OsFamily::current());
    Path::new(&home).is_dir().then_some(home)
}

fn comparable(path: &str) -> String {
    let os_family = OsFamily::current();
    let path = path.trim_matches(is_space);
    if path.is_empty() {
        return String::new();
    }
    let path = expanduser(path, &process_home(), os_family);
    let path = normpath(&join(&process_cwd(), &path, os_family), os_family);
    if os_family == OsFamily::Windows {
        path.to_lowercase()
    } else {
        path
    }
}

/// `get_real_home`: the home of the user, also when `HOME` is the home of a profile.
fn real_home(profile_home: Option<&str>) -> String {
    let (drive, path) = (variable("HOMEDRIVE"), variable("HOMEPATH"));
    let drive_home = if drive.is_empty() || path.is_empty() {
        String::new()
    } else {
        join(&drive, &path, OsFamily::Windows)
    };
    let profile = profile_home.map(comparable);
    [
        variable("HERMES_REAL_HOME"),
        variable("HOME"),
        user_home().unwrap_or_default(),
        variable("USERPROFILE"),
        drive_home,
        process_home(),
    ]
    .into_iter()
    .find(|home| {
        let key = comparable(home);
        !key.is_empty() && Some(&key) != profile.as_ref()
    })
    .unwrap_or_else(|| std::env::temp_dir().to_string_lossy().into_owned())
}

/// `get_subprocess_home`: the home that `~` means in a file tool, when it is not the one of the process.
pub(crate) fn tool_home() -> Option<String> {
    let profile_home = profile_home();
    let mode = variable("TERMINAL_HOME_MODE").to_lowercase();
    if matches!(
        mode.as_str(),
        "profile" | "isolated" | "profile_home" | "profile-home"
    ) {
        return profile_home;
    }
    let real = real_home(profile_home.as_deref());
    let current = comparable(&variable("HOME"));
    let repaired = (comparable(&real) != current).then_some(real);
    if matches!(
        mode.as_str(),
        "real" | "host" | "user" | "real_home" | "real-home"
    ) {
        return repaired;
    }
    if profile_home.is_some() && in_container() {
        return profile_home;
    }
    let is_profile = profile_home.as_deref().map(comparable).as_ref() == Some(&current);
    (current.is_empty() || is_profile)
        .then_some(repaired)
        .flatten()
}

/// `_guard_homes`: every home that has files a tool must not write. The one of the process is the first.
pub(crate) fn guard_homes() -> Vec<String> {
    let profile_home = profile_home();
    let mut homes = vec![process_home(), real_home(profile_home.as_deref())];
    homes.extend(tool_home());
    homes.extend(profile_home);
    homes.retain(|home| isabs(home, OsFamily::current()));
    homes
}

fn in_container() -> bool {
    let read = |path| fs::read_to_string(path).unwrap_or_default();
    let has = |text: &str, markers: &[&str]| markers.iter().any(|marker| text.contains(marker));
    std::env::var_os("KUBERNETES_SERVICE_HOST").is_some_and(|host| !host.is_empty())
        || Path::new("/.dockerenv").exists()
        || Path::new("/run/.containerenv").exists()
        || has(&read("/proc/1/cgroup"), CONTAINER_MARKERS)
        // The other mounts name the containers that this computer runs, and not the one that it is.
        || lines(&read("/proc/self/mountinfo")).any(|mount| {
            mount.split_whitespace().nth(4) == Some("/") && has(mount, CONTAINER_MOUNT_MARKERS)
        })
}
