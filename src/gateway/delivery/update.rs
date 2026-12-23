//! The messages while `hermes update` runs: its lines, its questions, and how it ended. It is all of
//! `gateway/run_notifications_update.py` of Hermes.
//!
//! The update runs in another program. The two programs talk over files in the home of Hermes.

use std::{fs, path::Path, time::UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::{
    Result, caught,
    objects::{shown, translated},
    python_text::strip,
    restart::{read_json, read_text, remove},
    values::is_true,
};
use crate::gateway::rules::{
    Call, HermesError, Rule,
    live::Live,
    values::{Dict, HermesPath, Record, Tuple},
};

/// The seconds until the gateway gives up a message for an app that has no connection.
const LONGEST_WAIT: f64 = 3600.0;
/// The seconds until an update counts as dead.
const LONGEST_UPDATE: f64 = 1800.0;
/// The size of one message with lines of the update.
const MOST_LETTERS: usize = 3500;

const TARGET: &str =
    "gateway.run_notifications_update:GatewayUpdateNotificationsMixin._UpdateTarget";
const FIND_ADAPTER: &str = "gateway.run_notifications_update:GatewayUpdateNotificationsMixin._resolve_update_target.\
                            <locals>.<lambda>";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.run_notifications_update:_update_failed_notice",
        &[],
        |call| async {
            let any = Live::name(call, "agent.i18n:t");
            translated(&any, "gateway.update.failed_notice", json!({})).await
        }
    ),
    plain!(
        "gateway.run_notifications_update:_update_output_tail",
        &[],
        |_call, output: String, limit: usize| end_of(&output, limit)
    ),
    plain!(
        "gateway.run_notifications_update:GatewayUpdateNotificationsMixin._UpdatePaths.any_pending",
        &[],
        |call| call.get::<Record<Files>>("self")?.fields.has_update()
    ),
    flow!(
        "gateway.run_notifications_update:GatewayUpdateNotificationsMixin._UpdatePaths.unlink_all",
        &[],
        |call| async { files(call, "self")?.remove_all() }
    ),
    flow!(
        "gateway.run_notifications_update:GatewayUpdateNotificationsMixin._UpdateTarget.adapter",
        &[],
        |call| async { adapter_of(&Live::argument(call, "self")).await }
    ),
    flow!(
        "gateway.run_notifications_update:GatewayUpdateNotificationsMixin._UpdateTarget.send_metadata",
        &[],
        |call| async { metadata_of(&Live::argument(call, "self")).await }
    ),
    flow!(
        "gateway.run_notifications_update:GatewayUpdateNotificationsMixin._UpdateTarget.send",
        &[],
        |call, text: String| async {
            let target = Live::argument(call, "self");
            let metadata = json!({"metadata": metadata_of(&target).await?});
            let chat: Value = target.field("chat_id").await?;
            let adapter = adapter_of(&target).await?;
            adapter.make_named("send", (chat, text), metadata).await
        }
    ),
    flow!(
        "gateway.run_notifications_update:GatewayUpdateNotificationsMixin._schedule_update_notification_watch",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let name = "_update_notification_task";
            if let Some(task) = this.child(name).await?
                && !task.says("done", ()).await?
            {
                return Ok(());
            }
            let asyncio = this.other("gateway.run_notifications_update:asyncio");
            let work = this.make("_watch_update_progress", ()).await?;
            match asyncio.make("create_task", [work]).await {
                Ok(task) => this.set(name, task).await,
                Err(error) if error.is("builtins:RuntimeError") => {
                    tracing::debug!("Skipping update notification watcher: no running event loop");
                    Ok(())
                }
                Err(error) => Err(error),
            }
        }
    ),
    flow!(
        "gateway.run_notifications_update:GatewayUpdateNotificationsMixin._update_paths",
        &[],
        |call| async {
            let files = Files::find(&Live::argument(call, "cls")).await?;
            Ok(Record {
                class:
                    "gateway.run_notifications_update:GatewayUpdateNotificationsMixin._UpdatePaths"
                        .to_owned(),
                fields: files,
            })
        }
    ),
    flow!(
        "gateway.run_notifications_update:GatewayUpdateNotificationsMixin._marker_profile",
        &[],
        |call, data: Dict| async { profile_of(&Live::argument(call, "data"), &data.0).await }
    ),
    flow!(
        "gateway.run_notifications_update:GatewayUpdateNotificationsMixin._marker_bot_profile",
        &[],
        |call, data: Dict| async { bot_of(&Live::argument(call, "cls"), &data.0).await }
    ),
    flow!(
        "gateway.run_notifications_update:GatewayUpdateNotificationsMixin._marker_age_seconds",
        &[],
        |call, data: Dict| async { age_of(&Live::argument(call, "data"), &data.0).await }
    ),
    flow!(
        "gateway.run_notifications_update:GatewayUpdateNotificationsMixin._update_in_flight",
        &[],
        |call| async {
            let this = Live::argument(call, "cls");
            let files = Files::find(&this).await?;
            if files.exit_code.path.exists() {
                return Ok(false);
            }
            for file in [&files.claimed, &files.pending] {
                let Ok(note) = read_text(&file.path).and_then(|text| read_json(&text)) else {
                    continue;
                };
                let age = match &note {
                    Value::Object(note) => age_of(&this, note).await?,
                    _ => None,
                };
                return Ok(age.is_some_and(|age| age < LONGEST_UPDATE));
            }
            Ok(false)
        }
    ),
    flow!(
        "gateway.run_notifications_update:GatewayUpdateNotificationsMixin._resolve_update_target",
        &[],
        |call| async { find_target(&Live::argument(call, "self"), &files(call, "paths")?).await }
    ),
    inner!(FIND_ADAPTER, &[], |call| async {
        let runner = Live::argument(call, "self");
        let of = (
            Live::argument(call, "platform"),
            Live::argument(call, "profile"),
        );
        runner.make("_authorization_adapter", of).await
    }),
    flow!(
        "gateway.run_notifications_update:GatewayUpdateNotificationsMixin._pending_marker_metadata",
        &[],
        |call, data: Dict| async {
            let named = json!({
                "chat_type": data.0.get("chat_type"),
                "reply_to_message_id": data.0.get("message_id"),
                "adapter": Live::argument(call, "adapter"),
            });
            let (platform, chat) = ("platform", "chat_id");
            let to = (
                Live::argument(call, platform),
                Live::argument(call, chat),
                data.0.get("thread_id"),
            );
            let this = Live::argument(call, "self");
            this.make_named("_thread_metadata_for_target", to, named)
                .await
        }
    ),
    flow!(
        "gateway.run_notifications_update:GatewayUpdateNotificationsMixin._watch_update_completion_only",
        &[],
        |call, deadline: f64, poll_interval: f64| async {
            let watch = Watch::of(call, files(call, "paths")?, deadline, poll_interval).await?;
            watch.wait_for_end().await
        }
    ),
    flow!(
        "gateway.run_notifications_update:GatewayUpdateNotificationsMixin._update_exit_code",
        &[],
        |call| async { files(call, "paths")?.result() }
    ),
    plain!(
        "gateway.run_notifications_update:GatewayUpdateNotificationsMixin._read_update_output_since",
        &[],
        |_call, path: HermesPath, offset: usize| {
            let (text, size) = read_after(&path.path, offset);
            Tuple {
                items: (text, size),
            }
        }
    ),
    flow!(
        "gateway.run_notifications_update:GatewayUpdateNotificationsMixin._send_update_output",
        &[],
        |call, text: String| async { send_lines(&Live::argument(call, "target"), &text).await }
    ),
    flow!(
        "gateway.run_notifications_update:GatewayUpdateNotificationsMixin._forward_update_prompt",
        &[],
        |call, prompt_text: Value, default: Value| async {
            let target = Live::argument(call, "target");
            ask(
                &Live::argument(call, "self"),
                &target,
                &prompt_text,
                &default,
            )
            .await
        }
    ),
    flow!(
        "gateway.run_notifications_update:GatewayUpdateNotificationsMixin._clear_update_markers",
        &[],
        |call, session_key: Value| async {
            forget(
                &Live::argument(call, "self"),
                &files(call, "paths")?,
                &session_key,
            )
            .await
        }
    ),
    flow!(
        "gateway.run_notifications_update:GatewayUpdateNotificationsMixin._watch_update_progress",
        &[],
        |call, poll_interval: f64, stream_interval: f64, timeout: f64| async {
            let files = Files::find(&Live::argument(call, "self")).await?;
            let watch = Watch::of(call, files, 0.0, poll_interval).await?;
            Box::pin(watch.run(stream_interval, timeout)).await
        }
    ),
    flow!(
        "gateway.run_notifications_update:GatewayUpdateNotificationsMixin._send_update_notification",
        &[],
        |call| async { say_end(&Live::argument(call, "self")).await }
    ),
];

