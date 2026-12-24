//! The changed lines of a file that a tool wrote. Hermes keeps the file as it was before, and compares it after.

use std::{
    fs::{self, File},
    io::Read as _,
    path::{Path, PathBuf},
};

use ferrmes_base::difflib::unified_diff;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::{Show, keep, parsed};
use crate::{
    files::resolve,
    loose::{split_lines, to_text},
    python::strip,
    rules::{
        HermesError,
        live::Live,
        values::{HermesPath, Record, Set, is_true},
    },
    skins::texts,
    step::{Step, except, new},
};

const END: &str = "\u{1b}[0m";

/// The files as they were before the tool ran.
pub(super) type Before = Record<Files>;

#[derive(Deserialize, Serialize)]
pub(super) struct Files {
    paths: Vec<HermesPath>,
    before: Map<String, Value>,
    /// Files that are there and that nobody read, because they are too long or no text.
    skipped: Set<String>,
}

/// The text of a file. It is `None` for a file that is not there, that is no text, or that is too long.
pub(super) fn content(path: &Path, most: usize) -> Option<String> {
    let state = fs::metadata(path).ok()?;
    // To read a pipe can wait without an end.
    if !state.is_file() || state.len() > most as u64 {
        return None;
    }
    // The file system can say that a file is empty when it is not, as in `/proc`. A letter has at most four bytes.
    let limit = 4 * (most as u64 + 1) + 4;
    let mut bytes = Vec::new();
    let file = File::open(path).ok()?;
    file.take(limit).read_to_end(&mut bytes).ok()?;
    let text = String::from_utf8(bytes).ok()?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    text.chars().nth(most).is_none().then_some(text)
}

/// Whether the tool writes the file on this computer. When it is not sure, the answer is no.
pub(super) async fn is_here(near: &Live<'_>, args: &Value, task: &str) -> Step<bool> {
    let device = texts(args).and_then(|mut args| args.remove("device"));
    let is_own = match device {
        None | Some(Value::Null) => true,
        Some(Value::String(device)) => matches!(device.as_str(), "" | "agent"),
        Some(_) => false,
    };
    if !is_own {
        return Ok(false);
    }
    let look = async {
        let room: Option<Value> = near
            .function("terminal_backends.hosted_scope:hosted_scope", ())
            .await?;
        if room.is_some() {
            return Ok(false);
        }
        // It breaks for settings with which the tool would refuse the work.
        let planned: Set<String> = near
            .function("tools.terminal_tool:_planned_backends", [task])
            .await?;
        if planned.items != ["local"] {
            return Ok(false);
        }
        let kind = "terminal_backends.workspace_paths:_terminal_env_type_for_task";
        let kind: Value = near.function(kind, [task]).await?;
        if kind != "local" {
            return Ok(false);
        }
        is_shell_here(near, task).await
    };
    except(look.await).map(|is_here| is_here.unwrap_or(false))
}

/// Whether the shell that the tools use again for this task, if there is one, runs on this computer.
async fn is_shell_here(near: &Live<'_>, task: &str) -> Step<bool> {
    let find = near.other("tools.terminal_tool:_cached_env_on_backend");
    let lock = near.other("tools.terminal_tool:_env_lock");
    let work = async {
        let key: Value = near
            .function("tools.terminal_tool:_resolve_container_task_id", [task])
            .await?;
        let kinds = Set {
            items: vec!["local"],
            is_frozen: true,
        };
        find.make("", (key, kinds)).await
    };
    match lock.hold("", work).await? {
        Some(shell) => {
            let class = near.other("terminal_backends.local:LocalEnvironment");
            near.function("builtins:isinstance", (shell, class)).await
        }
        None => Ok(true),
    }
}

/// The files that a tool is about to write.
async fn targets(
    near: &Live<'_>,
    tool: &str,
    args: &Value,
    task: Option<String>,
) -> Step<Vec<PathBuf>> {
    let Some(known) = texts(args) else {
        return Ok(Vec::new());
    };
    if tool == "skill_manage" {
        return skill_files(near, &known).await;
    }
    let path = known.get("path").filter(|path| is_true(path));
    let (Some(path), Some(task)) = (path, task.filter(|task| !task.is_empty())) else {
        return Ok(Vec::new());
    };
    if !matches!(tool, "write_file" | "patch") {
        return Ok(Vec::new());
    }
    // A file with this name can also be on this computer when the tool writes to another one.
    let is_here = "agent.display:edit_runs_on_local_backend";
    if !near.function::<bool>(is_here, (args, &task)).await? {
        return Ok(Vec::new());
    }
    let find = "terminal_backends.workspace_paths:_resolve_path_for_task";
    let path: Value = near.function(find, (path, &task)).await?;
    let path: HermesPath = near.function("agent.display:Path", [path]).await?;
    Ok(vec![path.path])
}

