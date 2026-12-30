//! The rules in the folders below the work folder.
//!
//! The system text has only the rules of the work folder, so that it can stay the same for the whole chat. When a call of
//! a tool touches another folder for the first time, the rules in that folder go to the model with the result of the call.
//!
//! Ported from Hermes Agent v1.0.8 `agent/subdirectory_hints.py` (MIT, see `test-kit/HERMES-LICENSE`).

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use ferrmes_approval::{
    OsFamily,
    fnmatch::{shlex_split, shlex_split_posix},
    python_path::{clean, expanduser, realpath},
};
use ferrmes_tools::SEARCH_PRUNE_DIR_NAMES;
use ferrmes_types::{Json, JsonObject, Wtf8, str_repr};
use tracing::debug;

use crate::{
    context_files::{
        ContextLoadOptions, DEFAULT_READ_TIMEOUT_SECS, TextReader, containment_root,
        read_text_with_arc_timeout, resolved_hint_target, truncate_content,
    },
    threats::{is_py_ws_char, py_strip, scan_context_content},
};

const LOG: &str = "agent.subdirectory_hints";
/// In each folder, the first of these files that has a text counts.
const HINT_FILENAMES: [&str; 6] = [
    "AGENTS.override.md",
    "AGENTS.md",
    "agents.md",
    "CLAUDE.md",
    "claude.md",
    ".cursorrules",
];
const MAX_HINT_CHARS: usize = 32_000;
/// The arguments with a path, for all tools.
const PATH_ARGS: [&str; 3] = ["path", "file_path", "workdir"];
/// How many folders count for one path: its own one and those above it.
const MAX_ANCESTOR_WALK: usize = 5;
/// Containers have their home here, or directly below.
const CONTAINER_HOMES: [&str; 3] = ["/home", "/root", "/workspace"];
/// The names of folders where a sandbox has the home of the person.
const MOUNTED_HOMES: [&str; 3] = [".home", "host-home", "host_home"];

/// The folders of one chat whose rules the model already has. A new part of the chat starts with a new one.
///
/// Hermes: `SubdirectoryHintTracker`.
pub struct SubdirectoryHints {
    /// Relative paths start here, also after a `cd` in the terminal.
    working_dir: PathBuf,
    /// The work folder is a home and no project. A chat there gets no rules, because it would get those of everything
    /// that the person has.
    is_home: bool,
    loaded_dirs: HashSet<PathBuf>,
    /// A copy of the same rules in another folder does not go to the model again.
    loaded_texts: HashSet<String>,
    /// Reads the files in place of the disk, for a test.
    reader: Option<Arc<dyn TextReader>>,
}

impl SubdirectoryHints {
    /// `working_dir` is the folder whose rules are in the system text. It reads them.
    #[must_use]
    pub fn new(working_dir: &Path, options: &ContextLoadOptions) -> Self {
        let working_dir =
            std::path::absolute(working_dir).unwrap_or_else(|_| working_dir.to_owned());
        let working_dir = resolve(&working_dir.to_string_lossy(), Path::new("/"));
        let mut hints = Self {
            is_home: is_home_like(&working_dir, options.user_home.as_deref()),
            loaded_dirs: HashSet::from([working_dir.clone()]),
            loaded_texts: HashSet::new(),
            reader: None,
            working_dir,
        };
        let files = HINT_FILENAMES.map(|name| hints.working_dir.join(name));
        let first = files
            .iter()
            .find_map(|file| hints.read(file, &hints.working_dir, options));
        hints
            .loaded_texts
            .extend(first.filter(|text| !text.is_empty()));
        hints
    }

    /// The rules of the folders that this call touched for the first time, as a text for the end of its result.
    ///
    /// Hermes gives the rules of several folders in a random order. Here the order is the one of the arguments, and the
    /// folder of a path comes before those above it.
    pub fn check_tool_call(
        &mut self,
        tool_name: &str,
        args: &JsonObject,
        options: &ContextLoadOptions,
    ) -> Option<String> {
        if self.is_home {
            return None;
        }
        let folders = self.touched_folders(tool_name, args, options.user_home.as_deref());
        let hints: Vec<_> = folders
            .iter()
            .filter_map(|folder| self.load(folder, options))
            .collect();
        (!hints.is_empty()).then(|| format!("\n\n{}", hints.join("\n\n")))
    }