/// The end of a long text.
fn end_of(text: &str, most: usize) -> String {
    let size = super::python_text::len(text);
    if size <= most {
        return text.to_owned();
    }
    let start = super::python_text::after_letters(text, size - most);
    format!("…{}", &text[start..])
}

/// The files that the update and the gateway share.
#[derive(Clone, Debug, Deserialize, Serialize)]
struct Files {
    pending: HermesPath,
    claimed: HermesPath,
    output: HermesPath,
    exit_code: HermesPath,
    prompt: HermesPath,
    response: HermesPath,
}

fn files(call: &Call, name: &str) -> Result<Files> {
    let files = call.get::<Record<Files>>(name).map(|files| files.fields);
    files.ok_or_else(|| HermesError::new("builtins:TypeError", "the files of the update are wrong"))
}

impl Files {
    async fn find(any: &Live<'_>) -> Result<Self> {
        let home: HermesPath = any.other("gateway.run:_hermes_home").field("").await?;
        let file = |name| HermesPath {
            path: home.path.join(name),
        };
        Ok(Self {
            pending: file(".update_pending.json"),
            claimed: file(".update_pending.claimed.json"),
            output: file(".update_output.txt"),
            exit_code: file(".update_exit_code"),
            prompt: file(".update_prompt.json"),
            response: file(".update_response"),
        })
    }