async fn skill_files(near: &Live<'_>, args: &Map<String, Value>) -> Step<Vec<PathBuf>> {
    let get = |name: &str| args.get(name).filter(|value| is_true(value));
    let (Some(action), Some(name)) = (get("action"), get("name")) else {
        return Ok(Vec::new());
    };
    let action = action.as_str().unwrap_or_default();
    if action == "create" {
        let find = "tools.skill_manager_tool:_resolve_skill_dir";
        let folder: HermesPath = near.function(find, (name, args.get("category"))).await?;
        return Ok(vec![folder.path.join("SKILL.md")]);
    }
    let find = near.other("tools.skill_manager_tool:_find_skill");
    let Some(skill) = find.make("", [name]).await? else {
        return Ok(Vec::new());
    };
    let path: Option<Value> = skill.call("get", ["path"]).await?;
    let folder: HermesPath = near.function("agent.display:Path", [path]).await?;
    let folder = folder.path;
    let file = get("file_path").map(to_text);
    Ok(match (action, file) {
        ("delete", _) => files_in(&folder),
        ("edit" | "patch" | "write_file" | "remove_file", Some(file)) => vec![folder.join(file)],
        ("edit" | "patch", None) => vec![folder.join("SKILL.md")],
        _ => Vec::new(),
    })
}

/// All files in a folder, in the order of their paths. It does not follow a link to a folder.
fn files_in(folder: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut folders = vec![folder.to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                folders.push(path);
            } else if path.is_file() {
                files.push(path);
            }
        }
    }
    files.sort();
    files
}

async fn read(near: &Live<'_>, path: &Path) -> Step<Option<String>> {
    let path = HermesPath { path: path.into() };
    near.function("agent.display:_snapshot_text", [path]).await
}

/// The files before the tool runs. It is `None` when the tool writes none on this computer.
pub(super) async fn before(
    near: &Live<'_>,
    tool: &str,
    args: &Value,
    task: Option<String>,
) -> Step<Option<Value>> {
    let paths = targets(near, tool, args, task).await?;
    if paths.is_empty() {
        return Ok(None);
    }
    let mut texts = Map::new();
    let mut skipped = Vec::new();
    for path in &paths {
        let name = path.to_string_lossy().into_owned();
        let text = read(near, path).await?;
        if text.is_none() && path.symlink_metadata().is_ok() {
            skipped.push(name.clone());
        }
        texts.insert(name, json!(text));
    }
    let paths = paths.into_iter().map(|path| HermesPath { path });
    let skipped = Set {
        items: skipped,
        is_frozen: false,
    };
    let fields = json!({"paths": paths.collect::<Vec<_>>(), "before": texts, "skipped": skipped});
    Ok(Some(new("agent.display:LocalEditSnapshot", (), fields)))
}

/// The path from the folder of the program, when the file is in it.
fn short_path(path: &Path) -> String {
    let here = std::env::current_dir().map(|here| resolve(&here));
    let whole = here.as_ref().map(|here| resolve(&here.join(path)));
    let inside = match (&here, &whole) {
        (Ok(here), Ok(whole)) => whole.strip_prefix(here).ok(),
        _ => None,
    };
    match inside {
        Some(inside) if inside.as_os_str().is_empty() => ".".into(),
        inside => inside.unwrap_or(path).to_string_lossy().into_owned(),
    }
}

/// The lines of a text with their ends: `text.splitlines(keepends=True)`.
fn lines(text: &str) -> Vec<&str> {
    let mut at = 0;
    let lines = split_lines(text).into_iter().map(|line| {
        let start = at;
        let rest = &text[start + line.len()..];
        let end = match rest.chars().next() {
            Some('\r') if rest.starts_with("\r\n") => 2,
            letter => letter.map_or(0, char::len_utf8),
        };
        at += line.len() + end;
        &text[start..at]
    });
    lines.collect()
}

