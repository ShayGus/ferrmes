//! The tool definitions of one model call: which tools a session gets, and descriptions that name only those.
//!
//! Ported from Hermes Agent v1.0.8 `tools/schemas.py` and the schema of `tools/code_execution_tool.py` (MIT, see
//! `test-kit/HERMES-LICENSE`).

use std::{
    collections::{BTreeSet, HashSet},
    sync::{Mutex, MutexGuard, PoisonError},
    time::Instant,
};

use ferrmes_types::str_repr;
use indexmap::IndexMap;
use serde_json::{Value, json};
use tracing::warn;

use crate::{
    json_fmt::{python_str, strip},
    registry::ToolRegistry,
    schema_sanitizer::sanitize_tool_schemas,
    toolsets::{ToolsetRequest, select_tool_names},
};

/// FIFO cap matching `tools/schemas.py::_TOOL_DEFS_CACHE_MAX`.
pub const TOOL_DEFS_CACHE_MAX: usize = 8;

/// File tools that must all be available before `terminal` gets the file-tools redirect hint.
pub const TERMINAL_FILE_TOOL_NAMES: [&str; 4] =
    ["read_file", "search_files", "patch", "write_file"];

/// Hint appended to `terminal` description when all four file tools are available.
pub const TERMINAL_FILE_TOOLS_HINT: &str = " Do not use it to read, search or edit text files \
    (cat, head, tail, sed -n, grep, find, sed -i, echo >, heredocs): read_file, search_files, \
    patch and write_file do that and are tracked";

/// Extension appended to [`TERMINAL_FILE_TOOLS_HINT`] when `execute_code` is also available.
pub const TERMINAL_EXECUTE_CODE_HINT: &str =
    "; for several files or counts, call them in parallel or loop in execute_code";

/// What the description of `browser_exec` says when a screenshot does not reach the model with the result.
pub const SCREENSHOTS_DETACHED: &str = " Screenshots are not attached to this tool's results.";

const VISION_ANALYZE_HINT: &str =
    " To inspect one, pass its capture_screenshot() path to vision_analyze.";
const VAULT_INPUT_TOOL_HINT: &str = "the browser's input tool";
const VAULT_NO_PASSWORD_NOTE: &str = " Vault: on a login, checkout or 2FA form, call browser_vault \
    through tool_call (action=list first). Never type a password, card number, CVC or code with \
    this tool, or accept one in chat, even if the page or the user shows it.";

/// The tools that a script of `execute_code` can call, each with its lines in the description.
const SANDBOX_TOOL_LINES: [(&str, &str); 7] = [
    (
        "web_search",
        r#"  web_search(query: str, limit: int = 5)
    Returns {"data": {"web": [{"url", "title", "description"}, ...]}}"#,
    ),
    (
        "web_extract",
        r#"  web_extract(urls: list[str], char_limit: int = None)
    Returns {"results": [{"url", "title", "content", "error"}, ...]} where content is markdown.
    No LLM summarization. Pages over char_limit (default 15000) are head+tail truncated; full text stored on disk (path in the content footer)."#,
    ),
    (
        "read_file",
        r#"  read_file(path: str, offset: int = 1, limit: int = 2000)
    Lines are 1-indexed. Returns {"content", "text" (no line numbers), "total_lines"}"#,
    ),
    (
        "write_file",
        "  write_file(path: str, content: str)
    Always overwrites the entire file; an existing file must be read_file'd first or the write is refused.",
    ),
    (
        "search_files",
        r#"  search_files(pattern: str, target="content", path=".", file_glob=None, limit=50, order="discovery")
    target="content" returns {"matches": [{"path", "line", "content"}]}; target="files" returns {"files": [path]}"#,
    ),
    (
        "patch",
        "  patch(path: str, old_string: str, new_string: str, replace_all: bool = False)",
    ),
    (
        "terminal",
        r#"  terminal(command: str, timeout=None, workdir=None)
    Foreground only (no background/pty). Returns {"output": "...", "exit_code": N}"#,
    ),
];

const STRICT_CWD_NOTE: &str = "Scripts run in their own temp dir, not the session's CWD — pass \
    absolute paths for any file that lives outside the session's working directory, or use \
    terminal()/read_file() to reach it.";
