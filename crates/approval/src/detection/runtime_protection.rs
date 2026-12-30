//! Runtime self-deletion protection (prevents deleting the running interpreter/venv).
//!
//! Ported from Hermes Agent v1.0.8 `agent/runtime_self_protection.py` (MIT, see `test-kit/HERMES-LICENSE`).

use std::path::Path;
use std::sync::LazyLock;

use ferrmes_redact::pattern::Flags;
use ferrmes_redact::python::{is_space, lines};

use crate::detection::OsFamily;
use crate::fnmatch::shlex_split_posix;
use crate::python_path::{
    basename, can_enter, drive_len, expanduser, expandvars, isabs, join, normpath, process_home,
    realpath, separators,
};
use crate::re::Re;

const COMMAND_PREFIXES: &[&str] = &["sudo", "command", "nohup", "exec", "env", "nice", "time"];
const DELETING_COMMANDS: &[&str] = &["rm", "rmdir", "rd", "del", "erase", "remove-item", "ri"];
const DIRECTORY_CHANGE_COMMANDS: &[&str] = &["cd", "pushd"];
const DIRECTORY_POP_COMMANDS: &[&str] = &["popd"];
const MAX_CANDIDATE_CWDS: usize = 8;

static FIND_DELETE_RE: LazyLock<Re> =
    LazyLock::new(|| Re::with(r"(?:^|\s)-(?:delete|exec\s+rm\b)", Flags::IGNORE_CASE));

static UV_INSTALL_DIR_RE: LazyLock<Re> = LazyLock::new(|| {
    Re::new(
        r"(?i)(?P<root>.*[/\\](?:uv[/\\])?python[/\\]cpython-(?P<version>\d+(?:\.\d+)*)(?:[-_][^/\\]*)?)(?:[/\\].*)?$",
    )
});

static WIN_DRIVE_FROM_POSIX_RE: LazyLock<Re> =
    LazyLock::new(|| Re::new(r"^/(?:(mnt)/)?([a-zA-Z])/(.+)$"));

static ENV_PREFIX_RE: LazyLock<Re> = LazyLock::new(|| Re::new(r"^[A-Za-z_][A-Za-z0-9_]*="));

static SEGMENT_SEP_RE: LazyLock<Re> = LazyLock::new(|| Re::new(r"(\n|&&|\|\||[;|])"));

static COMMENT_RE: LazyLock<Re> = LazyLock::new(|| Re::new(r"(?:^|[\s;&|()])#"));

static HOME_WORD_RE: LazyLock<Re> = LazyLock::new(|| Re::new(r"\bHOME\b"));

static UNMODELED_CD_RE: LazyLock<Re> =
    LazyLock::new(|| Re::new(r"(?<![\w./-])(?:cd|pushd|popd)(?![\w./-])"));

static WIN_SLASH_OPT_RE: LazyLock<Re> = LazyLock::new(|| Re::new(r"^/[A-Za-z]$"));

static EXPANSION_GLOB_RE: LazyLock<Re> = LazyLock::new(|| Re::new(r"[$`%*?[]"));

/// Runtime paths guarded against agent self-deletion.
#[derive(Clone, Debug)]
pub struct RuntimeProtectionConfig {
    pub executable: String,
    pub prefix: String,
    pub base_executable: String,
    pub cwd: String,
    pub home: String,
    pub cdpath_set: bool,
    pub os_family: OsFamily,
    /// Reads a variable of the environment. The values stay where they are, because some are secrets.
    pub variable: fn(&str) -> Option<String>,
}

impl Default for RuntimeProtectionConfig {
    fn default() -> Self {
        Self {
            executable: String::new(),
            prefix: String::new(),
            base_executable: String::new(),
            cwd: String::new(),
            home: String::new(),
            cdpath_set: false,
            os_family: OsFamily::default(),
            variable: |_| None,
        }
    }
}

impl RuntimeProtectionConfig {
    /// Snapshot from the current process environment.
    #[must_use]
    pub fn from_process() -> Self {
        let executable = std::env::current_exe()
            .ok()
            .map_or_default(|p| p.to_string_lossy().into_owned());
        let prefix = std::env::var("VIRTUAL_ENV").unwrap_or_default();
        let cwd = std::env::current_dir()
            .ok()
            .map_or_default(|p| p.to_string_lossy().into_owned());
        let cdpath_set = !std::env::var("CDPATH").unwrap_or_default().is_empty();
        Self {
            executable,
            prefix,
            base_executable: String::new(),
            cwd,
            home: process_home(),
            cdpath_set,
            os_family: OsFamily::current(),
            variable: |name| std::env::var(name).ok(),
        }
    }

