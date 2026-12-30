//! Shared user skill-lock lookup for file and terminal write guards.
//!
//! Ported from Hermes Agent v1.0.8 `tools/skill_lock.py`, `tools/skill_usage.py`, and
//! `agent/skill_utils.py` (MIT, see `test-kit/HERMES-LICENSE`).

use std::{
    ffi::OsString,
    fs,
    os::unix::ffi::OsStrExt,
    path::{Component, Path, PathBuf},
};

use ferrmes_types::python_text::{decode, repr, shown};
use serde_json::Value;

use crate::{json_fmt::json_to_value, results::is_truthy_value};

/// Directories skipped by skill scanners (`EXCLUDED_SKILL_DIRS` in `agent/skill_utils.py`).
const EXCLUDED_SKILL_DIRS: &[&str] = &[
    ".git",
    ".github",
    ".hub",
    ".archive",
    ".curator_backups",
    ".locks",
    ".hermes-dist",
    ".venv",
    "venv",
    "node_modules",
    "site-packages",
    "__pycache__",
    ".tox",
    ".nox",
    ".pytest_cache",
    ".mypy_cache",
    ".ruff_cache",
];

/// Progressive-disclosure support directories inside a skill package (`SKILL_SUPPORT_DIRS`).
const SKILL_SUPPORT_DIRS: &[&str] = &["references", "templates", "assets", "scripts"];

/// Refusal when the agent tries to edit `skills/.usage.json` while any skill is locked.
pub const RECORD_REFUSAL: &str = "skills/.usage.json holds the user's skill locks, so the agent cannot change it while any skill is locked.";

/// Refusal when the agent tries to unlock a skill itself.
pub const UNLOCK_REFUSAL: &str = "Only the user can unlock a skill. Ask them to run `hermes curator unlock <skill>` themselves or use the lock switch in Desktop.";

/// Refusal for a locked skill (`skill_refusal` in `tools/skill_lock.py`).
#[must_use]
pub fn skill_refusal(name: &str) -> String {
    format!(
        "Skill '{name}' is locked by the user, so the agent cannot change it: skill_manage, \
         write_file, patch and terminal all refuse. Don't retry or work around it (no copying it \
         under another name); tell the user what you would change. They can unlock it with \
         `hermes curator unlock {name}` or the lock switch in Desktop."
    )
}

/// Fail-closed refusal when `skills/.usage.json` exists but cannot be read or parsed
/// (`UNREADABLE_RECORD_REFUSAL` in `tools/skill_lock.py`).
#[must_use]
pub fn unreadable_record_refusal(detail: &str) -> String {
    format!(
        "skills/.usage.json holds the user's skill locks but cannot be read right now ({detail}), \
         so the agent cannot tell which skills are locked and refuses to change any of them. Don't \
         retry or work around it (no copying a skill under another name); tell the user their lock \
         record is damaged — repairing or deleting that file restores the guards."
    )
}

/// Scope for matching ancestor directories of a locked skill (used by recursive terminal commands).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AncestorScope {
    /// Only paths at or inside the locked skill directory (or the lock record itself).
    #[default]
    None,
    /// Also count an ancestor directory that sits inside one of the skill roots.
    SkillsRoot,
    /// Count any non-root ancestor directory of a locked skill or the lock record.
    Any,
}

/// Loaded skill-lock state for a Hermes profile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkillLockState {
    /// Resolved path to `<hermes_home>/skills/.usage.json`.
    pub record_path: PathBuf,
    /// `(skill_name, resolved_skill_dir)` for locked skills, or for every discovered skill when
    /// `unreadable` is `Some` (fail-closed).
    pub locked_skills: Vec<(String, PathBuf)>,
    /// Resolved skill roots (`<hermes_home>/skills`, `skills.create_dir`, `skills.external_dirs`).
    pub skill_roots: Vec<PathBuf>,
    /// Read/parse error when `.usage.json` exists but cannot be read or parsed.
    pub unreadable: Option<String>,
}