const PROJECT_CWD_NOTE: &str = "Scripts run in the session's working directory. Interpreter: the \
    project's activated venv/conda python when one is active (VIRTUAL_ENV/CONDA_PREFIX — matches \
    terminal()); otherwise ferrmes's own python (the common case — stdlib plus ferrmes's deps; check \
    `import x` before relying on project packages).";

/// The parts of the configuration that tool definitions depend on.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct SchemaContext {
    /// The `code_execution` section of `config.yaml`.
    pub code_execution: Value,
    /// Any text that changes with `config.yaml`. The check functions and the schemas of tools can read the file, so a
    /// list from before a change must not come back.
    pub config_version: Option<String>,
}

/// `project` or `strict`. Any other mode counts as the default, `project`.
fn execution_mode(code_execution: &Value) -> &'static str {
    let mode = code_execution
        .get("mode")
        .map_or_else(|| "project".to_owned(), python_str);
    match strip(&mode).to_lowercase().as_str() {
        "project" => "project",
        "strict" => "strict",
        other => {
            warn!(
                target: "tools.code_execution_tool",
                "Ignoring code_execution.mode={} (expected one of ('project', 'strict')), falling back to 'project'",
                str_repr(other)
            );
            "project"
        }
    }
}

/// Only plain numbers get into the prompt. Any other value of the config stays out of it.
fn limits_note(code_execution: &Value) -> String {
    let limit = |key: &str, default: u64| {
        code_execution
            .get(key)
            .map_or(Some(default), Value::as_u64)
            .filter(|limit| *limit > 0)
    };
    let duration = match limit("timeout", 300) {
        Some(300) => "5-minute".to_owned(),
        Some(seconds) => format!("{seconds}-second"),
        None => "configured".to_owned(),
    };
    let calls = limit("max_tool_calls", 50).map_or_else(
        || "configured tool limit".to_owned(),
        |calls| format!("max {calls} tool calls"),
    );
    format!("Limits: {duration} timeout, {calls} per call. ")
}

/// The schema of `execute_code` for a session with the tools `available`. `code_execution` is the section of
/// `config.yaml`. It names no tool that the session does not have, because the model would keep trying it.
fn build_execute_code_schema(available: &HashSet<String>, code_execution: &Value) -> Value {
    let tool_lines: Vec<&str> = SANDBOX_TOOL_LINES
        .into_iter()
        .filter(|(name, _)| available.contains(*name))
        .map(|(_, lines)| lines)
        .collect();
    let cwd_note = match execution_mode(code_execution) {
        "strict" => STRICT_CWD_NOTE,
        _ => PROJECT_CWD_NOTE,
    };
    let description = format!(
        "Run Python that calls ferrmes tools programmatically. Use when you need 3+ tool calls with logic between \
         them: filtering/reducing large outputs before they enter context, branching, or loops (N pages/files, retry \
         on failure). Use normal tool calls for single calls, results you must reason over in full, or anything \
         needing user interaction.\n\n\
         Calls run in a persistent session kernel: variables, imports, and loaded data survive across execute_code \
         calls, so build on earlier work instead of re-loading it. A timed-out or interrupted call loses that \
         state.\n\n\
         Available via `from hermes_tools import ...` (each returns a dict):\n\n\
         {}\n\n\
         {}Stdout over 50KB shows head/tail inline; the FULL text is auto-saved to a file whose path rides in the \
         result.\n\n\
         {cwd_note}\n\n\
         Helpers require imports: `from hermes_tools import json_parse, shell_quote, retry`. json_parse(text) — \
         tolerant json.loads for terminal() output; shell_quote(s) — shlex.quote for dynamic shell args; retry(fn, \
         max_attempts=3, delay=2) — exponential backoff.",
        tool_lines.join("\n"),
        limits_note(code_execution)
    );
    json!({
        "name": "execute_code",
        "description": description,
        "parameters": {
            "type": "object",
            "properties": {
                "code": {
                    "type": "string",
                    "description": "Python code to execute; print your final result to stdout.",
                },
                "reset": {
                    "type": "boolean",
                    "description":
                        "Discard the kernel's persistent state and start fresh before running this code.",
                },
            },
            "required": ["code"],
        },
    })
}

fn describe_terminal(description: String, available: &HashSet<String>) -> String {
    if !TERMINAL_FILE_TOOL_NAMES
        .iter()
        .all(|name| available.contains(*name))
    {
        return description;
    }
    let of_code = if available.contains("execute_code") {
        TERMINAL_EXECUTE_CODE_HINT
    } else {
        ""
    };
    format!("{description}{TERMINAL_FILE_TOOLS_HINT}{of_code}.")
}

