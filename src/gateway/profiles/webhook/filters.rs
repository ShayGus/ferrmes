//! Which events of a service the agent sees. A route can have rules such as `{"field": "action", "equals": "opened"}`,
//! and a script that changes the event or drops it.

use std::{
    borrow::Cow,
    collections::HashMap,
    fs,
    path::{Component, Path, PathBuf},
    process::Stdio,
    time::Duration,
};

use serde_json::{Map, Value, json};
use tokio::{io::AsyncWriteExt, process::Command, time::timeout};

use super::template::Event;
use crate::gateway::{
    profiles::{
        headers::Headers,
        http::{Halt, ask, or_python},
        regex,
    },
    python::{equal, integer, is_true, json_dumps, repr, sorted, str_of, strip},
    rules::{
        Answer, Call, Rule,
        values::{HermesPath, Plain, PlainRef, Tuple},
    },
};

/// The home outside the block that belongs to a profile.
const HOME: &str = "hermes_constants:get_hermes_home()";
const LIMIT: &str = "script_timeout_seconds";
/// The program for a script that is no shell script.
const PYTHON: &str = "sys:executable";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::plain(
        "gateway.platforms.webhook_filters:WebhookRouteProcessor.__init__",
        &[],
        |call| {
            let limit: u64 = call.get("script_timeout_seconds")?;
            Some(Answer::from(Value::Null).changes(&format!("self.{LIMIT}"), limit.max(1)))
        },
    ),
    Rule::flow(
        "gateway.platforms.webhook_filters:WebhookRouteProcessor.route_filters_match",
        &[HOME],
        |call| Box::pin(async move { route_filters_match(&call).await }),
    ),
    Rule::flow(
        "gateway.platforms.webhook_filters:WebhookRouteProcessor.run_route_script",
        &[HOME, LIMIT, PYTHON],
        |call| Box::pin(async move { run_route_script(&call).await }),
    ),
];

async fn route_filters_match(call: &Call) -> Option<Answer> {
    let (Plain(route), Plain(payload)) = (call.get("route_config")?, call.get("payload")?);
    let event = Event {
        payload: &payload,
        kind: &call.get::<String>("event_type")?,
        route: "",
    };
    let matches = matches(call, &route, event, call.get("headers")?).await?;
    Some(Answer::from(matches))
}

/// Whether the rules of a route let an event through. `None` if Rust does not know a regular expression in them.
async fn matches(call: &Call, route: &Value, event: Event<'_>, headers: Headers) -> Option<bool> {
    let Some(filters) = route.get("filters").filter(|filters| is_true(filters)) else {
        return Some(true);
    };
    let HermesPath { path: home } = call.need(HOME)?;
    let mut paths = HashMap::new();
    for name in list_files(filters) {
        paths.insert(name, profile_path(call, &home, name).await?);
    }
    let mut rules = Rules {
        fields: event.payload.as_object()?,
        event,
        headers,
        paths,
    };
    rules.match_all(filters)
}

/// The files with lists of values that the rules name.
fn list_files(rules: &Value) -> Vec<&str> {
    match rules {
        Value::Array(rules) => rules.iter().flat_map(list_files).collect(),
        Value::Object(rule) => {
            let mut files: Vec<_> = ["all", "any", "not"]
                .iter()
                .filter_map(|name| rule.get(*name))
                .flat_map(list_files)
                .collect();
            files.extend(rule.get("in_file").and_then(Value::as_str));
            files
        }
        _ => Vec::new(),
    }
}

/// The path that a person wrote into the settings. `~/.hermes` is the home of the profile, and a short path begins
/// there. The outer `None` means that Python could not look it up, and the inner one is an empty path.
/// `gateway.platforms.webhook_filters:_resolve_profile_path` of Hermes.
async fn profile_path(call: &Call, home: &Path, name: &str) -> Option<Option<PathBuf>> {
    let name = strip(name);
    let name: String = ask(call, "os.path:expandvars", json!([name])).await.ok()?;
    if name.is_empty() {
        return Some(None);
    }
    if let Some(rest) = name.strip_prefix("~/.hermes")
        && (rest.is_empty() || rest.starts_with('/'))
    {
        return Some(Some(home.join(rest.trim_start_matches('/'))));
    }
    let name: String = ask(call, "os.path:expanduser", json!([name])).await.ok()?;
    Some(Some(home.join(name)))
}

/// The rules of a route, with the event that they look at.
struct Rules<'a> {
    event: Event<'a>,
    fields: &'a Map<String, Value>,
    headers: Headers,
    paths: HashMap<&'a str, Option<PathBuf>>,
}