impl SkillLockState {
    /// Loads skill-lock state for `hermes_home` using `<hermes_home>/skills` plus `extra_roots`.
    #[must_use]
    pub fn load(hermes_home: &Path, extra_roots: &[PathBuf]) -> Self {
        let local_skills = hermes_home.join("skills");
        let mut roots = Vec::with_capacity(1 + extra_roots.len());
        roots.push(local_skills);
        for extra in extra_roots {
            if !roots.contains(extra) {
                roots.push(extra.clone());
            }
        }
        Self::load_with_roots(hermes_home, &roots)
    }

    /// Loads skill-lock state using `skills.create_dir` and `skills.external_dirs` from `config`
    /// and variable lookup `env` (for `<home>/.env` + process environment).
    #[must_use]
    pub fn load_with_config(
        hermes_home: &Path,
        config: &Value,
        env: &dyn Fn(&str) -> Option<String>,
    ) -> Self {
        let roots = skill_dirs_from_config(hermes_home, config, env);
        Self::load_with_roots(hermes_home, &roots)
    }

    /// Loads skill-lock state using `skills.create_dir` and `skills.external_dirs` from a YAML
    /// config and variable lookup `env`.
    #[must_use]
    pub fn load_with_yaml(
        hermes_home: &Path,
        config: &ferrmes_yaml::Yaml,
        env: &dyn Fn(&str) -> Option<String>,
    ) -> Self {
        let roots = skill_dirs_from_yaml(hermes_home, config, env);
        Self::load_with_roots(hermes_home, &roots)
    }

    fn load_with_roots(hermes_home: &Path, roots: &[PathBuf]) -> Self {
        let record = usage_file_path(hermes_home);
        let record_path = realpath(&record);
        let skill_roots = roots.iter().map(|root| realpath(root)).collect();
        match locked_skill_names_strict(&record) {
            Ok(names) if names.is_empty() => Self {
                record_path,
                locked_skills: Vec::new(),
                skill_roots,
                unreadable: None,
            },
            Ok(names) => Self {
                record_path,
                locked_skills: discover_skill_dirs(roots, Some(&names)),
                skill_roots,
                unreadable: None,
            },
            // Fail closed: an unreadable lock record treats every skill in the profile as locked.
            Err(damage) => Self {
                record_path,
                locked_skills: discover_skill_dirs(roots, None),
                skill_roots,
                unreadable: Some(damage),
            },
        }
    }

    /// True when any discovered locked skill exists or `.usage.json` is damaged.
    #[must_use]
    pub const fn is_active(&self) -> bool {
        self.unreadable.is_some() || !self.locked_skills.is_empty()
    }

    /// Checks a list of already-resolved paths (`path_refusal` in `tools/skill_lock.py`).
    #[must_use]
    pub fn path_refusal(&self, resolved_paths: &[&Path]) -> Option<String> {
        if !self.is_active() {
            return None;
        }
        resolved_paths
            .iter()
            .find_map(|path| self.hit_resolved(path, AncestorScope::None))
    }

    /// Checks a single path (resolving symlinks first), with optional ancestor matching.
    #[must_use]
    pub fn hit(&self, path: &Path, ancestor: AncestorScope) -> Option<String> {
        if !self.is_active() {
            return None;
        }
        let resolved = realpath(path);
        self.hit_resolved(&resolved, ancestor)
    }

    fn hit_resolved(&self, resolved: &Path, ancestor: AncestorScope) -> Option<String> {
        let is_root = resolved == Path::new("/");
        let hits_record = resolved == self.record_path
            || (ancestor == AncestorScope::Any
                && !is_root
                && is_inside(&self.record_path, resolved));

        let hit_skill = self.locked_skills.iter().find(|(_, dir)| {
            if is_inside(resolved, dir) {
                return true;
            }
            if ancestor != AncestorScope::None && !is_root && is_inside(dir, resolved) {
                return ancestor == AncestorScope::Any
                    || self
                        .skill_roots
                        .iter()
                        .any(|root| is_inside(resolved, root));
            }
            false
        });

        if !hits_record && hit_skill.is_none() {
            return None;
        }

        match (&self.unreadable, hit_skill) {
            (Some(damage), _) => Some(unreadable_record_refusal(damage)),
            (None, Some((name, _))) if !hits_record => Some(skill_refusal(name)),
            (None, _) => Some(RECORD_REFUSAL.to_owned()),
        }
    }
}