    fn has_update(&self) -> bool {
        self.pending.path.exists() || self.claimed.path.exists()
    }

    fn is_done(&self) -> bool {
        self.exit_code.path.exists()
    }

    fn remove_all(&self) -> Result<()> {
        for file in [
            &self.pending,
            &self.claimed,
            &self.output,
            &self.exit_code,
            &self.prompt,
            &self.response,
        ] {
            remove(&file.path)?;
        }
        Ok(())
    }

    /// The number that the update ended with. 0 is good.
    fn result(&self) -> Result<i64> {
        let text = read_text(&self.exit_code.path)?;
        let text = strip(&text);
        let text = if text.is_empty() { "1" } else { text };
        text.parse().map_err(|_| {
            let text = format!("invalid literal for int() with base 10: '{text}'");
            HermesError::new("builtins:ValueError", text)
        })
    }

    /// Writes that the update took too long.
    fn end_as_late(&self) -> Result<()> {
        fs::write(&self.exit_code.path, "124").map_err(|error| HermesError::os(&error))
    }
}

/// The text of a file after this place, and the size of the file. The text can have broken letters.
fn read_after(path: &Path, start: usize) -> (String, usize) {
    let Ok(content) = fs::read(path) else {
        return (String::new(), start);
    };
    let new = content.get(start..).unwrap_or_default();
    (String::from_utf8_lossy(new).into_owned(), content.len())
}

/// The adapter of this moment. The bot can have a new connection since the update started.
async fn adapter_of<'a>(target: &Live<'a>) -> Result<Live<'a>> {
    if let Some(find) = target.child("resolve_adapter").await?
        && let Some(adapter) = find.make("", ()).await?
    {
        return Ok(adapter);
    }
    target.part("pinned_adapter").await
}

async fn metadata_of(target: &Live<'_>) -> Result<Value> {
    let metadata = target.child("metadata").await?;
    let platform = target.child("platform").await?;
    not_from_chat(target, metadata, platform).await
}

/// The address of a message that is not a part of the chat with the agent.
async fn not_from_chat(
    any: &Live<'_>,
    metadata: Option<Live<'_>>,
    platform: Option<Live<'_>>,
) -> Result<Value> {
    let mark = any.other("gateway.run:_non_conversational_metadata");
    let platform = json!({"platform": platform});
    mark.call_named("", [metadata], platform).await
}

fn field<'v>(note: &'v Map<String, Value>, name: &str) -> Option<&'v Value> {
    note.get(name).filter(|value| is_true(value))
}

fn text_field(note: &Map<String, Value>, name: &str) -> String {
    let text = field(note, name).map_or_default(shown);
    strip(&text).to_owned()
}

