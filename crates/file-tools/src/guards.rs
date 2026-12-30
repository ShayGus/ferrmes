//! What stops a write before it starts (`tools/builtin/files/guards.py`, `tools/skill_lock.py`).

use std::{fs, path::PathBuf};

use ferrmes_tools::{ApprovalDecision, ApprovalKind, ApprovalRequest, json_fmt::json_to_value};
use serde_json::Value;
use unicode_normalization::UnicodeNormalization;

use crate::{
    fnmatch,
    kinds::{is_binary, is_document, is_journal, is_pdf},
    posix::{
        PathError, extension, is_inside, join, name, normal, os, parent, real, text, try_real,
    },
    python::{
        is_blank, is_true, length, lines, next_number, number_of_digits, os_error, shown, strip,
        strip_start, type_name, utf8_error,
    },
    safety::{
        ApprovalKey, deny_key, fold_case, is_device_place, mirror_warning, windows_namespace_error,
    },
    task::Task,
};

const NOBODY: &str =
    "requires approval but no interactive user or gateway is present to approve it.";
/// The answer of `read_file` for a part that the chat has. It must never become the content of a file.
pub(crate) const UNCHANGED: &str = "File unchanged since last read. The content from the earlier read_file result in \
                                    this conversation is still current — refer to that instead of re-reading.";