/// Path to `<hermes_home>/skills/.usage.json`.
#[must_use]
pub fn usage_file_path(hermes_home: &Path) -> PathBuf {
    hermes_home.join("skills").join(".usage.json")
}

/// Resolves `<hermes_home>/skills`, `skills.create_dir`, and `skills.external_dirs` from a
/// parsed `ferrmes_yaml::Yaml` config.
#[must_use]
pub fn skill_dirs_from_yaml(
    hermes_home: &Path,
    config: &ferrmes_yaml::Yaml,
    env: &dyn Fn(&str) -> Option<String>,
) -> Vec<PathBuf> {
    skill_dirs_from_config(hermes_home, &config.to_json(), env)
}

/// Resolves `<hermes_home>/skills` followed by configured `skills.create_dir` and
/// `skills.external_dirs` (`get_all_skills_dirs` in `agent/skill_utils.py`).
#[must_use]
pub fn skill_dirs_from_config(
    hermes_home: &Path,
    config: &Value,
    env: &dyn Fn(&str) -> Option<String>,
) -> Vec<PathBuf> {
    let mut dirs = vec![hermes_home.join("skills")];
    for extra in extra_skill_dirs_from_config(hermes_home, config, env) {
        if !dirs.contains(&extra) {
            dirs.push(extra);
        }
    }
    dirs
}

