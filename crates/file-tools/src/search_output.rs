//! What `rg`, `grep` and `find` wrote, as results and as warnings (the first part of `tools/builtin/files/search.py`).

use std::sync::LazyLock;

use indexmap::IndexMap;
use regex::Regex;

use crate::{
    commands::Finished,
    python::{first_chars, lines, number_of_digits, strip},
    regex,
};

/// How much of a line a match shows.
pub(crate) const PREVIEW_CHARS: usize = 500;
/// The start of each file name in the output of a shell pipeline. A name can have any shape, also the one of a message.
pub(crate) const FILE_MARK: &str = "@hermes-file@ ";
pub(crate) const NOTHING_READABLE: &str =
    "Nothing matched in the readable part of the search scope.";
const NO_ORDER: &str = "Exact modification-time order requires GNU find with -printf support; install ripgrep 14+ or use \
    order='discovery'.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Show {
    Lines,
    Files,
    Counts,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Order {
    Discovery,
    Modified,
}

#[derive(Debug)]
pub(crate) struct Match {
    pub(crate) path: String,
    /// The digits of the number, which has no limit: a line around a match can have a long number between two dashes.
    pub(crate) line: String,
    pub(crate) content: String,
}

/// The paths that nobody could read. The warnings name some of them.
#[derive(Debug, Default)]
pub(crate) struct Skipped {
    paths: Vec<String>,
    /// The messages of ripgrep that did not fit.
    left_out: usize,
}

#[derive(Debug, Default)]
pub(crate) struct Results {
    pub(crate) matches: Vec<Match>,
    pub(crate) files: Vec<String>,
    pub(crate) counts: IndexMap<String, u64>,
    pub(crate) total: u64,
    pub(crate) truncated: bool,
    pub(crate) limit_reason: Option<&'static str>,
    pub(crate) warning: Option<String>,
    pub(crate) error: Option<String>,
    pub(crate) skipped: Skipped,
}

impl Results {
    pub(crate) fn failed(error: impl Into<String>) -> Self {
        Self {
            error: Some(error.into()),
            ..Self::default()
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.matches.is_empty() && self.files.is_empty() && self.counts.is_empty()
    }

    /// Puts another warning behind the first one.
    pub(crate) fn warn(&mut self, more: &str) {
        self.warning = Some(joined(self.warning.take(), more));
    }
}

/// The page of the results that the model wants.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Page {
    pub(crate) offset: usize,
    pub(crate) limit: usize,
}

impl Page {
    pub(crate) fn end(self) -> usize {
        self.offset.saturating_add(self.limit)
    }

    /// One more than the page, so the answer knows if there are more.
    pub(crate) fn fetched(self) -> usize {
        self.end().saturating_add(1)
    }

    pub(crate) fn of<T>(self, all: Vec<T>) -> Vec<T> {
        all.into_iter().skip(self.offset).take(self.limit).collect()
    }
}

fn joined(first: Option<String>, second: &str) -> String {
    first.map_or_else(|| second.to_owned(), |first| format!("{first} {second}"))
}

/// The output without the message of a timeout, and the reason for a list that is not complete.
pub(crate) fn without_timeout(finished: &Finished) -> (&str, Option<&'static str>) {
    static MESSAGE: LazyLock<Regex> =
        LazyLock::new(|| regex(r"\n?\[Command timed out after \d+s\][\s\x1c-\x1f]*$"));
    if finished.code != 124 {
        return (&finished.output, None);
    }
    let end = MESSAGE
        .find(&finished.output)
        .map_or(finished.output.len(), |found| found.start());
    (&finished.output[..end], Some("search_timeout"))
}

/// The message about a path without a permission, of each program. Its groups are the program and the path. A shell that
/// cannot start ripgrep has another one, and then nothing was searched.
fn permission_message(line: &str) -> Option<(&str, &str)> {
    static MESSAGE: LazyLock<Regex> = LazyLock::new(|| {
        regex(
            r"^(rg|grep|find): (.+?): (?:IO error for operation on .+?: )?Permission denied(?: \(os error \d+\))?$",
        )
    });
    let found = MESSAGE.captures(line)?;
    let (_, [program, path]) = found.extract();
    Some((program, path))
}