impl Task<'_> {
    /// The checks of `write_file`, in the order of Hermes.
    pub(crate) fn check_write(&self, path: &str, any_home: bool) -> Result<(), Refusal> {
        self.check_place(path)?;
        refuse(self.check_document(path))?;
        self.check_instructions(&[path])?;
        self.check_approval(&[path])?;
        self.check_mirror(path, any_home)
    }

    /// The checks of `patch`. One question covers all of its files. `written` are the files that get a new text.
    pub(crate) fn check_patch(
        &self,
        paths: &[&str],
        written: &[&str],
        any_home: bool,
    ) -> Result<(), Refusal> {
        for path in paths {
            self.check_place(path)?;
            self.check_mirror(path, any_home)?;
        }
        refuse(written.iter().find_map(|path| self.check_document(path)))?;
        self.check_instructions(paths)?;
        self.check_approval(paths)
    }

    /// `_check_cross_profile_path`
    fn check_mirror(&self, path: &str, any_home: bool) -> Result<(), Refusal> {
        if any_home {
            return Ok(());
        }
        refuse(mirror_warning(&self.try_resolve(path)?))
    }

    /// `_check_sensitive_path`
    fn check_place(&self, path: &str) -> Result<(), Refusal> {
        let refuse = |reason: String| Err(Refusal::Answer(reason));
        if let Some(error) = windows_namespace_error(path, "Write") {
            return refuse(error);
        }
        let expanded = self
            .places
            .try_expand(path)
            .map_err(|error| Refusal::Answer(format!("Refusing to write to {path}: {error}")))?;
        let candidates = [self.resolve(path), normal(&expanded)];
        if candidates.iter().any(|path| is_device_place(path)) {
            return refuse(format!(
                "Refusing to write to device or kernel pseudo-filesystem path: {path}\nUse the terminal tool if you need \
                 to write to a device or kernel file."
            ));
        }
        let is_system = |candidate: &String| {
            let key = deny_key(candidate);
            [
                "/etc/",
                "/boot/",
                "/usr/lib/systemd/",
                "/private/etc/",
                "/private/var/db/",
                "/private/var/root/",
            ]
            .iter()
            .any(|folder| key.starts_with(folder))
                || matches!(key.as_ref(), "/var/run/docker.sock" | "/run/docker.sock")
        };
        if candidates.iter().any(is_system) {
            return refuse(format!(
                "Refusing to write to sensitive system path: {path}\nUse the terminal tool with sudo if you need to \
                 modify system files."
            ));
        }
        // `approvals.mode` is in this file. A model that was tricked could turn the approvals off.
        let config = real(&join(&self.places.hermes_home, "config.yaml"));
        if candidates
            .iter()
            .any(|path| deny_key(path) == deny_key(&config))
            || is_same_file(&candidates[0], &config)
        {
            return refuse(format!(
                "Refusing to write to Hermes config file: {path}\nAgent cannot modify security-sensitive configuration \
                 with file tools. Change a setting with 'hermes config set <key> <value>' and read it back with 'hermes \
                 config get <key>'; 'hermes config path' prints where the file is."
            ));
        }
        self.locked_skill(&candidates)?.map_or(Ok(()), |reason| {
            refuse(format!("Refusing to write to {path}: {reason}"))
        })
    }

    /// `path_refusal`: the person locked a skill, and the list of the locks is a file too.
    ///
    /// # Errors
    ///
    /// The error of Python for a path that no file can have. It comes only when there is a lock.
    fn locked_skill(&self, candidates: &[String]) -> Result<Option<String>, PathError> {
        let skills = join(&self.places.hermes_home, "skills");
        let record = join(&skills, ".usage.json");
        let folders = || {
            std::iter::once(skills.clone()).chain(
                self.settings
                    .skill_folders
                    .iter()
                    .map(|folder| text(folder)),
            )
        };
        let (locked, damage) = match locked_names(&record) {
            Ok(names) if names.is_empty() => return Ok(None),
            Ok(names) => (skill_folders(folders(), Some(&names)), None),
            // Without the list, each skill counts as locked.
            Err(damage) => (skill_folders(folders(), None), Some(damage)),
        };
        let record = real(&record);
        let paths: Vec<String> = candidates
            .iter()
            .map(|path| try_real(&join(&self.folder, path)))
            .collect::<Result<_, _>>()?;
        Ok(paths.into_iter().find_map(|path| {
            let skill = locked.iter().find(|(_, folder)| is_inside(&path, folder));
            if path != record && skill.is_none() {
                return None;
            }
            Some(match (&damage, skill) {
                (Some(damage), _) => format!(
                    "skills/.usage.json holds the user's skill locks but cannot be read right now ({damage}), so the \
                     agent cannot tell which skills are locked and refuses to change any of them. Don't retry or work \
                     around it (no copying a skill under another name); tell the user their lock record is damaged — \
                     repairing or deleting that file restores the guards."
                ),
                (None, Some((name, _))) if path != record => format!(
                    "Skill '{name}' is locked by the user, so the agent cannot change it: skill_manage, write_file, \
                     patch and terminal all refuse. Don't retry or work around it (no copying it under another name); \
                     tell the user what you would change. They can unlock it with `hermes curator unlock {name}` or the \
                     lock switch in Desktop."
                ),
                (None, _) => "skills/.usage.json holds the user's skill locks, so the agent cannot change it while any \
                              skill is locked."
                    .to_owned(),
            })
        }))
    }

    /// `_check_binary_document_write`: a text cannot be a document, a database or a picture. The model saw only text that
    /// was taken out of the file.
    fn check_document(&self, path: &str) -> Option<String> {
        let kind = extension(path);
        if is_document(path) {
            return Some(format!(
                "Refusing to write plain text to binary document '{path}' ({kind}). A text write cannot produce a valid \
                 document container and would corrupt the file (read_file showed you EXTRACTED text, not the real bytes). \
                 Use the microsoft-office skill or a library like python-docx/openpyxl/python-pptx via the terminal to \
                 create or edit this document."
            ));
        }
        if is_journal(path) {
            return Some(format!(
                "Refusing to write plain text to binary SQLite sidecar '{path}' ({kind}). A -wal/-shm/-journal file \
                 holds raw database pages that SQLite reads on the next open; text there corrupts the database. Use the \
                 sqlite3 CLI or a SQLite library via the terminal to modify the database instead."
            ));
        }
        let is_pdf = is_pdf(path);
        if !is_pdf && !is_binary(path) {
            return None;
        }
        if self.open_shell().is_err() {
            return Some(format!(
                "Refusing to write to '{path}': could not establish whether the target file already exists where this \
                 write would execute (the terminal environment may be starting, unreachable, or was removed). The file \
                 was NOT modified — retry once the environment is reachable."
            ));
        }
        if !os(&self.resolve(path)).is_file() {
            return None;
        }
        Some(if is_pdf {
            format!(
                "Refusing to overwrite existing PDF '{path}' with plain text. read_file showed you EXTRACTED text, not \
                 the real bytes — writing text back would destroy the document. Use the pdf skill or a PDF library via \
                 the terminal to modify it. (Creating a NEW .pdf file is allowed.)"
            )
        } else {
            format!(
                "Refusing to overwrite existing binary file '{path}' ({kind}) with plain text — read_file showed you \
                 extracted or mojibake text, not the real bytes, and writing text back would destroy the file. Use a \
                 binary-aware tool via the terminal to modify it (for SQLite databases, the sqlite3 CLI or a SQLite \
                 library). (Creating a NEW file with this extension is allowed.)"
            )
        })
    }

    /// `_protected_instruction_reason`: the name of a file that later chats read as instructions.
    ///
    /// # Errors
    ///
    /// The error of Python for a path that no file can have.
    fn instruction_file(&self, path: &str) -> Result<Option<String>, PathError> {
        let normal = normal(&self.places.try_expand(path)?);
        let resolved = self
            .try_resolve(path)
            .or_else(|_| try_real(&join(&self.folder, &normal)))?;
        let candidates = [normal, resolved];
        for candidate in &candidates {
            let name = name(candidate);
            let folded = name_key(name);
            let is_known = matches!(
                folded.as_str(),
                "agents.md" | "claude.md" | "soul.md" | ".cursorrules"
            );
            if is_known
                || self.settings.instruction_patterns.iter().any(|pattern| {
                    // A `?` of the pattern takes a `ß`, but not the `ss` that it becomes.
                    fnmatch::matches(&name.to_lowercase(), &pattern.to_lowercase())
                        || fnmatch::matches(&folded, &name_key(pattern))
                })
            {
                return Ok(Some(shown(name)));
            }
        }
        if self
            .places
            .own_trees
            .iter()
            .any(|tree| is_inside(&candidates[1], tree))
        {
            return Ok(None);
        }
        let project_file = candidates
            .iter()
            .find(|path| {
                // Only the folder of the file itself. A checkout can be somewhere below `~/.hermes`.
                let path = path.replace('\\', "/");
                let folder = path.trim_end_matches('/').rsplit('/').nth(1);
                folder.is_some_and(|folder| deny_key(folder) == ".hermes")
            })
            .map(|path| shown(path));
        Ok(project_file)
    }

    /// `_check_protected_instruction_write`. The gate must ask the person each time, also when no other question comes.
    fn check_instructions(&self, paths: &[&str]) -> Result<(), Refusal> {
        if !self.settings.protect_instructions {
            return Ok(());
        }
        let files: Vec<Option<String>> = paths
            .iter()
            .map(|path| self.instruction_file(path))
            .collect::<Result<_, _>>()?;
        let targets = joined(files.into_iter().flatten());
        if targets.is_empty() {
            return Ok(());
        }
        let decision = self.ask(ApprovalKind::ProtectedWrite {
            path: PathBuf::from(&targets),
            reason: format!(
                "Write to protected agent-instruction file(s): {targets}. These files steer future agent behavior; \
                 approval is always required (not bypassed by auto-approve)."
            ),
        });
        let why = match decision {
            ApprovalDecision::Allow(_) => return Ok(()),
            ApprovalDecision::Stage { .. } => NOBODY.to_owned(),
            ApprovalDecision::Deny(denial) => match denial.outcome.as_deref() {
                Some("denied") => "was denied by the user.".to_owned(),
                Some("timeout") => {
                    "approval prompt timed out without a user response. Silence is not consent."
                        .to_owned()
                }
                Some("notify_failed") => {
                    "requires approval but the approval request could not be delivered.".to_owned()
                }
                Some("cancelled") => {
                    let cause = denial.reason.as_deref().unwrap_or("no answer");
                    if self.ctx.platform == "cli" {
                        format!(
                            "approval prompt could not be delivered or was not answered ({cause})."
                        )
                    } else {
                        format!("approval was withdrawn before the user answered ({cause}).")
                    }
                }
                _ => NOBODY.to_owned(),
            },
        };
        Err(Refusal::Answer(format!(
            "BLOCKED: write to protected agent-instruction file(s) ({targets}) {why} The user has NOT consented to this \
             write. Do NOT retry it or attempt the same edit via another path (terminal, execute_code, etc.)."
        )))
    }

    /// `_check_approval_required_write`: the configuration of SSH and the start files of a shell. The usual rules for
    /// questions count here.
    fn check_approval(&self, paths: &[&str]) -> Result<(), Refusal> {
        let resolved: Vec<String> = paths
            .iter()
            .map(|path| self.try_resolve(path))
            .collect::<Result<_, _>>()?;
        // A path that is denied anyway needs no question.
        if let Some(denied) = resolved
            .iter()
            .find_map(|path| self.places.write_denied(path, "Write", false))
        {
            return Err(Refusal::Answer(shown(&denied)));
        }
        let mut keys: Vec<ApprovalKey> = Vec::new();
        let with_keys: Vec<(ApprovalKey, &str)> = resolved
            .iter()
            .zip(paths)
            .filter_map(|(resolved, path)| Some((self.places.approval_key(resolved)?, *path)))
            .collect();
        for (key, _) in &with_keys {
            if !keys.contains(key) {
                keys.push(*key);
            }
        }
        refuse(keys.into_iter().find_map(|key| {
            let (noun, reason) = match key {
                ApprovalKey::SshConfig => (
                    "SSH client config file(s)",
                    "The SSH config can carry ProxyCommand / Match exec directives that run commands",
                ),
                ApprovalKey::ShellStart => (
                    "shell startup file(s)",
                    "Shell startup files run their commands in every new login shell",
                ),
            };
            let targets = joined(
                with_keys.iter().filter(|(of, _)| *of == key).map(|(_, path)| (*path).to_owned()),
            );
            let blocked = |why: &str| {
                format!(
                    "BLOCKED: write to {noun} ({targets}) {why} Do NOT retry it via another path (terminal, \
                     execute_code) without the user's explicit consent."
                )
            };
            let decision = self.ask(ApprovalKind::SensitiveWrite {
                path: PathBuf::from(&targets),
                reason: format!("Write to {noun}: {targets}. {reason}, so writes require your approval."),
            });
            match decision {
                ApprovalDecision::Allow(_) => None,
                ApprovalDecision::Stage { message } => Some(message),
                ApprovalDecision::Deny(denial) if denial.outcome.is_none() => Some(blocked(NOBODY)),
                ApprovalDecision::Deny(denial) if denial.message.is_empty() => {
                    Some(blocked("was denied."))
                }
                ApprovalDecision::Deny(denial) => Some(denial.message),
            }
        }))
    }

    /// Waits for the answer of the person. This runs on a thread for blocking work.
    fn ask(&self, kind: ApprovalKind) -> ApprovalDecision {
        let request = ApprovalRequest {
            call_ids: self.ctx.call_ids.clone(),
            tool_name: "write_file".to_owned(),
            kind,
            args: Value::Null,
        };
        tokio::runtime::Handle::current().block_on(self.ctx.approval.check(&request))
    }
}