/// Each result is `None` if a rule has a regular expression that Rust does not know.
impl<'a> Rules<'a> {
    fn match_all(&mut self, rules: &Value) -> Option<bool> {
        match rules {
            Value::Object(_) => self.matches(rules),
            Value::Array(rules) => {
                for rule in rules {
                    if !self.matches(rule)? {
                        return Some(false);
                    }
                }
                Some(true)
            }
            _ => {
                tracing::warn!("[webhook] filters must be a list or object");
                Some(false)
            }
        }
    }

    /// `gateway.platforms.webhook_filters:WebhookRouteProcessor.filter_matches` of Hermes.
    fn matches(&mut self, rule: &Value) -> Option<bool> {
        let Value::Object(parts) = rule else {
            tracing::warn!("[webhook] Ignoring invalid filter spec: {}", repr(rule));
            return Some(false);
        };
        // `all` ends with the first rule that does not match, and `any` with the first one that does.
        for (name, last) in [("all", false), ("any", true)] {
            let Some(rules) = parts.get(name) else {
                continue;
            };
            let Value::Array(rules) = rules else {
                return Some(false);
            };
            for rule in rules {
                if self.matches(rule)? == last {
                    return Some(last);
                }
            }
            return Some(!last);
        }
        if let Some(rule) = parts.get("not") {
            return self.matches(rule).map(|matches| !matches);
        }
        let value = self.field(parts.get("field")).ok()?;
        let value = value.as_deref();
        if !parts.contains_key("exists") && parts.get("missing") == Some(&Value::Bool(true)) {
            return Some(value.is_none());
        }
        let operators = [
            "exists",
            "equals",
            "not_equals",
            "contains",
            "in",
            "in_file",
            "regex",
        ];
        let mut found = operators
            .iter()
            .filter_map(|name| Some((*name, parts.get(*name)?)));
        let Some((name, expected)) = found.next() else {
            tracing::warn!(
                "[webhook] Filter spec has no supported operator: {}",
                repr(rule)
            );
            return Some(false);
        };
        match name {
            "exists" => Some(value.is_some() == is_true(expected)),
            "equals" => Some(value.is_some_and(|value| equal(value, expected))),
            "not_equals" => Some(value.is_none_or(|value| !equal(value, expected))),
            "contains" => Some(value.is_some_and(|value| contains(value, expected))),
            "in" => Some(value.is_some_and(|value| {
                let list = expected.as_array();
                list.is_some_and(|list| list.iter().any(|other| equal(value, other)))
            })),
            "in_file" => {
                let list = self.list(expected);
                Some(value.is_some_and(|value| list.iter().any(|other| equal(value, other))))
            }
            _ => match value {
                Some(value) => regex::search(&str_of(expected), &text_of(value)),
                None => Some(false),
            },
        }
    }

    /// The value of a field such as `payload.pull_request.number`. `None` is a field that the event does not have.
    /// `gateway.platforms.webhook_filters:WebhookRouteProcessor.resolve_filter_field` of Hermes.
    fn field(&self, name: Option<&Value>) -> Result<Option<Cow<'a, Value>>, Halt> {
        let Some(name) = name.and_then(Value::as_str) else {
            return Ok(None);
        };
        let mut parts = strip(name)
            .split('.')
            .filter(|part| !part.is_empty())
            .peekable();
        let Some(first) = parts.peek() else {
            return Ok(None);
        };
        let start = match *first {
            "payload" => Cow::Borrowed(self.fields.get("payload").unwrap_or(self.event.payload)),
            "event" | "event_type" => Cow::Owned(self.event.kind.into()),
            "headers" => Cow::Owned(or_python(self.headers.as_dictionary())?.into()),
            _ => Cow::Borrowed(self.event.payload),
        };
        if matches!(*first, "payload" | "event" | "event_type" | "headers") {
            parts.next();
        }
        Ok(match start {
            Cow::Borrowed(value) => follow(value, parts).map(Cow::Borrowed),
            Cow::Owned(value) => follow(&value, parts).cloned().map(Cow::Owned),
        })
    }

    /// The values in a file: a JSON list, the names of a JSON object, or one value in each line.
    /// `gateway.platforms.webhook_filters:_load_filter_file_values` of Hermes.
    fn list(&mut self, name: &Value) -> Vec<Value> {
        let path = name.as_str().and_then(|name| self.paths.get(name));
        let Some(Some(path)) = path else {
            return Vec::new();
        };
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) => {
                tracing::warn!(
                    "[webhook] filter in_file read failed for {}: {error}",
                    path.display()
                );
                return Vec::new();
            }
        };
        let text = text.trim_start_matches('\u{feff}');
        match serde_json::from_str(text) {
            Ok(Value::Array(list)) => list,
            Ok(Value::Object(map)) => map.into_iter().map(|(name, _)| name.into()).collect(),
            Ok(value) => vec![value],
            Err(_) => text
                .split(is_line_end)
                .map(strip)
                .filter(|line| !line.is_empty())
                .map(Value::from)
                .collect(),
        }
    }
}