    #[must_use]
    pub fn protected_entries(&self) -> Vec<(String, String)> {
        let mut entries = Vec::new();
        let exe = self.normalize_path(&self.executable);
        if !exe.is_empty() {
            entries.push((
                exe.clone(),
                "the Python interpreter this ferrmes runtime is running from".to_owned(),
            ));
        }
        let venv = self.normalize_path(&self.prefix);
        if !venv.is_empty() && venv != exe {
            entries.push((venv, "this ferrmes runtime's own virtualenv".to_owned()));
        }
        let pyvenv = pyvenv_home(&self.prefix);
        let base_dir = if pyvenv.is_empty() {
            self.normalize_path(&self.base_executable)
        } else {
            self.normalize_path(&pyvenv)
        };
        if !base_dir.is_empty() {
            entries.push((
                base_dir.clone(),
                "the base interpreter this ferrmes venv depends on".to_owned(),
            ));
            let slash_base = base_dir.replace('\\', "/");
            if let Some(caps) = UV_INSTALL_DIR_RE.match_at(&slash_base, 0)
                && let Some(root_m) = caps.named("root")
                && let Some(ver_m) = caps.named("version")
            {
                let uv_root = self.normalize_path(root_m.as_str());
                if !uv_root.is_empty() {
                    entries.push((
                        uv_root,
                        format!(
                            "the uv-managed Python install this ferrmes venv depends on ({})",
                            ver_m.as_str()
                        ),
                    ));
                }
            }
        }
        entries
    }

    fn expand_tilde(&self, raw: &str) -> String {
        expanduser(raw, &self.home, self.os_family)
    }

    fn expand_env_vars(&self, raw: &str) -> String {
        expandvars(raw, |name| {
            (self.variable)(name)
                .or_else(|| (name == "HOME" && !self.home.is_empty()).then(|| self.home.clone()))
        })
    }

    #[must_use]
    pub fn normalize_path(&self, raw: &str) -> String {
        let path = raw.trim_matches(is_space);
        if path.is_empty() {
            return String::new();
        }
        let unquoted = ['"', '\'']
            .into_iter()
            .find_map(|quote| path.strip_prefix(quote)?.strip_suffix(quote));
        let mut path = self.expand_env_vars(&self.expand_tilde(unquoted.unwrap_or(path)));
        if self.os_family == OsFamily::Windows {
            if let Some(found) = WIN_DRIVE_FROM_POSIX_RE.find(&path, 0)
                && let (Some(drive), Some(rest)) = (found.get(2), found.get(3))
            {
                path = format!("{}:\\{}", drive.as_str(), rest.as_str());
            }
            path = path.replace('/', "\\");
        }
        let path = normpath(&path, self.os_family);
        self.normcase(realpath(&path, &self.cwd, self.os_family))
    }

    /// `os.path.normcase`
    fn normcase(&self, path: String) -> String {
        if self.os_family == OsFamily::Windows {
            path.replace('/', "\\").to_lowercase()
        } else {
            path
        }
    }

    /// Description of the protected runtime path `path` touches, else `None`.
    #[must_use]
    pub fn is_protected_path(&self, path: &str, follow: bool) -> Option<String> {
        let resolved = if follow {
            self.normalize_path(path)
        } else {
            let (parent, leaf) = split_entry(path, self.os_family);
            let parent = self.normalize_path(if parent.is_empty() { "." } else { &parent });
            if parent.is_empty() {
                parent
            } else {
                self.normcase(join(&parent, &leaf, self.os_family))
            }
        };
        if resolved.is_empty() {
            return None;
        }
        let sep = if self.os_family == OsFamily::Windows {
            '\\'
        } else {
            '/'
        };
        for (protected, description) in self.protected_entries() {
            if paths_overlap(&resolved, &protected, sep) {
                return Some(description);
            }
        }
        None
    }