/// Resolves configured `skills.create_dir` and `skills.external_dirs` (existing directories only,
/// skipping `<hermes_home>/skills` and duplicates). Accepts `skills.external_dirs` as either a
/// single string or a list of strings, matching Hermes `_config_str_list`.
#[must_use]
pub fn extra_skill_dirs_from_config(
    hermes_home: &Path,
    config: &Value,
    env: &dyn Fn(&str) -> Option<String>,
) -> Vec<PathBuf> {
    let home = env("HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from));
    extra_skill_dirs_with_env(hermes_home, config, home.as_deref(), env)
}

fn extra_skill_dirs_with_env(
    hermes_home: &Path,
    config: &Value,
    home: Option<&Path>,
    env: &dyn Fn(&str) -> Option<String>,
) -> Vec<PathBuf> {
    let Some(skills_cfg) = config.get("skills").and_then(Value::as_object) else {
        return Vec::new();
    };
    let local_resolved = realpath(&hermes_home.join("skills"));
    let mut result = Vec::new();

    if let Some(raw_create) = skills_cfg.get("create_dir").and_then(Value::as_str) {
        let entry = raw_create.trim();
        if !entry.is_empty() {
            let resolved = realpath(&expand_config_path(entry, hermes_home, home, env));
            if resolved != local_resolved && resolved.is_dir() {
                result.push(resolved);
            }
        }
    }

    for entry in config_str_list(skills_cfg.get("external_dirs")) {
        let resolved = realpath(&expand_config_path(&entry, hermes_home, home, env));
        if resolved == local_resolved || result.contains(&resolved) {
            continue;
        }
        if resolved.is_dir() {
            result.push(resolved);
        }
    }

    result
}

/// `_config_str_list` from `agent/skill_utils.py`: scalar string or list of entries.
fn config_str_list(raw: Option<&Value>) -> Vec<String> {
    let Some(raw) = raw else {
        return Vec::new();
    };
    match raw {
        Value::String(text) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                Vec::new()
            } else {
                vec![trimmed.to_owned()]
            }
        }
        Value::Array(items) => items
            .iter()
            .filter_map(|item| {
                let text = match item {
                    Value::String(text) => text.clone(),
                    Value::Null => "None".to_owned(),
                    Value::Bool(true) => "True".to_owned(),
                    Value::Bool(false) => "False".to_owned(),
                    other => other.to_string(),
                };
                let trimmed = text.trim();
                (!trimmed.is_empty()).then(|| trimmed.to_owned())
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// `locked_skill_names(strict=True)` from `tools/skill_usage.py`.
///
/// A missing file returns `Ok(Vec::new())`. An unreadable, invalid UTF-8, invalid JSON, or
/// non-object file returns an error formatted identically to Python/Hermes.
///
/// # Errors
///
/// Returns the Python-formatted read or parse error string when `.usage.json` exists but cannot be
/// read or parsed into a JSON object.
pub fn locked_skill_names_strict(record: &Path) -> Result<Vec<String>, String> {
    if !record.exists() {
        return Ok(Vec::new());
    }
    let path_str = decode(record.as_os_str().as_bytes());
    let bytes = fs::read(record).map_err(|error| os_error(&error, &path_str))?;
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
    let text = std::str::from_utf8(bytes).map_err(|error| utf8_error(bytes, &error))?;
    let data = ferrmes_types::Json::parse(text).map_err(|error| error.to_string())?;
    let data = json_to_value(&data);
    let Value::Object(skills) = data else {
        return Err(format!(
            "{} holds a JSON {}, not an object",
            shown(&path_str),
            json_type_name(&data)
        ));
    };
    let mut locked: Vec<String> = skills
        .into_iter()
        .filter(|(_, skill)| {
            skill
                .as_object()
                .is_some_and(|skill| skill.get("locked").is_some_and(is_truthy_value))
        })
        .map(|(name, _)| name)
        .collect();
    locked.sort_unstable();
    Ok(locked)
}

/// `_skill_dirs` from `tools/skill_lock.py`: discovers `(skill_name, realpath)` pairs across
/// `roots`, optionally filtered to `names`.
#[must_use]
pub fn discover_skill_dirs(roots: &[PathBuf], names: Option<&[String]>) -> Vec<(String, PathBuf)> {
    if names.is_some_and(<[String]>::is_empty) {
        return Vec::new();
    }
    let mut found: Vec<(String, PathBuf)> = Vec::new();
    for root in roots {
        let mut stack = vec![root.clone()];
        while let Some(folder) = stack.pop() {
            let Ok(entries) = fs::read_dir(&folder) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                    stack.push(path);
                    continue;
                }
                if entry.file_name() != "SKILL.md" {
                    continue;
                }
                let Some(skill) = folder.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                let is_wanted = names.is_none_or(|wanted| wanted.iter().any(|w| w == skill))
                    && !found.iter().any(|(existing, _)| existing == skill);
                if is_wanted && !is_excluded_skill_path(&path) {
                    found.push((skill.to_owned(), realpath(&folder)));
                }
            }
        }
    }
    found.sort_unstable();
    found
}

fn is_excluded_skill_path(path: &Path) -> bool {
    let has_excluded_component = path.components().any(|component| {
        matches!(component, Component::Normal(name) if name.to_str().is_some_and(|s| EXCLUDED_SKILL_DIRS.contains(&s)))
    });
    has_excluded_component || is_skill_support_path(path)
}

fn is_skill_support_path(path: &Path) -> bool {
    let mut folder = path.parent();
    while let Some(current) = folder {
        let Some(above) = current.parent() else {
            break;
        };
        if current
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|name| SKILL_SUPPORT_DIRS.contains(&name))
            && above.join("SKILL.md").exists()
        {
            return true;
        }
        folder = Some(above);
    }
    false
}

/// Resolves symlinks component by component like Python `os.path.realpath`, following dangling
/// symlinks and collapsing `..` even across missing segments.
#[must_use]
pub fn realpath(path: &Path) -> PathBuf {
    if let Ok(canon) = fs::canonicalize(path) {
        return canon;
    }
    let mut waiting: Vec<OsString> = Vec::new();
    let mut result = if path.is_absolute() {
        PathBuf::from("/")
    } else {
        std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"))
    };
    let push_parts = |waiting: &mut Vec<OsString>, target: &Path| {
        let parts: Vec<OsString> = target
            .components()
            .map(|part| part.as_os_str().to_owned())
            .collect();
        waiting.extend(parts.into_iter().rev());
    };
    push_parts(&mut waiting, path);
    // Match kernel / Python symlink loop limit (40); circular links stay in the path.
    let mut links_left = 40;
    while let Some(part) = waiting.pop() {
        if part == *"/" {
            result = PathBuf::from("/");
        } else if part == *".." {
            result.pop();
        } else if part != *"." {
            let next = result.join(&part);
            match fs::read_link(&next) {
                Ok(target) if links_left > 0 => {
                    links_left -= 1;
                    push_parts(&mut waiting, &target);
                }
                _ => result = next,
            }
        }
    }
    result
}

