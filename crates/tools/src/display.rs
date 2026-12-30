//! What a local viewer (the CLI, the TUI or the Desktop) shows about a tool call: its arguments and its result up to a
//! limit, the short text of its row, and the lines that an edit changed.
//!
//! Ported from Hermes Agent v1.0.8 `gateway/session_tool_events.py`, `agent/display.py` and
//! `gateway/local_viewer_events.py` (MIT, see `test-kit/HERMES-LICENSE`). The texts are the English ones of
//! `locales/en.yaml`.

use std::{
    borrow::Cow,
    collections::HashMap,
    ffi::{OsStr, OsString},
    fs::{self, File},
    io::Read,
    ops::Range,
    os::unix::ffi::OsStrExt,
    path::{Component, Path, PathBuf},
    sync::LazyLock,
};

use ferrmes_redact::{Redactor, Shown, python::lines};
use ferrmes_types::Json;
use regex::Regex;
use serde_json::{Map, Value, json};

use crate::{
    context::ToolContext,
    json_fmt::{compile_regex, is_space, json_loads, python_str, strip},
    results::{is_truthy_value, redact_tool_args_for_display},
    traits::ToolOutput,
};

/// A viewer gets no more characters of the arguments or of a result. The chat has all of them.
const MOST_EVENT_CHARS: usize = 64 * 1024;
const MOST_DIFF_FILES: usize = 6;
const MOST_DIFF_LINES: usize = 80;
/// No diff for a file with more bytes or more characters.
const LARGEST_FILE: usize = 1024 * 1024;

/// `text[:count]`
fn first_chars(text: &str, count: usize) -> &str {
    text.char_indices()
        .nth(count)
        .map_or(text, |(end, _)| &text[..end])
}

/// `len(text)`
fn length(text: &str) -> usize {
    text.chars().count()
}

/// `json.dumps(value)`
fn dumps(value: Value) -> String {
    Json::from(value).to_string()
}

// --- The arguments and the result ---

/// The arguments of a call for a viewer. If their JSON has more than 65,536 characters, each one is a text with at most
/// 4096 characters, so that the path or the command stays when the text of a file is long.
#[must_use]
pub fn bounded_args(args: &Map<String, Value>) -> Cow<'_, Map<String, Value>> {
    if dumps(Value::Object(args.clone())).len() <= MOST_EVENT_CHARS {
        return Cow::Borrowed(args);
    }
    let mut bounded = Map::new();
    let mut remaining = MOST_EVENT_CHARS / 2;
    for (name, value) in args {
        if remaining == 0 || bounded.len() >= 64 {
            break;
        }
        let name = first_chars(name, 256);
        let text = match value {
            Value::String(text) => Cow::Borrowed(text.as_str()),
            other => Cow::Owned(dumps(other.clone())),
        };
        let text = first_chars(&text, remaining.min(4096));
        remaining = remaining.saturating_sub(dumps(json!([name, text])).len());
        bounded.insert(name.to_owned(), text.into());
    }
    Cow::Owned(bounded)
}

/// The result of a call for a viewer. One with more than 65,536 characters becomes a JSON object with its first half of
/// them, in `error` or in `output`.
#[must_use]
pub fn bounded_result(result: &ToolOutput, is_error: bool) -> Cow<'_, str> {
    let text = result
        .as_text()
        .map_or_else(|| Cow::Owned(dumps(result.to_wire_value())), Cow::Borrowed);
    if length(&text) <= MOST_EVENT_CHARS {
        return text;
    }
    let name = if is_error { "error" } else { "output" };
    let start = first_chars(&text, MOST_EVENT_CHARS / 2);
    Cow::Owned(dumps(json!({name: start, "truncated": true})))
}

// --- The short text of a call ---

/// A short text for the row of a call: the command, the name of the file or another main argument. `max_len` counts
/// characters, and 0 is no limit. As in Hermes, a key in a command stays visible.
///
/// `browser_exec`, `delegate_task`, `process_manage`, `todo_list`, `memory`, `send_message`, `skill_view`, `clarify`,
/// `session_search` and the `tool_*` bridge have a text of their own in Hermes. ferrmes does not have these tools, so
/// here they get the one for any other tool.
#[must_use]
pub fn build_tool_preview(
    tool_name: &str,
    args: &Map<String, Value>,
    max_len: usize,
    ctx: &ToolContext,
) -> Option<String> {
    if args.is_empty() {
        return None;
    }
    let args = redact_tool_args_for_display(tool_name, args, ctx);
    let preview = match tool_name {
        "terminal" => shell_preview("command", &args, ctx),
        "execute_code" => shell_preview("code", &args, ctx),
        "read_file" => read_file_preview(&args),
        _ => primary_arg_preview(tool_name, &args),
    }?;
    let preview = tail_trunc(preview, max_len);
    if preview.is_empty() {
        return None;
    }
    Some(match remote_device_name(&args) {
        Some(device) => tail_trunc(format!("[{device}] {preview}"), max_len),
        None => preview,
    })
}

