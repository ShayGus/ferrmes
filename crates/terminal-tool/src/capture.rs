//! The output of a command while it runs: the start and the end stay in memory, the whole text goes to a file when it is
//! too long, and known secrets are hidden before any cut.
//!
//! The rules are copied from `terminal_backends/environment_output.py` of Hermes Agent v1.0.8 (MIT, see
//! `test-kit/HERMES-LICENSE`). Hermes counts characters, so this module does too.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs::{self, File};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use ferrmes_redact::{KnownSecrets, StreamRedactor};
use ferrmes_tools::results::{head_tail_split, truncation_notice};
use ferrmes_tools::spill_safety::{Access, ensure_spill_dir, open_exclusive};
use regex::Regex;

/// The longest text between two marks. A longer one is output of the command.
const MARK_CHARS: usize = 4096;
/// The longest line in which a message of `sudo` is looked for.
const WATCH_CHARS: usize = 4096;
/// The most that the file with the whole output holds.
const FILE_CHARS: usize = 5_000_000;
const FILE_END: &str = "\n... [spill capped at 5,000,000 chars] ...\n";
/// How long the files with whole outputs stay.
const FILE_AGE: Duration = Duration::from_hours(7 * 24);

fn count(text: &str) -> usize {
    text.chars().count()
}

/// The place in bytes of the character with this number.
fn place(text: &str, chars: usize) -> usize {
    text.char_indices()
        .nth(chars)
        .map_or(text.len(), |(at, _)| at)
}

/// The last characters of the text.
fn last(text: &str, chars: usize) -> &str {
    &text[place(text, count(text).saturating_sub(chars))..]
}

/// The messages that are looked for in the raw output. A password can be a word of such a message, and then the hidden
/// output does not show it any more.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Watch {
    pub(crate) pattern: &'static Regex,
    /// Each message has one of these words, so a line without them needs no search.
    pub(crate) cues: &'static [&'static str],
}

/// The start and the end of a text that can be longer than the memory for it.
#[derive(Debug)]
struct Window {
    head_limit: usize,
    tail_limit: usize,
    head: String,
    head_chars: usize,
    tail: VecDeque<(String, usize)>,
    tail_chars: usize,
    total: usize,
}

impl Window {
    fn new(max_chars: usize) -> Self {
        let (head_limit, tail_limit) = head_tail_split(max_chars);
        Self {
            head_limit,
            tail_limit,
            head: String::new(),
            head_chars: 0,
            tail: VecDeque::new(),
            tail_chars: 0,
            total: 0,
        }
    }

    fn push(&mut self, text: &str) {
        let length = count(text);
        self.total += length;
        let taken = length.min(self.head_limit - self.head_chars);
        let (start, rest) = text.split_at(place(text, taken));
        self.head.push_str(start);
        self.head_chars += taken;
        let rest_chars = length - taken;
        if rest_chars == 0 || self.tail_limit == 0 {
            return;
        }
        if rest_chars >= self.tail_limit {
            self.tail.clear();
            self.tail
                .push_back((last(rest, self.tail_limit).to_owned(), self.tail_limit));
            self.tail_chars = self.tail_limit;
            return;
        }
        self.tail.push_back((rest.to_owned(), rest_chars));
        self.tail_chars += rest_chars;
        while self.tail_chars > self.tail_limit {
            let excess = self.tail_chars - self.tail_limit;
            let Some((first, chars)) = self.tail.front_mut() else {
                break;
            };
            if *chars <= excess {
                self.tail_chars -= *chars;
                self.tail.pop_front();
            } else {
                first.drain(..place(first, excess));
                *chars -= excess;
                self.tail_chars -= excess;
            }
        }
    }

    fn tail_text(&self) -> String {
        self.tail.iter().map(|(text, _)| text.as_str()).collect()
    }
}

/// The file that gets the whole output once it is too long for the memory.
#[derive(Debug)]
struct Spill {
    path: PathBuf,
    file: Option<File>,
    chars: usize,
    is_full: bool,
}

impl Spill {
    /// Adds a text. The first time the file also gets what the memory holds. A disk that refuses stops only the file.
    fn push(&mut self, text: &str, window: &Window) {
        if self.is_full {
            return;
        }
        if let Err(error) = self.try_push(text, window) {
            tracing::debug!("The file with the whole output stops: {error}");
            self.is_full = true;
        }
    }

