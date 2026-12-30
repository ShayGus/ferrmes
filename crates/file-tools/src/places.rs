//! The homes of the person, of Hermes and of this program. The guards compare each path with them.

use std::{fs, path::Path, sync::LazyLock};

use ferrmes_plugin_library::ProgramFolder;
use nix::unistd::{User, getuid};

use crate::{
    posix::{PathError, is_absolute, is_inside, join, name, normal, os, parent, real, text},
    python::strip,
};

/// Reads one variable of the environment. The tests have their own.
pub(crate) type Variable<'v> = &'v dyn Fn(&str) -> Option<String>;

/// The homes at the time of one call. A path here is a text of [`crate::posix`].
#[derive(Clone, Debug)]
pub(crate) struct Places {
    /// `~` of this process.
    home: String,
    /// `~` in a path of the model, when it is not [`home`](Self::home) (`get_subprocess_home`).
    tool_home: Option<String>,
    /// `get_hermes_home`
    pub(crate) hermes_home: String,
    /// `_guard_homes`. The home of another account is not here: Hermes looks for it in a path such as `~root/.ssh`, but
    /// the tools expand each path before they ask.
    pub(crate) guarded_homes: Vec<String>,
    /// `_hermes_dirs`: the active home and the root.
    pub(crate) hermes_dirs: Vec<String>,
    /// `_credential_store_dirs`: [`hermes_dirs`](Self::hermes_dirs) and the home of each profile.
    pub(crate) hermes_homes: Vec<String>,
    /// `_hermes_exempt_homes`
    pub(crate) own_trees: Vec<String>,
    /// `get_safe_write_roots`. An empty list allows each place.
    pub(crate) safe_roots: Vec<String>,
    /// This program and its Python. A change of them stops the next start.
    pub(crate) runtime: Vec<String>,
}

impl Places {
    /// What `~` is in a path of the model.
    pub(crate) fn home(&self) -> &str {
        self.tool_home.as_deref().unwrap_or(&self.home)
    }

    pub(crate) fn new(hermes_home: &Path, variable: Variable<'_>) -> Self {
        let set = |name: &str| variable(name).filter(|value| !value.is_empty());
        let home = process_home(variable);
        let hermes_home = text(hermes_home);
        let usual_home = join(
            &home,
            &format!(
                ".hermes{}",
                set("HERMES_DATA_DIR_SUFFIX").unwrap_or_default()
            ),
        );
        // Hermes looks here only when `HERMES_HOME` is set. Its launcher and its gateway always set it.
        let profile_home = Some(join(&hermes_home, "home")).filter(|home| os(home).is_dir());
        let real_home = real_home(variable, &home, profile_home.as_deref());
        let tool_home = tool_home(variable, &real_home, profile_home.as_deref());

        let mut guarded_homes: Vec<String> = Vec::new();
        for candidate in [
            Some(&home),
            Some(&real_home),
            tool_home.as_ref(),
            profile_home.as_ref(),
        ] {
            push_new(&mut guarded_homes, candidate.map(|home| real(home)));
        }

        let root = hermes_root(&usual_home, &hermes_home);
        let mut hermes_dirs = Vec::new();
        push_new(&mut hermes_dirs, [real(&hermes_home), real(&root)]);
        let mut hermes_homes = hermes_dirs.clone();
        push_new(&mut hermes_homes, profile_homes(&root));

        let mut own_trees = vec![real(&hermes_home)];
        let profile = named_profile_home(&own_trees[0], &root);
        push_new(
            &mut own_trees,
            profile.map(|home| real(parent(parent(&home)))),
        );

        let safe_roots = set("HERMES_WRITE_SAFE_ROOT").unwrap_or_default();
        let mut places = Self {
            home,
            tool_home,
            hermes_home,
            guarded_homes,
            hermes_dirs,
            hermes_homes,
            own_trees,
            safe_roots: Vec::new(),
            runtime: RUNTIME.clone(),
        };
        places.safe_roots = safe_roots
            .split(':')
            .filter(|root| !root.is_empty())
            .map(|root| real(&absolute(&places.expand_user(root))))
            .collect();
        places.safe_roots.sort_unstable();
        places.safe_roots.dedup();
        places
    }

    /// `os.path.expanduser`: `~` is the home of this process.
    pub(crate) fn expand_user(&self, path: &str) -> String {
        expand_user(path, &self.home)
    }