/// What the tool changed in the files.
async fn compare(near: &Live<'_>, before: &Files) -> Step<Option<String>> {
    let mut all = String::new();
    for HermesPath { path } in &before.paths {
        let name = path.to_string_lossy();
        if before.skipped.items.iter().any(|skipped| *skipped == name) {
            continue;
        }
        let old = before.before.get(&*name).and_then(Value::as_str);
        let new = read(near, path).await?;
        // A file that nobody can read now is not a deleted one.
        if old == new.as_deref() || (new.is_none() && path.exists()) {
            continue;
        }
        let (old, new) = (old.unwrap_or_default(), new.unwrap_or_default());
        let name = short_path(path);
        let (from, to) = (format!("a/{name}"), format!("b/{name}"));
        let diff = unified_diff(&lines(old), &lines(&new), &from, &to).concat();
        all.push_str(&diff);
        if !diff.is_empty() && !diff.ends_with('\n') {
            all.push('\n');
        }
    }
    Ok(Some(all).filter(|all| !all.is_empty()))
}

/// The changes of a tool that writes files: those in its result, or those in the files.
pub(super) async fn diff(
    near: &Live<'_>,
    tool: &str,
    result: Option<String>,
    before: Option<Before>,
) -> Step<Option<String>> {
    let Some(result) = result.filter(|result| !result.is_empty()) else {
        return Ok(None);
    };
    if !matches!(tool, "write_file" | "patch" | "skill_manage") {
        return Ok(None);
    }
    let Some(result) = parsed(near, &result).await?.and_then(|data| texts(&data)) else {
        return Ok(None);
    };
    if tool == "patch"
        && let Some(Value::String(diff)) = result.get("diff")
        && !strip(diff).is_empty()
    {
        return Ok(Some(diff.clone()));
    }
    let has_error = result.get("error").is_some_and(is_true);
    let is_done = !has_error && result.get("success").is_none_or(is_true);
    match before {
        Some(before) if is_done => compare(near, &before.fields).await,
        _ => Ok(None),
    }
}

/// The colours of the changed lines, from the skin of the terminal.
struct Colours {
    /// The colours of a file name, a place, a deleted line, a new line and an old line.
    all: Map<String, Value>,
}

impl Colours {
    async fn read(near: &Live<'_>) -> Step<Self> {
        let known = near.other("agent.display:_diff_colors_cached");
        if let Some(all) = known.field("").await? {
            return Ok(Self { all });
        }
        let mut colours = Self { all: Map::new() };
        for (name, colour) in [
            ("dim", front([150, 150, 150])),
            ("file", front([180, 160, 255])),
            ("hunk", front([120, 120, 140])),
            ("minus", behind([120, 20, 20])),
            ("plus", behind([20, 90, 20])),
        ] {
            colours.all.insert(name.into(), colour.into());
        }
        except(colours.of_skin(near).await)?.ok();
        keep(near, "_diff_colors_cached", &colours.all).await?;
        Ok(colours)
    }

    async fn of_skin(&mut self, near: &Live<'_>) -> Step<()> {
        let skin = near
            .other("agent.display:_get_skin")
            .part_of("", ())
            .await?;
        for (name, key) in [
            ("dim", "banner_dim"),
            ("file", "session_label"),
            ("hunk", "session_border"),
        ] {
            let colour: String = skin.call("get_color", (key, "")).await?;
            if let Some(numbers) = colour.starts_with('#').then(|| numbers(&colour)).flatten() {
                self.all.insert(name.into(), front(numbers?).into());
            }
        }
        let old: String = skin.call("get_color", ("ui_error", "#ef5350")).await?;
        let new: String = skin.call("get_color", ("ui_ok", "#4caf50")).await?;
        for (name, colour, strong) in [("minus", old, 0), ("plus", new, 1)] {
            if let Some(numbers) = numbers(&colour) {
                let mut numbers = numbers?;
                for (place, number) in numbers.iter_mut().enumerate() {
                    *number = if place == strong {
                        (*number / 2).max(20)
                    } else {
                        (*number / 4).max(10)
                    };
                }
                self.all.insert(name.into(), behind(numbers).into());
            }
        }
        Ok(())
    }

    fn paint(&self, name: &str, text: &str) -> String {
        let colour = self.all.get(name).and_then(Value::as_str);
        format!("{}{text}{END}", colour.unwrap_or_default())
    }
}

fn front([red, green, blue]: [u8; 3]) -> String {
    format!("\u{1b}[38;2;{red};{green};{blue}m")
}

fn behind([red, green, blue]: [u8; 3]) -> String {
    format!("\u{1b}[38;2;255;255;255;48;2;{red};{green};{blue}m")
}

/// The numbers of a colour such as `#ef5350`. It is `None` for a text of another length.
fn numbers(colour: &str) -> Option<Step<[u8; 3]>> {
    if colour.chars().count() != 7 {
        return None;
    }
    let part = |start: usize| {
        let part = colour.get(start..start + 2).unwrap_or_default();
        u8::from_str_radix(part, 16).map_err(|_| {
            let text = format!("invalid literal for int() with base 16: '{part}'");
            HermesError::new("builtins:ValueError", text)
        })
    };
    Some((|| Ok([part(1)?, part(3)?, part(5)?]))())
}

