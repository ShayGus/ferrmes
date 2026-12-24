//! `/compress` from the terminal or the desktop app for a chat of a chat app. The chat makes the summary itself, as if
//! the person wrote the command there.

use serde_json::{Map, Value, json};

use super::{
    super::{
        discard::storage,
        loose::{split_lines, text},
        step::{Explain, Step, except, is_a, read, reason, refusal},
    },
    chat::{Request, is_of_app},
    compact::{countable, preview, request},
};
use crate::gateway::rules::{
    Rule,
    live::Live,
    values::{Tuple, is_true},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "gateway.session_messaging_compress:is_chat_compress",
        |call| {
            let live = Live::optional(&call, "live");
            let operation: Value = call.get("operation")?;
            let is_one = async {
                let Some(live) = live.filter(|_| operation == "compress") else {
                    return Ok(false);
                };
                Ok(live.child("source").await?.is_some() && is_of_app(Some(&live)).await?)
            };
            is_one.await
        }
    ),
    function!(
        "gateway.session_messaging_compress:_countable_messages",
        |call| {
            let any = Live::name(&call, "builtins:list");
            let lines = async {
                match Live::optional(&call, "history") {
                    Some(lines) => countable(&lines).await,
                    None => any.part_of("", ()).await,
                }
            };
            lines.await.map(|lines| json!(lines))
        }
    ),
    function!(
        "gateway.session_messaging_compress:_lookup_session_entry",
        |call| {
            let authority = Live::argument(&call, "authority");
            let owner = Live::argument(&call, "owner");
            let entry = place(&authority, &owner, &Live::argument(&call, "live")).await;
            entry.map(|entry| json!(entry))
        }
    )
    .in_step(),
    function!("gateway.session_messaging_compress:_load_history", |call| {
        let runner = Live::argument(&call, "runner");
        let lines = history(&runner, &call.get("session_id")?).await;
        lines.map(|lines| json!(lines))
    })
    .in_step(),
    function!(IS_IDLE, |call| {
        let runtime = Live::argument(&call, "runtime");
        check_idle(&runtime, call.get("keys")?)
            .await
            .map(|()| Value::Null)
    }),
    function!(
        "gateway.session_messaging_compress:apply_chat_compress",
        |call| {
            let work = Work {
                authority: Live::argument(&call, "authority"),
                chat: Live::argument(&call, "ref"),
                owner: Live::argument(&call, "owner"),
                live: Live::argument(&call, "live"),
            };
            let lock = Live::optional(&call, "commit_lock");
            work.apply(&call.get("params")?, call.get("principal_id")?, lock)
                .await
        }
    )
    .in_step(),
];

const IS_IDLE: &str = "gateway.session_messaging_compress:_check_durable_idle";

/// The place of the chat now. After `/new` in the chat, the viewer has an old one.
async fn place<'a>(authority: &Live<'a>, owner: &Live<'a>, live: &Live<'a>) -> Step<Live<'a>> {
    let find = authority.other("gateway.session_detached:route_entry");
    let thread = authority.other("asyncio:to_thread");
    let route: Value = live.field("route").await?;
    let old = || refusal("stale_generation");
    let entry = thread
        .make("", (find, authority, route))
        .await?
        .ok_or_else(old)?;
    let id: Value = entry.field("session_id").await?;
    let of_entry: Value = authority.call("logical_owner", [id]).await?;
    if of_entry != owner.field::<Value>("session_id").await? {
        return Err(old());
    }
    Ok(entry)
}

async fn history<'a>(runner: &Live<'a>, id: &Value) -> Step<Option<Live<'a>>> {
    let lines = runner
        .make("async_session_store.load_transcript", [id])
        .await;
    let unreadable = ["gateway.slash_commands_session:TranscriptReadError"];
    match lines {
        Err(error) if is_a(runner, &error, &unreadable).await? => {
            let refused = refusal("storage_unavailable").explain(error.text());
            Err(refused.because(&error))
        }
        lines => lines,
    }
}

/// Refuses while the database has work for the chat that did not end.
async fn check_idle(runtime: &Live<'_>, keys: Vec<Value>) -> Step<()> {
    for key in keys.iter().filter(|key| is_true(key)) {
        let state: Value = runtime.call("pending_ledger_status", [key]).await?;
        if state == "unknown" {
            return Err(refusal("unknown_execution"));
        }
        if !state.is_null() {
            return Err(refusal("session_busy"));
        }
    }
    Ok(())
}

struct Work<'a> {
    authority: Live<'a>,
    chat: Live<'a>,
    owner: Live<'a>,
    live: Live<'a>,
}

impl<'a> Work<'a> {
    async fn apply(
        &self,
        params: &Map<String, Value>,
        person: Value,
        lock: Option<Live<'a>>,
    ) -> Step<Value> {
        let authority = &self.authority;
        let payload = params.get("payload").and_then(Value::as_object);
        // Hermes checks the operation before the options.
        let asked = Request::of(authority, &self.owner, params, person).await?;
        let wish = request(authority, &payload.cloned().unwrap_or_default()).await?;
        let home = storage(authority).await?;
        let home = home.part("scope.profile_dir").await?;
        let work = async {
            if is_true(&wish.field("preview").await?) {
                return self.preview(&asked, &wish).await;
            }
            // The chat writes its messages new, and nobody can take that back. So the lock stays until the end.
            let work = self.compress(&asked, &wish);
            match &lock {
                Some(lock) if lock.is_true().await? => lock.hold("", work).await,
                _ => work.await,
            }
        };
        let scope = authority.other("gateway.run:_async_profile_runtime_scope");
        scope.within("", [home], work).await
    }