    /// `_guard_homes(path)`: `self.guarded_homes` plus the named account's home when `path`
    /// starts with `~account/...`, so `~root/.ssh/authorized_keys` and `~root/.bashrc` stay guarded.
    pub(crate) fn guarded_homes_for(&self, path: &str) -> Vec<String> {
        let mut homes = self.guarded_homes.clone();
        if let Some(rest) = path.strip_prefix('~')
            && !rest.is_empty()
            && !rest.starts_with('/')
            && !rest.starts_with('\\')
        {
            let account = rest.split(['/', '\\']).next().unwrap_or_default();
            if let Some(account_home) = home_of(account) {
                push_new(&mut homes, [real(&account_home)]);
            }
        }
        homes
    }

    /// [`expand`](Self::expand) for a path of the model.
    ///
    /// # Errors
    ///
    /// The error of `pwd.getpwnam` for a name such as `~\ud800`.
    pub(crate) fn try_expand(&self, path: &str) -> Result<String, PathError> {
        if let Some(rest) = path.strip_prefix('~') {
            let account = rest.split('/').next().unwrap_or_default();
            PathError::check(account, "embedded null byte")?;
        }
        Ok(self.expand(path))
    }

    /// `_expand_tilde`: `~` is the home that the commands of the terminal have.
    pub(crate) fn expand(&self, path: &str) -> String {
        match &self.tool_home {
            Some(home) if path == "~" => home.clone(),
            Some(home) if path.starts_with("~/") => join(home, &path[2..]),
            _ => self.expand_user(path),
        }
    }
}

fn push_new(list: &mut Vec<String>, items: impl IntoIterator<Item = String>) {
    for item in items {
        if !list.contains(&item) {
            list.push(item);
        }
    }
}

/// The program and its Python. They cannot change while it runs.
static RUNTIME: LazyLock<Vec<String>> = LazyLock::new(|| {
    let program = std::env::current_exe().ok();
    let folder = ProgramFolder::of_this_program().ok().flatten();
    let environment = folder.map(|folder| folder.environment());
    let mut runtime = Vec::new();
    for path in [program, environment].into_iter().flatten() {
        push_new(&mut runtime, [real(&text(&path))]);
    }
    runtime
});

/// `os.path.abspath` without the last look for `..`.
fn absolute(path: &str) -> String {
    if is_absolute(path) {
        return path.to_owned();
    }
    let folder = std::env::current_dir().map_or_else(|_| "/".to_owned(), |folder| text(&folder));
    join(&folder, path)
}

fn home_of(account: &str) -> Option<String> {
    User::from_name(account)
        .ok()
        .flatten()
        .map(|user| text(&user.dir))
}

fn home_of_this_account() -> Option<String> {
    User::from_uid(getuid())
        .ok()
        .flatten()
        .map(|user| text(&user.dir))
}