    fn try_push(&mut self, text: &str, window: &Window) -> io::Result<()> {
        if self.file.is_none() {
            if let Some(folder) = self.path.parent() {
                ensure_spill_dir(folder, Access::Private)?;
            }
            let mut file = open_exclusive(&self.path, true, false)?;
            let backlog = window.head.clone() + &window.tail_text();
            let written = file.write_all(backlog.as_bytes());
            self.chars = window.head_chars + window.tail_chars;
            self.file = Some(file);
            written?;
        }
        let Some(file) = self.file.as_mut() else {
            return Ok(());
        };
        let left = FILE_CHARS.saturating_sub(self.chars);
        let length = count(text);
        if left == 0 || length > left {
            self.is_full = true;
            file.write_all(&text.as_bytes()[..place(text, left)])?;
            file.write_all(FILE_END.as_bytes())?;
        } else {
            file.write_all(text.as_bytes())?;
        }
        self.chars += length;
        Ok(())
    }
}

/// How the output of one command is kept.
#[derive(Debug)]
pub(crate) struct CaptureSettings<'a> {
    pub(crate) max_chars: usize,
    /// The file for an output that is too long.
    pub(crate) spill: Option<PathBuf>,
    /// The mark around a line that comes before all output.
    pub(crate) leading: Option<&'a str>,
    /// The marks around the lines that come after all output.
    pub(crate) trailing: Vec<&'a str>,
    pub(crate) watch: Option<Watch>,
    pub(crate) secrets: Arc<KnownSecrets>,
}

/// Where a message of [`Watch`] was first and last in the stored text.
#[derive(Debug, Clone, Copy)]
struct Hit {
    first: usize,
    last: usize,
}

/// The output of one command.
#[derive(Debug)]
pub(crate) struct Capture {
    max_chars: usize,
    window: Window,
    spill: Option<Spill>,
    redactor: StreamRedactor,
    leading: String,
    /// The start of the output while its first line can still be the marked one.
    pending: Option<String>,
    leading_value: Option<String>,
    /// A new line and a mark, for each mark at the end.
    openers: Vec<String>,
    /// The end of the output that can be a marked line. It stays raw, because a password can be a part of a path.
    trail: String,
    marked: BTreeMap<String, Option<String>>,
    watch: Option<Watch>,
    /// The raw line that is not complete. Nothing while a line is too long to search.
    watch_line: Option<String>,
    hits: BTreeMap<String, Hit>,
    raw_chars: usize,
    fed_chars: usize,
    seen: BTreeSet<String>,
}

/// What stays of an output after the last [`Capture::render`].
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Kept {
    /// The messages of [`Watch`] that the shown part of the output has.
    pub(crate) seen: BTreeSet<String>,
    /// The values between the marks at the end.
    pub(crate) marked: BTreeMap<String, Option<String>>,
    /// The value between the marks at the start.
    pub(crate) leading: Option<String>,
    /// The file with the whole output and its length, when the output was too long.
    pub(crate) file: Option<(PathBuf, usize)>,
}

impl Capture {
    pub(crate) fn new(settings: CaptureSettings<'_>) -> Self {
        let max_chars = settings.max_chars.max(1);
        Self {
            max_chars,
            window: Window::new(max_chars),
            spill: settings.spill.map(|path| Spill {
                path,
                file: None,
                chars: 0,
                is_full: false,
            }),
            redactor: StreamRedactor::new(settings.secrets),
            leading: settings.leading.unwrap_or_default().to_owned(),
            pending: settings.leading.map(|_| String::new()),
            leading_value: None,
            openers: settings
                .trailing
                .into_iter()
                .map(|marker| format!("\n{marker}"))
                .collect(),
            trail: String::new(),
            marked: BTreeMap::new(),
            watch: settings.watch,
            watch_line: Some(String::new()),
            hits: BTreeMap::new(),
            raw_chars: 0,
            fed_chars: 0,
            seen: BTreeSet::new(),
        }
    }

    pub(crate) fn total_chars(&self) -> usize {
        self.window.total
    }

    pub(crate) fn push(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        if let Some(pending) = &mut self.pending {
            pending.push_str(text);
            self.release_pending(false);
        } else {
            self.push_raw(text);
        }
    }

    fn release_pending(&mut self, is_final: bool) {
        let Some(pending) = self.pending.take() else {
            return;
        };
        match self.split_leading(&pending, is_final) {
            Some((value, rest)) => {
                self.leading_value = value;
                self.push_raw(&rest);
            }
            None => self.pending = Some(pending),
        }
    }

