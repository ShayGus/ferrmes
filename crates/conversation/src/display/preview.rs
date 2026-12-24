//! The short form of what a tool gets: the command, the file, the question.

use serde_json::{Map, Value, json};

use super::{
    Show,
    shell::{self, Summary},
    shorten,
};
use crate::{
    loose::to_text,
    python::{class_name, first_letters, strip, words},
    rules::{HermesError, values::is_true},
    skins::texts,
    step::{Step, read},
};

type Args = Map<String, Value>;

/// The value that says most about a call, for tools without a form of their own.
fn main_value(tool: &str) -> Option<&'static str> {
    Some(match tool {
        "web_search" => "query",
        "web_extract" => "urls",
        "read_file" | "write_file" | "patch" => "path",
        "search_files" => "pattern",
        "browser_navigate" => "url",
        "browser_click" => "ref",
        "browser_type" | "text_to_speech" => "text",
        "image_generate" => "prompt",
        "vision_analyze" => "question",
        "skill_view" | "skill_manage" => "name",
        "skills_list" => "category",
        "cronjob_manage" => "action",
        "terminal" => "command",
        "execute_code" | "browser_exec" => "code",
        "delegate_task" => "goal",
        _ => return None,
    })
}

/// The names that a tool of somebody else often has.
const OTHER_VALUES: [&str; 8] = [
    "query", "text", "command", "path", "name", "prompt", "code", "goal",
];

fn one_line(text: &str) -> String {
    words(text).collect::<Vec<_>>().join(" ")
}

/// `text.split()` of a value that must be a text.
fn line_of(value: &Value) -> Step<String> {
    match value {
        Value::String(text) => Ok(one_line(text)),
        other => {
            let class = class_name(other);
            let text = format!("'{class}' object has no attribute 'split'");
            Err(HermesError::new("builtins:AttributeError", text))
        }
    }
}

/// The first letters, and `...` after them when there are more.
fn clip(text: &str, count: usize) -> String {
    let first = first_letters(text, count);
    let more = if first.len() < text.len() { "..." } else { "" };
    format!("{first}{more}")
}

/// The value with this name, when Python takes it for true.
fn get<'a>(args: &'a Args, name: &str) -> Option<&'a Value> {
    args.get(name).filter(|value| is_true(value))
}

/// The value as a text, and an empty one for nothing: `str(args.get(name) or "")`.
fn text_of(args: &Args, name: &str) -> String {
    get(args, name).map(to_text).unwrap_or_default()
}