    /// Description of the runtime path `command` would delete, else `None`.
    #[must_use]
    pub fn command_deletes_runtime(&self, command: &str) -> Option<String> {
        if command.chars().all(is_space) {
            return None;
        }
        let protected = self.protected_entries();
        if protected.is_empty() {
            return None;
        }
        let start = if self.cwd.is_empty() {
            String::new()
        } else {
            self.normalize_path(&self.cwd)
        };
        let mut walk = ShellWalk::new(
            vec![start],
            command.contains("CDPATH") || self.cdpath_set,
            COMMENT_RE.is_match(command),
        );
        let home_known = !HOME_WORD_RE.is_match(command);

        let parts = split_keeping_separators(command);
        let mut idx = 0usize;
        while idx < parts.len() {
            let segment = parts[idx];
            let joiner = parts.get(idx + 1).copied().unwrap_or("");
            idx += 2;
            let raw = split_words(segment);
            let words = strip_prefixes(&raw);
            if raw.is_empty() || (raw.len() == 1 && raw[0] == "\\") {
                walk.prev_joiner = if walk.prev_joiner == "|" {
                    "|".to_owned()
                } else {
                    joiner.to_owned()
                };
                continue;
            }
            if words.is_empty() {
                walk.trusted = false;
                let cwds = walk.cwds.clone();
                walk.step(cwds, false, joiner);
                continue;
            }
            if is_directory_change(&raw, self.os_family) && walk.prev_joiner != "|" && joiner != "|"
            {
                let change = self.parse_directory_change(&raw, segment, home_known);
                let (after, certain) = walk.after_directory_change(&change, self.os_family);
                walk.step(after, certain, joiner);
                continue;
            }
            let cmd_name = basename(&words[0], self.os_family).to_lowercase();
            if let Some(hit) = self.segment_deletes_runtime(segment, &words, &cmd_name, &walk.cwds)
            {
                return Some(hit);
            }
            walk.trusted = false;
            let unmodeled_cd = UNMODELED_CD_RE.is_match(segment);
            let next_cwds = if unmodeled_cd {
                let mut extended = walk.cwds.clone();
                extended.push(String::new());
                cap_cwds(extended)
            } else {
                walk.cwds.clone()
            };
            walk.step(next_cwds, false, joiner);
        }
        None
    }

    fn resolve_target(&self, raw: &str, cwd: &str) -> String {
        let word = raw.trim_matches(is_space).trim_matches(['"', '\'']);
        if word.is_empty() {
            return String::new();
        }
        let expanded = self.expand_env_vars(&self.expand_tilde(word));
        if isabs(&expanded, self.os_family) || cwd.is_empty() {
            word.to_owned()
        } else {
            join(cwd, word, self.os_family)
        }
    }

    fn parse_directory_change(
        &self,
        words: &[String],
        segment: &str,
        home_known: bool,
    ) -> DirectoryChange {
        let name = words[0].to_lowercase();
        if DIRECTORY_POP_COMMANDS.contains(&name.as_str()) {
            return DirectoryChange::unknown();
        }
        if name == "pushd"
            && (words.len() != 2 || words[1].is_empty() || words[1].starts_with(['+', '-']))
        {
            return DirectoryChange::unknown();
        }
        let mut options = Vec::new();
        let mut operands = Vec::new();
        for word in &words[1..] {
            if word == "-" || word == "--" {
                return DirectoryChange::unknown();
            }
            if (word.starts_with('-') && operands.is_empty())
                || (self.os_family == OsFamily::Windows && WIN_SLASH_OPT_RE.is_match(word))
            {
                options.push(word.as_str());
            } else {
                operands.push(word.as_str());
            }
        }
        let target = operands.first().copied().unwrap_or("~");
        if target.contains('\'') || target.contains('"') || EXPANSION_GLOB_RE.is_match(target) {
            return DirectoryChange::unknown();
        }
        let expanded = self.expand_tilde(target);
        if target.starts_with('~')
            && (expanded.starts_with('~') || !home_known || segment.contains(['"', '\'', '\\']))
        {
            return DirectoryChange::unknown();
        }
        let plain = operands.len() <= 1 && options.iter().all(|&o| o == "-L");
        let physical = options
            .iter()
            .any(|o| o.starts_with('-') && o.contains('P'));
        DirectoryChange {
            target: expanded,
            plain,
            physical,
        }
    }

