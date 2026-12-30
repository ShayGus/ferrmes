//! `search_files` (`search_tool` in `tools/builtin/files/tool.py`).

use std::collections::HashSet;

use ferrmes_tools::{ToolError, json_fmt::python_json};
use serde_json::{Map, Value, json};

use crate::{
    answer::{blocked, error, json as answer},
    arguments::Arguments,
    python::{
        encode_error, escaped, is_blank, is_true, no_attribute, no_container, no_path, no_string,
        not_hashable, repr, shown, strip_end, type_name,
    },
    safety::windows_namespace_error,
    search::{Search, glob_of_name},
    search_output::{Page, Results, Show},
    state::Finder,
    task::Task,
};

/// With fewer matches, a path for each of them is short enough.
const GROUPED: usize = 5;

/// `_handle_search_files`
pub(crate) fn search_files(task: &Task<'_>, arguments: &Arguments) -> Result<String, ToolError> {
    let target = match arguments.get("target") {
        None => "content",
        Some(Value::String(target)) => match target.as_str() {
            "grep" => "content",
            "find" => "files",
            target => target,
        },
        Some(target) => {
            if let Some(message) = not_hashable(target, "dict key") {
                return Err(ToolError::Execution {
                    error_type: "TypeError".to_owned(),
                    message,
                });
            }
            "another one"
        }
    };
    let for_names = target == "files";
    let pattern = arguments
        .get("pattern")
        .filter(|pattern| is_true(pattern))
        .unwrap_or(&Value::Null);
    if !for_names && pattern.is_null() {
        return Ok(error(
            "search_files is missing required argument(s): pattern. The tool was NOT invoked. A content search needs text or \
             a regex to look for; to list files use target='files'.",
        ));
    }
    let path = match arguments.get("path") {
        None | Some(Value::Null) => ".",
        Some(Value::String(path)) if is_blank(path) => ".",
        Some(Value::String(path)) => path,
        Some(path @ (Value::Bool(_) | Value::Number(_))) if is_true(path) => {
            return Ok(error(&no_container(path)));
        }
        Some(path) => return Ok(error(&no_path(path))),
    };
    let page = match page_of(arguments) {
        Ok(page) => page,
        Err(message) => return Ok(error(&message)),
    };
    let mode = arguments
        .text("output_mode")
        .unwrap_or(match arguments.get("output_mode") {
            None => "content",
            Some(_) => "another one",
        });
    let context = arguments.positive_number("context");
    let order = arguments.repr("order").unwrap_or_else(|| repr("discovery"));
    let search = Search {
        pattern: pattern.as_str().unwrap_or_default(),
        for_names,
        file_glob: arguments.text("file_glob").filter(|glob| !glob.is_empty()),
        page,
        show: match mode {
            "files_only" => Show::Files,
            "count" => Show::Counts,
            _ => Show::Lines,
        },
        context: context.as_deref(),
        order: &order,
    };
    let key = key_of(arguments, path, (target, mode), &search.page);
    let count = task.state.count_search(&task.id, &key);
    if count >= 4 {
        return Ok(blocked(
            &format!(
                "BLOCKED: You have requested this exact search {count} times in a row. This search was not run again. STOP \
                 re-searching and proceed with your task."
            ),
            [
                (
                    "pattern",
                    pattern
                        .as_str()
                        .map_or_else(|| pattern.clone(), |text| shown(text).into()),
                ),
                ("already_searched", count.into()),
            ],
        ));
    }
    let fault = task.fault_of(arguments, for_names);
    Ok(task
        .answer_search(&search, path, (target, mode), count, fault)
        .unwrap_or_else(|message| error(&message)))
}

/// # Errors
///
/// The error of Python for an infinite number.
fn page_of(arguments: &Arguments) -> Result<Page, String> {
    let number = |name: &str, default: i64, least: i64| {
        let number = arguments.whole_number(name)?.unwrap_or(default).max(least);
        Ok::<_, String>(usize::try_from(number).unwrap_or(usize::MAX))
    };
    Ok(Page {
        offset: number("offset", 0, 0)?,
        limit: number("limit", 50, 1)?,
    })
}