/// `_oneline`
fn oneline(text: &str) -> String {
    let words: Vec<_> = text
        .split(is_space)
        .filter(|word| !word.is_empty())
        .collect();
    words.join(" ")
}

/// `_tail_trunc`: at most `limit` characters, with `...` at the end of a longer text. 0 is no limit.
fn tail_trunc(text: String, limit: usize) -> String {
    if limit == 0 || length(&text) <= limit {
        return text;
    }
    match limit.checked_sub(3) {
        Some(kept) => format!("{}...", first_chars(&text, kept)),
        None => ".".repeat(limit),
    }
}

fn primary_arg_preview(tool_name: &str, args: &Map<String, Value>) -> Option<String> {
    /// For a tool of a plugin or of an MCP server.
    const FALLBACK_KEYS: [&str; 8] = [
        "query", "text", "command", "path", "name", "prompt", "code", "goal",
    ];
    let key = match tool_name {
        "web_search" => "query",
        "web_extract" => "urls",
        "write_file" | "patch" => "path",
        "search_files" => "pattern",
        "browser_navigate" => "url",
        "browser_click" => "ref",
        "browser_type" | "text_to_speech" => "text",
        "image_generate" => "prompt",
        "vision_analyze" => "question",
        "skill_view" | "skill_manage" => "name",
        "skills_list" => "category",
        "cronjob_manage" => "action",
        "browser_exec" => "code",
        "delegate_task" => "goal",
        _ => FALLBACK_KEYS
            .into_iter()
            .find(|key| args.contains_key(*key))?,
    };
    let value = match args.get(key)? {
        Value::Array(items) => items.first().map_or_default(python_str),
        other => python_str(other),
    };
    Some(oneline(&value))
}

/// `_preview_read_file`: the name of the file and the lines.
fn read_file_preview(args: &Map<String, Value>) -> Option<String> {
    let given = |name| args.get(name).filter(|value| is_truthy_value(value));
    let path = given("path")
        .or_else(|| given("file"))
        .or_else(|| args.get("filepath"))
        .filter(|path| !path.is_null())?;
    let path = python_str(path);
    let slashes = path.replace('\\', "/");
    let mut names = slashes.split('/').filter(|name| !matches!(*name, "" | "."));
    let name = names.next_back().unwrap_or(&path);
    let label = format!("{name} {}", line_label(args));
    Some(strip(&label).to_owned())
}

/// `_read_file_line_label`
fn line_label(args: &Map<String, Value>) -> String {
    // A `bool` is an `int` in Python, so `true` is the first line, with the name `True`.
    let whole = |name| match args.get(name)? {
        Value::Bool(is_true) => Some(i128::from(*is_true)),
        Value::Number(number) => number.as_i128(),
        _ => None,
    };
    let Some(first) = whole("offset").filter(|offset| *offset > 0) else {
        return String::new();
    };
    let shown = args.get("offset").map_or_default(python_str);
    match whole("limit") {
        Some(limit @ 2..) => format!("L{shown}-{}", first + limit - 1),
        _ => format!("L{shown}"),
    }
}

/// `remote_device_name`: the other computer that a call is for.
fn remote_device_name(args: &Map<String, Value>) -> Option<&str> {
    let device = strip(args.get("device")?.as_str()?);
    (!matches!(device, "" | "agent")).then_some(device)
}

// --- The short text of a command ---

/// Parts of a command that only prepare it.
const SILENT_HEADS: [&str; 11] = [
    "cd", "pushd", "popd", "export", "set", "unset", "source", ".", "true", "false", ":",
];
/// Programs that only make the output shorter.
const PIPE_TAIL_HEADS: [&str; 5] = ["head", "tail", "wc", "sort", "uniq"];