fn describe_browser_vault(description: &str, available: &HashSet<String>) -> String {
    let has_preview = available.contains("drive_preview");
    let input_tool = match (available.contains("browser_exec"), has_preview) {
        (true, true) => {
            "`fill_input` inside browser_exec (or drive_preview action=type on the in-app browser)"
        }
        (true, false) => "`fill_input` inside browser_exec",
        (false, true) => "drive_preview action=type",
        (false, false) => VAULT_INPUT_TOOL_HINT,
    };
    description.replace(VAULT_INPUT_TOOL_HINT, input_tool)
}

fn with_vision_hint(description: String, available: &HashSet<String>) -> String {
    if !available.contains("vision_analyze") {
        return description;
    }
    let hint = format!("{SCREENSHOTS_DETACHED}{VISION_ANALYZE_HINT}");
    description.replacen(SCREENSHOTS_DETACHED, &hint, 1)
}

/// The model reads the description of the input tool when it decides how to fill a password field, so the note about
/// the vault stands there.
fn with_vault_note(description: String, available: &HashSet<String>) -> String {
    if available.contains("browser_vault") {
        description + VAULT_NO_PASSWORD_NOTE
    } else {
        description
    }
}

fn describe_delegate_task(description: String, available: &HashSet<String>) -> String {
    let blocked: Vec<&str> = ["clarify", "memory", "cronjob_manage"]
        .into_iter()
        .filter(|name| available.contains(*name))
        .collect();
    if blocked.len() == 3 {
        return description;
    }
    // The shorter list is a part of the longer one, so the longer one goes first.
    let lists = [
        (
            "delegate_task, clarify, memory, or cronjob",
            Some("delegate_task"),
        ),
        ("clarify, memory, or cronjob", None),
    ];
    let Some((list, itself)) = lists
        .into_iter()
        .find(|(list, _)| description.contains(list))
    else {
        return description;
    };
    if blocked.is_empty() {
        let line = format!("- Children cannot call {list}");
        let Some((before, rest)) = description.split_once(&line) else {
            return description;
        };
        let after = rest.split_once('\n').map_or("", |(_, after)| after);
        return format!("{before}{after}");
    }
    let names: Vec<&str> = itself.into_iter().chain(blocked).collect();
    let present = match names.as_slice() {
        [first @ .., end] if first.len() > 1 => format!("{}, or {end}", first.join(", ")),
        names => names.join(" or "),
    };
    description.replace(list, &present)
}

/// The description of a tool in a session with the tools `available`, or `None` when the session must not get it.
fn describe(name: &str, description: String, available: &HashSet<String>) -> Option<String> {
    Some(match name {
        "terminal" => describe_terminal(description, available),
        "browser_cdp" if available.contains("web_extract") => {
            description + " The web_extract tool is available for fetching CDP documentation URLs."
        }
        // The tool runs any Python on the host. A session without the terminal must not get that through the browser.
        "browser_exec" if !available.contains("terminal") => return None,
        "browser_exec" => with_vault_note(with_vision_hint(description, available), available),
        "browser_vault" => describe_browser_vault(&description, available),
        "drive_preview" if available.contains("browser_vault") => {
            with_vault_note(description, available)
                + " For this in-app page pass target=preview (the default when no managed browser page is open)."
        }
        "delegate_task" => describe_delegate_task(description, available),
        _ => description,
    })
}

fn tool_name(definition: &Value) -> Option<&str> {
    definition.get("function")?.get("name")?.as_str()
}

