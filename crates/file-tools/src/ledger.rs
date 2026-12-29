//! Which version of a file each task read or wrote (`tools/builtin/files/state.py`).
//!
//! It decides if a task may replace a file: not when it never saw the whole file, and not when somebody changed the file
//! after that.

use std::collections::HashMap;

use chrono::{DateTime, Local};
use indexmap::IndexMap;

use crate::{
    python::{repr, shown},
    version::Version,
};

const PATHS_OF_A_TASK: usize = 4096;
const WRITERS: usize = 4096;

#[derive(Clone, Debug)]
pub(crate) struct View {
    /// Nothing for a file whose version is not known. It counts as current then.
    pub(crate) version: Option<Version>,
    /// The task saw every line, and nothing in it was hidden.
    complete: bool,
    sequence: u64,
    at: DateTime<Local>,
    /// The task changed the file, but never saw all of it.
    blind_patch: bool,
}

#[derive(Debug)]
struct Writer {
    task: String,
    sequence: u64,
    at: DateTime<Local>,
}

#[derive(Debug, Default)]
pub(crate) struct Ledger {
    views: HashMap<String, IndexMap<String, View>>,
    writers: IndexMap<String, Writer>,
    sequence: u64,
}

/// Drops the oldest entries until one more has room.
pub(crate) fn keep_newest<K, V>(map: &mut IndexMap<K, V>, count: usize) {
    if map.len() > count {
        map.drain(..map.len() - count);
    }
}

impl Ledger {
    fn next(&mut self) -> u64 {
        self.sequence += 1;
        self.sequence
    }

    fn put(&mut self, task: &str, path: &str, view: View) {
        let views = self.views.entry(task.to_owned()).or_default();
        views.insert(path.to_owned(), view);
        keep_newest(views, PATHS_OF_A_TASK);
    }

    pub(crate) fn view(&self, task: &str, path: &str) -> Option<&View> {
        self.views.get(task)?.get(path)
    }

    /// A read. A read of a part keeps the view of the whole file as long as the file is the same.
    pub(crate) fn saw(&mut self, task: &str, path: &str, version: Option<Version>, complete: bool) {
        let complete = complete || self.has_complete_view(task, path, version.as_ref());
        let sequence = self.next();
        let view = View {
            version,
            complete,
            sequence,
            at: Local::now(),
            blind_patch: false,
        };
        self.put(task, path, view);
    }

    /// A write whose content the task knows.
    pub(crate) fn wrote(&mut self, task: &str, path: &str, version: Version) {
        self.claim(task, path, version, true);
    }

    /// A patch by a task that never saw the whole file.
    pub(crate) fn patched_blindly(&mut self, task: &str, path: &str, version: Version) {
        self.claim(task, path, version, false);
    }

    fn claim(&mut self, task: &str, path: &str, version: Version, complete: bool) {
        let (sequence, at) = (self.next(), Local::now());
        self.writers.insert(
            path.to_owned(),
            Writer {
                task: task.to_owned(),
                sequence,
                at,
            },
        );
        keep_newest(&mut self.writers, WRITERS);
        let view = View {
            version: Some(version),
            complete,
            sequence,
            at,
            blind_patch: !complete,
        };
        self.put(task, path, view);
    }

    /// After a write that failed, the task does not know what is in the file.
    pub(crate) fn forget_view(&mut self, task: &str, path: &str) {
        if let Some(views) = self.views.get_mut(task) {
            views.shift_remove(path);
        }
    }

    pub(crate) fn has_complete_view(
        &self,
        task: &str,
        path: &str,
        current: Option<&Version>,
    ) -> bool {
        current.is_some()
            && self
                .view(task, path)
                .is_some_and(|view| view.complete && view.version.as_ref() == current)
    }

    /// Why `task` must read the file again before it changes it. `whole_file` is for a tool that replaces all of it.
    /// `current` is nothing for a file that does not exist.
    pub(crate) fn objection(
        &self,
        task: &str,
        path: &str,
        current: Option<&Version>,
        whole_file: bool,
    ) -> Option<String> {
        let current = current?;
        let view = self.view(task, path);
        let path_text = shown(path);
        let clock = |at: &DateTime<Local>| at.format("%H:%M:%S").to_string();
        if let Some(writer) = self.writers.get(path).filter(|writer| writer.task != task) {
            let sibling = repr(&writer.task);
            match view {
                None => {
                    return Some(format!(
                        "{path_text} was modified by sibling subagent {sibling} but this agent never read it. Read the \
                         file before writing to avoid overwriting the sibling's changes."
                    ));
                }
                Some(view) if writer.sequence > view.sequence => {
                    return Some(format!(
                        "{path_text} was modified by sibling subagent {sibling} at {} — after this agent's last read at \
                         {}. Re-read the file before writing.",
                        clock(&writer.at),
                        clock(&view.at)
                    ));
                }
                Some(_) => {}
            }
        }
        let Some(view) = view else {
            return whole_file.then(|| {
                format!(
                    "{path_text} exists but this task has not seen its full current content (never read, patched \
                     without a prior full read, or only a redacted/partial view). Read the file — every page of it, if \
                     it needs offset/limit — or use patch for a targeted edit; a stale conversation copy must not \
                     overwrite the current disk content."
                )
            });
        };
        if view.version.as_ref().is_some_and(|seen| seen != current) {
            return Some(format!(
                "{path_text} was modified since you last read it on disk (external edit or unrecorded writer). Re-read \
                 the file before writing."
            ));
        }
        if whole_file && view.blind_patch {
            return Some(
                "Your patch changed this file without a full view of its current content. Read the current file in full \
                 before a whole-file overwrite, or continue with targeted patches."
                    .to_owned(),
            );
        }
        (!view.complete && (whole_file || !view.blind_patch)).then(|| {
            format!(
                "{path_text} was last read with offset/limit pagination (partial view). Read the remaining pages, or \
                 use patch, before overwriting it."
            )
        })
    }

    /// Each view of `task`, or of all tasks, with a version.
    pub(crate) fn seen_versions(&self, task: Option<&str>) -> Vec<(String, String, Version)> {
        self.views
            .iter()
            .filter(|(name, _)| task.is_none_or(|task| task == name.as_str()))
            .flat_map(|(name, views)| {
                views
                    .iter()
                    .filter_map(|(path, view)| Some((name.clone(), path.clone(), view.version?)))
            })
            .collect()
    }

    /// Drops the view if it is still the one of `version`.
    pub(crate) fn drop_view_of(&mut self, task: &str, path: &str, version: &Version) {
        if self
            .view(task, path)
            .is_some_and(|view| view.version.as_ref() == Some(version))
        {
            self.forget_view(task, path);
        }
    }

    pub(crate) fn forget_task(&mut self, task: &str) {
        self.views.remove(task);
        self.writers.retain(|_, writer| writer.task != task);
    }
}