fn is_line_end(letter: char) -> bool {
    matches!(
        letter,
        '\n'..='\r' | '\u{1c}'..='\u{1e}' | '\u{85}' | '\u{2028}' | '\u{2029}'
    )
}

fn follow<'a, 'b>(value: &'a Value, parts: impl Iterator<Item = &'b str>) -> Option<&'a Value> {
    let mut value = value;
    for part in parts {
        value = match value {
            Value::Object(map) => map.get(part)?,
            Value::Array(items) if part.bytes().all(|digit| digit.is_ascii_digit()) => {
                items.get(usize::try_from(integer(part)?).ok()?)?
            }
            _ => return None,
        };
    }
    Some(value)
}

/// `gateway.platforms.webhook_filters:_op_contains` of Hermes.
fn contains(value: &Value, part: &Value) -> bool {
    match value {
        Value::Array(items) => items.iter().any(|item| equal(item, part)),
        Value::Object(map) => part.as_str().is_some_and(|name| map.contains_key(name)),
        _ => text_of(value).contains(&str_of(part)),
    }
}

/// The text that a regular expression sees.
/// `gateway.platforms.webhook_filters:_stringify_filter_value` of Hermes.
pub(super) fn text_of(value: &Value) -> String {
    match value {
        // To write a value of JSON as text cannot fail.
        Value::Array(_) | Value::Object(_) => {
            json_dumps(&sorted(value.clone())).unwrap_or_default()
        }
        value => str_of(value),
    }
}

async fn run_route_script(call: &Call) -> Option<Answer> {
    let Plain(Value::Object(payload)) = call.get("payload")? else {
        return None;
    };
    let Plain(script) = call.get("script_value")?;
    let HermesPath { path: home } = call.need(HOME)?;
    let run = run_script(call, &home, call.need(LIMIT)?, &script, &payload);
    let changed = run.await?.map(Value::Object);
    let result = Tuple {
        items: (changed.is_some(), changed.as_ref().map(PlainRef)),
    };
    Answer::of(&result)
}

/// Runs the script of a route. The result is the new content of the event, or `None` if the script drops it.
///
/// A script that fails, that prints nothing, or that prints `[SILENT]` drops the event. The outer `None` leaves the
/// work to Python.
async fn run_script(
    call: &Call,
    home: &Path,
    seconds: u64,
    script: &Value,
    payload: &Map<String, Value>,
) -> Option<Option<Map<String, Value>>> {
    let limit = Duration::from_secs(seconds);
    Some(
        match try_script(call, home, limit, script, payload).await? {
            Ok(changed) => changed,
            Err(problem) => {
                tracing::warn!("[webhook] {problem}");
                None
            }
        },
    )
}

async fn try_script(
    call: &Call,
    home: &Path,
    limit: Duration,
    script: &Value,
    payload: &Map<String, Value>,
) -> Option<Result<Option<Map<String, Value>>, String>> {
    let script = match script_path(call, home, script).await? {
        Ok(script) => script,
        Err(problem) => return Some(Err(format!("script ignored webhook: {problem}"))),
    };
    let name = script.file_name()?.to_string_lossy().into_owned();
    let lower = name.to_lowercase();
    let is_shell = [".sh", ".bash"]
        .iter()
        .any(|end| lower.ends_with(end) && lower != *end);
    let program: String = if is_shell {
        match ask(call, "terminal_backends.local:_find_bash", json!([])).await {
            Ok(shell) => shell,
            Err(error) => return Some(Err(format!("script ignored webhook: {}", error.text()))),
        }
    } else {
        call.need(PYTHON)?
    };
    let environment = ask(
        call,
        "terminal_backends.local:build_subprocess_env",
        json!([]),
    );
    let environment: HashMap<String, String> = match environment.await {
        Ok(environment) => environment,
        Err(error) => return Some(Err(format!("script execution failed: {}", error.text()))),
    };
    let input = json_dumps(payload).ok()?;
    let run = run_program(&program, &script, environment, input);
    let output = match timeout(limit, run).await {
        Ok(Ok(output)) => output,
        Ok(Err(error)) => return Some(Err(format!("script execution failed: {error}"))),
        Err(_) => return Some(Err(format!("script timed out: {}", script.display()))),
    };
    let texts = [&output.stdout, &output.stderr].map(|text| {
        let text = String::from_utf8_lossy(text).replace("\r\n", "\n");
        strip(&text.replace('\r', "\n")).to_owned()
    });
    let [text, errors] = without_secrets(call, texts).await;
    if !output.status.success() {
        let line = format!(
            "[webhook] script ignored webhook path={name} code={} stderr={}",
            exit_code(output.status),
            errors.chars().take(200).collect::<String>()
        );
        // No text at all is the sign of a shell that never started.
        if text.is_empty() && errors.is_empty() {
            tracing::warn!(line);
        } else {
            tracing::info!(line);
        }
        return Some(Ok(None));
    }
    if text.is_empty() || text == "[SILENT]" {
        return Some(Ok(None));
    }
    let changed = match serde_json::from_str(&text) {
        Ok(Value::Object(changed)) => changed,
        Ok(_) => {
            let problem = "script stdout must be a JSON object or text";
            return Some(Err(problem.to_owned()));
        }
        Err(_) => {
            let mut changed = payload.clone();
            changed.insert("script_output".to_owned(), text.into());
            changed
        }
    };
    let is_silent = ["[SILENT]", "__hermes_ignore__"]
        .iter()
        .any(|name| changed.get(*name) == Some(&Value::Bool(true)));
    Some(Ok((!is_silent).then_some(changed)))
}