/// `^[A-Za-z_]\w*=`. In Python, `\w` has no signs that only change the letter before them.
static ASSIGNMENT: LazyLock<Regex> = LazyLock::new(|| compile_regex(r"^[A-Za-z_][\p{L}\p{N}_]*="));
static REDIRECTION: LazyLock<Regex> = LazyLock::new(|| compile_regex(r"^\d*(?:>>?|<)$"));
static COPIED_STREAM: LazyLock<Regex> = LazyLock::new(|| compile_regex(r"^\d*(?:>&|<&)\d+$"));
static MARKER: LazyLock<Regex> =
    LazyLock::new(|| compile_regex(r"-{2,}|_exit=|(?:^|\s|=)\$[?{]|PIPESTATUS"));

/// `_preview_shell`. The row stands below the question for an approval, so it shows hidden signs too, and half of a
/// surrogate pair.
fn shell_preview(name: &str, args: &Map<String, Value>, ctx: &ToolContext) -> Option<String> {
    /// It is off, because it only gives a name to each hidden sign.
    static SIGNS: LazyLock<Redactor> = LazyLock::new(|| Redactor::new(false));
    let command = args.get(name).filter(|command| !command.is_null())?;
    let exact = ctx.exact_arg(name, command).and_then(Json::to_text);
    let exact = exact.unwrap_or_else(|| python_str(command).into());
    let shown = SIGNS.redact_shown(&exact, Shown::Command, false);
    Some(summarize_shell_command(&shown))
}

/// The main part of a command, without the parts that only prepare it or print a mark.
fn summarize_shell_command(command: &str) -> String {
    let original = oneline(command);
    let segments = split_compound(&original);
    if segments.len() <= 1 {
        let cleaned = clean_segment(segments.first().unwrap_or(&original));
        return if cleaned.is_empty() {
            original
        } else {
            cleaned
        };
    }
    let core: Vec<_> = segments
        .iter()
        .map(|segment| clean_segment(segment))
        .filter(|segment| {
            !segment.is_empty()
                && !SILENT_HEADS.contains(&head_word(segment))
                && !is_marker(segment)
        })
        .collect();
    match core.as_slice() {
        [] => original,
        [only] => only.clone(),
        [first, _] => format!("{first} + 1 command"),
        [first, rest @ ..] => format!("{first} + {} commands", rest.len()),
    }
}

/// `_scan_quoted`: each character with its place, and if it stands in quotes. The quotes themselves do.
fn scan_quoted(text: &str) -> impl Iterator<Item = (usize, char, bool)> {
    let mut quote = None;
    let mut before = None;
    text.char_indices().map(move |(at, ch)| {
        let is_escaped = before.replace(ch) == Some('\\');
        let is_quoted = quote.is_some() || matches!(ch, '\'' | '"');
        if quote.is_none() {
            quote = is_quoted.then_some(ch);
        } else if quote == Some(ch) && !is_escaped {
            quote = None;
        }
        (at, ch, is_quoted)
    })
}

/// `_split_shell_words`: a word keeps its quotes.
fn words(segment: &str) -> Vec<&str> {
    let mut signs = scan_quoted(segment);
    segment
        .split(|_| {
            signs
                .next()
                .is_some_and(|(_, ch, is_quoted)| !is_quoted && is_space(ch))
        })
        .filter(|word| !word.is_empty())
        .collect()
}

/// `_split_shell_compound`: the parts between `&&`, `||`, `;` and line breaks.
fn split_compound(command: &str) -> Vec<String> {
    let mut segments = Vec::new();
    let mut start = 0;
    for (at, ch, is_quoted) in scan_quoted(command) {
        // The second sign of `&&` starts no part of its own.
        if is_quoted || at < start {
            continue;
        }
        let end = if ["&&", "||"]
            .iter()
            .any(|sign| command[at..].starts_with(sign))
        {
            at + 2
        } else if matches!(ch, ';' | '\n') {
            at + 1
        } else {
            continue;
        };
        segments.push(&command[start..at]);
        start = end;
    }
    segments.push(&command[start..]);
    segments
        .into_iter()
        .map(without_pipe_tail)
        .filter(|segment| !segment.is_empty())
        .collect()
}

/// `_strip_shell_pipe_tail`: without `| head …` and what comes after it.
fn without_pipe_tail(segment: &str) -> String {
    let words = words(segment);
    let end = words
        .windows(2)
        .position(|pair| pair[0] == "|" && PIPE_TAIL_HEADS.contains(&basename(pair[1])))
        .unwrap_or(words.len());
    words[..end].join(" ")
}

/// `_clean_shell_segment`: without `> file` and `2>&1`.
fn clean_segment(segment: &str) -> String {
    let mut kept = Vec::new();
    let mut words = words(segment).into_iter();
    while let Some(word) = words.next() {
        if REDIRECTION.is_match(word) {
            words.next();
        } else if !COPIED_STREAM.is_match(word) {
            kept.push(word);
        }
    }
    kept.join(" ")
}