impl Show<'_> {
    /// The preview of a call. `None` as the limit is the one of the settings, and 0 is no limit.
    pub(super) async fn preview(
        &self,
        tool: &str,
        args: &Value,
        limit: Option<i64>,
    ) -> Step<Option<String>> {
        let limit = match limit {
            Some(limit) => limit,
            None => self.near.field("").await?,
        };
        if !is_true(args) {
            return Ok(None);
        }
        let Some(mut args) = texts(args) else {
            let text = format!("'{}' object has no attribute 'get'", class_name(args));
            return Err(HermesError::new("builtins:AttributeError", text));
        };
        self.hide_secrets(tool, &mut args).await?;
        let preview = self.form(tool, &args, limit).await?;
        let Some(preview) = preview.filter(|preview| !preview.is_empty()) else {
            return Ok(None);
        };
        let device = args.get("device").and_then(Value::as_str).map(strip);
        Ok(Some(match device {
            Some(device) if !matches!(device, "" | "agent") => {
                shorten(&format!("[{device}] {preview}"), limit)
            }
            _ => preview,
        }))
    }

    /// Hides passwords that the agent types into a website.
    async fn hide_secrets(&self, tool: &str, args: &mut Args) -> Step<()> {
        let name = match tool {
            "browser_type" => "text",
            "browser_exec" => "code",
            _ => return Ok(()),
        };
        let Some(Value::String(text)) = args.get(name) else {
            return Ok(());
        };
        let text: String = if tool == "browser_exec" {
            let mask = "agent.redact_browser_input:mask_typed_browser_text";
            self.near.function(mask, [text]).await?
        } else {
            text.clone()
        };
        let hide = self.near.other("agent.display:redact_sensitive_text");
        let text = hide.call_named("", [text], json!({"force": true})).await?;
        args.insert(name.into(), text);
        Ok(())
    }

    async fn form(&self, tool: &str, args: &Args, limit: i64) -> Step<Option<String>> {
        let short = |text: String| Ok(Some(shorten(&text, limit)));
        match tool {
            "browser_exec" => {
                let code = text_of(args, "code");
                match step_name(&code) {
                    Some(name) => short(name),
                    None => short(one_line(&code)),
                }
            }
            "delegate_task" => self.tasks(args, limit).await,
            "process_manage" => Ok(Some(process(args))),
            "todo_list" => self.todos(args).await.map(Some),
            "terminal" => self.command(args.get("command"), limit).await,
            "execute_code" => self.command(args.get("code"), limit).await,
            "read_file" => Ok(file(args).map(|text| shorten(&text, limit))),
            "memory" => self.memory(args).await.map(Some),
            "send_message" => {
                let message = args.get("message").map_or(Ok(String::new()), line_of)?;
                let target = args.get("target").cloned().unwrap_or_else(|| "?".into());
                let values = json!({"target": target, "message": shorten(&message, 20)});
                self.t("display.preview.send_message_to", values)
                    .await
                    .map(Some)
            }
            "skill_view" => {
                let name = one_line(&text_of(args, "name"));
                short(match get(args, "file_path").map(to_text) {
                    Some(file) if name.is_empty() => one_line(&file),
                    Some(file) => format!("{name} → {}", one_line(&file)),
                    None => name,
                })
            }
            "clarify" => {
                let questions = args.get("questions").and_then(Value::as_array);
                let first = questions.and_then(|questions| texts(questions.first()?));
                Ok(first.map(|first| shorten(&one_line(&text_of(&first, "question")), limit)))
            }
            "session_search" => {
                let query = args.get("query").map_or(Ok(String::new()), line_of)?;
                let values = json!({"query": clip(&query, 25)});
                self.t("display.preview.session_search_recall", values)
                    .await
                    .map(Some)
            }
            "tool_call" | "tool_search" | "tool_describe" => {
                self.other_tools(tool, args, limit).await
            }
            _ => Ok(value(tool, args, limit)),
        }
    }

    async fn command(&self, command: Option<&Value>, limit: i64) -> Step<Option<String>> {
        let Some(command) = command.filter(|command| !command.is_null()) else {
            return Ok(None);
        };
        // The line is under the question for the approval, so it must not hide what the command does.
        let clean = "agent.display:sanitize_command_for_display";
        let command: String = self.near.function(clean, [to_text(command)]).await?;
        let line = one_line(&command);
        let text = match shell::summary(&line) {
            Summary::Whole(text) => text,
            Summary::First(first, count) => {
                let key = if count == 1 {
                    "display.preview.shell_plus_one"
                } else {
                    "display.preview.shell_plus_many"
                };
                self.t(key, json!({"first": first, "count": count})).await?
            }
        };
        Ok(Some(shorten(&text, limit)))
    }

    /// The work that the agent gives to its helpers.
    async fn tasks(&self, args: &Args, limit: i64) -> Step<Option<String>> {
        let action = strip(&text_of(args, "action")).to_lowercase();
        if matches!(action.as_str(), "list" | "steer" | "stop") {
            let text = format!("{action} {}", strip(&text_of(args, "subagent_id")));
            return Ok(Some(shorten(strip(&text), limit)));
        }
        if let Some(tasks) = get(args, "tasks").and_then(Value::as_array) {
            let goals = tasks.iter().filter_map(texts).map(|task| {
                let goal = task.get("goal").filter(|goal| !goal.is_null());
                let goal = goal.map_or("?".into(), |goal| one_line(&to_text(goal)));
                shorten(if goal.is_empty() { "?" } else { &goal }, 40)
            });
            let goals: Vec<_> = goals.collect();
            let text = if goals.is_empty() {
                let key = "display.preview.delegate_parallel_tasks";
                self.t(key, json!({"count": tasks.len()})).await?
            } else {
                let values = json!({"count": goals.len(), "goals": goals.join(" | ")});
                self.t("display.preview.delegate_tasks", values).await?
            };
            return Ok(Some(shorten(&text, limit)));
        }
        let goal = args.get("goal").filter(|goal| !goal.is_null());
        Ok(goal.map(|goal| shorten(&one_line(&to_text(goal)), limit)))
    }

    async fn todos(&self, args: &Args) -> Step<String> {
        let verb = if get(args, "merge").is_some() {
            "display.preview.todo_verb_updating"
        } else {
            "display.preview.todo_verb_planning"
        };
        let verb = self.t(verb, json!({})).await?;
        let count = match args.get("todos") {
            None | Some(Value::Null) => {
                return self.t("display.preview.todo_reading", json!({})).await;
            }
            Some(Value::Array(todos)) => todos.len(),
            Some(Value::String(text)) => text.chars().count(),
            Some(todos) => match texts(todos) {
                Some(todos) => todos.len(),
                None => {
                    let text = format!("object of type '{}' has no len()", class_name(todos));
                    return Err(HermesError::new("builtins:TypeError", text));
                }
            },
        };
        let values = json!({"verb": verb, "count": count});
        self.t("display.preview.todo_tasks", values).await
    }

    async fn memory(&self, args: &Args) -> Step<String> {
        let steps = get(args, "operations").and_then(Value::as_array);
        let (first, more) = match steps {
            None => (args.clone(), String::new()),
            Some(steps) => {
                let first = steps.first().and_then(texts).unwrap_or_default();
                let more = match steps.len() - 1 {
                    0 => String::new(),
                    count => {
                        let values = json!({"count": count});
                        format!(" ({})", self.t("cli.shared.n_more", values).await?)
                    }
                };
                (first, more)
            }
        };
        let action = first.get("action").map(to_text).unwrap_or_default();
        let target = args.get("target").map(to_text).unwrap_or_default();
        let line = |names: [&str; 2]| {
            let text = names.iter().find_map(|name| get(&first, name));
            text.map_or(Ok(String::new()), line_of)
        };
        Ok(match action.as_str() {
            "add" => {
                let text = clip(&line(["content", "new_text"])?, 25);
                format!("+{target}: \"{text}\"{more}")
            }
            "replace" | "patch" | "remove" => {
                let mut old = line(["old_text", "old_text"])?;
                if old.is_empty() {
                    let key = "display.preview.missing_old_text";
                    old = self.t(key, json!({})).await?;
                }
                let sign = if action == "remove" { '-' } else { '~' };
                let old = first_letters(&old, 20);
                format!("{sign}{target}: \"{old}\"{more}")
            }
            _ => action,
        })
    }

    /// A tool that runs other tools shows the first of them.
    async fn other_tools(&self, tool: &str, args: &Args, limit: i64) -> Step<Option<String>> {
        let labels = if self.is_friendly().await? {
            let find = "agent.display:tool_labels_for_call";
            self.near.made_by(find, (tool, args)).await?
        } else {
            None
        };
        let Some(labels) = labels else {
            return Ok(value(tool, args, limit));
        };
        let count = labels.length().await?;
        let Some(first) = labels.item(0).await?.filter(|_| count > 0) else {
            return Ok(value(tool, args, limit));
        };
        let (text,): (String,) = (read(&first, &["text"]).await?,);
        let more = match count {
            1 => String::new(),
            count => format!(" +{}", count - 1),
        };
        Ok(Some(shorten(&format!("{text}{more}"), limit)))
    }
}

