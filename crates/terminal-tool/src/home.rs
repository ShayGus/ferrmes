//! The home folder and the temporary folder of a command.
//!
//! The rules are copied from `hermes_constants.py` of Hermes Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`).

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use nix::unistd::{User, getuid};
use rustix::fs::{Access, access};

use crate::errors::runtime_error;
use crate::host::{EnvMap, Host};
use crate::paths::{absolute, tidy};
use crate::text::python_strip;

const TEMPORARY_NAMES: [&str; 3] = ["TMPDIR", "TMP", "TEMP"];
/// The temporary folder that Hermes set itself. Another value in the variables above is a choice of the user.
const SCRATCH_MARKER: &str = "HERMES_SCRATCH_DIR";

/// The home folder that the system has for this account.
pub(crate) fn account_home() -> Option<PathBuf> {
    User::from_uid(getuid()).ok().flatten().map(|user| user.dir)
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn is_filled(value: &OsString) -> bool {
    !value.is_empty()
}

/// What a command will see as its home, while its environment is made.
struct Homes<'a> {
    host: &'a Host,
    env: &'a EnvMap,
}

impl Homes<'_> {
    /// The value for the command, or else the one of this program.
    fn value(&self, name: &str) -> String {
        let name = OsStr::new(name);
        let own = self.env.get(name).filter(|value| is_filled(value));
        own.or_else(|| self.host.env.get(name))
            .map_or_default(|value| python_strip(&value.to_string_lossy()).to_owned())
    }

    /// The path in the form in which two of them can be compared.
    fn full(&self, path: &str) -> OsString {
        let path = python_strip(path);
        if path.is_empty() {
            OsString::new()
        } else {
            absolute(&self.host.expand_user(path)).into()
        }
    }

    /// `<home>/home`, when it exists. A profile can have its own home folder for the programs it starts.
    fn of_profile(&self) -> Option<String> {
        let name = OsStr::new("HERMES_HOME");
        let own = self.env.get(name).filter(|value| is_filled(value));
        let home = own.or_else(|| self.host.env.get(name).filter(|value| is_filled(value)))?;
        let home = tidy(&self.host.expand_all(&home.to_string_lossy())).join("home");
        home.is_dir().then(|| text(&home))
    }

    fn are_same(&self, home: &str, other: &str) -> bool {
        self.full(home) == self.full(other)
    }

    /// The home folder of the account, also when this program runs with the home of a profile. The path stays as it is
    /// written.
    fn of_account(&self, profile: Option<&str>) -> String {
        let (drive, path) = (self.value("HOMEDRIVE"), self.value("HOMEPATH"));
        let on_drive = if drive.is_empty() || path.is_empty() {
            String::new()
        } else if path.starts_with(['\\', '/']) {
            drive + &path
        } else {
            text(&Path::new(&drive).join(path))
        };
        let account = account_home().map_or_default(|home| python_strip(&text(&home)).to_owned());
        let expanded = text(&self.host.expand_user("~"));
        [
            self.value("HERMES_REAL_HOME"),
            self.value("HOME"),
            account,
            self.value("USERPROFILE"),
            on_drive,
            if expanded == "~" {
                String::new()
            } else {
                expanded
            },
        ]
        .into_iter()
        .filter(|home| !home.is_empty())
        .find(|home| profile.is_none_or(|profile| !self.are_same(home, profile)))
        .unwrap_or_else(|| text(&temporary_folder(&self.host.env)))
    }

    /// The new `HOME` for the command, or nothing when it keeps the one it has.
    fn changed(&self, profile: Option<String>, account: &str) -> Option<String> {
        let mode = self.value("TERMINAL_HOME_MODE").to_lowercase();
        let current = self.value("HOME");
        let is_of_profile = |home: &str| {
            let profile = profile.as_deref();
            profile.is_some_and(|profile| self.are_same(home, profile))
        };
        let repaired = (!self.are_same(account, &current)).then(|| account.to_owned());
        match mode.as_str() {
            "profile" | "isolated" | "profile_home" | "profile-home" => profile,
            "real" | "host" | "user" | "real_home" | "real-home" => repaired,
            _ if self.host.is_container && profile.is_some() => profile,
            _ if current.is_empty() || is_of_profile(&current) => repaired,
            _ => None,
        }
    }
}

