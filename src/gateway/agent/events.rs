//! What the clients of a chat see of its tools.
//!
//! Hermes: `_tool_lifecycle_payload` in `gateway/run_turn_progress.py` and `gateway/local_viewer_events.py`.

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Instant,
};

use ferrmes_file_tools::FileTools;
use ferrmes_tools::{
    BoxFuture, ToolContext, ToolEventSink, ToolLifecycleEvent, ToolOutput,
    display::{
        DiffColors, EditFolders, EditSnapshot, bounded_args, bounded_result, build_tool_preview,
        inline_diff,
    },
    json_fmt::python_json,
    results::detect_tool_failure,
};
use ferrmes_types::JsonObject;
use serde_json::{Map, Value, json};
use tokio::task::spawn_blocking;

use crate::gateway::{
    session::{Observed, Session, ToolCall},
    wire::{ToolEnd, ToolStart},
};

/// The longest text that says what a call does, in characters.
const LONGEST_PREVIEW: usize = 80;

/// Sends the events of the tools of one turn to the clients of its chat.
pub(in crate::gateway) struct ToolEvents {
    session: Arc<Session>,
    /// The chat of the turn. Its own events go nowhere.
    context: ToolContext,
    files: FileTools,
    /// The files that the calls of now will change, by the ids of the calls.
    edits: Mutex<HashMap<String, EditSnapshot>>,
    running: Mutex<Running>,
}

/// The calls that run now.
#[derive(Default)]
struct Running {
    calls: Vec<Call>,
    /// When the first of them began. Calls that overlap count together.
    since: Option<Instant>,
    is_group: bool,
}

struct Call {
    id: String,
    tool: String,
    /// The arguments as the model wrote them.
    exact_args: Option<Arc<JsonObject>>,
}

impl ToolEvents {
    pub(super) fn new(session: Arc<Session>, context: ToolContext, files: FileTools) -> Self {
        Self {
            session,
            context,
            files,
            edits: Mutex::default(),
            running: Mutex::default(),
        }
    }

    fn running(&self) -> MutexGuard<'_, Running> {
        self.running.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What the tools do now, for a person who looks at the list of the chats. The texts are from Hermes (MIT, see
    /// test-kit/HERMES-LICENSE).
    ///
    /// Hermes: the heartbeats in `agent/tool_executor.py`.
    pub(in crate::gateway) fn doing(&self) -> Option<String> {
        const MOST_NAMES: usize = 3;
        let running = self.running();
        let seconds = running.since?.elapsed().as_secs();
        let names: Vec<_> = running.calls.iter().map(|call| &*call.tool).collect();
        Some(if running.is_group {
            let first = &names[..names.len().min(MOST_NAMES)];
            format!(
                "concurrent tools running ({seconds}s, {} remaining: {})",
                names.len(),
                first.join(", ")
            )
        } else {
            format!("sequential tool running ({seconds}s): {}", names.concat())
        })
    }

    fn edits(&self) -> MutexGuard<'_, HashMap<String, EditSnapshot>> {
        self.edits.lock().unwrap_or_else(PoisonError::into_inner)
    }

    async fn begin(
        &self,
        id: String,
        name: String,
        args: Map<String, Value>,
        exact_args: Option<Arc<JsonObject>>,
    ) {
        self.session.does(|| format!("executing tool: {name}"));
        {
            let mut running = self.running();
            running.calls.push(Call {
                id: id.clone(),
                tool: name.clone(),
                exact_args: exact_args.clone(),
            });
            running.since.get_or_insert_with(Instant::now);
            running.is_group |= running.calls.len() > 1;
        }
        if !matches!(&*name, "read_file" | "search_files") {
            self.files.other_tool_ran(self.context.effective_task_id());
        }
        let (files, context) = (self.files.clone(), self.context.clone());
        let look = move || {
            let home = files.home(&context.hermes_home);
            let folders = EditFolders {
                chat: &context.cwd.get(),
                home: &home,
                process: &std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/")),
            };
            let edit = EditSnapshot::capture(&name, &args, folders);
            (name, args, edit)
        };
        let Ok((name, args, edit)) = spawn_blocking(look).await else {
            return;
        };
        if let Some(edit) = edit {
            self.edits().insert(id.clone(), edit);
        }
        let context = self.in_few_words(&name, &args, exact_args.clone());
        self.session.observe(|| Observed::ToolStarted {
            call: ToolCall {
                id: id.clone(),
                tool: name.clone(),
                args: Arc::new(args.clone()),
                exact_args,
            },
            preview: Some(context.clone()).filter(|preview| !preview.is_empty()),
        });
        let args = bounded_args(&args);
        let event = start(&id, &name, &context, &args);
        self.session.note_tool(&id, Some(&name));
        self.session.tell_of_tool("tool.start", &event);
    }