/// Why a write does not start.
#[derive(Debug)]
pub(crate) enum Refusal {
    Answer(String),
    /// Hermes does not catch the error of Python for a path that no file can have.
    Raised(PathError),
}

impl From<PathError> for Refusal {
    fn from(error: PathError) -> Self {
        Self::Raised(error)
    }
}

fn refuse(reason: Option<String>) -> Result<(), Refusal> {
    reason.map_or(Ok(()), |reason| Err(Refusal::Answer(reason)))
}

/// Each target once, in its order.
fn joined(targets: impl Iterator<Item = String>) -> String {
    let mut seen = indexmap::IndexSet::new();
    seen.extend(targets);
    seen.into_iter().collect::<Vec<_>>().join(", ")
}

/// `_name_key`: how macOS compares two names. `AGENTſ.md` opens `AGENTS.md` there.
fn name_key(name: &str) -> String {
    fold_case(&name.nfc().collect::<String>()).nfc().collect()
}

fn is_same_file(path: &str, other: &str) -> bool {
    use std::os::unix::fs::MetadataExt;
    let id = |path: &str| {
        fs::metadata(os(path))
            .ok()
            .map(|found| (found.dev(), found.ino()))
    };
    id(path).is_some_and(|found| Some(found) == id(other))
}

/// `locked_skill_names(strict=True)`: the error says why the list cannot be read. A list that does not exist is empty.
fn locked_names(record: &str) -> Result<Vec<String>, String> {
    if !os(record).exists() {
        return Ok(Vec::new());
    }
    let bytes = fs::read(os(record)).map_err(|error| os_error(&error, record))?;
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
    let text = std::str::from_utf8(bytes).map_err(|error| utf8_error(bytes, &error))?;
    let data = ferrmes_types::Json::parse(text).map_err(|error| error.to_string())?;
    let data = json_to_value(&data);
    let Value::Object(skills) = data else {
        return Err(format!(
            "{} holds a JSON {}, not an object",
            shown(record),
            type_name(&data)
        ));
    };
    Ok(skills
        .into_iter()
        .filter(|(_, skill)| {
            skill
                .as_object()
                .is_some_and(|skill| skill.get("locked").is_some_and(is_true))
        })
        .map(|(name, _)| name)
        .collect())
}