/// `_shell_head_word`: the program of a part, after `NAME=value`.
fn head_word(segment: &str) -> &str {
    let mut words = words(segment).into_iter();
    basename(
        words
            .find(|word| !ASSIGNMENT.is_match(word))
            .unwrap_or_default(),
    )
}

fn basename(program: &str) -> &str {
    program.rsplit('/').next().unwrap_or_default()
}

/// `_is_shell_boundary_echo`: an `echo` that only marks a place in the output, such as `echo ---` or `echo $?`.
fn is_marker(segment: &str) -> bool {
    match words(segment).split_first() {
        Some((program, rest)) => basename(program) == "echo" && MARKER.is_match(&rest.join(" ")),
        None => false,
    }
}

// --- The lines that an edit changed ---

/// The folders where a path of an edit can start.
#[derive(Clone, Copy, Debug)]
pub struct EditFolders<'f> {
    /// The folder of the chat, for a relative path.
    pub chat: &'f Path,
    /// What `~` is for the file tools (`get_subprocess_home`, or else the home of this process).
    pub home: &'f Path,
    /// The folder of this process. A diff names a file below it by its relative path, and each other one by its whole
    /// path.
    pub process: &'f Path,
}

impl EditFolders<'_> {
    fn expanded(&self, path: &Path) -> PathBuf {
        path.strip_prefix("~")
            .map_or_else(|_| path.to_owned(), |rest| self.home.join(rest))
    }

    /// `_resolve_path_for_task`
    fn file(&self, path: &str) -> Option<PathBuf> {
        let folder = self.process.join(self.expanded(self.chat));
        resolved(&folder.join(self.expanded(Path::new(path))))
    }
}

/// The file of an edit before the tool runs (`capture_local_edit_snapshot`).
#[derive(Clone, Debug)]
pub struct EditSnapshot {
    file: PathBuf,
    before: Before,
    process_folder: PathBuf,
}

#[derive(Clone, Debug)]
enum Before {
    Missing,
    Text(String),
    /// Too large, no text or no usual file. Nobody knows what changes in it, so there is no diff.
    Unread,
}

impl EditSnapshot {
    /// Reads the file that `write_file` or `patch` is about to change. It blocks while it reads.
    ///
    /// None if the call has no `path` (a patch in the V4A form has its own diff in its result), or if the file is on
    /// another computer (`device`). A `patch` can show its diff without this.
    #[must_use]
    pub fn capture(
        tool_name: &str,
        args: &Map<String, Value>,
        folders: EditFolders<'_>,
    ) -> Option<Self> {
        let path = args.get("path")?.as_str().filter(|path| !path.is_empty())?;
        let is_here = match args.get("device") {
            None | Some(Value::Null) => true,
            Some(device) => matches!(device.as_str(), Some("" | "agent")),
        };
        if !matches!(tool_name, "write_file" | "patch") || !is_here {
            return None;
        }
        let file = folders.file(path)?;
        let before = match read_text(&file) {
            Some(text) => Before::Text(text),
            None if file.symlink_metadata().is_ok() => Before::Unread,
            None => Before::Missing,
        };
        Some(Self {
            file,
            before,
            process_folder: folders.process.to_owned(),
        })
    }

    /// `_diff_from_snapshot`
    fn diff(&self) -> Option<String> {
        let before = match &self.before {
            Before::Missing => None,
            Before::Text(text) => Some(text.as_str()),
            Before::Unread => return None,
        };
        let after = read_text(&self.file);
        // A file that is there and cannot be read now was not deleted.
        if before == after.as_deref() || after.is_none() && self.file.exists() {
            return None;
        }
        let name = self.name();
        let mut diff = unified_diff(
            before.unwrap_or_default(),
            after.as_deref().unwrap_or_default(),
            &format!("a/{name}"),
            &format!("b/{name}"),
        );
        if diff.is_empty() {
            return None;
        }
        if !diff.ends_with('\n') {
            diff.push('\n');
        }
        Some(diff)
    }

    /// `_display_diff_path`
    fn name(&self) -> String {
        let relative = || {
            let file = resolved(&self.file)?;
            let folder = resolved(&self.process_folder)?;
            file.strip_prefix(folder).ok().map(shown_path)
        };
        relative().unwrap_or_else(|| shown_path(&self.file))
    }
}