    async fn end(
        &self,
        id: String,
        name: String,
        args: Map<String, Value>,
        (result, is_error): (ToolOutput, bool),
        seconds: f64,
    ) {
        let exact_args = {
            let mut running = self.running();
            let place = running.calls.iter().position(|call| call.id == id);
            let call = place.map(|place| running.calls.remove(place));
            if running.calls.is_empty() {
                *running = Running::default();
            }
            call.and_then(|call| call.exact_args)
        };
        let failure = if is_error { " (error)" } else { "" };
        self.session
            .does(|| format!("tool completed: {name} ({seconds:.1}s){failure}"));
        // Hermes judges the text for its clients again. With a warning about a loop at its end, it is no JSON, so the
        // failure of a command does not show there.
        let is_error = detect_tool_failure(&name, &result).0;
        self.session.observe(|| Observed::ToolEnded {
            call: ToolCall {
                id: id.clone(),
                tool: name.clone(),
                args: Arc::new(args.clone()),
                exact_args: exact_args.clone(),
            },
            result: text_of(&result),
            is_error,
        });
        let edit = self.edits().remove(&id);
        let compare = move || {
            let text = result.as_text();
            let diff = text
                .and_then(|text| inline_diff(&name, text, edit.as_ref(), &DiffColors::default()));
            (name, result, diff)
        };
        let Ok((name, result, diff)) = spawn_blocking(compare).await else {
            return;
        };
        let context = self.in_few_words(&name, &args, exact_args);
        let (args, result) = (bounded_args(&args), bounded_result(&result, is_error));
        let event = ToolEnd {
            call: start(&id, &name, &context, &args),
            is_error,
            result: &result,
            duration_s: seconds,
            inline_diff: diff.as_deref(),
            image_path: None,
        };
        self.session.note_tool(&id, None);
        self.session.tell_of_tool("tool.complete", &event);
    }

    fn in_few_words(
        &self,
        name: &str,
        args: &Map<String, Value>,
        exact_args: Option<Arc<JsonObject>>,
    ) -> String {
        let context = ToolContext {
            exact_args,
            ..self.context.clone()
        };
        // A chat app has a length of its own in the settings, and no client gets the events of its chats.
        let longest = if self.session.is_of_a_chat_app() {
            0
        } else {
            LONGEST_PREVIEW
        };
        build_tool_preview(name, args, longest, &context).unwrap_or_default()
    }
}

fn start<'a>(
    id: &'a str,
    name: &'a str,
    context: &'a str,
    args: &'a Map<String, Value>,
) -> ToolStart<'a> {
    ToolStart {
        tool_id: id,
        name,
        context,
        tool_call_id: id,
        tool_name: name,
        args,
    }
}

/// The result as a text. Hermes gives a result with pictures as the JSON of its parts.
fn text_of(result: &ToolOutput) -> Arc<str> {
    match result {
        ToolOutput::Text(text) => text.as_str().into(),
        ToolOutput::Multimodal {
            content,
            text_summary,
        } => python_json(&json!({
            "_multimodal": true, "content": content, "text_summary": text_summary,
        }))
        .into(),
    }
}

fn to_map(args: Value) -> Map<String, Value> {
    match args {
        Value::Object(args) => args,
        _ => Map::new(),
    }
}

impl ToolEventSink for ToolEvents {
    fn emit(&self, event: ToolLifecycleEvent) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            match event {
                ToolLifecycleEvent::Started {
                    tool_id,
                    name,
                    args,
                    exact_args,
                    ..
                } => self.begin(tool_id, name, to_map(args), exact_args).await,
                ToolLifecycleEvent::Completed {
                    tool_id,
                    name,
                    args,
                    duration_s,
                    result,
                    is_error,
                    ..
                } => {
                    let result = (result, is_error);
                    self.end(tool_id, name, to_map(args), result, duration_s)
                        .await;
                }
                // The stream of the model already told of the call. Hermes shows the other two only in its own window.
                ToolLifecycleEvent::Generating { .. }
                | ToolLifecycleEvent::Progress { .. }
                | ToolLifecycleEvent::OutputRisk { .. } => {}
            }
        })
    }

    fn print(&self, line: String) {
        self.session.print(&line);
    }
}