/// The profile that a note belongs to. `None` is the main one. An old note has it only in the key of its chat.
async fn profile_of(any: &Live<'_>, note: &Map<String, Value>) -> Result<Option<String>> {
    let profile = text_field(note, "profile");
    if !profile.is_empty() {
        return Ok(Some(profile));
    }
    let key = field(note, "session_key").map_or_default(shown);
    let parts: Vec<_> = key.split(':').collect();
    if parts.len() >= 5 && parts[0] == "agent" && !["main", ""].contains(&parts[1]) {
        let name = "gateway.session:profile_from_session_key_namespace";
        return any.function(name, [parts[1]]).await;
    }
    Ok(None)
}

/// The profile of the bot that got the order to update.
async fn bot_of(any: &Live<'_>, note: &Map<String, Value>) -> Result<Option<String>> {
    let bot = text_field(note, "transport_profile");
    if bot.is_empty() {
        return profile_of(any, note).await;
    }
    Ok(Some(bot))
}

/// How many seconds ago the gateway wrote the note. `None` when it does not say it.
async fn age_of(any: &Live<'_>, note: &Map<String, Value>) -> Result<Option<f64>> {
    let time = text_field(note, "timestamp");
    if time.is_empty() {
        return Ok(None);
    }
    let datetime = any.other("gateway.run_notifications_update:datetime");
    let time = match datetime.part_of("fromisoformat", [time]).await {
        Err(error) if error.is("builtins:ValueError") => return Ok(None),
        time => time?,
    };
    let zone = time.child("tzinfo").await?;
    let now = datetime.part_of("now", [zone]).await?;
    let age = now.part_of("__sub__", [time]).await?;
    age.call("total_seconds", ()).await.map(Some)
}

/// The chat that ordered the update.
async fn find_target<'a>(this: &Live<'a>, files: &Files) -> Result<Option<Live<'a>>> {
    for file in [&files.claimed, &files.pending] {
        if !file.path.exists() {
            continue;
        }
        // A note that is not complete does not count.
        if let Ok(target) = caught(target_in(this, &file.path).await)? {
            return Ok(target);
        }
    }
    Ok(None)
}

/// `None` means that the app has no connection.
async fn target_in<'a>(this: &Live<'a>, path: &Path) -> Result<Option<Live<'a>>> {
    let note = read_json(&read_text(path)?)?;
    let Value::Object(note) = note else {
        return Err(HermesError::new(
            "builtins:AttributeError",
            "it is no object",
        ));
    };
    let (Some(app), Some(chat)) = (field(&note, "platform"), field(&note, "chat_id")) else {
        return Err(HermesError::new("builtins:KeyError", "chat_id"));
    };
    let platform = this.other("gateway.config:Platform");
    let platform = platform.part_of("", [app]).await?;
    let profile = bot_of(this, &note).await?;
    let adapter = "_authorization_adapter";
    let Some(adapter) = this.make(adapter, (&platform, &profile)).await? else {
        return Ok(None);
    };
    let to = (&platform, chat, &note, &adapter);
    let metadata = this.make("_pending_marker_metadata", to).await?;
    let known = json!({"self": this, "platform": platform, "profile": profile});
    let find = this.callback(FIND_ADAPTER, known, &[]).await?;
    let key = match field(&note, "session_key") {
        Some(key) => key.clone(),
        None => format!("{}:{}", shown(app), shown(chat)).into(),
    };
    let target = this.other(TARGET);
    let find = json!({"resolve_adapter": find});
    let of = (adapter, chat, key, metadata, platform);
    target.make_named("", of, find).await
}

async fn say(target: &Live<'_>, text: String) -> Result<()> {
    target.make("send", [text]).await.map(drop)
}

async fn clean(any: &Live<'_>, text: &str) -> Result<String> {
    let text: String = any.function("utils.text:strip_ansi", [text]).await?;
    Ok(strip(&text).to_owned())
}

/// Sends lines of the update in blocks of code that fit into one message.
async fn send_lines(target: &Live<'_>, text: &str) -> Result<()> {
    let text = clean(target, text).await?;
    let mut rest = &*text;
    while !rest.is_empty() {
        let (part, next) = rest.split_at(super::python_text::after_letters(rest, MOST_LETTERS));
        rest = next;
        let sent = say(target, format!("```\n{part}\n```")).await;
        if let Err(error) = caught(sent)? {
            tracing::debug!("Update stream send failed: {}", error.text());
        }
    }
    Ok(())
}

