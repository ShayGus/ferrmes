//! The edits of files that failed in one turn. A model can say that it changed a file although the call failed, so the
//! person gets a note under the answer.
//!
//! The rules and the texts are from Hermes (MIT, see test-kit/HERMES-LICENSE): `agent/turn_explainers.py` and
//! `_append_file_mutation_footer` in `agent/turn_finalizer.py`.

use std::{
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError},
};

use fancy_regex::Regex;
use serde_json::{Map, Value};

use crate::{
    batch::{canonical_scope_path, extract_file_mutation_targets},
    json_fmt::{compile_fancy_regex, is_space, json_loads, python_str, strip},
    results::{file_mutation_result_landed, is_truthy_value},
};

const MOST_SHOWN: usize = 10;
/// The longest text of an error in the note, in characters.
const LONGEST_ERROR: usize = 180;

/// All clones share one list.
#[derive(Clone, Debug, Default)]
pub struct FailedEdits(Arc<Mutex<Vec<FailedEdit>>>);

#[derive(Debug)]
struct FailedEdit {
    /// The path as the model wrote it.
    path: String,
    tool: String,
    error: String,
    target: PathBuf,
    state: FileState,
}

/// When a file changed last, in seconds and nanoseconds, and its size. `None`: nobody can read this.
type FileState = Option<(i64, i64, u64)>;

impl FailedEdits {
    /// Notes how a call ended. Of each path, the first error stays until an edit of the same file works. Reads the disk.
    pub fn note(
        &self,
        tool: &str,
        args: &Map<String, Value>,
        output: &str,
        is_error: bool,
        cwd: &Path,
    ) {
        let targets = extract_file_mutation_targets(tool, args);
        if targets.is_empty() {
            return;
        }
        let has_landed = file_mutation_result_landed(tool, output);
        let file = |path: &String| canonical_scope_path(path, Some(cwd));
        let mut edits = self.edits();
        if is_error && !has_landed {
            let error = short_error(output);
            for path in targets {
                if edits.iter().all(|edit| edit.path != path) {
                    let target = file(&path);
                    edits.push(FailedEdit {
                        path,
                        tool: tool.to_owned(),
                        error: error.clone(),
                        state: state_of(&target),
                        target,
                    });
                }
            }
            return;
        }
        let changed = has_landed.then(|| changed_files(output)).flatten();
        let changed: Vec<_> = changed.unwrap_or(targets).iter().map(file).collect();
        edits.retain(|edit| !changed.contains(&edit.target));
    }

    /// The note under the answer. A file that changed after its error, for example through a command, is not in it. Reads
    /// the disk.
    #[must_use]
    pub fn footer(&self) -> Option<String> {
        let edits = self.edits();
        let is_same = |edit: &&FailedEdit| state_of(&edit.target) == edit.state;
        let failed: Vec<_> = edits.iter().filter(is_same).collect();
        if failed.is_empty() {
            return None;
        }
        let number = failed.len();
        let mut text = format!(
            "⚠️ File-mutation verifier: {number} file edit(s) FAILED this turn despite any wording above that may suggest \
             otherwise. Run `git status` or `read_file` to confirm what actually landed."
        );
        let shown = failed.into_iter().take(MOST_SHOWN).map(|edit| {
            let FailedEdit {
                path, tool, error, ..
            } = edit;
            let error = if error.is_empty() { "failed" } else { error };
            format!("\n  • `{path}` — [{tool}] {error}")
        });
        let more = number.saturating_sub(MOST_SHOWN);
        let more = (more > 0).then(|| format!("\n  • … and {more} more"));
        text.extend(shown.chain(more));
        Some(with_marked_paths(&text))
    }

    fn edits(&self) -> MutexGuard<'_, Vec<FailedEdit>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn state_of(file: &Path) -> FileState {
    let file = fs::metadata(file).ok()?;
    Some((file.mtime(), file.mtime_nsec(), file.size()))
}

/// The files that a result names as changed.
fn changed_files(output: &str) -> Option<Vec<String>> {
    let output = json_loads(strip(output)).ok()?;
    let files = output.get("files_modified").and_then(Value::as_array);
    let files = files.into_iter().flatten();
    let files: Vec<_> = files
        .filter(|file| is_truthy_value(file))
        .map(python_str)
        .collect();
    if !files.is_empty() {
        return Some(files);
    }
    let file = output.get("resolved_path");
    file.filter(|file| is_truthy_value(file))
        .map(|file| vec![python_str(file)])
}

/// The error of a result in one line.
fn short_error(output: &str) -> String {
    let error = match json_loads(strip(output)) {
        Ok(Value::Object(output)) => match output.get("error") {
            Some(Value::String(error)) => Some(error.clone()),
            _ => None,
        },
        _ => None,
    };
    let error = error.as_deref().unwrap_or(output);
    let words = error.split(is_space).filter(|word| !word.is_empty());
    let line = words.collect::<Vec<_>>().join(" ");
    if line.chars().count() <= LONGEST_ERROR {
        return line;
    }
    let start: String = line.chars().take(LONGEST_ERROR - 1).collect();
    start + "…"
}

/// Puts each path of a file into backticks. A chat platform sends a file whose path stands in an answer without them.
fn with_marked_paths(text: &str) -> String {
    static PATH: LazyLock<Regex> = LazyLock::new(|| {
        compile_fancy_regex(r"(?<![/:\w.`])(?:~/|/|[A-Za-z]:[/\\])(?:[\w.\-]+[/\\])*[\w.\-]+\.\w+")
    });
    PATH.replace_all(text, "`$0`").into_owned()
}