    fn touched_folders(
        &self,
        tool_name: &str,
        args: &JsonObject,
        user_home: Option<&Path>,
    ) -> Vec<PathBuf> {
        let text = |name: &str| args.get(name).and_then(Json::to_text);
        let mut paths: Vec<_> = PATH_ARGS
            .into_iter()
            .filter_map(text)
            .map(|path| path_text(&path))
            .filter(|path| !py_strip(path).is_empty())
            .collect();
        if tool_name == "terminal"
            && let Some(command) = text("command")
        {
            paths.extend(paths_of_command(&path_text(&command)));
        }
        let mut folders = Vec::new();
        for path in paths {
            self.add_folders(&path, user_home, &mut folders);
        }
        folders
    }

    /// Adds the folder of a path and those above it, up to one that is loaded.
    ///
    /// Hermes: `_add_path_candidate`.
    fn add_folders(&self, path: &str, user_home: Option<&Path>, folders: &mut Vec<PathBuf>) {
        let family = OsFamily::current();
        let user_home = user_home.unwrap_or(Path::new("")).to_string_lossy();
        let path = expanduser(&clean(path, family), &user_home, family);
        // Python raises an error for a home that nobody knows, and for a sign that no path can have.
        if path.starts_with('~') || path.contains('\0') {
            return;
        }
        let mut folder = resolve(&path, &self.working_dir);
        if has_suffix(&folder) || folder.is_file() {
            folder.pop();
        }
        for _ in 0..MAX_ANCESTOR_WALK {
            if self.loaded_dirs.contains(&folder) {
                return;
            }
            if self.can_have_rules(&folder) && !folders.contains(&folder) {
                folders.push(folder.clone());
            }
            if !folder.pop() {
                return;
            }
        }
    }

    /// A folder below the work folder that has no copies of the work of others.
    ///
    /// Hermes: `_is_valid_subdir`.
    fn can_have_rules(&self, folder: &Path) -> bool {
        let Ok(below) = folder.strip_prefix(&self.working_dir) else {
            return false;
        };
        let is_copy = |name| SEARCH_PRUNE_DIR_NAMES.iter().any(|copy| name == *copy);
        !below.iter().any(is_copy) && folder.is_dir()
    }

    /// Hermes: `_load_hints_for_directory`.
    fn load(&mut self, folder: &Path, options: &ContextLoadOptions) -> Option<String> {
        self.loaded_dirs.insert(folder.to_owned());
        let root = containment_root(&self.working_dir, folder, options.user_home.as_deref());
        for name in HINT_FILENAMES {
            let file = folder.join(name);
            let Some(text) = self.read(&file, &root, options) else {
                continue;
            };
            if text.is_empty() {
                continue;
            }
            if !self.loaded_texts.insert(text.clone()) {
                debug!(target: LOG, "Skipping duplicate hint content at {}", file.display());
                return None;
            }
            let shown = file.strip_prefix(&self.working_dir).unwrap_or(&file);
            let shown = shown.to_string_lossy();
            let text = scan_context_content(&text, name, false);
            // Nobody can raise this limit, so no warning goes to the chat.
            let text = truncate_content(
                &text,
                name,
                MAX_HINT_CHARS,
                Some(&shown),
                false,
                &mut Vec::new(),
            );
            debug!(target: LOG, "Loaded subdirectory hints from {}: [{}]", folder.display(), str_repr(&*shown));
            return Some(format!(
                "[Subdirectory context discovered: {shown}]\n{text}"
            ));
        }
        None
    }

    /// The text of a file without the space around it. `None` for a file that is not there, that the model may not read or
    /// that is no text.
    fn read(&self, file: &Path, root: &Path, options: &ContextLoadOptions) -> Option<String> {
        if !file.is_file() {
            return None;
        }
        let target = resolved_hint_target(file, root, &options.hermes_credential_dirs)?;
        let limit = options.read_timeout;
        let limit = limit.unwrap_or_else(|| Duration::from_secs_f64(DEFAULT_READ_TIMEOUT_SECS));
        match read_text_with_arc_timeout(&target, limit, self.reader.clone()) {
            Ok(text) => text.map(|text| py_strip(&text).to_owned()),
            Err(error) => {
                debug!(target: LOG, "Could not read {}: {error}", file.display());
                None
            }
        }
    }
}

/// `Path.resolve`
fn resolve(path: &str, working_dir: &Path) -> PathBuf {
    let working_dir = working_dir.to_string_lossy();
    realpath(path, &working_dir, OsFamily::current()).into()
}

/// Hermes: `_is_home_like_working_dir`.
fn is_home_like(folder: &Path, user_home: Option<&Path>) -> bool {
    let is_container_home = |folder| CONTAINER_HOMES.iter().any(|home| folder == Path::new(home));
    user_home == Some(folder)
        || is_container_home(folder)
        || folder.parent().is_some_and(is_container_home)
        || folder
            .iter()
            .any(|name| MOUNTED_HOMES.iter().any(|home| name == *home))
}