/// Sends a question of the update to the chat, with buttons if the app has them.
async fn ask(this: &Live<'_>, target: &Live<'_>, text: &Value, default: &Value) -> Result<()> {
    let adapter = adapter_of(target).await?;
    let key: Value = target.field("session_key").await?;
    let mut has_buttons = false;
    if adapter
        .child("__class__.send_update_prompt")
        .await?
        .is_some()
    {
        let send = async {
            let question = json!({
                "chat_id": target.field::<Value>("chat_id").await?,
                "prompt": text,
                "default": default,
                "session_key": key,
                "metadata": metadata_of(target).await?,
            });
            adapter.make_named("send_update_prompt", (), question).await
        };
        match caught(send.await)? {
            Ok(_) => has_buttons = true,
            Err(error) => {
                tracing::debug!("Button-based update prompt failed: {}", error.text());
            }
        }
    }
    if !has_buttons {
        let hint = if is_true(default) {
            let default = json!({"default": default});
            translated(target, "gateway.update.prompt_default", default).await?
        } else {
            String::new()
        };
        let prefix: Option<Value> = adapter.known_field("typed_command_prefix").await?;
        let prefix = prefix.unwrap_or_else(|| "/".into());
        let values = json!({"prompt": text, "default_hint": hint, "prefix": prefix});
        say(
            target,
            translated(target, "gateway.update.prompt", values).await?,
        )
        .await?;
    }
    // The file with the question stays until the answer, so a new watcher can ask again.
    let state = this.part_of("_session_state", [&key]).await?;
    let state = state.part("persistent").await?;
    state.set("update_prompt_pending", true).await?;
    let size = super::python_text::len(&shown(text));
    tracing::info!("Forwarded update prompt to {} ({size} chars)", shown(&key));
    Ok(())
}

/// Ends the watch of an update.
async fn forget(this: &Live<'_>, files: &Files, key: &Value) -> Result<()> {
    files.remove_all()?;
    if let Some(state) = this.make("_peek_session_state", [key]).await? {
        let state = state.part("persistent").await?;
        state.set("update_prompt_pending", false).await?;
    }
    Ok(())
}

/// The watch of one update.
struct Watch<'a> {
    this: Live<'a>,
    files: Files,
    asyncio: Live<'a>,
    clock: Live<'a>,
    end: f64,
    pause: f64,
}

impl<'a> Watch<'a> {
    async fn of(call: &'a Call, files: Files, end: f64, pause: f64) -> Result<Self> {
        let asyncio = Live::name(call, "gateway.run_notifications_update:asyncio");
        Ok(Self {
            this: Live::argument(call, "self"),
            files,
            clock: asyncio.part_of("get_running_loop", ()).await?,
            asyncio,
            end,
            pause,
        })
    }

    async fn now(&self) -> Result<f64> {
        self.clock.call("time", ()).await
    }

    async fn sleep(&self) -> Result<()> {
        let sleep = self.asyncio.call::<Value>("sleep", [self.pause]);
        sleep.await.map(drop)
    }

    async fn say_end(&self) -> Result<bool> {
        self.this.says("_send_update_notification", ()).await
    }

    /// Nobody knows the chat, so only the end counts.
    async fn wait_for_end(&self) -> Result<()> {
        tracing::warn!(
            "Update watcher: cannot resolve adapter/chat_id, falling back to completion-only"
        );
        while self.files.has_update() && self.now().await? < self.end {
            if self.files.is_done() && self.say_end().await? {
                return Ok(());
            }
            self.sleep().await?;
        }
        if self.files.has_update() && !self.files.is_done() {
            self.files.end_as_late()?;
            self.say_end().await?;
        }
        Ok(())
    }