    fn uv_uninstall_target(&self, words: &[String]) -> Option<String> {
        let protected = self.protected_entries();
        let uv_entries: Vec<(String, String)> = protected
            .into_iter()
            .filter(|(_, desc)| desc.starts_with("the uv-managed Python install"))
            .collect();
        if uv_entries.is_empty() {
            return None;
        }
        let lowered: Vec<String> = words.iter().map(|w| w.to_lowercase()).collect();
        let python_at = lowered.iter().position(|w| w == "python")?;
        let uninstall_rel = lowered[python_at + 1..]
            .iter()
            .position(|w| w == "uninstall")?;
        let uninstall_at = python_at + 1 + uninstall_rel;
        let specs = &words[uninstall_at + 1..];
        for (root, description) in uv_entries {
            let slash_root = root.replace('\\', "/");
            let version = UV_INSTALL_DIR_RE
                .match_at(&slash_root, 0)
                .and_then(|found| found.named("version"))
                .map_or("", |m| m.as_str());
            let root_name = basename(&root, self.os_family);
            if specs
                .iter()
                .any(|spec| version_spec_matches(spec, version, root_name))
            {
                return Some(description);
            }
        }
        None
    }

    fn segment_deletes_runtime(
        &self,
        segment: &str,
        words: &[String],
        name: &str,
        cwds: &[String],
    ) -> Option<String> {
        if name == "uv" {
            return self.uv_uninstall_target(words);
        }
        let is_delete = DELETING_COMMANDS.contains(&name)
            || (name == "find" && FIND_DELETE_RE.is_match(segment));
        if !is_delete {
            return None;
        }
        for word in words[1..].iter().filter(|w| !w.starts_with('-')) {
            for cwd in cwds {
                let target = self.resolve_target(word, cwd);
                if let Some(hit) = self.is_protected_path(&target, true) {
                    return Some(hit);
                }
            }
        }
        None
    }
}

fn pyvenv_home(prefix: &str) -> String {
    if prefix.is_empty() {
        return String::new();
    }
    let Ok(content) = std::fs::read(Path::new(prefix).join("pyvenv.cfg")) else {
        return String::new();
    };
    let content = String::from_utf8_lossy(&content);
    let text = content.strip_prefix('\u{feff}').unwrap_or(&content);
    lines(text)
        .filter_map(|line| line.split_once('='))
        .find(|(key, _)| key.trim_matches(is_space).to_lowercase() == "home")
        .map_or_default(|(_, value)| value.trim_matches(is_space).to_owned())
}

fn paths_overlap(a: &str, b: &str, sep: char) -> bool {
    if a.is_empty() || b.is_empty() {
        return false;
    }
    if a == b {
        return true;
    }
    let a_prefix = format!("{a}{sep}");
    let b_prefix = format!("{b}{sep}");
    a.starts_with(&b_prefix) || b.starts_with(&a_prefix)
}

/// Directory entry split with trailing separators and `.` components dropped.
#[must_use]
pub fn split_entry(path: &str, os_family: OsFamily) -> (String, String) {
    let separators = separators(os_family);
    let drive = if os_family == OsFamily::Windows {
        drive_len(path)
    } else {
        0
    };
    let root = drive + usize::from(path[drive..].starts_with(separators));
    let entry = &path[..path.trim_end_matches(separators).len().max(root)];
    let at = entry
        .rfind(separators)
        .map_or(drive, |separator| separator + 1);
    let (head, leaf) = entry.split_at(at);
    let parent = match head.trim_end_matches(separators) {
        "" => head,
        parent if parent.len() < root => head,
        parent => parent,
    };
    if leaf == "." && !parent.is_empty() {
        return split_entry(parent, os_family);
    }
    (parent.to_owned(), leaf.to_owned())
}

fn split_words(segment: &str) -> Vec<String> {
    shlex_split_posix(segment).unwrap_or_else(|| {
        segment
            .split(is_space)
            .filter(|word| !word.is_empty())
            .map(str::to_owned)
            .collect()
    })
}

fn strip_prefixes(words: &[String]) -> Vec<String> {
    let mut idx = 0usize;
    while idx < words.len() {
        let first = &words[idx];
        if COMMAND_PREFIXES.contains(&first.as_str()) {
            idx += 1;
            continue;
        }
        if first.contains('=') && !first.starts_with(['-', '/']) && ENV_PREFIX_RE.is_match(first) {
            idx += 1;
            continue;
        }
        break;
    }
    words[idx..].to_vec()
}

fn version_spec_matches(spec: &str, version: &str, uv_root_name: &str) -> bool {
    let s = spec.trim_matches(is_space).to_lowercase();
    if s.is_empty() {
        return false;
    }
    if matches!(s.as_str(), "--all" | "-a" | "all") {
        return true;
    }
    if s.starts_with('-') {
        return false;
    }
    if uv_root_name.to_lowercase().starts_with(&s) {
        return true;
    }
    s == version || (version.starts_with(&s) && version[s.len()..].starts_with('.'))
}