/// Takes the secrets out of what the script printed. If that does not work, nothing of it stays.
async fn without_secrets(call: &Call, texts: [String; 2]) -> [String; 2] {
    let mut clean = Vec::new();
    for text in texts {
        match ask(call, "agent.redact:redact_sensitive_text", json!([text])).await {
            Ok(text) => clean.push(text),
            Err(error) => {
                tracing::warn!("[webhook] Failed to redact script output: {}", error.text());
                break;
            }
        }
    }
    clean
        .try_into()
        .unwrap_or_else(|_| ["[REDACTED - redaction failed]"; 2].map(str::to_owned))
}

async fn run_program(
    program: &str,
    script: &Path,
    environment: HashMap<String, String>,
    input: String,
) -> std::io::Result<std::process::Output> {
    let mut command = Command::new(program);
    command
        .arg(script)
        .env_clear()
        .envs(environment)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    if let Some(folder) = script.parent() {
        command.current_dir(folder);
    }
    let mut child = command.spawn()?;
    let stdin = child.stdin.take();
    let write = async move {
        if let Some(mut stdin) = stdin {
            // A script does not have to read the event.
            stdin.write_all(input.as_bytes()).await.ok();
        }
    };
    let ((), output) = tokio::join!(write, child.wait_with_output());
    output
}

/// The code as Python gives it: a signal is a negative number.
fn exit_code(status: std::process::ExitStatus) -> i32 {
    use std::os::unix::process::ExitStatusExt;
    status
        .code()
        .unwrap_or_else(|| -status.signal().unwrap_or_default())
}

/// The file of a script. It must be in the folder `scripts` of the home, also when a link leads to it.
/// `gateway.platforms.webhook_filters:_resolve_script_path` of Hermes.
async fn script_path(call: &Call, home: &Path, script: &Value) -> Option<Result<PathBuf, String>> {
    let Some(name) = script.as_str().filter(|name| !strip(name).is_empty()) else {
        return Some(Err("script path is empty".to_owned()));
    };
    let folder = real_path(&home.join("scripts"));
    let name: String = ask(call, "os.path:expandvars", json!([strip(name)]))
        .await
        .ok()?;
    let path = if name == "~/.hermes" || name.starts_with("~/.hermes/") {
        profile_path(call, home, &name)
            .await?
            .unwrap_or_else(|| folder.clone())
    } else {
        let name: String = ask(call, "os.path:expanduser", json!([name])).await.ok()?;
        folder.join(name)
    };
    let path = real_path(&path);
    Some(if !path.starts_with(&folder) {
        Err(format!("script path resolves outside {}", folder.display()))
    } else if !path.exists() {
        Err(format!("script not found: {}", path.display()))
    } else if !path.is_file() {
        Err(format!("script path is not a file: {}", path.display()))
    } else {
        Ok(path)
    })
}

/// The path without links and without `..`. The last parts of it do not have to exist.
fn real_path(path: &Path) -> PathBuf {
    let mut real = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => {
                real.pop();
            }
            Component::CurDir => {}
            part => {
                real.push(part);
                if let Ok(target) = fs::canonicalize(&real) {
                    real = target;
                }
            }
        }
    }
    real
}