pub(crate) fn is_permission_message(line: &str) -> bool {
    permission_message(line).is_some()
}

pub(crate) fn left_out_message(count: usize) -> String {
    format!("rg: ... {count} more diagnostic line(s) omitted")
}

fn left_out_count(line: &str) -> Option<usize> {
    line.strip_prefix("rg: ... ")?
        .strip_suffix(" more diagnostic line(s) omitted")?
        .parse()
        .ok()
}

/// `_is_permission_only_error`: the search itself was right.
fn is_only_permissions(messages: &str) -> bool {
    let mut lines = lines(messages)
        .map(strip)
        .filter(|line| !line.is_empty() && left_out_count(line).is_none())
        .peekable();
    lines.peek().is_some() && lines.all(is_permission_message)
}

impl Skipped {
    fn from(messages: &str) -> Self {
        let mut paths: Vec<String> = Vec::new();
        for (program, path) in lines(messages).filter_map(|line| permission_message(strip(line))) {
            let mut path = strip(path);
            if program == "find" {
                path = path.strip_prefix(['\'', '\u{2018}']).unwrap_or(path);
                path = path.strip_suffix(['\'', '\u{2019}']).unwrap_or(path);
            }
            if !path.is_empty() && !paths.iter().any(|known| known == path) {
                paths.push(path.to_owned());
            }
        }
        let left_out = if paths.is_empty() {
            0
        } else {
            lines(messages)
                .filter_map(|line| left_out_count(strip(line)))
                .sum()
        };
        Self { paths, left_out }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.paths.is_empty()
    }

    /// `_skipped_unreadable_warning`
    fn warning(&self) -> Option<String> {
        if self.is_empty() {
            return None;
        }
        let count = self.paths.len() + self.left_out;
        let hidden = count - self.paths.len().min(3);
        let more = if hidden > 0 {
            format!(" (+{hidden} more)")
        } else {
            String::new()
        };
        Some(format!(
            "Skipped {count} unreadable path(s) with restricted permissions: {}{more}. Results may be incomplete; fix \
             permissions or run as a user that can read them to include them.",
            self.paths[..self.paths.len().min(3)].join(", ")
        ))
    }
}

/// `_merge_child_warnings`: one sentence for the paths that nobody could read in all of the folders, and each other
/// sentence once.
pub(crate) fn merged_warnings(children: &[&Results], has_results: bool) -> Vec<String> {
    let mut all = Skipped::default();
    let mut count = 0;
    let mut rest: Vec<String> = Vec::new();
    for child in children {
        let Some(warning) = child.warning.as_deref() else {
            continue;
        };
        let sentence = child.skipped.warning();
        if sentence.is_some() {
            count += child.skipped.paths.len() + child.skipped.left_out;
            for path in &child.skipped.paths {
                if all.paths.len() < 3 && !all.paths.contains(path) {
                    all.paths.push(path.clone());
                }
            }
        }
        let pieces: Vec<&str> = match &sentence {
            Some(sentence) => warning.split(sentence.as_str()).collect(),
            None => vec![warning],
        };
        for piece in pieces {
            let piece = if has_results {
                piece.replace(NOTHING_READABLE, "")
            } else {
                piece.to_owned()
            };
            let piece = strip(&piece);
            if !piece.is_empty() && !rest.iter().any(|known| known == piece) {
                rest.push(piece.to_owned());
            }
        }
    }
    all.left_out = count - all.paths.len().min(count);
    all.warning().into_iter().chain(rest).collect()
}

/// `_split_tool_diagnostics`: the messages, and the lines with results. A message never becomes a result.
fn split(output: &str, show: Show) -> (String, Vec<&str>) {
    // A path, and then `:` before a match, `-` before a line around it, or nothing.
    static RESULT: LazyLock<Regex> = LazyLock::new(|| {
        regex(r"^([A-Za-z]:)?[^\s\x1c-\x1f:][^\n]*?[:\-]\d|^[^\s\x1c-\x1f:][^\s\x1c-\x1f]*$")
    });
    let (mut messages, mut results) = (Vec::new(), Vec::new());
    for line in output.split('\n').filter(|line| !strip(line).is_empty()) {
        let result = if show == Show::Files {
            line.strip_prefix(FILE_MARK)
        } else {
            // The path of a result can have the shape of a match too, so the start of a message counts first.
            Some(line).filter(|line| {
                !["rg: ", "grep: ", "find: "]
                    .iter()
                    .any(|start| crate::python::strip_start(line).starts_with(start))
                    && (*line == "--" || RESULT.is_match(line))
            })
        };
        match result {
            Some(result) => results.push(result),
            None => messages.push(line),
        }
    }
    (messages.join("\n"), results)
}