/// The search is a repeated one when all of this is the same.
fn key_of(
    arguments: &Arguments,
    path: &str,
    (target, mode): (&str, &str),
    page: &Page,
) -> [String; 8] {
    let nothing = Value::Null;
    let or_other = |name: &str, text: &str| match arguments.get(name) {
        Some(other) if !other.is_string() => other.clone(),
        _ => text.into(),
    };
    let number = |name: &str, number: usize| {
        let large = arguments.digits_of_large(name);
        large.map_or_else(|| number.into(), Value::String)
    };
    let is_negative = |lines: &Value| lines.as_i64().is_some_and(|lines| lines < 0);
    let lines = arguments
        .repr("context")
        .filter(|_| !arguments.get("context").is_some_and(is_negative))
        .unwrap_or_else(|| "0".to_owned());
    [
        arguments
            .get("pattern")
            .filter(|pattern| is_true(pattern))
            .unwrap_or(&nothing),
        &or_other("target", target),
        &path.into(),
        arguments.get("file_glob").unwrap_or(&nothing),
        &number("limit", page.limit),
        &number("offset", page.offset),
        &arguments
            .repr("order")
            .unwrap_or_else(|| repr("discovery"))
            .into(),
        // Only what changes the results of this kind of search.
        &match (target, mode) {
            ("content", "content") => json!([mode, lines]),
            ("content", _) => or_other("output_mode", mode),
            _ => Value::Null,
        },
    ]
    .map(ToString::to_string)
}