/// `Path.suffix` is not empty.
fn has_suffix(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    name.trim_start_matches('.').contains('.')
}

/// A text of a call as a text for paths. A half of a surrogate pair becomes NUL, which no path can have either. Only the
/// halves that stand for a byte in Python can be in a path, and there is no file with such a name.
fn path_text(text: &Wtf8) -> String {
    text.code_points()
        .map(|sign| match (sign.to_char(), sign.to_u32()) {
            (Some(sign), _) => sign,
            (None, 0xDC80..=0xDCFF) => char::REPLACEMENT_CHARACTER,
            (None, _) => '\0',
        })
        .collect()
}

/// The words of a command that can be paths.
///
/// Hermes: `_extract_paths_from_command`.
fn paths_of_command(command: &str) -> Vec<String> {
    const NO_PATH: [&str; 4] = ["-", "http://", "https://", "git@"];
    let words = shlex_split_posix(command).unwrap_or_else(|| {
        let words = command.split(is_py_ws_char);
        words
            .filter(|word| !word.is_empty())
            .map(str::to_owned)
            .collect()
    });
    let words = words.into_iter().filter(|word| {
        !NO_PATH.iter().any(|start| word.starts_with(start)) && word.contains(['/', '.'])
    });
    let mut paths = nav_targets(command);
    paths.extend(words);
    paths
}

/// The folders that `cd` and `pushd` name at the start of a part of a command. In `echo cd sub` it is only a word.
///
/// Hermes: `_nav_targets`.
fn nav_targets(command: &str) -> Vec<String> {
    const OPERATORS: [&str; 9] = ["&&", "||", "|", ";", "&", ";;", "|&", "(", ")"];
    let is_operator = |word: &str| OPERATORS.contains(&word);
    let words = shlex_split(command, "();<>|&", Some('#')).unwrap_or_default();
    let mut targets = Vec::new();
    let mut is_start = true;
    for (place, word) in words.iter().enumerate() {
        if is_operator(word) {
            is_start = true;
            continue;
        }
        if is_start && matches!(&**word, "cd" | "pushd") {
            let mut rest = words[place + 1..].iter();
            let target = rest.find(|word| is_operator(word) || !word.starts_with('-'));
            targets.extend(
                target
                    .filter(|word| !word.is_empty() && !is_operator(word))
                    .cloned(),
            );
        }
        is_start = false;
    }
    targets
}

#[cfg(test)]
mod tests {
    use std::{error::Error, fs, io, thread, time::Instant};

    use super::*;

    struct Slow;

    impl TextReader for Slow {
        fn read_text(&self, _: &Path) -> io::Result<String> {
            thread::sleep(Duration::from_secs(30));
            Ok("Too late".to_owned())
        }
    }

    /// The paths and answers are from `test-kit/subdirectory_hints_oracle.py`.
    #[test]
    fn a_home_is_no_project() -> Result<(), Box<dyn Error>> {
        let file = include_str!("../tests/hermes/subdirectory_hints.json");
        let file: serde_json::Value = serde_json::from_str(file)?;
        let homes = file["homes"].as_object().ok_or("no homes")?;
        assert!(!homes.is_empty());
        for (path, is_home) in homes {
            let found = is_home_like(Path::new(path), Some(Path::new("/home/me/own")));
            assert_eq!(serde_json::Value::from(found), *is_home, "{path}");
        }
        Ok(())
    }

    /// Hermes: `test_timeout_skips_slow_hint_files` in `tests/agent/test_subdirectory_hints.py`.
    #[test]
    fn a_disk_that_does_not_answer_stops_no_call() -> Result<(), Box<dyn Error>> {
        let folder = tempfile::tempdir()?;
        fs::create_dir(folder.path().join("sub"))?;
        fs::write(folder.path().join("sub/AGENTS.md"), "Sub rule")?;
        let options = ContextLoadOptions {
            user_home: Some("/nobody".into()),
            read_timeout: Some(Duration::from_millis(50)),
            ..ContextLoadOptions::default()
        };
        let mut hints = SubdirectoryHints::new(folder.path(), &options);
        hints.reader = Some(Arc::new(Slow));
        let args = Json::parse(r#"{"path": "sub/x.txt"}"#)?;
        let args = args.to_object().ok_or("no object")?;
        let start = Instant::now();
        assert_eq!(hints.check_tool_call("read_file", &args, &options), None);
        assert!(start.elapsed() < Duration::from_secs(10));
        Ok(())
    }
}