/// `_parse_search_output`: the results of a search for a text.
pub(crate) fn content_results(
    finished: &Finished,
    show: Show,
    page: Page,
    has_context: bool,
    note: Option<&str>,
) -> Results {
    let (output, limit_reason) = without_timeout(finished);
    let (messages, found) = split(output, show);
    let failed = |text: &str| Results::failed(format!("Search failed: {text}"));
    let or_general = |text: &str| {
        if text.is_empty() {
            "Search error".to_owned()
        } else {
            text.to_owned()
        }
    };
    // The shell could not start the program.
    if matches!(finished.code, 126 | 127) {
        return failed(&or_general(strip(&finished.output)));
    }
    if finished.code == 2 && found.is_empty() {
        let message = if strip(&messages).is_empty() {
            strip(&finished.output)
        } else {
            strip(&messages)
        };
        if !is_only_permissions(message) {
            return failed(&or_general(message));
        }
        let skipped = Skipped::from(message);
        let mut results = Results {
            warning: skipped.warning(),
            skipped,
            ..Results::default()
        };
        if let Some(note) = note {
            results.warn(note);
        }
        results.warn(NOTHING_READABLE);
        return results;
    }

    let skipped = Skipped::from(&messages);
    let mut warning = skipped.warning();
    // Another error is not a missing permission.
    let other = lines(&messages).map(strip).find(|line| {
        (line.starts_with("rg: ") || line.starts_with("grep: "))
            && !is_permission_message(line)
            && left_out_count(line).is_none()
    });
    if let Some(other) = other.filter(|_| finished.code == 2) {
        let error = format!(
            "The search reported errors for some paths; results may be incomplete ({other})."
        );
        warning = Some(warning.map_or(error.clone(), |warning| format!("{error} {warning}")));
    }
    let mut results = Results {
        limit_reason,
        warning,
        skipped,
        ..Results::default()
    };
    if let Some(note) = note {
        results.warn(note);
    }
    results.fill(&found, show, page, has_context);
    results.truncated |= limit_reason.is_some();
    results
}

impl Results {
    fn fill(&mut self, found: &[&str], show: Show, page: Page, has_context: bool) {
        // Only a file name can start or end with a space.
        let all = found.join("\n");
        let all = if show == Show::Files {
            all.as_str()
        } else {
            strip(&all)
        };
        let rows: Vec<&str> = all.split('\n').filter(|row| !row.is_empty()).collect();
        self.truncated = rows.len() > page.end();
        match show {
            Show::Files => {
                self.total = rows.len() as u64;
                self.files = page.of(rows).into_iter().map(str::to_owned).collect();
            }
            Show::Counts => {
                let counts: IndexMap<String, u64> = rows
                    .iter()
                    .take(page.end())
                    .filter_map(|row| row.rsplit_once(':'))
                    .filter_map(|(path, count)| Some((path.to_owned(), strip(count).parse().ok()?)))
                    .collect();
                self.total = counts.values().sum();
                self.counts = counts.into_iter().skip(page.offset).collect();
            }
            Show::Lines => {
                let matches: Vec<Match> = rows
                    .iter()
                    .filter(|row| **row != "--")
                    .filter_map(|row| {
                        matching_line(row).or_else(|| line_around(row).filter(|_| has_context))
                    })
                    .collect();
                self.truncated = matches.len() > page.end();
                self.total = matches.len() as u64;
                self.matches = page.of(matches);
            }
        }
    }
}

fn a_match(path: &str, line: &str, content: &str) -> Option<Match> {
    Some(Match {
        path: path.to_owned(),
        line: number_of_digits(line).ok()??,
        content: first_chars(content, PREVIEW_CHARS).to_owned(),
    })
}