/// The comment in the first line of a program for the browser.
fn step_name(code: &str) -> Option<String> {
    let line = strip(strip(code).split('\n').next()?);
    let name = strip(line.strip_prefix('#')?.trim_start_matches('#'));
    if name.is_empty() {
        None
    } else if name.chars().nth(80).is_some() {
        Some(format!("{}…", first_letters(name, 79)))
    } else {
        Some(name.into())
    }
}

/// The command for a program that runs in the background.
fn process(args: &Args) -> String {
    let action = text_of(args, "action");
    let id = text_of(args, "session_id");
    let data = get(args, "data").map(|data| {
        let data = to_text(data);
        format!("\"{}\"", one_line(first_letters(&data, 20)))
    });
    let time = get(args, "timeout").filter(|_| action == "wait");
    let time = time.map(|time| format!("{}s", to_text(time)));
    let parts = [
        action,
        first_letters(&id, 16).into(),
        data.unwrap_or_default(),
        time.unwrap_or_default(),
    ];
    let parts: Vec<_> = parts.into_iter().filter(|part| !part.is_empty()).collect();
    parts.join(" ")
}

/// The name of a file and its lines.
fn file(args: &Args) -> Option<String> {
    let names = ["path", "file", "filepath"];
    let path = names.iter().find_map(|name| get(args, name));
    // The last name counts also when it is empty.
    let path = to_text(path.or_else(|| args.get("filepath").filter(|path| !path.is_null()))?);
    let slashes = path.replace('\\', "/");
    let mut parts = slashes
        .rsplit('/')
        .filter(|part| !matches!(*part, "" | "."));
    let name = parts.next().unwrap_or(&path);
    let whole = |name: &str| args.get(name).and_then(Value::as_i64);
    let lines = match (whole("offset").filter(|start| *start > 0), whole("limit")) {
        (Some(start), Some(count)) if count > 1 => format!("L{start}-{}", start + count - 1),
        (Some(start), _) => format!("L{start}"),
        (None, _) => String::new(),
    };
    Some(strip(&format!("{name} {lines}")).into())
}

/// The value that says most.
fn value(tool: &str, args: &Args, limit: i64) -> Option<String> {
    let mut others = OTHER_VALUES.into_iter();
    let name = main_value(tool).or_else(|| others.find(|name| args.contains_key(*name)))?;
    let text = match args.get(name)? {
        Value::Array(items) => items.first().map(to_text).unwrap_or_default(),
        value => to_text(value),
    };
    Some(shorten(&one_line(&text), limit))
}