/// The lines of the changes in colours.
fn painted(colours: &Colours, diff: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut from = None;
    for line in split_lines(diff) {
        if let Some(file) = line.strip_prefix("--- ") {
            from = Some(strip(file)).filter(|file| !file.is_empty());
        } else if let Some(file) = line.strip_prefix("+++ ") {
            let to = Some(strip(file)).filter(|file| !file.is_empty());
            if from.is_some() || to.is_some() {
                let names = format!("{} → {}", from.unwrap_or("a/?"), to.unwrap_or("b/?"));
                lines.push(colours.paint("file", &names));
            }
        } else {
            let name = match line.chars().next() {
                Some('@') if line.starts_with("@@") => "hunk",
                Some('-') => "minus",
                Some('+') => "plus",
                Some(' ') => "dim",
                Some(_) => {
                    lines.push(line.into());
                    continue;
                }
                None => continue,
            };
            lines.push(colours.paint(name, line));
        }
    }
    lines
}

/// The changes of each file.
fn by_file(diff: &str) -> Vec<String> {
    let mut files: Vec<Vec<&str>> = vec![Vec::new()];
    for line in split_lines(diff) {
        let is_new = line.starts_with("--- ") && files.last().is_some_and(|file| !file.is_empty());
        if is_new {
            files.push(Vec::new());
        }
        if let Some(file) = files.last_mut() {
            file.push(line);
        }
    }
    let files = files.into_iter().filter(|file| !file.is_empty());
    files.map(|file| file.join("\n")).collect()
}

/// The lines for the person, with at most so many files and lines.
pub(super) async fn shown(
    show: &Show<'_>,
    diff: &str,
    files: usize,
    most: usize,
) -> Step<Vec<String>> {
    let parts = by_file(diff);
    if parts.is_empty() {
        return Ok(Vec::new());
    }
    let colours = Colours::read(&show.near).await?;
    let mut lines: Vec<String> = Vec::new();
    let (mut other_files, mut other_lines) = (0, 0);
    for (place, part) in parts.iter().enumerate() {
        let part = painted(&colours, part);
        let room = most.saturating_sub(lines.len());
        if place >= files || room == 0 {
            other_files += 1;
            other_lines += part.len();
        } else if part.len() <= room {
            lines.extend(part);
        } else {
            other_lines += part.len() - room;
            lines.extend(part.into_iter().take(room));
            let rest = &parts[place + 1..];
            other_files += 1 + rest.len();
            other_lines += rest
                .iter()
                .map(|part| painted(&colours, part).len())
                .sum::<usize>();
            break;
        }
    }
    if other_files > 0 || other_lines > 0 {
        let values = json!({"count": other_lines});
        let mut text = show.t("display.diff.omitted_lines", values).await?;
        if other_files > 0 {
            let values = json!({"count": other_files});
            text.push_str(&show.t("display.diff.omitted_files", values).await?);
        }
        lines.push(colours.paint("hunk", &text));
    }
    Ok(lines)
}

/// Shows the changes of a tool. It says whether there was something to show.
pub(super) async fn print(show: &Show<'_>, tool: &str) -> Step<bool> {
    let near = &show.near;
    let find = near.other("agent.display:extract_edit_diff");
    let named = json!({
        "function_args": near.given("function_args"), "snapshot": near.given("snapshot"),
    });
    let diff: Option<String> = find
        .call_named("", (tool, near.given("result")), named)
        .await?;
    let Some(diff) = diff.filter(|diff| !diff.is_empty()) else {
        return Ok(false);
    };
    let sum = "agent.display:_summarize_rendered_diff_sections";
    let lines: Vec<String> = match except(near.function(sum, [diff]).await)? {
        Ok(lines) => lines,
        Err(error) => {
            let text = "Could not render inline diff: %s";
            near.other("agent.display:logger")
                .call::<Value>("debug", (text, error.text()))
                .await?;
            return Ok(false);
        }
    };
    let text = lines.join("\n");
    let Some(write) = near.given_or_none("print_fn").filter(|_| !text.is_empty()) else {
        return Ok(false);
    };
    let work = async {
        let head = show.t("display.diff.review_header", json!({})).await?;
        write.call::<Value>("", [head]).await?;
        for line in split_lines(text.trim_end_matches('\n')) {
            write.call::<Value>("", [line]).await?;
        }
        Ok(())
    };
    except(work.await).map(|done| done.is_ok())
}