/// `str(path)` in a message: U+FFFD for each byte that is not UTF-8.
fn shown_path(path: &Path) -> String {
    let mut shown = String::new();
    for chunk in path.as_os_str().as_bytes().utf8_chunks() {
        shown.push_str(chunk.valid());
        shown.extend(chunk.invalid().iter().map(|_| char::REPLACEMENT_CHARACTER));
    }
    shown
}

/// `Path.resolve()`: the absolute path without links and `..`. `fs::canonicalize` cannot do this for a new file.
///
/// None for links in a circle. Hermes keeps such a link as the path, but it shows no diff for it either.
fn resolved(path: &Path) -> Option<PathBuf> {
    const MOST_LINKS: usize = 1000;
    /// The names of a path, the last one first.
    fn names(path: &Path) -> impl Iterator<Item = OsString> {
        path.components().rev().filter_map(|part| match part {
            Component::Normal(_) | Component::ParentDir => Some(part.as_os_str().to_owned()),
            _ => None,
        })
    }

    let mut waiting: Vec<_> = names(path).collect();
    let mut found = PathBuf::from("/");
    let mut links = 0;
    while let Some(name) = waiting.pop() {
        if name == OsStr::new("..") {
            found.pop();
            continue;
        }
        found.push(name);
        let Ok(target) = fs::read_link(&found) else {
            continue;
        };
        links += 1;
        if links > MOST_LINKS {
            return None;
        }
        if target.is_absolute() {
            found = PathBuf::from("/");
        } else {
            found.pop();
        }
        waiting.extend(names(&target));
    }
    Some(found)
}

/// `_snapshot_text`: the text with `\n` as the only line break, as Python opens a file. None if there is no such file,
/// if it is too large, or if it is no text.
fn read_text(path: &Path) -> Option<String> {
    /// So many bytes always have more characters than [`LARGEST_FILE`], if the file has them. The size of a file can
    /// be wrong: each one in `/proc` has the size 0.
    const MOST_BYTES: u64 = 4 * (LARGEST_FILE as u64 + 2);
    let about = fs::metadata(path).ok()?;
    if !about.is_file() || about.len() > LARGEST_FILE as u64 {
        return None;
    }
    let mut bytes = Vec::new();
    let file = File::open(path).ok()?;
    file.take(MOST_BYTES).read_to_end(&mut bytes).ok()?;
    let text = String::from_utf8(bytes).ok()?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    (length(&text) <= LARGEST_FILE).then_some(text)
}

/// The changed lines of a finished call with their colors, for `inline_diff` of `tool.complete`
/// (`render_edit_diff_with_delta`). None if the call changed nothing, failed, or is no edit.
///
/// `snapshot` is what [`EditSnapshot::capture`] gave before the call. It blocks while it reads the file again.
#[must_use]
pub fn inline_diff(
    tool_name: &str,
    result: &str,
    snapshot: Option<&EditSnapshot>,
    colors: &DiffColors,
) -> Option<String> {
    if !matches!(tool_name, "write_file" | "patch") {
        return None;
    }
    let result = json_loads(result).ok()?;
    let result = result.as_object()?;
    let own_diff = result
        .get("diff")
        .and_then(Value::as_str)
        .filter(|diff| tool_name == "patch" && !strip(diff).is_empty());
    let diff = match own_diff {
        Some(diff) => Cow::Borrowed(diff),
        None if has_succeeded(result) => Cow::Owned(snapshot?.diff()?),
        None => return None,
    };
    let lines = render(&diff, colors);
    (!lines.is_empty()).then(|| format!("  ┊ review diff\n{}", lines.join("\n")))
}

/// `_result_succeeded`
fn has_succeeded(result: &Map<String, Value>) -> bool {
    !result.get("error").is_some_and(is_truthy_value)
        && result.get("success").is_none_or(is_truthy_value)
}

/// `_summarize_rendered_diff_sections`: the first files and lines, and how many there are more.
fn render(diff: &str, colors: &DiffColors) -> Vec<String> {
    let mut rendered = Vec::new();
    let (mut omitted_files, mut omitted_lines) = (0, 0);
    for (place, section) in sections(diff).iter().enumerate() {
        let mut lines = render_section(section, colors);
        let budget = if place < MOST_DIFF_FILES {
            MOST_DIFF_LINES - rendered.len()
        } else {
            0
        };
        // Without a budget, also a file without any line counts.
        if budget == 0 || lines.len() > budget {
            omitted_files += 1;
            omitted_lines += lines.len() - budget;
            lines.truncate(budget);
        }
        rendered.append(&mut lines);
    }
    if omitted_files > 0 {
        let summary = format!(
            "… omitted {omitted_lines} diff line(s) across {omitted_files} additional file(s)/section(s)"
        );
        rendered.push(colored(&colors.hunk, &summary));
    }
    rendered
}