/// `path:line:content`
fn matching_line(row: &str) -> Option<Match> {
    static ROW: LazyLock<Regex> = LazyLock::new(|| regex(r"^((?:[A-Za-z]:)?.*?):(\d+):(.*)$"));
    let found = ROW.captures(row)?;
    a_match(&found[1], &found[2], &found[3])
}

/// `path-line-content`. The path can have a number between two dashes, so the last one counts.
fn line_around(row: &str) -> Option<Match> {
    static NUMBER: LazyLock<Regex> = LazyLock::new(|| regex(r"-(\d+)-"));
    let found = NUMBER.captures_iter(row).last()?;
    let number = found.get_match();
    if number.start() == 0 {
        return None;
    }
    a_match(&row[..number.start()], &found[1], &row[number.end()..])
}

/// The start of a line that `find -printf '%T@ %p'` wrote is a time.
pub(crate) fn after_time(line: &str) -> Option<&str> {
    let (time, path) = line.split_once(' ')?;
    let digits = time.replacen('.', "", 1);
    (!digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit())).then_some(path)
}

/// `_split_find_output` and `_find_exit_verdict`: the results of a search for file names with `find`.
pub(crate) fn find_results(finished: &Finished, page: Page, order: Order) -> Results {
    let (output, limit_reason) = without_timeout(finished);
    let (mut files, mut messages) = (Vec::new(), Vec::new());
    for line in lines(output) {
        if line.starts_with("find: ") {
            messages.push(line);
        } else if order == Order::Modified {
            files.extend(after_time(line));
        } else if !line.is_empty() {
            files.push(line);
        }
    }
    // `head` closed the pipe after enough lines.
    let is_full = finished.code == 141 && files.len() >= page.fetched();
    if !matches!(finished.code, 0 | 1 | 124) && !is_full {
        return Results::failed(match order {
            Order::Modified => NO_ORDER,
            Order::Discovery => "File search failed while running bounded find traversal.",
        });
    }
    let all_messages = messages.join("\n");
    let skipped = Skipped::from(&all_messages);
    let mut warning = skipped.warning();
    // It could not read one of the folders, or it did not understand the call.
    if finished.code == 1 {
        if files.is_empty() && is_only_permissions(&all_messages) {
            let mut results = Results {
                warning,
                skipped,
                ..Results::default()
            };
            results.warn(NOTHING_READABLE);
            return results;
        }
        if files.is_empty() {
            return Results::failed(match (order, messages.first()) {
                (Order::Modified, _) => NO_ORDER.to_owned(),
                (_, Some(message)) => {
                    format!("File search failed while running bounded find traversal: {message}")
                }
                (_, None) => "File search failed while running bounded find traversal.".to_owned(),
            });
        }
        let other = messages
            .iter()
            .map(|message| strip(message))
            .find(|message| !is_permission_message(message));
        warning = Some(match (other, warning) {
            (Some(other), warning) => {
                let other = format!("Some paths could not be read: {other}. Results may be incomplete.");
                warning.map_or(other.clone(), |warning| format!("{other} {warning}"))
            }
            (None, Some(warning)) => warning,
            (None, None) => "find traversal skipped one or more unreadable paths (restricted permissions); results are \
                partial."
                .to_owned(),
        });
    }
    Results {
        total: files.len() as u64,
        truncated: files.len() > page.end() || limit_reason.is_some(),
        files: page.of(files).into_iter().map(str::to_owned).collect(),
        limit_reason,
        warning,
        skipped,
        ..Results::default()
    }
}

/// What `rg --files` found. The caller adds the folders and cuts the page.
pub(crate) struct ListedFiles {
    pub(crate) files: Vec<String>,
    pub(crate) limit_reason: Option<&'static str>,
    pub(crate) skipped: Skipped,
    pub(crate) warning: Option<String>,
    /// Ripgrep ended with an error, but only because of paths that it could not read.
    pub(crate) is_only_permissions: bool,
}