    /// The value of the marked line at the start and the output after it, or nothing while the line can still come.
    fn split_leading(&self, pending: &str, is_final: bool) -> Option<(Option<String>, String)> {
        let opener = format!("\n{}", self.leading);
        let plain = || (None, pending.to_owned());
        let Some(after) = pending.strip_prefix(&opener) else {
            return (is_final || !opener.starts_with(pending)).then(plain);
        };
        let line = after.find(&self.leading).and_then(|close| {
            let end = after[close + self.leading.len()..].find('\n')?;
            Some((close, close + self.leading.len() + end + 1))
        });
        let Some((close, end)) = line else {
            return (is_final || count(pending) > MARK_CHARS).then(plain);
        };
        let value = Some(after[..close].to_owned()).filter(|value| !value.is_empty());
        Some((value, after[end..].to_owned()))
    }

    fn push_raw(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        self.watch_raw(text, false);
        let raw = std::mem::take(&mut self.trail) + text;
        let cut = self.trailer_start(&raw);
        raw[cut..].clone_into(&mut self.trail);
        if cut > 0 {
            self.fed_chars += count(&raw[..cut]);
            let shown = self.redactor.feed(&raw[..cut]);
            self.store(&shown);
        }
    }

    /// Looks for the messages in the lines that the text completes.
    fn watch_raw(&mut self, text: &str, is_final: bool) {
        let Some(watch) = self.watch else { return };
        let mut start = self.raw_chars - self.watch_line.as_deref().map_or(0, count);
        self.raw_chars += count(text);
        let mut text = text;
        let line = if let Some(line) = self.watch_line.take() {
            line
        } else {
            let Some(end) = text.find('\n') else { return };
            start += count(&text[..=end]);
            text = &text[end + 1..];
            String::new()
        };
        let window = line + text;
        let end = if is_final {
            window.len()
        } else {
            window.rfind('\n').map_or(0, |at| at + 1)
        };
        let rest = &window[end..];
        self.watch_line = (count(rest) <= WATCH_CHARS).then(|| rest.to_owned());
        let lines = &window[..end];
        let has_cue = |cue: &&str| {
            let mut letters = cue.chars();
            let capital: String = letters
                .next()
                .into_iter()
                .flat_map(char::to_uppercase)
                .chain(letters.flat_map(char::to_lowercase))
                .collect();
            lines.contains(&cue.to_lowercase())
                || lines.contains(&cue.to_uppercase())
                || lines.contains(&capital)
        };
        if !watch.cues.iter().any(has_cue) {
            return;
        }
        // All raw text is stored up to what the redactor still holds. Only a hidden key before this place moves it.
        let stored = (start + self.window.total + count(self.redactor.held_back()))
            .saturating_sub(self.fed_chars);
        for found in watch.pattern.find_iter(lines) {
            let at = stored + count(&lines[..found.start()]);
            let hit = self.hits.entry(found.as_str().to_owned()).or_insert(Hit {
                first: at,
                last: at,
            });
            hit.first = hit.first.min(at);
            hit.last = hit.last.max(at);
        }
    }

    /// Keeps the messages that are whole in the first `head_end` characters, or start after `tail_start`.
    fn settle_seen(&mut self, head_end: usize, tail_start: usize) {
        self.seen = self
            .hits
            .iter()
            .filter(|(text, hit)| hit.first + count(text) <= head_end || hit.last >= tail_start)
            .map(|(text, _)| text.clone())
            .collect();
    }

    fn next_opener(&self, text: &str, start: usize) -> Option<usize> {
        self.openers
            .iter()
            .filter_map(|opener| text[start..].find(opener).map(|at| start + at))
            .min()
    }

    /// Where the marked lines at the end can start.
    fn trailer_start(&self, raw: &str) -> usize {
        let longest = self.openers.iter().map(String::len).max().unwrap_or(0);
        if longest == 0 {
            return raw.len();
        }
        let bound = 2 * (MARK_CHARS + 2 * longest);
        let mut start = self.next_opener(raw, 0);
        while let Some(at) = start
            && count(&raw[at..]) > bound
        {
            start = self.next_opener(raw, at + 1);
        }
        if let Some(at) = start {
            return at;
        }
        // No whole mark: the end of the text can still be the start of one.
        let held = self
            .openers
            .iter()
            .filter_map(|opener| {
                let tail = last(raw, opener.len() - 1);
                tail.match_indices('\n')
                    .find(|(at, _)| opener.starts_with(&tail[*at..]))
                    .map(|(at, _)| tail.len() - at)
            })
            .max()
            .unwrap_or(0);
        raw.len() - held
    }

    /// Takes the marked lines out of the end of the output. Only the last line of each mark counts.
    fn release_trail(&mut self) {
        let mut segments = vec![std::mem::take(&mut self.trail)];
        for opener in &self.openers {
            if let Some((index, value, before, after)) = find_marked_line(&segments, opener) {
                self.marked.insert(opener[1..].to_owned(), value);
                segments.splice(index..=index, [before, after]);
            }
        }
        let last_segment = segments.len() - 1;
        for (at, segment) in segments.iter().enumerate() {
            let mut shown = self.redactor.feed(segment);
            if at < last_segment {
                shown.push_str(&self.redactor.finish());
            }
            self.store(&shown);
        }
    }