impl Task<'_> {
    /// What Python raises for arguments of another type. It does so where Hermes uses them, so a path that is not there is an
    /// error before that.
    fn fault_of(&self, arguments: &Arguments, for_names: bool) -> Option<String> {
        let other = |name: &str| arguments.get(name).filter(|value| !value.is_string());
        // The arguments of ripgrep, in their order. Python encodes all of them before it looks for a zero byte. Without
        // ripgrep they are a part of a command for the shell, which has its own check.
        let has_ripgrep = self.find_ripgrep().is_some();
        let bad_texts = |texts: &[Option<String>]| {
            if !has_ripgrep {
                return None;
            }
            let texts_of = |fault: fn(&str) -> Option<String>| {
                texts.iter().flatten().find_map(|text| fault(text))
            };
            texts_of(encode_error).or_else(|| {
                texts_of(|text| text.contains('\0').then(|| "embedded null byte".to_owned()))
            })
        };
        let text = |name: &str| arguments.text(name).map(str::to_owned);
        let pattern = other("pattern").filter(|pattern| is_true(pattern));
        if for_names {
            return other("order")
                .and_then(|order| not_hashable(order, "set element"))
                .or_else(|| pattern.map(|pattern| no_attribute(pattern, "startswith")))
                .or_else(|| bad_texts(&[text("pattern").map(|name| glob_of_name(&name))]));
        }
        let pattern = pattern.map(|pattern| match pattern {
            _ if !has_ripgrep => no_attribute(pattern, "startswith"),
            Value::Array(_) | Value::Object(_) => no_string(pattern),
            _ => no_container(pattern),
        });
        pattern
            .or_else(|| {
                arguments
                    .get("context")
                    .filter(|lines| !lines.is_boolean() && !lines.is_number())
                    .map(|lines| {
                        format!(
                            "'>' not supported between instances of '{}' and 'int'",
                            type_name(lines)
                        )
                    })
            })
            .or_else(|| {
                other("file_glob")
                    .filter(|glob| is_true(glob))
                    .map(|glob| no_attribute(glob, "replace"))
            })
            .or_else(|| other("output_mode").and_then(|mode| not_hashable(mode, "dict key")))
            .or_else(|| bad_texts(&[text("file_glob"), text("pattern")]))
    }

    /// # Errors
    ///
    /// The text of the refusal.
    fn answer_search(
        &self,
        search: &Search<'_>,
        path: &str,
        (target, mode): (&str, &str),
        count: u32,
        fault: Option<String>,
    ) -> Result<String, String> {
        let Page { offset, .. } = search.page;
        if let Some(error) = windows_namespace_error(path, "Search") {
            return Err(error);
        }
        let resolved = self.try_resolve(path)?;
        if let Some(denied) = self.places.read_denied(&resolved) {
            return Err(denied);
        }
        if let Some(answer) = self
            .state
            .known_missing(Finder::Search, &resolved, &self.id)
        {
            return Ok(answer);
        }
        self.open_shell()?;

        if let Some(fault) = fault.filter(|_| self.has_a_root(path)) {
            return Err(fault);
        }
        let mut results = self.search(*search, path)?;
        let omitted = self.leave_out_secrets(&mut results);
        for found in &mut results.matches {
            found.content = self.hide_keys_in(&found.content, &self.resolve(&escaped(&found.path)));
        }
        let mut fields = results.fields();
        if omitted > 0 {
            fields.insert(
                "_omitted".to_owned(),
                format!(
                    "{omitted} result(s) omitted because they target credential, token, cache, or secret-bearing environment \
                     files."
                )
                .into(),
            );
        }
        if results
            .error
            .as_ref()
            .is_some_and(|error| error.starts_with("Path not found:"))
        {
            self.state
                .record_missing(Finder::Search, &resolved, &self.id, &answer(fields.clone()));
        }
        if count >= 3 {
            fields.insert(
                "_warning".to_owned(),
                format!(
                    "You have requested this exact search {count} times consecutively. Change the query or proceed with your \
                     task instead of repeating it."
                )
                .into(),
            );
        }
        if results.truncated {
            fields.insert(
                "_hint".to_owned(),
                format!(
                    "Results truncated. Use offset={} to see more, or narrow with a more specific pattern or file_glob.",
                    search.page.end()
                )
                .into(),
            );
        } else if target == "content" && offset == 0 {
            self.note_complete(&results, &mut fields, search, path, mode);
        }
        Ok(results.text(&fields))
    }

    /// `_filter_read_blocked_search_results`: takes away the files that nobody may read, and counts them.
    fn leave_out_secrets(&self, results: &mut Results) -> usize {
        let size =
            |results: &Results| results.matches.len() + results.files.len() + results.counts.len();
        let before = size(results);
        results.matches.retain(|found| !self.is_secret(&found.path));
        results.files.retain(|path| !self.is_secret(path));
        results.counts.retain(|path, _| !self.is_secret(path));
        before - size(results)
    }

    /// `path` is a path from the output of a search.
    fn is_secret(&self, path: &str) -> bool {
        self.places
            .read_denied(&self.resolve(&escaped(path)))
            .is_some()
    }

    /// `_note_search_complete`: says that these are all results. Models search again with `grep` if the answer does not say it.
    fn note_complete(
        &self,
        results: &Results,
        fields: &mut Map<String, Value>,
        search: &Search<'_>,
        path: &str,
        mode: &str,
    ) {
        if results.error.is_some() || results.warning.is_some() || fields.contains_key("_omitted") {
            return;
        }
        let total = results.total;
        let (visible, found): (HashSet<&str>, String) = match mode {
            "count" => {
                let mut counts: Vec<(&String, &u64)> = results.counts.iter().collect();
                counts.sort_by(|(path, count), (other_path, other)| {
                    other.cmp(count).then(path.cmp(other_path))
                });
                let sorted: Map<String, Value> = counts
                    .iter()
                    .map(|(path, count)| ((*path).clone(), (**count).into()))
                    .collect();
                fields.insert("counts".to_owned(), sorted.into());
                // `grep` counts the files without a match too.
                let visible = counts
                    .iter()
                    .filter(|(_, count)| **count > 0)
                    .map(|(path, _)| path.as_str())
                    .collect();
                (visible, format!("{total} matching lines in "))
            }
            "files_only" => (
                results.files.iter().map(String::as_str).collect(),
                String::new(),
            ),
            _ => {
                let visible = results
                    .matches
                    .iter()
                    .map(|found| found.path.as_str())
                    .collect();
                (visible, format!("{total} result rows in "))
            }
        };
        let mut note = format!(
            "Complete: {found}{} files in the requested search scope under {}",
            visible.len(),
            shown(path)
        );
        match self.count_everywhere(search.pattern, path, search.file_glob) {
            None => note.push_str(". Hidden and gitignored files were not verified."),
            // A file that nobody may read has a match, and the answer must not say that there is none.
            Some(everywhere) if everywhere.keys().any(|path| self.is_secret(path)) => return,
            Some(everywhere) => {
                note.push_str(
                    " (hidden and gitignored files checked too, except dependency/build trees such as .git, node_modules, \
                     .venv, build, dist, vendor): ",
                );
                let mut others: Vec<&str> = everywhere
                    .keys()
                    .map(String::as_str)
                    .filter(|path| !visible.contains(path))
                    .collect();
                others.sort_unstable();
                if others.is_empty() {
                    note.push_str("none match among the additional files checked.");
                } else {
                    let some = others[..others.len().min(5)].join(", ");
                    let end = if others.len() > 5 { " (+more)" } else { "" };
                    note.push_str(&others.len().to_string());
                    note.extend([" more file(s) match there, not shown: ", &some, end]);
                }
            }
        }
        fields.insert("complete".to_owned(), note.into());
    }
}

