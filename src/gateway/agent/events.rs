//! What the clients of a chat see of its tools.
//!
//! Hermes: `_tool_lifecycle_payload` in `gateway/run_turn_progress.py` and `gateway/local_viewer_events.py`.

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use ferrmes_file_tools::FileTools;
use ferrmes_tools::{
    BoxFuture, ToolContext, ToolEventSink, ToolLifecycleEvent, ToolOutput,
    display::{
        DiffColors, EditFolders, EditSnapshot, bounded_args, bounded_result, build_tool_preview,
        inline_diff,
    },
};
use serde_json::{Map, Value};
use tokio::task::spawn_blocking;

use crate::gateway::{
    session::Session,
    wire::{ToolEnd, ToolStart},
};

/// The longest text that says what a call does, in characters.
const LONGEST_PREVIEW: usize = 80;

/// Sends the events of the tools of one turn to the clients of its chat.
pub(super) struct ToolEvents {
    session: Arc<Session>,
    /// The chat of the turn. Its own events go nowhere.
    context: ToolContext,
    files: FileTools,
    /// The files that the calls of now will change, by the ids of the calls.
    edits: Mutex<HashMap<String, EditSnapshot>>,
}

impl ToolEvents {
    pub(super) fn new(session: Arc<Session>, context: ToolContext, files: FileTools) -> Self {
        Self {
            session,
            context,
            files,
            edits: Mutex::default(),
        }
    }

    fn edits(&self) -> MutexGuard<'_, HashMap<String, EditSnapshot>> {
        self.edits.lock().unwrap_or_else(PoisonError::into_inner)
    }

    async fn begin(&self, id: String, name: String, args: Map<String, Value>) {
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
        let context = self.in_few_words(&name, &args);
        let args = bounded_args(&args);
        let event = start(&id, &name, &context, &args);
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
        let context = self.in_few_words(&name, &args);
        let (args, result) = (bounded_args(&args), bounded_result(&result, is_error));
        let event = ToolEnd {
            call: start(&id, &name, &context, &args),
            is_error,
            result: &result,
            duration_s: seconds,
            inline_diff: diff.as_deref(),
            image_path: None,
        };
        self.session.tell_of_tool("tool.complete", &event);
    }

    fn in_few_words(&self, name: &str, args: &Map<String, Value>) -> String {
        build_tool_preview(name, args, LONGEST_PREVIEW, &self.context).unwrap_or_default()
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
                    ..
                } => self.begin(tool_id, name, to_map(args)).await,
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