    fn store(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        if let Some(spill) = &mut self.spill
            && (spill.file.is_some() || self.window.total + count(text) > self.max_chars)
        {
            spill.push(text, &self.window);
        }
        self.window.push(text);
    }

    /// The output with a text at its end, within the limit. The text at the end is never cut away.
    pub(crate) fn render(&mut self, suffix: &str) -> String {
        self.release_pending(true);
        if self
            .watch_line
            .as_deref()
            .is_some_and(|line| !line.is_empty())
        {
            self.watch_raw("", true);
        }
        self.release_trail();
        let rest = self.redactor.finish();
        self.store(&rest);
        let total = self.window.total;
        let suffix_chars = count(suffix);
        if suffix_chars >= self.max_chars {
            self.settle_seen(0, total + 1);
            return last(suffix, self.max_chars).to_owned();
        }
        let tail = self.window.tail_text();
        let available = self.max_chars - suffix_chars;
        if total <= available {
            self.settle_seen(total, 0);
            return [&self.window.head, tail.as_str(), suffix].concat();
        }
        // The length of the notice depends on the number in it, and that number on the length.
        let mut notice = String::new();
        for _ in 0..4 {
            let omitted = total.saturating_sub(available.saturating_sub(count(&notice)));
            let updated = truncation_notice(omitted, total, "OUTPUT", "chars");
            if updated == notice {
                break;
            }
            notice = updated;
        }
        let (head_chars, tail_chars) = head_tail_split(available.saturating_sub(count(&notice)));
        let shown_tail = last(&tail, tail_chars);
        self.settle_seen(head_chars, total - count(shown_tail));
        [
            &self.window.head[..place(&self.window.head, head_chars)],
            &notice[..place(&notice, available)],
            shown_tail,
            suffix,
        ]
        .concat()
    }

    /// Closes the file and gives the facts beside the text. No later text can open a file again, because nobody would hide
    /// the keys in it.
    pub(crate) fn finish(&mut self) -> Kept {
        let file = self
            .spill
            .take()
            .and_then(|spill| spill.file.map(|_| spill.path));
        Kept {
            seen: std::mem::take(&mut self.seen),
            marked: std::mem::take(&mut self.marked),
            leading: self.leading_value.take(),
            file: file.map(|path| (path, self.window.total)),
        }
    }
}

/// The last whole line `<mark>value<mark>`: its segment, its value and the texts around it.
fn find_marked_line(
    segments: &[String],
    opener: &str,
) -> Option<(usize, Option<String>, String, String)> {
    let marker = &opener[1..];
    for (index, text) in segments.iter().enumerate().rev() {
        let mut end = text.len();
        while let Some(at) = text[..end].rfind(opener) {
            let start = at + opener.len();
            let line_end = text[start..].find('\n').map(|length| start + length);
            let line = &text[start..line_end.unwrap_or(text.len())];
            if let Some(value) = line.strip_suffix(marker)
                && line.find(marker) == Some(value.len())
            {
                let value = Some(value.to_owned()).filter(|value| !value.is_empty());
                let after = line_end.map_or("", |line_end| &text[line_end + 1..]);
                return Some((index, value, text[..at].to_owned(), after.to_owned()));
            }
            end = at;
        }
    }
    None
}

/// The file for the whole output of a new command. Files of the last week stay beside it.
pub(crate) fn spill_path(hermes_home: &Path) -> PathBuf {
    let folder = hermes_home.join("cache/terminal-output");
    remove_old_files(&folder);
    let seconds = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let number = &uuid::Uuid::new_v4().simple().to_string()[..4];
    folder.join(format!("out-{seconds}-{}-{number}.log", std::process::id()))
}

fn remove_old_files(folder: &Path) {
    let Some(oldest) = SystemTime::now().checked_sub(FILE_AGE) else {
        return;
    };
    let Ok(files) = fs::read_dir(folder) else {
        return;
    };
    for file in files.flatten() {
        let name = file.file_name();
        let name = name.to_string_lossy();
        let is_output = name.starts_with("out-") && name.ends_with(".log");
        // A link counts as the file behind it, as in Hermes.
        let is_old = || {
            fs::metadata(file.path()).is_ok_and(|found| {
                found.is_file() && found.modified().is_ok_and(|changed| changed < oldest)
            })
        };
        if is_output && is_old() {
            // The next command tries again.
            fs::remove_file(file.path()).ok();
        }
    }
}