fn split_keeping_separators(command: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut last = 0usize;
    for place in SEGMENT_SEP_RE.find_all(command).map(|found| found.place(0)) {
        parts.push(&command[last..place.start]);
        parts.push(&command[place.clone()]);
        last = place.end;
    }
    parts.push(&command[last..]);
    parts
}

fn is_directory_change(raw: &[String], os_family: OsFamily) -> bool {
    let Some(first) = raw.first() else {
        return false;
    };
    let candidate = if os_family == OsFamily::Windows {
        first.to_lowercase()
    } else {
        first.clone()
    };
    DIRECTORY_CHANGE_COMMANDS.contains(&candidate.as_str())
        || DIRECTORY_POP_COMMANDS.contains(&candidate.as_str())
}

struct DirectoryChange {
    target: String,
    plain: bool,
    physical: bool,
}

impl DirectoryChange {
    fn unknown() -> Self {
        Self {
            target: String::new(),
            plain: false,
            physical: false,
        }
    }

    fn destination(&self, cwd: &str, os_family: OsFamily) -> String {
        if self.target.is_empty() || isabs(&self.target, os_family) {
            return self.target.clone();
        }
        if cwd.is_empty() {
            String::new()
        } else {
            join(cwd, &self.target, os_family)
        }
    }
}

fn cap_cwds(cwds: Vec<String>) -> Vec<String> {
    let mut unique = Vec::new();
    for c in cwds {
        if !unique.contains(&c) {
            unique.push(c);
        }
    }
    if unique.len() <= MAX_CANDIDATE_CWDS {
        return unique;
    }
    let keep = MAX_CANDIDATE_CWDS / 2;
    let mut trimmed = vec![String::new()];
    for item in &unique[unique.len() - keep..] {
        if !trimmed.contains(item) {
            trimmed.push(item.clone());
        }
    }
    trimmed
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "mirrors Hermes _ShellWalk state flags 1-for-1"
)]
struct ShellWalk {
    cwds: Vec<String>,
    list_cwds: Vec<String>,
    list_certain: bool,
    list_has_or: bool,
    trusted: bool,
    cdpath: bool,
    commented: bool,
    prev_joiner: String,
}

impl ShellWalk {
    fn new(cwds: Vec<String>, cdpath: bool, commented: bool) -> Self {
        Self {
            list_cwds: cwds.clone(),
            cwds,
            list_certain: true,
            list_has_or: false,
            trusted: true,
            cdpath,
            commented,
            prev_joiner: String::new(),
        }
    }

    fn after_directory_change(
        &self,
        change: &DirectoryChange,
        os_family: OsFamily,
    ) -> (Vec<String>, bool) {
        let mut moved: Vec<String> = self
            .cwds
            .iter()
            .map(|cwd| change.destination(cwd, os_family))
            .collect();
        if change.physical {
            moved.push(String::new());
        }
        if self.cdpath && !change.target.is_empty() && !isabs(&change.target, os_family) {
            let mut combined = self.cwds.clone();
            combined.extend(moved);
            combined.push(String::new());
            return (cap_cwds(combined), false);
        }
        let reachable = if self.trusted {
            let filtered: Vec<String> = moved
                .iter()
                .filter(|t| t.is_empty() || can_enter(t))
                .cloned()
                .collect();
            if filtered.is_empty() {
                vec![String::new()]
            } else {
                filtered
            }
        } else {
            moved.clone()
        };
        if self.list_has_or || self.commented {
            let mut combined = self.cwds.clone();
            combined.extend(reachable);
            return (cap_cwds(combined), false);
        }
        let certain = self.trusted
            && change.plain
            && !moved.is_empty()
            && moved.iter().all(|t| !t.is_empty())
            && reachable == moved;
        (cap_cwds(reachable), certain)
    }

    fn step(&mut self, after: Vec<String>, certain: bool, joiner: &str) {
        self.list_certain = self.list_certain && certain;
        let mut combined = self.list_cwds.clone();
        combined.extend(after.iter().cloned());
        self.list_cwds = cap_cwds(combined);
        if joiner == "&&" || joiner == "|" {
            self.cwds = after;
        } else if joiner == "||" {
            self.cwds = self.list_cwds.clone();
            self.list_has_or = true;
        } else {
            self.cwds = if self.list_certain {
                after
            } else {
                self.list_cwds.clone()
            };
            self.list_cwds = self.cwds.clone();
            self.list_certain = true;
            self.list_has_or = false;
        }
        joiner.clone_into(&mut self.prev_joiner);
    }
}