/// `_skill_dirs`: the name and the folder of each skill, or only of those in `names`.
fn skill_folders(
    roots: impl Iterator<Item = String>,
    names: Option<&[String]>,
) -> Vec<(String, String)> {
    const NO_SKILLS: &[&str] = &[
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
    let mut found: Vec<(String, String)> = Vec::new();
    for root in roots {
        let mut folders = vec![root];
        while let Some(folder) = folders.pop() {
            let Ok(entries) = fs::read_dir(os(&folder)) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = join(&folder, &text(&PathBuf::from(entry.file_name())));
                if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                    folders.push(path);
                    continue;
                }
                let skill = name(&folder);
                let is_wanted = names.is_none_or(|names| names.iter().any(|name| name == skill))
                    && !found.iter().any(|(name, _)| name == skill);
                if name(&path) == "SKILL.md"
                    && is_wanted
                    && !path.split('/').any(|part| NO_SKILLS.contains(&part))
                    && !is_part_of_skill(&path)
                {
                    found.push((skill.to_owned(), real(&folder)));
                }
            }
        }
    }
    found.sort_unstable();
    found
}

/// `is_skill_support_path`: below `scripts` and such folders of another skill.
fn is_part_of_skill(path: &str) -> bool {
    let mut folder = parent(path);
    while folder != "/" && !folder.is_empty() {
        let above = parent(folder);
        if matches!(
            name(folder),
            "references" | "templates" | "assets" | "scripts"
        ) && os(&join(above, "SKILL.md")).exists()
        {
            return true;
        }
        folder = above;
    }
    false
}

/// `_is_internal_file_tool_content`: the text is an answer of `read_file`, with its numbers of lines or its status.
///
/// # Errors
///
/// The text of the `ValueError` for a number such as `²`.
pub(crate) fn is_answer_of_a_read(content: &str) -> Result<bool, String> {
    let text = strip(content);
    if text.contains(UNCHANGED) && length(text) <= 2 * length(UNCHANGED) {
        return Ok(true);
    }
    let lines: Vec<&str> = lines(content).filter(|line| !is_blank(line)).collect();
    if lines.len() < 2 {
        return Ok(false);
    }
    let mut numbers = Vec::new();
    for line in &lines {
        if let Some((number, _)) = strip_start(line).split_once('|') {
            numbers.extend(number_of_digits(number)?);
        }
    }
    let follows =
        |pair: &&[String]| matches!(pair, [before, after] if next_number(before) == *after);
    // At least 60 percent of the lines.
    Ok(numbers.len() >= 2
        && numbers.len() * 5 >= lines.len() * 3
        && numbers.windows(2).filter(follows).count() + 1 >= numbers.len())
}