/// `_split_unified_diff_sections`: the lines of each file.
fn sections(diff: &str) -> Vec<Vec<&str>> {
    let mut sections: Vec<Vec<&str>> = Vec::new();
    for line in lines(diff) {
        match sections.last_mut() {
            Some(section) if !line.starts_with("--- ") => section.push(line),
            _ => sections.push(vec![line]),
        }
    }
    sections
}

/// `_render_inline_unified_diff`
fn render_section(section: &[&str], colors: &DiffColors) -> Vec<String> {
    let or = |name: &'_ str, unknown| if name.is_empty() { unknown } else { name }.to_owned();
    let mut rendered = Vec::new();
    let mut from_file = "";
    for line in section {
        if let Some(name) = line.strip_prefix("--- ") {
            from_file = strip(name);
        } else if let Some(name) = line.strip_prefix("+++ ") {
            let to_file = strip(name);
            if !from_file.is_empty() || !to_file.is_empty() {
                let names = format!("{} → {}", or(from_file, "a/?"), or(to_file, "b/?"));
                rendered.push(colored(&colors.file, &names));
            }
        } else if line.starts_with("@@") {
            rendered.push(colored(&colors.hunk, line));
        } else if line.starts_with('-') {
            rendered.push(colored(&colors.minus, line));
        } else if line.starts_with('+') {
            rendered.push(colored(&colors.plus, line));
        } else if line.starts_with(' ') {
            rendered.push(colored(&colors.dim, line));
        } else if !line.is_empty() {
            rendered.push((*line).to_owned());
        }
    }
    rendered
}

fn colored(color: &str, text: &str) -> String {
    format!("{color}{text}\x1b[0m")
}

// --- The colors of a diff ---

/// The escape codes of the lines of a diff. The default is the skin `default` of Hermes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffColors {
    /// A line that did not change.
    dim: String,
    /// The names of the files.
    file: String,
    /// The place of a change.
    hunk: String,
    minus: String,
    plus: String,
}

impl DiffColors {
    /// `_diff_ansi`: the codes for the `colors` of a skin, which are such as `"ui_error": "#ef5350"`. Hermes puts the
    /// colors of a skin over the ones of the skin `default` before it asks for one.
    #[must_use]
    pub fn of_skin(colors: &Map<String, Value>) -> Self {
        let mut codes = Self {
            dim: foreground([150, 150, 150]),
            file: foreground([180, 160, 255]),
            hunk: foreground([120, 120, 140]),
            minus: "\x1b[38;2;255;255;255;48;2;120;20;20m".to_owned(),
            plus: "\x1b[38;2;255;255;255;48;2;20;90;20m".to_owned(),
        };
        // Hermes stops at a color that it cannot read, and the ones after it stay as they are.
        codes.read(colors);
        codes
    }

    fn read(&mut self, colors: &Map<String, Value>) -> Option<()> {
        let foregrounds = [
            (&mut self.dim, "banner_dim"),
            (&mut self.file, "session_label"),
            (&mut self.hunk, "session_border"),
        ];
        for (code, name) in foregrounds {
            let color = skin_color(colors, name, "")?;
            if color.starts_with('#') && length(color) == 7 {
                *code = foreground(rgb(color)?);
            }
        }
        let backgrounds = [
            (&mut self.minus, "ui_error", "#ef5350", 0),
            (&mut self.plus, "ui_ok", "#4caf50", 1),
        ];
        for (code, name, usual, dominant) in backgrounds {
            let color = skin_color(colors, name, usual)?;
            if length(color) == 7 {
                *code = tinted_background(rgb(color)?, dominant);
            }
        }
        Some(())
    }
}

impl Default for DiffColors {
    fn default() -> Self {
        let colors = [
            ("banner_dim", "#B8860B"),
            ("session_label", "#DAA520"),
            ("session_border", "#8B8682"),
            ("ui_error", "#ef5350"),
            ("ui_ok", "#4caf50"),
        ];
        let colors = colors.map(|(name, color)| (name.to_owned(), color.into()));
        Self::of_skin(&colors.into_iter().collect())
    }
}