    async fn run(mut self, pause_of_lines: f64, timeout: f64) -> Result<()> {
        self.end = self.now().await? + timeout;
        let Some(target) = find_target(&self.this, &self.files).await? else {
            return self.wait_for_end().await;
        };
        let key: Value = target.field("session_key").await?;
        let mut lines = Lines {
            target: &target,
            path: &self.files.output.path,
            place: 0,
            waiting: String::new(),
            last: self.now().await?,
        };
        while self.now().await? < self.end {
            if self.files.is_done() {
                lines.read();
                lines.send(&self.clock).await?;
                if let Err(error) = caught(self.say_result(&target, &key).await)? {
                    tracing::warn!("Update final notification failed: {}", error.text());
                }
                return forget(&self.this, &self.files, &key).await;
            }
            lines.read();
            if lines.has_text() && self.now().await? - lines.last >= pause_of_lines {
                lines.send(&self.clock).await?;
            }
            if self.has_new_question(&key).await? {
                match self.ask(&mut lines, &target).await {
                    Err(error) if is_broken_file(&error) => {
                        tracing::debug!("Failed to read update prompt: {}", error.text());
                    }
                    asked => asked?,
                }
            }
            self.sleep().await?;
        }
        if self.files.is_done() {
            return Ok(());
        }
        tracing::warn!("Update watcher timed out after {timeout:.0}s");
        self.files.end_as_late()?;
        lines.send(&self.clock).await?;
        let text = translated(&target, "gateway.update.timed_out", json!({}));
        let sent = async { say(&target, text.await?).await };
        caught(sent.await)?.ok();
        forget(&self.this, &self.files, &key).await
    }

    async fn say_result(&self, target: &Live<'_>, key: &Value) -> Result<()> {
        let result = self.files.result()?;
        let text = if result == 0 {
            "gateway.update.finished"
        } else {
            "gateway.update.failed_notice"
        };
        say(target, translated(target, text, json!({})).await?).await?;
        tracing::info!("Update finished (exit={result}), notified {}", shown(key));
        Ok(())
    }

    /// Whether the update asks something that the chat did not see yet.
    async fn has_new_question(&self, key: &Value) -> Result<bool> {
        if !is_true(key) {
            return Ok(false);
        }
        let state = self.this.make("_peek_session_state", [key]).await?;
        if !self.files.prompt.path.exists() {
            return Ok(false);
        }
        Ok(match state {
            Some(state) => !state.is_on("persistent.update_prompt_pending").await?,
            None => true,
        })
    }

    async fn ask(&self, lines: &mut Lines<'_, '_>, target: &Live<'_>) -> Result<()> {
        let question = read_json(&read_text(&self.files.prompt.path)?)?;
        let text = question.get("prompt").cloned().unwrap_or_default();
        if !is_true(&text) {
            return Ok(());
        }
        // The person sees what happened before the question.
        lines.send(&self.clock).await?;
        let default = question.get("default").cloned();
        let default = default.unwrap_or_else(|| "".into());
        ask(&self.this, target, &text, &default).await
    }
}

/// Whether the file is not there, or not complete yet.
fn is_broken_file(error: &HermesError) -> bool {
    let name = error.class_name();
    name == "JSONDecodeError"
        || name == "OSError"
        || name.starts_with("File")
        || name == "PermissionError"
}

/// The lines of the update that the chat did not get yet.
struct Lines<'t, 'a> {
    target: &'t Live<'a>,
    path: &'t Path,
    place: usize,
    waiting: String,
    /// The time of the last message with lines.
    last: f64,
}

impl Lines<'_, '_> {
    fn has_text(&self) -> bool {
        !strip(&self.waiting).is_empty()
    }

    fn read(&mut self) {
        if self.path.exists() {
            let (text, place) = read_after(self.path, self.place);
            self.waiting += &text;
            self.place = place;
        }
    }

    async fn send(&mut self, clock: &Live<'_>) -> Result<()> {
        let text = std::mem::take(&mut self.waiting);
        if strip(&text).is_empty() {
            return Ok(());
        }
        self.last = clock.call("time", ()).await?;
        send_lines(self.target, &text).await
    }
}

/// Says how the update ended. `false` when it still runs or when the app has no connection yet.
async fn say_end(this: &Live<'_>) -> Result<bool> {
    let files = Files::find(this).await?;
    if !files.has_update() {
        return Ok(false);
    }
    let end = match caught(end_update(this, &files).await) {
        Ok(Ok(end)) => end,
        Ok(Err(error)) => {
            tracing::warn!("Post-update notification failed: {}", error.text());
            End::Said
        }
        Err(cancel) => {
            files.remove_note()?;
            return Err(cancel);
        }
    };
    if matches!(end, End::Said) {
        files.remove_note()?;
    }
    Ok(!matches!(end, End::Later))
}