/// Gives a command its home folder and its temporary folder: `HERMES_REAL_HOME`, and `HOME` when the setting
/// `terminal.home_mode` changes it.
pub(crate) fn apply_home(host: &Host, env: &mut EnvMap) {
    let homes = Homes { host, env };
    let profile = homes.of_profile();
    let account = homes.of_account(profile.as_deref());
    env.insert("HERMES_REAL_HOME".into(), account.clone().into());
    let homes = Homes { host, env };
    if let Some(home) = homes.changed(profile, &account) {
        env.insert("HOME".into(), home.into());
    }
    apply_scratch(host, env);
}

/// Points the temporary folder at the home, because the one of the system is often in memory. A folder that the user
/// chose stays.
pub(crate) fn apply_scratch(host: &Host, env: &mut EnvMap) {
    let value = |name: &str| {
        env.get(OsStr::new(name))
            .map(|value| value.to_string_lossy())
    };
    let ours = value(SCRATCH_MARKER).unwrap_or_default();
    let is_chosen = |name: &str| {
        let chosen = value(name).unwrap_or_default();
        // Hermes takes the spaces off one side of this comparison only.
        let chosen = python_strip(&chosen);
        !chosen.is_empty() && chosen != ours
    };
    if TEMPORARY_NAMES.into_iter().any(is_chosen) {
        return;
    }
    let home = value("HERMES_HOME").unwrap_or_default();
    let home = match python_strip(&home) {
        "" => host.hermes_home.clone(),
        home => host.expand_all(home),
    };
    let scratch = tidy(&home).join("cache/scratch");
    if fs::create_dir_all(&scratch).is_ok() {
        (host.close_folder)(&scratch);
    }
    for name in TEMPORARY_NAMES.into_iter().chain([SCRATCH_MARKER]) {
        env.insert(name.into(), scratch.clone().into());
    }
}

fn is_writable(folder: &Path) -> bool {
    folder.is_dir() && access(folder, Access::WRITE_OK | Access::EXEC_OK).is_ok()
}

/// The first usual temporary folder that this program can write in (`tempfile.gettempdir`).
pub(crate) fn temporary_folder(env: &EnvMap) -> PathBuf {
    let here = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"));
    let named = ["TMPDIR", "TEMP", "TMP"]
        .into_iter()
        .filter_map(|name| env.get(OsStr::new(name)))
        .filter(|value| is_filled(value))
        .map(PathBuf::from);
    let usual = ["/tmp", "/var/tmp", "/usr/tmp"].map(PathBuf::from);
    named
        .chain(usual)
        .map(|folder| absolute(&folder))
        .find(|folder| is_writable(folder))
        .unwrap_or(here)
}

/// The folder for the files of a shell.
pub(crate) fn shell_folder(host: &Host) -> PathBuf {
    let chosen = ["TERMINAL_TEMP_DIR", "TMPDIR", "TMP", "TEMP"]
        .into_iter()
        .filter_map(|name| Some((name, PathBuf::from(host.env.get(OsStr::new(name))?))))
        .find(|(name, path)| path.is_absolute() && (*name != "TERMINAL_TEMP_DIR" || path.is_dir()));
    if let Some((_, path)) = chosen {
        return path;
    }
    let own = tidy(&host.hermes_home).join("cache/terminal");
    if own.is_absolute() && fs::create_dir_all(&own).is_ok() && is_writable(&own) {
        own
    } else {
        temporary_folder(&host.env)
    }
}

/// `Path.home()`. A `HOME` that names no folder is an error in Python.
pub(crate) fn user_folder(host: &Host) -> io::Result<PathBuf> {
    let home = host.expand_user("~");
    if home.as_os_str() == "~" {
        return Err(runtime_error("Could not determine home directory."));
    }
    Ok(home)
}
