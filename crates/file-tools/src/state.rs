//! What the tools remember of each task (`tools/builtin/files/tracking.py`): the ledger, the parts of files that the model
//! has in its chat, its repeated calls and its failed patches.

use std::{
    collections::{HashMap, HashSet},
    hash::{DefaultHasher, Hash, Hasher},
    sync::{Condvar, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

use ferrmes_tools::Interrupt;
use indexmap::{IndexMap, IndexSet};

use crate::{
    ledger::{Ledger, keep_newest},
    posix::os,
    version::{Fingerprint, Version},
};

const REGIONS: usize = 1000;
const COVERED_FILES: usize = 1000;
const RANGES_OF_A_FILE: usize = 256;
const MISSING_PATHS: usize = 500;
const MISSING_FOR: Duration = Duration::from_secs(60);
const PATHS_WITH_FAILURES: usize = 64;

/// A part of a file that `read_file` gave: the path, the first line and the count of lines.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Region {
    pub(crate) path: String,
    pub(crate) offset: i64,
    /// The digits of an offset that is too large for 64 bits.
    pub(crate) large_offset: Option<String>,
    pub(crate) limit: i64,
}

/// Which tool did not find a path.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Finder {
    Read,
    Search,
}

/// The lines of one version of a file that the model saw page by page.
#[derive(Debug)]
struct Coverage {
    version: Version,
    /// Sorted, and with a gap between each two.
    ranges: Vec<(i64, i64)>,
    redacted: bool,
}

#[derive(Debug, Default)]
struct Reads {
    /// The last call of `read_file` or `search_files`, and how many times in a row it came.
    last_call: Option<u64>,
    repeats: u32,
    seen: IndexMap<Region, Fingerprint>,
    /// The regions that the chat has since its last compression.
    in_chat: IndexSet<Region>,
    unchanged_answers: IndexMap<Region, u32>,
    coverage: IndexMap<String, Coverage>,
    missing: IndexMap<(Finder, String), (Instant, String)>,
}

impl Reads {
    fn count_repeats(&mut self, call: u64) -> u32 {
        self.repeats = if self.last_call == Some(call) {
            self.repeats + 1
        } else {
            1
        };
        self.last_call = Some(call);
        self.repeats
    }

    fn limit_sizes(&mut self) {
        keep_newest(&mut self.seen, REGIONS);
        keep_newest(&mut self.unchanged_answers, REGIONS);
        keep_newest(&mut self.coverage, COVERED_FILES);
        keep_newest(&mut self.missing, MISSING_PATHS);
        if self.in_chat.len() > REGIONS {
            self.in_chat.drain(..self.in_chat.len() - REGIONS);
        }
    }

    /// Adds a page. Gives back if the model saw all lines, and if something in them was hidden.
    fn cover(&mut self, path: &str, version: Version, page: &Page<'_>) -> (bool, bool) {
        let entry = self
            .coverage
            .entry(path.to_owned())
            .or_insert_with(|| Coverage {
                version,
                ranges: Vec::new(),
                redacted: false,
            });
        if entry.version != version || entry.ranges.len() > RANGES_OF_A_FILE {
            *entry = Coverage {
                version,
                ranges: Vec::new(),
                redacted: false,
            };
        }
        entry.redacted |= page.redacted;
        entry.ranges.push((page.first, page.last));
        entry.ranges.sort_unstable();
        let mut merged: Vec<(i64, i64)> = Vec::new();
        for (first, last) in entry.ranges.drain(..) {
            match merged.last_mut() {
                Some(before) if first <= before.1 + 1 => before.1 = before.1.max(last),
                _ => merged.push((first, last)),
            }
        }
        entry.ranges = merged;
        let is_complete = page.total_lines > 0
            && entry
                .ranges
                .first()
                .is_some_and(|(first, last)| *first <= 1 && *last >= page.total_lines);
        (is_complete, entry.redacted)
    }
}

/// The lines that one answer of `read_file` had.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Page<'a> {
    pub(crate) content: &'a str,
    pub(crate) first: i64,
    pub(crate) last: i64,
    pub(crate) total_lines: i64,
    /// Not the whole file.
    pub(crate) partial: bool,
    /// The model did not see all of these lines: a key was hidden, or a line was cut.
    pub(crate) redacted: bool,
}

#[derive(Debug, Default)]
struct Tables {
    ledger: Ledger,
    reads: HashMap<String, Reads>,
    failed_patches: HashMap<String, IndexMap<String, u32>>,
    /// The name of the last shell of each chat.
    shells: HashMap<String, String>,
    /// The folder of each chat, and where its programs start.
    folders: HashMap<String, (String, String)>,
    /// What each chat found out about the programs of the computer.
    programs: HashMap<String, HashMap<String, bool>>,
}

#[derive(Debug, Default)]
pub(crate) struct State {
    tables: Mutex<Tables>,
    locked: Mutex<HashSet<String>>,
    unlocked: Condvar,
}

/// Holds the locks of some paths. No other edit of them runs at the same time.
#[derive(Debug)]
pub(crate) struct PathLocks<'s> {
    state: &'s State,
    paths: Vec<String>,
}