enum End {
    Said,
    /// The note is back in its first place, for the next try.
    Later,
    /// The note could not go back, so it stays where it is.
    Stuck,
}

impl Files {
    fn remove_note(&self) -> Result<()> {
        for file in [&self.claimed, &self.output, &self.exit_code] {
            remove(&file.path)?;
        }
        Ok(())
    }

    /// Puts the note back for the next try.
    fn wait(&self) -> End {
        match fs::rename(&self.claimed.path, &self.pending.path) {
            Ok(()) => End::Later,
            Err(error) => {
                tracing::warn!("Post-update notification failed: {error}");
                End::Stuck
            }
        }
    }
}

async fn end_update(this: &Live<'_>, files: &Files) -> Result<End> {
    // Only one try at a time has the note.
    if files.pending.path.exists() {
        match fs::rename(&files.pending.path, &files.claimed.path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            moved => moved.map_err(|error| HermesError::os(&error))?,
        }
    }
    if !files.claimed.path.exists() {
        return Ok(End::Said);
    }
    let note: Dict = serde_json::from_value(read_json(&read_text(&files.claimed.path)?)?)
        .map_err(|error| HermesError::new("builtins:AttributeError", error.to_string()))?;
    let note = note.0;
    let app = note.get("platform").cloned().unwrap_or_default();
    if !files.is_done() {
        tracing::info!("Update notification deferred: update still running");
        return Ok(files.wait());
    }
    let result = files.result()?;
    let output = if files.output.path.exists() {
        let output = fs::read(&files.output.path).map_err(|error| HermesError::os(&error))?;
        String::from_utf8_lossy(&output).into_owned()
    } else {
        String::new()
    };
    // The app of a plugin has no name until the plugin starts.
    let platform = this.other("gateway.config:Platform");
    let platform = match platform.make("", [&app]).await {
        Err(error) if error.is("builtins:ValueError") => None,
        platform => platform?,
    };
    let adapter = match &platform {
        Some(platform) => {
            let bot = bot_of(this, &note).await?;
            this.make("_authorization_adapter", (platform, bot)).await?
        }
        None => None,
    };
    let Some(chat) = field(&note, "chat_id") else {
        return Ok(End::Said);
    };
    let (app, chat_name) = (shown(&app), shown(chat));
    let Some(adapter) = adapter else {
        let age = if let Some(age) = age_of(this, &note).await? {
            age
        } else {
            let changed = fs::metadata(&files.claimed.path).and_then(|about| about.modified());
            let changed = changed.map_err(|error| HermesError::os(&error))?;
            let changed = changed.duration_since(UNIX_EPOCH).unwrap_or_default();
            let now = this.other("gateway.run_notifications_update:time");
            now.call::<f64>("time", ()).await? - changed.as_secs_f64()
        };
        if age <= LONGEST_WAIT {
            tracing::info!("Update notification deferred: {app} adapter not connected yet");
            return Ok(files.wait());
        }
        let hours = age / 3600.0;
        tracing::warn!(
            "Post-update notification for {app}:{chat_name} dropped after {hours:.1}h: {app} adapter never connected"
        );
        let key = note.get("session_key").cloned().unwrap_or_default();
        forget(this, files, &key).await?;
        return Ok(End::Said);
    };
    let to = (&platform, chat, &note, &adapter);
    let metadata = this.make("_pending_marker_metadata", to).await?;
    let output = clean(this, &output).await?;
    let text = if result == 0 {
        let text = translated(this, "gateway.update.finished_success", json!({})).await?;
        if output.is_empty() {
            text
        } else {
            format!("{text}\n\n```\n{}\n```", end_of(&output, MOST_LETTERS))
        }
    } else {
        let text = translated(this, "gateway.update.failed_notice", json!({})).await?;
        if output.is_empty() {
            text
        } else {
            let values = json!({"msg": text, "tail": end_of(&output, 800)});
            translated(this, "gateway.update.last_lines", values).await?
        }
    };
    let metadata = not_from_chat(this, metadata, platform).await?;
    let metadata = json!({"metadata": metadata});
    adapter.make_named("send", (chat, text), metadata).await?;
    tracing::info!("Sent post-update notification to {app}:{chat_name} (exit={result})");
    Ok(End::Said)
}
