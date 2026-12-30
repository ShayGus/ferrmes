//! `write_file` (`write_file_tool` in `tools/builtin/files/tool.py`).

use std::collections::HashMap;

use ferrmes_tools::ToolError;
use serde_json::{Map, Value};

use crate::{
    answer::{error, json},
    arguments::Arguments,
    guards::{Refusal, is_answer_of_a_read},
    python::{is_true, length, lines, shown, type_name, with_commas},
    results::failed_write,
    task::Task,
    version::Version,
};

/// Only a file with a size in this range gets the advice to use `patch`. A comparison of larger ones takes too long.
const COMPARED_CHARS: std::ops::RangeInclusive<usize> = 20_000..=400_000;

/// # Errors
///
/// The error of Python for a path that no file can have.
pub(crate) fn write_file(task: &Task<'_>, arguments: &Arguments) -> Result<String, ToolError> {
    let Some(path) = arguments.text("path").filter(|path| !path.is_empty()) else {
        return Ok(error(
            "write_file: missing required field 'path'. Re-emit the tool call with both 'path' and 'content' set.",
        ));
    };
    let content = match arguments.get("content") {
        Some(Value::String(content)) => content,
        Some(other) => {
            return Ok(error(&format!(
                "write_file: 'content' must be a string, got {}.",
                type_name(other)
            )));
        }
        None => {
            return Ok(error(
                "write_file: missing required field 'content'. The tool call included a path but no content argument — \
                 this is almost always a dropped-arg bug under context pressure. Re-emit the tool call with the full \
                 content payload, or use execute_code with hermes_tools.write_file() for very large files.",
            ));
        }
    };
    let any_home = arguments.get("cross_profile").is_some_and(is_true);
    if let Err(refusal) = task.check_write(path, any_home) {
        return answer_to(refusal);
    }
    if is_answer_of_a_read(content).map_err(|error| ToolError::execution("ValueError", error))? {
        return Ok(error(
            "Refusing to write internal read_file display text as file content. Strip read_file line-number prefixes or \
             reconstruct the intended file contents before writing.",
        ));
    }
    Ok(task
        .write(path, content)
        .map_or_else(|message| error(&message), json))
}

/// # Errors
///
/// The error of Python for a path that no file can have.
pub(crate) fn answer_to(refusal: Refusal) -> Result<String, ToolError> {
    match refusal {
        Refusal::Answer(reason) => Ok(error(&reason)),
        Refusal::Raised(error) => Err(error.into()),
    }
}

impl Task<'_> {
    /// # Errors
    ///
    /// The text of the error if the chat can have no shell.
    fn write(&self, path: &str, content: &str) -> Result<Map<String, Value>, String> {
        let resolved = self.resolve(path);
        let _lock = self.state.lock([resolved.clone()]);
        self.open_shell()?;
        let current = Version::read(&resolved);
        if !self.is_ledger_off()
            && let Some(objection) = self
                .state
                .ledger(|ledger| ledger.objection(&self.id, &resolved, current.as_ref(), true))
        {
            return Ok(stale(path, &objection, &resolved));
        }
        let warning = self.edit_warning(path, &resolved, current.as_ref());
        let advice = rewrite_advice(self, &resolved, content);

        let written = self.write_file(&resolved, content, None);
        let sha256 = written.as_ref().ok().map(|written| written.sha256.clone());
        let mut answer = match written {
            Ok(written) => written.into_map(),
            Err(error) => failed_write(&error),
        };
        let mut put = |key: &str, value: Value| answer.insert(key.to_owned(), value);
        if let Some(warning) = warning {
            put("_warning", shown(&warning).into());
        }
        if let Some(advice) = advice.filter(|_| sha256.is_some()) {
            put("hint", advice.into());
        }
        put("resolved_path", shown(&resolved).into());
        if sha256.is_some() {
            put("files_modified", vec![shown(&resolved)].into());
        }
        self.state.forget_reads_of(&resolved, &self.id);
        self.record_write(&resolved, sha256.as_deref(), true);
        Ok(answer)
    }

    /// `_edit_warnings`: the file changed since the task saw it, or the path leaves the folder of the chat.
    pub(crate) fn edit_warning(
        &self,
        path: &str,
        resolved: &str,
        current: Option<&Version>,
    ) -> Option<String> {
        if self.is_ledger_off() {
            None
        } else {
            self.state
                .ledger(|ledger| ledger.objection(&self.id, resolved, current, false))
        }
        .or_else(|| self.outside_warning(path, resolved))
    }

    /// Tells the ledger about a write. The file has to have the bytes of `sha256`: with other bytes, or without a hash
    /// after a write that failed, nobody knows what is in it.
    ///
    /// `is_known` says if the task knows the whole text.
    pub(crate) fn record_write(&self, resolved: &str, sha256: Option<&str>, is_known: bool) {
        let now = Version::read(resolved).filter(|now| Some(now.sha256_hex().as_str()) == sha256);
        self.state.ledger(|ledger| match now {
            Some(version) if is_known => ledger.wrote(&self.id, resolved, version),
            Some(version) => ledger.patched_blindly(&self.id, resolved, version),
            None => ledger.forget_view(&self.id, resolved),
        });
    }
}

/// `_stale_write_refusal`
fn stale(path: &str, objection: &str, resolved: &str) -> Map<String, Value> {
    let mut answer = Map::new();
    let mut put = |key: &str, value: Value| answer.insert(key.to_owned(), value);
    put("error", shown(&format!(
        "Refusing to overwrite {path}: {objection} The file was NOT modified. Reload the current contents with read_file \
         (every page, for a file that needs offset/limit), merge the requested change, then call write_file again. For \
         small edits, prefer patch so existing unrelated changes are preserved."
    )).into());
    put("stale_write_blocked", true.into());
    put("path", shown(path).into());
    put("resolved_path", shown(resolved).into());
    answer
}

/// `_whole_file_rewrite_hint`: most of the new text is in the file already.
fn rewrite_advice(task: &Task<'_>, resolved: &str, content: &str) -> Option<String> {
    let new_length = length(content);
    if !COMPARED_CHARS.contains(&new_length) {
        return None;
    }
    let old = task.read_raw(resolved).ok()?.content;
    if !COMPARED_CHARS.contains(&length(&old)) {
        return None;
    }
    let mut left: HashMap<&str, usize> = HashMap::new();
    for line in lines(&old) {
        *left.entry(line).or_default() += 1;
    }
    let (old_count, new_count) = (lines(&old).count(), lines(content).count());
    let same = lines(content)
        .filter(|line| match left.get_mut(line) {
            Some(count) if *count > 0 => {
                *count -= 1;
                true
            }
            _ => false,
        })
        .count();
    let most = old_count.max(new_count);
    #[expect(
        clippy::cast_precision_loss,
        reason = "a text has at most 400,000 lines here"
    )]
    let share = same as f64 / most as f64;
    (share >= 0.8).then(|| {
        format!(
            "{} of {} lines were already on disk ({:.0}% unchanged); ~{} line(s) actually changed. Re-sending a {}-char \
             file costs output tokens for every unchanged line; for edits like this use patch (old_string/new_string), \
             which sends only the changed region.",
            with_commas(same),
            with_commas(new_count),
            share * 100.0,
            with_commas(most - same),
            with_commas(new_length)
        )
    })
}
