//! The arguments of a call.
//!
//! The checks and their texts are the ones of `_handle_terminal` in `tools/terminal_tool.py` of Hermes Agent v1.0.8
//! (MIT, see `test-kit/HERMES-LICENSE`).

use ferrmes_tools::ToolContext;
use serde_json::{Value, json};

/// The schema that the model reads.
pub(crate) fn schema(max_foreground: i64) -> Value {
    let timeout = format!(
        "Max seconds (default 180, foreground max {max_foreground}). Finishing early returns at once, so set it \
         generously. Above {max_foreground}s the command runs as a tracked background process with \
         notify_on_complete=true (the result says so; do not re-run it)."
    );
    json!({
        "name": "terminal",
        "description": "Run shell commands on the OS/shell/backend named in your environment section. The cwd and env \
            persist between calls: activate a virtualenv or export once. Output is truncated, full text saved to a \
            file; never pipe through head/tail just to shorten output.\n\nForeground (default) returns when done; to \
            wait a fixed time, sleep in the foreground, never a background or polling loop. Health-check background \
            servers separately; use process_manage for jobs. Trust the result's \"cwd\" after a cd.",
        "parameters": {
            "type": "object",
            "properties": {
                "command": {"type": "string"},
                "background": {
                    "type": "boolean",
                    "description": "Only for commands that must keep running after this call returns; returns a \
                        session_id.",
                    "default": false
                },
                "timeout": {"type": "integer", "description": timeout, "minimum": 1},
                "workdir": {
                    "type": "string",
                    "description": "Absolute working directory for this command only."
                },
                "pty": {
                    "type": "boolean",
                    "description": "With background=true: pseudo-terminal for interactive CLIs (REPLs, coding \
                        agents); drive it with process_manage write/submit. Local backend only.",
                    "default": false
                },
                "notify": {
                    "description": "With background=true. true: one notification on exit; use it for anything that \
                        ends (builds, tests, deploys), or the job runs silently. ['pattern', ...]: notify when a \
                        line matches, only for one-shot readiness on processes that never exit; rate-limited. Omit \
                        for servers/daemons.",
                    "anyOf": [
                        {"type": "boolean"},
                        {"type": "array", "items": {"type": "string"}}
                    ]
                },
                "heartbeat": {
                    "type": "integer",
                    "minimum": 0,
                    "default": 0,
                    "description": "With background=true: also notify every N seconds (min 60) with new output; \
                        quiet ticks are skipped. For bounded jobs you must react to mid-run, never servers. Implies \
                        notify=true; 0 = off."
                },
                "persist_on_release": {
                    "type": "boolean",
                    "default": false,
                    "description": "With background=true: survive session end, /new, compression and other cleanup \
                        (not host exit). Only for jobs the user explicitly wants to outlive the conversation."
                }
            },
            "required": ["command"]
        }
    })
}

/// A checked call.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Request {
    /// This and the next two can still have a wrong type.
    pub(crate) command: Value,
    pub(crate) timeout: Option<Value>,
    pub(crate) workdir: Option<Value>,
    /// Nothing for a command that the call waits for.
    pub(crate) background: Option<Background>,
}

/// What the model wants from a program in the background.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Background {
    pub(crate) wants_terminal: bool,
    pub(crate) wants_notice: Notice,
    pub(crate) has_heartbeat: bool,
    pub(crate) persists: bool,
}

/// When the chat wants to hear from the program.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Notice {
    #[default]
    Never,
    AtEnd,
    AtPattern,
}

/// The truth of a value in Python. Models also send texts and numbers for a yes.
pub(crate) fn is_true(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(value)) => *value,
        Some(Value::Number(number)) => number.as_f64() != Some(0.0),
        Some(Value::String(text)) => !text.is_empty(),
        Some(Value::Array(list)) => !list.is_empty(),
        Some(Value::Object(fields)) => !fields.is_empty(),
    }
}

impl Request {
    /// Reads the arguments. The error is the text for the model.
    pub(crate) fn read(args: &Value) -> Result<Self, &'static str> {
        let get = |name: &str| args.get(name);
        if get("command").is_none() && get("code").is_some() {
            return Err(
                "terminal received a 'code' parameter, but it requires a shell command in 'command'. \
                 Use execute_code(code=...) for Python; for shell, retry as terminal(command=...).",
            );
        }
        let heartbeat = get("heartbeat").filter(|value| is_true(Some(value)));
        let is_count = |value: &Value| value.is_u64();
        if !heartbeat.is_none_or(is_count) {
            return Err(
                "heartbeat must be a whole number of seconds (0 disables; positive values are clamped to min 60).",
            );
        }
        let background = if is_true(get("background")) {
            Some(Background {
                wants_terminal: is_true(get("pty")),
                wants_notice: if heartbeat.is_some() {
                    // The heartbeat comes on the way of the notice at the end.
                    Notice::read(args)?;
                    Notice::AtEnd
                } else {
                    Notice::read(args)?
                },
                has_heartbeat: heartbeat.is_some(),
                persists: is_true(get("persist_on_release")),
            })
        } else {
            refuse_background_only(args)?;
            Notice::read(args)?;
            None
        };
        Ok(Self {
            command: get("command").cloned().unwrap_or_default(),
            timeout: get("timeout").filter(|value| !value.is_null()).cloned(),
            workdir: get("workdir").filter(|value| is_true(Some(value))).cloned(),
            background,
        })
    }

    /// The same call with the command and the folder as the model wrote them, in the form of
    /// [`ferrmes_types::python_text`].
    pub(crate) fn with_exact_texts(self, ctx: &ToolContext) -> Self {
        Self {
            command: ctx.python_arg("command", &self.command),
            workdir: self
                .workdir
                .map(|folder| ctx.python_arg("workdir", &folder)),
            ..self
        }
    }
}

/// The arguments that have a meaning only for a program in the background. A heartbeat is none of them, because some
/// providers send it with each call.
fn refuse_background_only(args: &Value) -> Result<(), &'static str> {
    let has = |name: &str| is_true(args.get(name));
    if has("notify") || has("watch_patterns") || has("notify_on_complete") {
        return Err(
            "notify only applies to background commands (foreground results return directly). \
             Either drop it, or run as terminal(command=..., background=true, notify=...).",
        );
    }
    if has("pty") {
        return Err(
            "pty requires background=true (a PTY session is interacted with via \
             process_manage(action='write'/'submit'), which needs a tracked background process). \
             Retry as terminal(command=..., background=true, pty=true).",
        );
    }
    if has("persist_on_release") {
        return Err(
            "persist_on_release only applies to background commands (a foreground process is awaited inline and has \
             nothing to persist). Retry as terminal(command=..., background=true, persist_on_release=true).",
        );
    }
    Ok(())
}

impl Notice {
    /// `notify` wins over the two older arguments for the same thing.
    fn read(args: &Value) -> Result<Self, &'static str> {
        let (at_end, at_pattern) = match args.get("notify") {
            None | Some(Value::Null) => (
                is_true(args.get("notify_on_complete")),
                is_true(args.get("watch_patterns")),
            ),
            Some(Value::Bool(at_end)) => (*at_end, false),
            Some(Value::Array(patterns)) => (false, !patterns.is_empty()),
            Some(_) => {
                return Err(
                    "notify must be true/false (notify on exit) or a list of strings (notify on output pattern match).",
                );
            }
        };
        Ok(match (at_end, at_pattern) {
            // Both together would tell the same end twice.
            (true, _) => Self::AtEnd,
            (false, true) => Self::AtPattern,
            (false, false) => Self::Never,
        })
    }
}