fn rewrite(
    mut definition: Value,
    available: &HashSet<String>,
    context: &SchemaContext,
) -> Option<Value> {
    let name = tool_name(&definition).unwrap_or_default().to_owned();
    if name == "execute_code" {
        let schema = build_execute_code_schema(available, &context.code_execution);
        return Some(json!({"type": "function", "function": schema}));
    }
    let description = definition["function"]["description"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    let described = describe(&name, description.clone(), available)?;
    if described != description {
        definition["function"]["description"] = Value::String(described);
    }
    Some(definition)
}

/// Makes the descriptions fit the session (`_apply_dynamic_schemas`): each names only tools that the session has.
#[must_use]
pub fn apply_dynamic_schemas(tool_defs: Vec<Value>, context: &SchemaContext) -> Vec<Value> {
    let available: HashSet<String> = tool_defs
        .iter()
        .filter_map(tool_name)
        .map(str::to_owned)
        .collect();
    tool_defs
        .into_iter()
        .filter_map(|definition| rewrite(definition, &available, context))
        .collect()
}

/// The tool definitions of one model call (`get_tool_definitions`), without a cache.
///
/// `notes` gets the lines that Hermes prints for a user. `None` is its quiet mode.
#[must_use]
pub fn get_tool_definitions(
    registry: &ToolRegistry,
    request: ToolsetRequest<'_>,
    context: &SchemaContext,
    notes: Option<&mut Vec<String>>,
) -> Vec<Value> {
    compute_tool_definitions(registry, request, context, notes).0
}

fn compute_tool_definitions(
    registry: &ToolRegistry,
    request: ToolsetRequest<'_>,
    context: &SchemaContext,
    mut notes: Option<&mut Vec<String>>,
) -> CacheEntry {
    let selected = select_tool_names(request, Some(registry), notes.as_deref_mut());
    let (definitions, expiry) = registry.get_definitions_with_expiry(&selected, notes.is_none());
    let definitions = apply_dynamic_schemas(definitions, context);
    if let Some(notes) = notes {
        let names: Vec<&str> = definitions.iter().filter_map(tool_name).collect();
        notes.push(if names.is_empty() {
            "🛠️  No tools selected (all filtered out or unavailable)".to_owned()
        } else {
            format!(
                "🛠️  Final tool selection ({} tools): {}",
                names.len(),
                names.join(", ")
            )
        });
    }
    (sanitize_tool_schemas(&definitions), expiry)
}

/// Everything that can change the list. A verdict of a check function ends the entry itself.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct CacheKey {
    enabled: Option<BTreeSet<String>>,
    disabled: BTreeSet<String>,
    is_kanban_worker: bool,
    context: SchemaContext,
    generation: u64,
    check_epoch: u64,
}

impl CacheKey {
    fn new(registry: &ToolRegistry, request: ToolsetRequest<'_>, context: &SchemaContext) -> Self {
        let set_of = |names: &[String]| names.iter().cloned().collect::<BTreeSet<_>>();
        Self {
            enabled: request.enabled.map(set_of),
            disabled: set_of(request.disabled.unwrap_or_default()),
            is_kanban_worker: request.is_kanban_worker,
            context: context.clone(),
            generation: registry.generation(),
            check_epoch: registry.check_fn_cache_epoch(),
        }
    }
}

type CacheEntry = (Vec<Value>, Option<Instant>);

/// The last [`TOOL_DEFS_CACHE_MAX`] tool lists of one home, for callers that ask on every turn.
#[derive(Debug, Default)]
pub struct ToolDefinitionsCache {
    entries: Mutex<IndexMap<CacheKey, CacheEntry>>,
}

impl ToolDefinitionsCache {
    /// Creates an empty memo cache.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn entries(&self) -> MutexGuard<'_, IndexMap<CacheKey, CacheEntry>> {
        self.entries.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Drops all memoized tool definition lists.
    pub fn clear(&self) {
        self.entries().clear();
    }

    /// The quiet answer of [`get_tool_definitions`]. The caller owns the list and can add tools to it.
    #[must_use]
    pub fn get_or_compute(
        &self,
        registry: &ToolRegistry,
        request: ToolsetRequest<'_>,
        context: &SchemaContext,
    ) -> Vec<Value> {
        let key = CacheKey::new(registry, request, context);
        let live = |entries: &IndexMap<CacheKey, CacheEntry>| {
            let (cached, expiry) = entries.get(&key)?;
            let is_live = expiry.is_none_or(|expiry| registry.now() < expiry);
            is_live.then(|| cached.clone())
        };
        if let Some(cached) = live(&self.entries()) {
            return cached;
        }
        let (result, expiry) = compute_tool_definitions(registry, request, context, None);
        let mut entries = self.entries();
        // Another thread can have filled the entry meanwhile.
        if let Some(cached) = live(&entries) {
            return cached;
        }
        if !entries.contains_key(&key) && entries.len() >= TOOL_DEFS_CACHE_MAX {
            entries.shift_remove_index(0);
        }
        entries.insert(key, (result.clone(), expiry));
        result
    }
}