/// The color of this name, or nothing if Python raises an error for its value. In YAML, `ui_ok: #4caf50` without quotes
/// is a null, and Hermes takes it for an empty text.
fn skin_color<'c>(colors: &'c Map<String, Value>, name: &str, usual: &'c str) -> Option<&'c str> {
    match colors.get(name) {
        None => Some(usual),
        Some(Value::String(color)) => Some(color),
        Some(color @ (Value::Number(_) | Value::Bool(_))) if is_truthy_value(color) => None,
        Some(_) => Some(""),
    }
}

/// `_hex_rgb`
fn rgb(color: &str) -> Option<[i64; 3]> {
    let channel = |from| {
        let digits: String = color.chars().skip(from).take(2).collect();
        i64::from_str_radix(strip(&digits), 16).ok()
    };
    Some([channel(1)?, channel(3)?, channel(5)?])
}

/// `_fg`
fn foreground([red, green, blue]: [i64; 3]) -> String {
    format!("\x1b[38;2;{red};{green};{blue}m")
}

/// `_tinted_bg`: white on a dark form of the color. The channel `dominant` stays the strongest.
fn tinted_background(color: [i64; 3], dominant: usize) -> String {
    let mut dark = color.map(|channel| (channel / 4).max(10));
    dark[dominant] = (color[dominant] / 2).max(20);
    let [red, green, blue] = dark;
    format!("\x1b[38;2;255;255;255;48;2;{red};{green};{blue}m")
}

// --- `difflib` of Python ---
//
// `ferrmes-file-tools` has a `difflib.rs` for its own answers. That package depends on this one, so its code cannot be
// used here.

/// A part of both texts, in lines.
#[derive(Clone, Debug)]
struct Part {
    is_equal: bool,
    old: Range<usize>,
    new: Range<usize>,
}

/// `"".join(difflib.unified_diff(old.splitlines(keepends=True), new.splitlines(keepends=True), from_file, to_file))`.
/// The texts have no `\r`.
fn unified_diff(old: &str, new: &str, from_file: &str, to_file: &str) -> String {
    /// Python knows more line ends than Rust.
    fn ends_line(ch: char) -> bool {
        matches!(ch, '\n'..='\r' | '\u{1c}'..='\u{1e}' | '\u{85}' | '\u{2028}' | '\u{2029}')
    }
    let old: Vec<_> = old.split_inclusive(ends_line).collect();
    let new: Vec<_> = new.split_inclusive(ends_line).collect();
    let mut diff = String::new();
    for group in hunks(parts(&old, &new)) {
        let (Some(first), Some(last)) = (group.first(), group.last()) else {
            continue;
        };
        if diff.is_empty() {
            diff = format!("--- {from_file}\n+++ {to_file}\n");
        }
        let old_range = line_range(first.old.start..last.old.end);
        let new_range = line_range(first.new.start..last.new.end);
        diff.extend(["@@ -", &old_range, " +", &new_range, " @@\n"]);
        let mut push = |sign, lines: &[&str]| {
            for line in lines {
                diff.extend([sign, *line]);
            }
        };
        for part in group {
            if part.is_equal {
                push(" ", &old[part.old]);
            } else {
                push("-", &old[part.old]);
                push("+", &new[part.new]);
            }
        }
    }
    diff
}

/// `_format_range_unified`
fn line_range(lines: Range<usize>) -> String {
    match lines.len() {
        0 => format!("{},0", lines.start),
        1 => (lines.start + 1).to_string(),
        length => format!("{},{length}", lines.start + 1),
    }
}

/// `SequenceMatcher.get_grouped_opcodes(3)`: the changes, each with the 3 equal lines before and after it.
fn hunks(mut parts: Vec<Part>) -> Vec<Vec<Part>> {
    const AROUND: usize = 3;
    /// The last lines of a part.
    fn end_of(lines: &Range<usize>) -> Range<usize> {
        lines.start.max(lines.end.saturating_sub(AROUND))..lines.end
    }
    fn start_of(lines: &Range<usize>) -> Range<usize> {
        lines.start..lines.end.min(lines.start + AROUND)
    }
    if let Some(first) = parts.first_mut().filter(|part| part.is_equal) {
        (first.old, first.new) = (end_of(&first.old), end_of(&first.new));
    }
    if let Some(last) = parts.last_mut().filter(|part| part.is_equal) {
        (last.old, last.new) = (start_of(&last.old), start_of(&last.new));
    }
    let mut hunks = vec![Vec::new()];
    for mut part in parts {
        if part.is_equal && part.old.len() > 2 * AROUND {
            let end = Part {
                old: end_of(&part.old),
                new: end_of(&part.new),
                ..part
            };
            (part.old, part.new) = (start_of(&part.old), start_of(&part.new));
            if let Some(hunk) = hunks.last_mut() {
                hunk.push(part);
            }
            hunks.push(Vec::new());
            part = end;
        }
        if let Some(hunk) = hunks.last_mut() {
            hunk.push(part);
        }
    }
    hunks.retain(|hunk| hunk.iter().any(|part| !part.is_equal));
    hunks
}