fn is_inside(path: &Path, root: &Path) -> bool {
    path == root || path.starts_with(root)
}

fn expand_config_path(
    entry: &str,
    hermes_home: &Path,
    home: Option<&Path>,
    env: &dyn Fn(&str) -> Option<String>,
) -> PathBuf {
    let expanded_vars = expand_vars(entry, env);
    let expanded = if let Some(home) = home {
        if expanded_vars == "~" {
            home.to_path_buf()
        } else if let Some(rest) = expanded_vars.strip_prefix("~/") {
            home.join(rest)
        } else {
            PathBuf::from(expanded_vars)
        }
    } else {
        PathBuf::from(expanded_vars)
    };
    if expanded.is_absolute() {
        expanded
    } else {
        hermes_home.join(expanded)
    }
}

/// Expands `$VAR` and `${VAR}` like `os.path.expandvars`, leaving unknown variables untouched.
fn expand_vars(text: &str, env: &dyn Fn(&str) -> Option<String>) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'$' && i + 1 < bytes.len() {
            if bytes[i + 1] == b'{'
                && let Some(rel_end) = text[i + 2..].find('}')
            {
                let name = &text[i + 2..i + 2 + rel_end];
                if !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                {
                    if let Some(value) = env(name) {
                        out.push_str(&value);
                    } else {
                        out.push_str(&text[i..=i + 2 + rel_end]);
                    }
                    i += 3 + rel_end;
                    continue;
                }
            } else if bytes[i + 1].is_ascii_alphabetic() || bytes[i + 1] == b'_' {
                let start = i + 1;
                let mut end = start + 1;
                while end < bytes.len()
                    && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_')
                {
                    end += 1;
                }
                let name = &text[start..end];
                if let Some(value) = env(name) {
                    out.push_str(&value);
                } else {
                    out.push_str(&text[i..end]);
                }
                i = end;
                continue;
            }
        }
        let ch = text[i..].chars().next().unwrap_or_default();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn os_error(error: &std::io::Error, path: &str) -> String {
    let text = error.to_string();
    match error.raw_os_error() {
        Some(number) => {
            let reason = text
                .strip_suffix(&format!(" (os error {number})"))
                .unwrap_or(&text);
            format!("[Errno {number}] {reason}: {}", repr(path))
        }
        None => text,
    }
}

fn utf8_error(bytes: &[u8], error: &std::str::Utf8Error) -> String {
    let start = error.valid_up_to();
    let damage = &bytes[start..];
    let (length, reason) = match (error.error_len(), damage) {
        (None, _) => (damage.len(), "unexpected end of data"),
        (Some(_), [0x80..=0xC1 | 0xF5.., ..]) => (1, "invalid start byte"),
        (Some(length), _) => (length, "invalid continuation byte"),
    };
    let what = match damage {
        [byte, ..] if length == 1 => format!("byte 0x{byte:02x} in position {start}"),
        _ => format!("bytes in position {start}-{}", start + length - 1),
    };
    format!("'utf-8' codec can't decode {what}: {reason}")
}