fn process_home(variable: Variable<'_>) -> String {
    let home = variable("HOME")
        .or_else(home_of_this_account)
        .unwrap_or_else(|| "~".to_owned());
    // `HOME=/` would give `//x`.
    let trimmed = home.trim_end_matches('/');
    if trimmed.is_empty() {
        "/".to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn expand_user(path: &str, home: &str) -> String {
    let Some(rest) = path.strip_prefix('~') else {
        return path.to_owned();
    };
    let (account, rest) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    let home = if account.is_empty() {
        Some(home.to_owned())
    } else {
        home_of(account)
    };
    match home {
        Some(home) => {
            let whole = format!("{}{rest}", home.trim_end_matches('/'));
            if whole.is_empty() {
                "/".to_owned()
            } else {
                whole
            }
        }
        None => path.to_owned(),
    }
}

/// `get_real_home`: the home of the person, also when `HOME` is the one of a profile.
fn real_home(variable: Variable<'_>, home: &str, profile_home: Option<&str>) -> String {
    let comparable = |path: &str| normal(&absolute(&expand_user(strip(path), home)));
    let profile_home = profile_home.map(comparable);
    ["HERMES_REAL_HOME", "HOME"]
        .into_iter()
        .map(variable)
        .chain([
            home_of_this_account(),
            variable("USERPROFILE"),
            Some(home.to_owned()),
        ])
        .flatten()
        .map(|candidate| strip(&candidate).to_owned())
        .find(|candidate| !candidate.is_empty() && profile_home != Some(comparable(candidate)))
        .unwrap_or_else(|| text(&std::env::temp_dir()))
}

/// `get_subprocess_home`
fn tool_home(
    variable: Variable<'_>,
    real_home: &str,
    profile_home: Option<&str>,
) -> Option<String> {
    let trimmed =
        |name: &str| variable(name).map_or_else(String::new, |value| strip(&value).to_owned());
    let comparable = |path: &str| {
        if path.is_empty() {
            String::new()
        } else {
            normal(&absolute(&expand_user(path, real_home)))
        }
    };
    let home = trimmed("HOME");
    let repaired = || (comparable(real_home) != comparable(&home)).then(|| real_home.to_owned());
    match trimmed("TERMINAL_HOME_MODE").to_lowercase().as_str() {
        "profile" | "isolated" | "profile_home" | "profile-home" => profile_home.map(str::to_owned),
        "real" | "host" | "user" | "real_home" | "real-home" => repaired(),
        _ => {
            if let Some(profile_home) = profile_home
                && is_container(variable)
            {
                return Some(profile_home.to_owned());
            }
            let is_profile_home =
                profile_home.is_some_and(|profile| comparable(profile) == comparable(&home));
            if home.is_empty() || is_profile_home {
                repaired()
            } else {
                None
            }
        }
    }
}

/// The signs of a container for which Hermes looks.
fn is_container(variable: Variable<'_>) -> bool {
    static HAS_FILES: LazyLock<bool> = LazyLock::new(|| {
        const RUNTIMES: [&str; 3] = ["kubepods", "containerd", "crio"];
        let names = |text: &str, names: &[&str]| names.iter().any(|name| text.contains(name));
        let read = |path| fs::read_to_string(path).unwrap_or_default();
        let groups = read("/proc/1/cgroup");
        Path::new("/.dockerenv").exists()
            || Path::new("/run/.containerenv").exists()
            || names(&groups, &RUNTIMES)
            || names(&groups, &["docker", "podman", "/lxc/"])
            // Another line can name a container that this computer runs.
            || read("/proc/self/mountinfo")
                .lines()
                .any(|line| line.split_whitespace().nth(4) == Some("/") && names(line, &RUNTIMES))
    });
    variable("KUBERNETES_SERVICE_HOST").is_some_and(|host| !host.is_empty()) || *HAS_FILES
}

/// `_hermes_root_of`: a home of a profile is `<root>/profiles/<name>`.
fn hermes_root(usual_home: &str, hermes_home: &str) -> String {
    if is_inside(&real(hermes_home), &real(usual_home)) {
        return usual_home.to_owned();
    }
    let home = without_dots(hermes_home);
    let folder = parent(&home);
    if name(folder) == "profiles" {
        parent(folder).to_owned()
    } else {
        hermes_home.to_owned()
    }
}

/// `_apply_pardir`: like `normpath`, but `..` after a link goes up from the target of the link, as on the disk.
fn without_dots(path: &str) -> String {
    let mut whole = "/".to_owned();
    for part in absolute(path).split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if os(&whole).is_symlink() {
                    whole = real(&whole);
                }
                whole.truncate(parent(&whole).len());
            }
            _ => whole = join(&whole, part),
        }
    }
    whole
}

fn profile_homes(root: &str) -> Vec<String> {
    let Ok(entries) = fs::read_dir(os(&join(root, "profiles"))) else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .map(|path| real(&text(&path)))
        .collect()
}

/// `named_profile_home`: `<root>/profiles/<name>`, if `path` is that folder or below it.
fn named_profile_home(path: &str, default_root: &str) -> Option<String> {
    let mut current = path;
    loop {
        let folder = parent(current);
        if name(folder) == "profiles"
            && !name(current).starts_with('.')
            && holds_profiles(parent(folder), default_root)
        {
            return Some(current.to_owned());
        }
        if name(current) == ".hermes" || folder == current {
            return None;
        }
        current = folder;
    }
}

/// `_is_hermes_profiles_root`
fn holds_profiles(root: &str, default_root: &str) -> bool {
    name(root) == ".hermes"
        || ["config.yaml", ".env", "state.db"]
            .iter()
            .any(|marker| os(&join(root, marker)).exists())
        || os(&join(root, "profiles/.deleted")).is_dir()
        || real(root) == real(default_root)
}