/// `SequenceMatcher(None, old, new).get_opcodes()`
fn parts(old: &[&str], new: &[&str]) -> Vec<Part> {
    let mut parts = Vec::new();
    let (mut at_old, mut at_new) = (0, 0);
    let end = (old.len(), new.len(), 0);
    for (block_old, block_new, size) in equal_blocks(old, new).into_iter().chain([end]) {
        if at_old < block_old || at_new < block_new {
            parts.push(Part {
                is_equal: false,
                old: at_old..block_old,
                new: at_new..block_new,
            });
        }
        (at_old, at_new) = (block_old + size, block_new + size);
        if size > 0 {
            parts.push(Part {
                is_equal: true,
                old: block_old..at_old,
                new: block_new..at_new,
            });
        }
    }
    parts
}

/// Equal lines: where they start in the old text and in the new one, and how many there are.
type Block = (usize, usize, usize);

/// `SequenceMatcher.get_matching_blocks()` without its last, empty one.
fn equal_blocks(old: &[&str], new: &[&str]) -> Vec<Block> {
    let mut places: HashMap<&str, Vec<usize>> = HashMap::new();
    for (at, line) in new.iter().enumerate() {
        places.entry(line).or_default().push(at);
    }
    // `autojunk`: in a long text, a match never starts at a line that is there often.
    if new.len() >= 200 {
        let most = new.len() / 100 + 1;
        places.retain(|_, places| places.len() <= most);
    }
    let mut waiting = vec![(0..old.len(), 0..new.len())];
    let mut found = Vec::new();
    while let Some((in_old, in_new)) = waiting.pop() {
        let block = longest_match(old, new, &places, &in_old, &in_new);
        let (at_old, at_new, size) = block;
        if size == 0 {
            continue;
        }
        found.push(block);
        if in_old.start < at_old && in_new.start < at_new {
            waiting.push((in_old.start..at_old, in_new.start..at_new));
        }
        if at_old + size < in_old.end && at_new + size < in_new.end {
            waiting.push((at_old + size..in_old.end, at_new + size..in_new.end));
        }
    }
    found.sort_unstable();
    let mut blocks: Vec<Block> = Vec::with_capacity(found.len());
    for block in found {
        match blocks.last_mut() {
            Some(last) if (last.0 + last.2, last.1 + last.2) == (block.0, block.1) => {
                last.2 += block.2;
            }
            _ => blocks.push(block),
        }
    }
    blocks
}

/// `SequenceMatcher.find_longest_match`
fn longest_match(
    old: &[&str],
    new: &[&str],
    places: &HashMap<&str, Vec<usize>>,
    in_old: &Range<usize>,
    in_new: &Range<usize>,
) -> Block {
    let (mut best_old, mut best_new, mut best_size) = (in_old.start, in_new.start, 0);
    // For each line of the new text: how many equal lines end there and at the line of the old text before this one.
    let mut sizes: HashMap<usize, usize> = HashMap::new();
    for at_old in in_old.clone() {
        let mut next_sizes = HashMap::new();
        let places = places.get(old[at_old]).map_or_default(Vec::as_slice);
        for &at_new in places.iter().filter(|at_new| in_new.contains(at_new)) {
            let before = at_new.checked_sub(1).and_then(|at| sizes.get(&at));
            let size = before.map_or(1, |size| size + 1);
            next_sizes.insert(at_new, size);
            if size > best_size {
                (best_old, best_new, best_size) = (at_old + 1 - size, at_new + 1 - size, size);
            }
        }
        sizes = next_sizes;
    }
    while best_old > in_old.start
        && best_new > in_new.start
        && old[best_old - 1] == new[best_new - 1]
    {
        (best_old, best_new, best_size) = (best_old - 1, best_new - 1, best_size + 1);
    }
    while best_old + best_size < in_old.end
        && best_new + best_size < in_new.end
        && old[best_old + best_size] == new[best_new + best_size]
    {
        best_size += 1;
    }
    (best_old, best_new, best_size)
}