impl Drop for PathLocks<'_> {
    fn drop(&mut self) {
        let mut locked = self
            .state
            .locked
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        for path in &self.paths {
            locked.remove(path);
        }
        drop(locked);
        self.state.unlocked.notify_all();
    }
}

impl State {
    fn tables(&self) -> MutexGuard<'_, Tables> {
        self.tables.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits until all of these paths are free, and takes them at once. So two patches of the same files never wait for
    /// each other.
    pub(crate) fn lock(&self, paths: impl IntoIterator<Item = String>) -> PathLocks<'_> {
        let mut paths: Vec<String> = paths.into_iter().collect();
        paths.sort_unstable();
        paths.dedup();
        let locked = self.locked.lock().unwrap_or_else(PoisonError::into_inner);
        let mut locked = self
            .unlocked
            .wait_while(locked, |locked| {
                paths.iter().any(|path| locked.contains(path))
            })
            .unwrap_or_else(PoisonError::into_inner);
        locked.extend(paths.iter().cloned());
        PathLocks { state: self, paths }
    }

    /// Waits until no other search for file names walks through one of these folders. Nothing if the turn stops before that.
    pub(crate) fn lock_walk(
        &self,
        folders: &[String],
        interrupt: &Interrupt,
    ) -> Option<PathLocks<'_>> {
        // The lock of an edit is only a path.
        let mut names: Vec<String> = folders
            .iter()
            .map(|folder| format!("walk {folder}"))
            .collect();
        names.sort_unstable();
        names.dedup();
        let mut locked = self.locked.lock().unwrap_or_else(PoisonError::into_inner);
        while names.iter().any(|name| locked.contains(name)) {
            if interrupt.is_stopped() {
                return None;
            }
            locked = self
                .unlocked
                .wait_timeout(locked, Duration::from_millis(50))
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        if interrupt.is_stopped() {
            return None;
        }
        locked.extend(names.iter().cloned());
        Some(PathLocks {
            state: self,
            paths: names,
        })
    }

    pub(crate) fn ledger<T>(&self, run: impl FnOnce(&mut Ledger) -> T) -> T {
        run(&mut self.tables().ledger)
    }

    /// The chat uses this shell now. What it found out in another one before does not count any more.
    pub(crate) fn use_shell(&self, task: &str, shell: &str) {
        let mut tables = self.tables();
        if tables.shells.get(task).is_some_and(|last| last == shell) {
            return;
        }
        tables.shells.insert(task.to_owned(), shell.to_owned());
        tables.folders.remove(task);
        tables.programs.remove(task);
    }

    /// Where the programs of the chat start. Hermes looks for a folder once, when the shell of the chat starts. A chat that
    /// goes to another folder later was in it.
    pub(crate) fn shell_folder(
        &self,
        task: &str,
        folder: &str,
        first: impl FnOnce() -> String,
    ) -> String {
        let mut tables = self.tables();
        let (last, shell) = tables
            .folders
            .entry(task.to_owned())
            .or_insert_with(|| (folder.to_owned(), first()));
        if last != folder {
            folder.clone_into(last);
            folder.clone_into(shell);
        }
        shell.clone()
    }

    /// The first answer that `look` gave to this question about a program. Hermes does not see a later change of it.
    pub(crate) fn ask_once(
        &self,
        task: &str,
        question: &str,
        look: impl FnOnce() -> Option<bool>,
    ) -> bool {
        let known = |tables: &Tables| tables.programs.get(task)?.get(question).copied();
        if let Some(answer) = known(&self.tables()) {
            return answer;
        }
        // It can start a program, and other chats do not wait for that.
        let Some(answer) = look() else {
            return false;
        };
        let mut tables = self.tables();
        let programs = tables.programs.entry(task.to_owned()).or_default();
        *programs.entry(question.to_owned()).or_insert(answer)
    }

    /// Counts a search. The same one again counts up.
    pub(crate) fn count_search(&self, task: &str, key: &impl Hash) -> u32 {
        self.tables()
            .reads
            .entry(task.to_owned())
            .or_default()
            .count_repeats(hash(&("search", key)))
    }

    /// If the chat has this part of the file and the file is the same: the count of these answers, with this one.
    pub(crate) fn unchanged(
        &self,
        task: &str,
        region: &Region,
        now: Option<Fingerprint>,
    ) -> Option<u32> {
        let mut tables = self.tables();
        let reads = tables.reads.entry(task.to_owned()).or_default();
        let is_the_same = now.is_some() && reads.seen.get(region).copied() == now;
        if !is_the_same || !reads.in_chat.contains(region) {
            return None;
        }
        let count = reads.unchanged_answers.entry(region.clone()).or_insert(0);
        *count += 1;
        let count = *count;
        reads.limit_sizes();
        Some(count)
    }

    /// Remembers an answer with content, and gives back how many times in a row it came (`_record_successful_read`).
    ///
    /// `before` is the file before the read, and `read` the version that was read.
    pub(crate) fn record_read(
        &self,
        task: &str,
        path: &str,
        region: &Region,
        page: &Page<'_>,
        before: Option<Fingerprint>,
        read: Option<Version>,
    ) -> u32 {
        let read = before.and(read.or_else(|| Version::read(&region.path)));
        let now = Fingerprint::read(&region.path);
        let is_stable = read.is_some_and(|read| Some(read.fingerprint) == before && before == now);
        let mut tables = self.tables();
        let Tables { ledger, reads, .. } = &mut *tables;
        let reads = reads.entry(task.to_owned()).or_default();
        reads.unchanged_answers.shift_remove(region);
        reads.in_chat.insert(region.clone());
        let repeats = reads.count_repeats(hash(&(
            "read",
            path,
            region.offset,
            &region.large_offset,
            region.limit,
            page.content,
        )));
        let mut complete = false;
        match read.zip(before) {
            Some((version, before)) if is_stable && repeats < 4 => {
                reads.seen.insert(region.clone(), before);
                complete = ledger.has_complete_view(task, &region.path, Some(&version)) || {
                    let (is_complete, redacted) = if page.partial {
                        reads.cover(&region.path, version, page)
                    } else {
                        (true, page.redacted)
                    };
                    is_complete && !redacted
                };
            }
            _ => {
                reads.seen.shift_remove(region);
                reads.in_chat.shift_remove(region);
            }
        }
        reads.limit_sizes();
        if read.is_some() {
            ledger.saw(task, &region.path, read, complete);
        }
        repeats
    }

    /// The answer for a path that was not there a moment ago and is not there now.
    pub(crate) fn known_missing(&self, finder: Finder, path: &str, task: &str) -> Option<String> {
        let key = (finder, path.to_owned());
        let answer = {
            let mut tables = self.tables();
            let missing = &mut tables.reads.get_mut(task)?.missing;
            let (at, answer) = missing.get(&key)?;
            if at.elapsed() > MISSING_FOR {
                missing.shift_remove(&key);
                return None;
            }
            answer.clone()
        };
        if os(path).exists() {
            if let Some(reads) = self.tables().reads.get_mut(task) {
                reads.missing.shift_remove(&key);
            }
            return None;
        }
        Some(answer)
    }

    pub(crate) fn record_missing(&self, finder: Finder, path: &str, task: &str, answer: &str) {
        let mut tables = self.tables();
        let reads = tables.reads.entry(task.to_owned()).or_default();
        reads.missing.insert(
            (finder, path.to_owned()),
            (Instant::now(), answer.to_owned()),
        );
        reads.limit_sizes();
    }

    /// After an edit, the next read of the file gives its content again.
    pub(crate) fn forget_reads_of(&self, path: &str, task: &str) {
        if let Some(reads) = self.tables().reads.get_mut(task) {
            reads.seen.retain(|region, _| region.path != path);
            for finder in [Finder::Read, Finder::Search] {
                reads.missing.shift_remove(&(finder, path.to_owned()));
            }
        }
    }

    /// How many times in a row a patch of this file failed, with this time.
    pub(crate) fn count_failed_patch(&self, task: &str, path: &str) -> u32 {
        let mut tables = self.tables();
        let failures = tables.failed_patches.entry(task.to_owned()).or_default();
        if !failures.contains_key(path) {
            keep_newest(failures, PATHS_WITH_FAILURES - 1);
        }
        let count = failures.entry(path.to_owned()).or_insert(0);
        *count += 1;
        *count
    }

    pub(crate) fn forget_failed_patches(&self, task: &str, paths: &[String]) {
        if let Some(failures) = self.tables().failed_patches.get_mut(task) {
            failures.retain(|path, _| !paths.contains(path));
        }
    }

    /// `notify_other_tool_call`
    pub(crate) fn other_tool_ran(&self, task: &str) {
        if let Some(reads) = self.tables().reads.get_mut(task) {
            reads.last_call = None;
            reads.repeats = 0;
            reads.unchanged_answers.clear();
            reads.missing.clear();
        }
    }

    /// `reset_file_dedup`
    pub(crate) fn chat_was_compressed(&self, task: Option<&str>) {
        let views = {
            let mut tables = self.tables();
            for (name, reads) in &mut tables.reads {
                if task.is_none_or(|task| task == name.as_str()) {
                    reads.last_call = None;
                    reads.repeats = 0;
                    reads.unchanged_answers.clear();
                    reads.in_chat.clear();
                }
            }
            tables.ledger.seen_versions(task)
        };
        for (task, path, version) in views {
            if Fingerprint::read(&path) != Some(version.fingerprint) {
                self.tables().ledger.drop_view_of(&task, &path, &version);
            }
        }
    }

    /// `clear_file_ops_cache(task_id)`
    pub(crate) fn forget_task(&self, task: &str) {
        let mut tables = self.tables();
        tables.reads.remove(task);
        tables.failed_patches.remove(task);
        tables.shells.remove(task);
        tables.folders.remove(task);
        tables.programs.remove(task);
        tables.ledger.forget_task(task);
    }
}

fn hash(key: &impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    key.hash(&mut hasher);
    hasher.finish()
}