    async fn preview(&self, asked: &Request<'a>, wish: &Live<'a>) -> Step<Value> {
        if let Err(saved) = asked.row().await? {
            return Ok(saved);
        }
        let entry = place(&self.authority, &self.owner, &self.live).await?;
        let runner = self.authority.part("runner").await?;
        let id: Value = entry.field("session_id").await?;
        let lines = self.countable(history(&runner, &id).await?).await?;
        let report = preview(&lines, wish).await?;
        let id: Value = self.chat.field("session_id").await?;
        let mut shown = json!({"session_id": id, "operation": asked.operation});
        for (name, value) in report.as_object().into_iter().flatten() {
            shown[name] = value.clone();
        }
        Ok(shown)
    }

    async fn countable(&self, lines: Option<Live<'a>>) -> Step<Live<'a>> {
        match lines {
            Some(lines) => countable(&lines).await,
            None => self.authority.other("builtins:list").part_of("", ()).await,
        }
    }

    async fn compress(&self, asked: &Request<'a>, wish: &Live<'a>) -> Step<Value> {
        let Self {
            authority, live, ..
        } = self;
        let row = match asked.row().await? {
            Ok(row) => row,
            Err(saved) => return Ok(saved),
        };
        let runner = authority.part("runner").await?;
        let entry = place(authority, &self.owner, live).await?;
        let known: Tuple<(Value, Value)> = read(&entry, &["session_key", "session_id"]).await?;
        let (key, before) = known.items;
        let settling: Option<Value> = live.known_field("settling").await?;
        if is_true(&runner.call("_is_session_running", [&key]).await?)
            || settling.as_ref().is_some_and(is_true)
        {
            return Err(refusal("session_busy"));
        }
        let mut keys = vec![self.owner.field("session_id").await?];
        for other in [&before, &key] {
            if !keys.contains(other) {
                keys.push(other.clone());
            }
        }
        let thread = authority.other("asyncio:to_thread");
        let check = (authority.other(IS_IDLE), asked.runtime(), keys);
        thread.make("", check).await?;
        let all = history(&runner, &before).await?;
        let length = match &all {
            Some(all) => all.length().await?,
            None => 0,
        };
        let lines = self.countable(all.clone()).await?;
        let least = authority.other("agent.conversation_compression_manual:MIN_MESSAGES");
        let least: usize = least.field("").await?;
        let mut shown = Shown {
            chat: self.chat.field("session_id").await?,
            row,
            before: before.clone(),
            count: lines.length().await?.into(),
        };
        if length == 0 || length < least {
            let short: Value = authority
                .function("agent.i18n:t", ["gateway.compress.not_enough"])
                .await?;
            return shown.answer("noop", before, vec![short]).await;
        }
        let run = "_run_manual_compression_outcome";
        let args = (live.child("source").await?, &entry, all, wish);
        let ended = match except(runner.part_of(run, args).await)? {
            Err(error) if reason(&error).is_none() => {
                let id = text(&before);
                tracing::warn!(
                    "Viewer /compress on messaging chat {id} failed: {}",
                    error.text()
                );
                let refused = refusal("compression_failed").explain(error.text());
                return Err(refused.because(&error));
            }
            ended => ended?,
        };
        // The chat can have a new id after the summary.
        let after: Value = entry.field("session_id").await?;
        let known: Tuple<(String, Value, Value)> =
            read(&ended, &["text", "status", "message_count"]).await?;
        let (said, status, count) = known.items;
        let mut lines: Vec<Value> = split_lines(&said)
            .into_iter()
            .filter(|line| !line.is_empty())
            .map(Value::from)
            .collect();
        if lines.is_empty() {
            lines.push(said.into());
        }
        match super::super::loose::plain(&status).as_str() {
            Some("no_provider" | "failed") => {
                Err(refusal("compression_failed").explain(lines[0].clone()))
            }
            Some("compressed") => {
                if !count.is_null() {
                    shown.count = count;
                }
                let result = shown.answer("compressed", after, lines).await?;
                let saved = asked.commit(result).await?;
                let id: Value = self.owner.field("session_id").await?;
                let named = json!({"event_type": "session.updated"});
                let publish = "event_stream.publish";
                live.make_named(publish, (id, &saved), named).await?;
                Ok(saved)
            }
            _ => shown.answer("noop", after, lines).await,
        }
    }
}

/// What the viewers show after the command.
struct Shown<'a> {
    chat: Value,
    row: Live<'a>,
    before: Value,
    count: Value,
}

impl Shown<'_> {
    async fn answer(&self, status: &str, after: Value, lines: Vec<Value>) -> Step<Value> {
        let now: Tuple<(Value, Value)> = read(&self.row, &["revision", "generation"]).await?;
        let (revision, generation) = now.items;
        Ok(json!({
            "session_id": self.chat, "operation": "compress", "status": status, "target_session_id": after,
            "previous_target_session_id": self.before, "revision": revision, "execution_generation": generation,
            "message_count": self.count, "lines": lines,
        }))
    }
}