fn json_type_name(value: &Value) -> &'static str {
    match value {
        Value::Null => "NoneType",
        Value::Bool(_) => "bool",
        Value::Number(number) if number.is_f64() => "float",
        Value::Number(_) => "int",
        Value::String(_) => "str",
        Value::Array(_) => "list",
        Value::Object(_) => "dict",
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use tempfile::TempDir;

    use super::*;

    fn write_skill(root: &Path, rel: &str) -> PathBuf {
        let dir = root.join(rel);
        fs::create_dir_all(&dir).expect("create skill dir");
        fs::write(dir.join("SKILL.md"), "---\nname: test\n---\nBody.\n").expect("write SKILL.md");
        dir
    }

    #[test]
    fn resolves_external_dirs_as_single_string_or_list_and_create_dir() {
        let tmp = TempDir::new().expect("tempdir");
        let hermes_home = tmp.path().join("hermes");
        let create_dir = tmp.path().join("custom-create");
        let ext_one = tmp.path().join("ext-one");
        let ext_two = tmp.path().join("ext-two");
        fs::create_dir_all(hermes_home.join("skills")).expect("local skills");
        fs::create_dir_all(&create_dir).expect("create_dir");
        fs::create_dir_all(&ext_one).expect("ext_one");
        fs::create_dir_all(&ext_two).expect("ext_two");

        // Single-string external_dirs + create_dir
        let single_cfg = json!({
            "skills": {
                "create_dir": create_dir.to_str().unwrap(),
                "external_dirs": ext_one.to_str().unwrap(),
            }
        });
        let dirs =
            skill_dirs_from_config(&hermes_home, &single_cfg, &|name| std::env::var(name).ok());
        assert_eq!(
            dirs,
            vec![
                hermes_home.join("skills"),
                realpath(&create_dir),
                realpath(&ext_one),
            ]
        );

        // List external_dirs (with relative path anchored at hermes_home and missing dir skipped)
        let rel_ext = hermes_home.join("rel-ext");
        fs::create_dir_all(&rel_ext).expect("rel_ext");
        let list_cfg = json!({
            "skills": {
                "create_dir": create_dir.to_str().unwrap(),
                "external_dirs": [
                    ext_one.to_str().unwrap(),
                    "rel-ext",
                    tmp.path().join("does-not-exist").to_str().unwrap(),
                    ext_two.to_str().unwrap(),
                ],
            }
        });
        let dirs =
            skill_dirs_from_config(&hermes_home, &list_cfg, &|name| std::env::var(name).ok());
        assert_eq!(
            dirs,
            vec![
                hermes_home.join("skills"),
                realpath(&create_dir),
                realpath(&ext_one),
                realpath(&rel_ext),
                realpath(&ext_two),
            ]
        );
    }

    #[test]
    fn locks_skills_in_create_dir_and_single_string_external_dir() {
        let tmp = TempDir::new().expect("tempdir");
        let hermes_home = tmp.path().join("hermes");
        let create_dir = tmp.path().join("created-skills");
        let ext_dir = tmp.path().join("external-skills");
        fs::create_dir_all(hermes_home.join("skills")).expect("local skills");

        let created_skill = write_skill(&create_dir, "alpha");
        let ext_skill = write_skill(&ext_dir, "beta");
        fs::write(
            usage_file_path(&hermes_home),
            r#"{"alpha": {"locked": true}, "beta": {"locked": true}}"#,
        )
        .expect("write .usage.json");

        let config = json!({
            "skills": {
                "create_dir": create_dir.to_str().unwrap(),
                "external_dirs": ext_dir.to_str().unwrap(),
            }
        });
        let state = SkillLockState::load_with_config(&hermes_home, &config, &|name| {
            std::env::var(name).ok()
        });
        assert!(state.is_active());
        assert_eq!(
            state.hit(&created_skill.join("notes.md"), AncestorScope::None),
            Some(skill_refusal("alpha"))
        );
        assert_eq!(
            state.hit(&ext_skill.join("SKILL.md"), AncestorScope::None),
            Some(skill_refusal("beta"))
        );
        assert_eq!(
            state.hit(&usage_file_path(&hermes_home), AncestorScope::None),
            Some(RECORD_REFUSAL.to_owned())
        );
    }

    #[test]
    fn damaged_usage_json_fails_closed_with_exact_hermes_message() {
        let tmp = TempDir::new().expect("tempdir");
        let hermes_home = tmp.path().join("hermes");
        let skill_dir = write_skill(&hermes_home.join("skills"), "deploy");

        // Non-object JSON
        let record = usage_file_path(&hermes_home);
        fs::write(&record, "[1, 2, 3]").expect("write array");
        let state = SkillLockState::load(&hermes_home, &[]);
        assert!(state.is_active());
        let refusal = state
            .hit(&skill_dir.join("new.txt"), AncestorScope::None)
            .expect("damaged record must refuse every skill");
        assert!(
            refusal.contains("holds a JSON list, not an object"),
            "unexpected refusal: {refusal}"
        );
        assert!(
            refusal.starts_with(
                "skills/.usage.json holds the user's skill locks but cannot be read right now ("
            ),
            "unexpected refusal prefix: {refusal}"
        );

        // Invalid UTF-8
        fs::write(&record, [0xff, 0xfe]).expect("write invalid utf8");
        let state = SkillLockState::load(&hermes_home, &[]);
        let refusal = state
            .hit(&skill_dir.join("new.txt"), AncestorScope::None)
            .expect("invalid utf8 must fail closed");
        assert!(
            refusal
                .contains("'utf-8' codec can't decode byte 0xff in position 0: invalid start byte"),
            "unexpected utf8 refusal: {refusal}"
        );

        // Invalid JSON syntax
        fs::write(&record, "{broken").expect("write broken json");
        let state = SkillLockState::load(&hermes_home, &[]);
        let refusal = state
            .hit(&record, AncestorScope::None)
            .expect("broken json must protect record too");
        assert!(
            refusal.contains("tell the user their lock record is damaged"),
            "unexpected json refusal: {refusal}"
        );
    }

    #[test]
    fn dangling_symlink_and_dotdot_into_locked_skill_are_refused() {
        let dir = tempfile::tempdir().expect("tempdir");
        let hermes_home = dir.path().canonicalize().expect("canon");
        let skill_dir = hermes_home.join("skills").join("locked-one");
        fs::create_dir_all(&skill_dir).expect("mkdir");
        fs::write(skill_dir.join("SKILL.md"), "# locked\n").expect("write skill");
        fs::write(
            hermes_home.join("skills").join(".usage.json"),
            r#"{"locked-one": {"locked": true}}"#,
        )
        .expect("write usage");

        let state = SkillLockState::load(&hermes_home, &[]);
        // 1. Dangling symlink pointing to a not-yet-existing file inside the locked skill.
        let link = hermes_home.join("out-link.md");
        std::os::unix::fs::symlink(skill_dir.join("new.md"), &link).expect("symlink");
        assert!(
            state.hit(&link, AncestorScope::None).is_some(),
            "dangling symlink into locked skill must be refused"
        );
        // 2. Non-existent parent followed by `..` into locked skill.
        let dotdot = hermes_home
            .join("nope")
            .join("..")
            .join("skills")
            .join("locked-one")
            .join("new.md");
        assert!(
            state.hit(&dotdot, AncestorScope::None).is_some(),
            "nope/../skills/locked-one/new.md must be refused"
        );
    }

    #[test]
    fn missing_locked_skill_folder_is_not_active() {
        let dir = tempfile::tempdir().expect("tempdir");
        let hermes_home = dir.path().canonicalize().expect("canon");
        let skills_dir = hermes_home.join("skills");
        fs::create_dir_all(&skills_dir).expect("mkdir");
        fs::write(
            skills_dir.join(".usage.json"),
            r#"{"deleted-skill": {"locked": true}}"#,
        )
        .expect("write usage");

        let state = SkillLockState::load(&hermes_home, &[]);
        assert!(
            !state.is_active(),
            "lock must not stay active when no locked skill folder exists"
        );
    }

    #[test]
    fn env_variable_in_external_dirs_is_expanded_from_home_env_lookup() {
        let dir = tempfile::tempdir().expect("tempdir");
        let hermes_home = dir.path().canonicalize().expect("canon");
        let ext_root = hermes_home.join("from-dotenv");
        let ext_skill = ext_root.join("dotenv-locked");
        fs::create_dir_all(&ext_skill).expect("mkdir");
        fs::write(ext_skill.join("SKILL.md"), "# dotenv\n").expect("write skill");
        fs::create_dir_all(hermes_home.join("skills")).expect("mkdir skills");
        fs::write(
            hermes_home.join("skills").join(".usage.json"),
            r#"{"dotenv-locked": {"locked": true}}"#,
        )
        .expect("write usage");

        let config = serde_json::json!({
            "skills": { "external_dirs": "$HOME_DOTENV_SKILLS_DIR" }
        });
        let ext_str = ext_root.to_string_lossy().into_owned();
        let state = SkillLockState::load_with_config(&hermes_home, &config, &|name| {
            (name == "HOME_DOTENV_SKILLS_DIR").then(|| ext_str.clone())
        });
        assert!(state.is_active());
        assert!(
            state
                .hit(&ext_skill.join("SKILL.md"), AncestorScope::None)
                .is_some(),
            "locked skill in $HOME_DOTENV_SKILLS_DIR must be refused"
        );
    }
}