/// # Errors
///
/// The text that says why the search failed.
pub(crate) fn listed_files(finished: &Finished, order: Order) -> Result<ListedFiles, String> {
    let (output, limit_reason) = without_timeout(finished);
    let (messages, files): (Vec<&str>, Vec<&str>) = lines(output)
        .filter(|line| !line.is_empty())
        .partition(|line| {
            let line = crate::python::strip_start(line);
            line.starts_with("rg: ") || line.starts_with("grep: ")
        });
    let messages = messages.join("\n");
    let skipped = if is_only_permissions(&messages) {
        Skipped::from(&messages)
    } else {
        Skipped::default()
    };
    let is_only_permissions = finished.code == 2 && !skipped.is_empty();
    if !matches!(finished.code, 0 | 1 | 124) && !is_only_permissions {
        let detail = strip(&messages);
        let detail = if detail.is_empty() {
            "no diagnostics"
        } else {
            detail
        };
        return Err(match order {
            Order::Modified => format!(
                "Exact modification-time order search failed (ripgrep 14+ required for --sortr=modified; the installed rg \
                 passed the version check, so this is an invocation failure: {detail}). Use order='discovery'."
            ),
            Order::Discovery => format!("File search failed while running ripgrep: {detail}"),
        });
    }
    Ok(ListedFiles {
        files: files.into_iter().map(str::to_owned).collect(),
        limit_reason,
        warning: skipped.warning(),
        skipped,
        is_only_permissions,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Expected pagination numbers taken from the Hermes v1.0.8 recording of
    /// `pages with grep` (at `a4279e33`) over three files:
    /// `three.py` (2 hits), `two.py` (3 hits), `one.py` (1 hit).
    #[test]
    fn files_only_and_count_pages_match_hermes_when_limit_cuts() {
        let files_out = Finished {
            output: format!(
                "{FILE_MARK}$T/work/three.py\n{FILE_MARK}$T/work/two.py\n{FILE_MARK}$T/work/one.py\n"
            ),
            code: 0,
        };
        let files_cases = [
            (
                2,
                0,
                3_u64,
                vec!["$T/work/three.py", "$T/work/two.py"],
                true,
            ),
            (1, 1, 3, vec!["$T/work/two.py"], true),
            (2, 2, 3, vec!["$T/work/one.py"], false),
            (1, 3, 3, vec![], false),
            (
                5,
                0,
                3,
                vec!["$T/work/three.py", "$T/work/two.py", "$T/work/one.py"],
                false,
            ),
        ];
        for (limit, offset, total, expected_files, truncated) in files_cases {
            let res = content_results(&files_out, Show::Files, Page { offset, limit }, false, None);
            assert_eq!(res.total, total, "files_only total for ({limit}, {offset})");
            assert_eq!(
                res.files, expected_files,
                "files_only files for ({limit}, {offset})"
            );
            assert_eq!(
                res.truncated, truncated,
                "files_only truncated for ({limit}, {offset})"
            );
        }

        let counts_out = Finished {
            output: "$T/work/three.py:2\n$T/work/two.py:3\n$T/work/one.py:1\n".to_owned(),
            code: 0,
        };
        let counts_cases = [
            (
                2,
                0,
                5_u64,
                vec![("$T/work/three.py", 2_u64), ("$T/work/two.py", 3)],
                true,
            ),
            (1, 1, 5, vec![("$T/work/two.py", 3)], true),
            (2, 2, 6, vec![("$T/work/one.py", 1)], false),
            (1, 3, 6, vec![], false),
            (
                5,
                0,
                6,
                vec![
                    ("$T/work/three.py", 2),
                    ("$T/work/two.py", 3),
                    ("$T/work/one.py", 1),
                ],
                false,
            ),
        ];
        for (limit, offset, total, expected_counts, truncated) in counts_cases {
            let res = content_results(
                &counts_out,
                Show::Counts,
                Page { offset, limit },
                false,
                None,
            );
            let actual: Vec<(&str, u64)> =
                res.counts.iter().map(|(k, v)| (k.as_str(), *v)).collect();
            assert_eq!(res.total, total, "count total for ({limit}, {offset})");
            assert_eq!(
                actual, expected_counts,
                "count rows for ({limit}, {offset})"
            );
            assert_eq!(
                res.truncated, truncated,
                "count truncated for ({limit}, {offset})"
            );
        }
    }
}