impl Results {
    /// `SearchResult.to_dict(densify=True)`
    fn fields(&self) -> Map<String, Value> {
        let mut fields = Map::new();
        let mut put = |key: &str, value: Value| fields.insert(key.to_owned(), value);
        put("total_count", self.total.into());
        if self.matches.len() >= GROUPED {
            put(
                "matches_format",
                "path-grouped: each file path on its own line, followed by indented '<line>: <content>' rows for matches in \
                 that file"
                    .into(),
            );
            put("matches_text", self.grouped().into());
        } else if !self.matches.is_empty() {
            // The rows come in `text`.
            put("matches", Value::Null);
        }
        if !self.files.is_empty() {
            put("files", self.files.clone().into());
        }
        if !self.counts.is_empty() {
            let counts: Map<String, Value> = self
                .counts
                .iter()
                .map(|(path, count)| (path.clone(), (*count).into()))
                .collect();
            put("counts", counts.into());
        }
        if self.truncated {
            put("truncated", true.into());
            put("total_count_is_lower_bound", true.into());
        }
        let texts = [
            ("limit_reason", self.limit_reason),
            ("warning", self.warning.as_deref()),
            ("error", self.error.as_deref()),
        ];
        for (key, text) in texts {
            if let Some(text) = text {
                put(key, shown(text).into());
            }
        }
        fields
    }

    /// The answer with these fields. A [`Value`] has no place for a large number of a line, so its digits go into the text.
    fn text(&self, fields: &Map<String, Value>) -> String {
        let rows = || {
            let rows = self.matches.iter().map(|found| {
                format!(
                    r#"{{"path": {}, "line": {}, "content": {}}}"#,
                    python_json(&found.path),
                    found.line,
                    python_json(&found.content)
                )
            });
            format!("[{}]", rows.collect::<Vec<_>>().join(", "))
        };
        let members = fields.iter().map(|(name, value)| {
            let text = if name == "matches" {
                rows()
            } else {
                python_json(value)
            };
            format!("{}: {text}", python_json(name))
        });
        format!("{{{}}}", members.collect::<Vec<_>>().join(", "))
    }

    /// Each path once, before its lines.
    fn grouped(&self) -> String {
        let mut rows: Vec<String> = Vec::new();
        let mut path = None;
        for found in &self.matches {
            if path != Some(&found.path) {
                rows.push(found.path.clone());
                path = Some(&found.path);
            }
            rows.push(format!("  {}: {}", found.line, strip_end(&found.content)));
        }
        rows.join("\n")
    }
}
