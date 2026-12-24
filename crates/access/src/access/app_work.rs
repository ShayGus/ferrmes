//! What the chat apps share while they take and send messages: which message came already, in which threads the bot
//! talks, who may see that the bot works, and voice messages that call the bot by its name. It is a part of
//! `gateway/platforms/helpers.py` of Hermes.

use std::fs;

use rustix::rand::{GetRandomFlags, getrandom};
use serde_json::{Map, Value, json};

use super::{
    adapters::{flag, method, text},
    ask::{Done, except, must},
    dictionary::field,
    settings::yes,
};
use crate::{
    python::{is_space, number, parse, str_of},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{HermesPath, Truth, Tuple, is_true},
    },
};

const MODULE: &str = "gateway.platforms.helpers:MessageDeduplicator";
/// The first numbers of the buttons are not the same after a new start of the gateway.
const FIRST_NUMBERS: u64 = 1_000_000_000_000;
/// The flag and the name of a channel of Discord that the bot cannot see.
const HIDDEN_CHANNEL: i64 = 1 << 17;
const HIDDEN_CHANNEL_NAME: &str = "___hidden___";

const RUN: &str = "gateway.platforms.helpers:ChatOrderedWork.submit.<locals>.run";
const FINISHED: &str = "gateway.platforms.helpers:ChatOrderedWork.submit.<locals>.<lambda>";

/// A function of the module.
macro_rules! helper {
    ($name:literal, |$near:ident, $call:ident| $work:expr) => {
        function!(concat!("gateway.platforms.helpers:", $name), &[], |$call| {
            let $near = Live::name(&$call, MODULE);
            $work.map(|done| json!(done))
        })
    };
}

pub(super) const RULES: &[Rule] = &[
    Rule::plain(
        "gateway.platforms.helpers:MessageDeduplicator.__init__",
        &[],
        |call| {
            let done = Answer::from(Value::Null).changes("self._seen", json!({}));
            let done = done.changes("self._max_size", call.get::<Value>("max_size")?);
            Some(done.changes("self._ttl", call.get::<Value>("ttl_seconds")?))
        },
    ),
    helper!("ThreadParticipationTracker.__init__", |near, _call| async {
        let this = near.given("self");
        this.set("_platform", near.given("platform_name")).await?;
        this.set("_max_tracked", near.given("max_tracked")).await?;
        for lock in ["_lock", "_io_lock"] {
            let new = near.other("threading:Lock").part_of("", ()).await?;
            this.set(lock, new).await?;
        }
        let threads: Vec<String> = this.call("_load", ()).await?;
        let threads: Map<_, _> = threads.into_iter().map(|id| (id, Value::Null)).collect();
        this.set("_threads", threads).await
    }
    .await),
    helper!("ChatOrderedWork.__init__", |near, _call| async {
        let this = near.given("self");
        this.set("_adapter", near.given("adapter")).await?;
        this.set("_tails", json!({})).await?;
        let limit = near.other("asyncio:Semaphore");
        this.set("_slots", limit.part_of("", [near.given("limit")]).await?)
            .await
    }
    .await),
    helper!("MessageDeduplicator.is_duplicate", |near, call| {
        let id: Value = call.get("msg_id")?;
        Seen::of(&near).is_second(&id).await
    }),
    helper!("MessageDeduplicator.contains", |near, call| {
        let id: Value = call.get("msg_id")?;
        Seen::of(&near).has(&id).await
    }),
    helper!("MessageDeduplicator.discard", |near, call| {
        let id: Value = call.get("msg_id")?;
        async {
            let messages = near.given("self").part("_seen").await?;
            messages.call::<Value>("pop", (id, ())).await?;
            Ok(())
        }
        .await
    }),
    helper!("MessageDeduplicator.clear", |near, _call| async {
        let messages = near.given("self").part("_seen").await?;
        messages.call::<()>("clear", ()).await
    }
    .await),
    helper!("MessageDeduplicator.absorb", |near, _call| {
        let other = near.given("other");
        Seen::of(&near).add(&other).await
    }),
    helper!("carry_inbound_dedup", |near, call| {
        let old = Live::optional(&call, "predecessor");
        async {
            match old {
                Some(old) => keep_seen(&near, &old, &near.given("adapter")).await,
                None => Ok(()),
            }
        }
        .await
    }),
    helper!("hand_over_held_inbound", |_near, call| {
        let (from, to) = (
            Live::optional(&call, "source"),
            Live::optional(&call, "target"),
        );
        async {
            let take = method(to.as_ref(), "adopt_held_inbound").await?;
            if let (Some(from), Some(take)) = (from, take) {
                take.call::<Value>("", (from,)).await?;
            }
            Ok(())
        }
        .await
    }),
    helper!("cancel_task", |near, call| {
        let task = Live::optional(&call, "task");
        let limit: Option<Value> = call.get("timeout")?;
        async {
            match task {
                Some(task) => end_task(&near, &task, limit).await,
                None => Ok(true),
            }
        }
        .await
    }),
    helper!("prompt_id_counter", |near, _call| async {
        let first = 1 + random()? % FIRST_NUMBERS;
        near.made_by("itertools:count", (first,)).await
    }
    .await),
    helper!("bounded_put", |near, call| {
        let key: Value = call.get("key")?;
        let most: usize = call.get("cap")?;
        async {
            let store = near.given("store");
            store.call::<Value>("pop", (&key, ())).await?;
            let value = near.given("value");
            store.call::<()>("__setitem__", (&key, value)).await?;
            while store.length().await? > most {
                let keys = must(near.made_by("builtins:iter", (&store,)).await?)?;
                let first: Value = near.function("builtins:next", (keys,)).await?;
                store.call::<()>("__delitem__", (first,)).await?;
            }
            Ok(())
        }
        .await
    }),
    helper!("typing_metadata_for_turn", |near, call| {
        let (chat, message): (Value, Value) = (call.get("chat_id")?, call.get("anchor")?);
        async {
            let adapter = near.given("adapter");
            let given = near.given("metadata");
            let own = method_of_class(&adapter, "status_metadata_for_turn").await?;
            let Some(own) = own.filter(|_| !message.is_null()) else {
                return Ok(json!(given));
            };
            let chat = text(&near, &chat).await?;
            let message = text(&near, &message).await?;
            let made = own.make("", (adapter, chat, message, given)).await?;
            Ok(json!(made))
        }
        .await
    }),
    helper!("typing_refresh_wanted", |near, _call| async {
        let (adapter, event) = (near.given("adapter"), near.given("event"));
        let is_on: Option<Truth> = adapter.known_field("config.typing_indicator").await?;
        let is_quiet = is_on.is_some_and(|Truth(is_on)| !is_on);
        if is_quiet || flag(&event, "_heartbeat_session_id").await? {
            return Ok(false);
        }
        let may_see = "gateway.platforms.helpers:sender_may_see_activity";
        near.function(may_see, (adapter, event)).await
    }
    .await),
    helper!("sender_may_see_activity", |near, call| {
        let event = Live::optional(&call, "event");
        async {
            match event {
                Some(event) => may_see_work(&near, &near.given("adapter"), &event).await,
                None => Ok(json!(true)),
            }
        }
        .await
    }),
    Rule::plain("gateway.platforms.helpers:typing_pause_key", &[], |call| {
        let data: Value = call.get("metadata")?;
        Answer::of(&Tuple {
            items: (call.get::<Value>("chat_id")?, field(&data, "thread_id")),
        })
    }),
    helper!("ThreadParticipationTracker._state_path", |near, _call| {
        async {
            let app: String = near.given("self").field("_platform").await?;
            let home: HermesPath = near
                .function("hermes_constants:get_hermes_home", ())
                .await?;
            let path = home.path.join(format!("{app}_threads.json"));
            Ok(HermesPath { path })
        }
        .await
    }),
    helper!("ThreadParticipationTracker._load", |near, _call| async {
        let path = near.given("self").call("_state_path", ()).await;
        let path: Option<HermesPath> = except(path)?.ok();
        let text = path.and_then(|path| fs::read_to_string(path.path).ok());
        let saved = text.and_then(|text| parse(&text).ok());
        Ok(match saved {
            Some(Value::Array(threads)) => threads.iter().map(str_of).collect(),
            _ => Vec::new(),
        })
    }
    .await),
    helper!("ThreadParticipationTracker._save", |near, _call| {
        Threads::of(&near).save().await
    }),
    helper!("ThreadParticipationTracker._remember", |near, call| {
        let thread: Value = call.get("thread_id")?;
        Threads::of(&near).remember(&thread).await
    }),
    helper!("ThreadParticipationTracker.mark", |near, call| {
        let thread: Value = call.get("thread_id")?;
        async {
            let threads = Threads::of(&near);
            if threads.remember(&thread).await? {
                threads.this.call::<()>("_save", ()).await?;
            }
            Ok(())
        }
        .await
    }),
    helper!("ThreadParticipationTracker.mark_async", |near, call| {
        let thread: Value = call.get("thread_id")?;
        async {
            let threads = Threads::of(&near);
            // The bot is in the thread from now on, also while the file is not written yet.
            if threads.remember(&thread).await? {
                let save = threads.this.part("_save").await?;
                let away = "gateway.platforms.helpers:_to_thread";
                near.function::<Value>(away, (save,)).await?;
            }
            Ok(())
        }
        .await
    }),
    helper!("ThreadParticipationTracker.__contains__", |near, call| {
        let thread: Value = call.get("thread_id")?;
        Threads::of(&near).has(&thread).await
    }),
    helper!("ThreadParticipationTracker.clear", |near, _call| async {
        let this = near.given("self");
        let work = async {
            let threads = this.part("_threads").await?;
            threads.call::<()>("clear", ()).await
        };
        this.hold("_lock", work).await
    }
    .await),
    helper!("send_chunks", |near, call| {
        let parts: Vec<Value> = call.get("chunks")?;
        send_parts(&near, &near.given("send_one"), &parts).await
    }),
    Rule::plain(
        "gateway.platforms.helpers:voice_mention_gate_enabled",
        &[],
        |call| {
            let extra: Value = call.get("extra")?;
            Some(yes(field(&extra, "voice_mention_patterns"), false).into())
        },
    ),
    helper!("_gate_stt_scope", |near, call| {
        let source = Live::optional(&call, "source");
        async {
            let adapter = near.given("adapter");
            let runner = adapter.child("gateway_runner").await?;
            let enter = method(runner.as_ref(), "_async_profile_scope_for_source").await?;
            let (Some(source), Some(enter)) = (source, enter) else {
                return near.made_by("contextlib:nullcontext", ()).await;
            };
            adapter.call::<Value>("_canonicalize", (&source,)).await?;
            enter.make("", (source,)).await
        }
        .await
    }),
    helper!("authorization_ready", |near, _call| async {
        let check = near.given("adapter").child("_authorization_check").await?;
        if let Some(prepare) = method(check.as_ref(), "prepare").await? {
            // The check itself meets the same problem and decides then.
            drop(except(prepare.call::<Value>("", ()).await)?);
        }
        Ok(true)
    }
    .await),
    helper!("_sender_may_use_bot", |near, call| {
        let source = Live::optional(&call, "source");
        may_use_bot(&near.given("adapter"), source.as_ref()).await
    }),
    helper!("bypasses_chat_order", |near, call| {
        let written: Value = call.get("text")?;
        async {
            let written = if is_true(&written) {
                text(&near, &written).await?
            } else {
                String::new()
            };
            is_urgent(&near, &written).await
        }
        .await
    }),
    helper!("spoken_mention_clips", |near, call| {
        let files: Vec<Value> = call.get("paths")?;
        let voice = Voice {
            adapter: Live::optional(&call, "adapter"),
            source: Live::optional(&call, "source"),
            near,
        };
        voice.with_name_of_bot(files).await
    }),
    helper!("ChatOrderedWork.busy", |near, call| {
        let chat: Value = call.get("chat")?;
        async {
            let last = near.given("self").part("_tails").await?;
            match last.later("get", (chat,)).await? {
                Some(last) => Ok(!last.call::<bool>("done", ()).await?),
                None => Ok(false),
            }
        }
        .await
    }),
    helper!("ChatOrderedWork.submit", |near, call| {
        let chat: Value = call.get("chat")?;
        let is_voice: Value = call.get("transcribes")?;
        in_order(&near, &chat, &is_voice).await
    }),
    function!(RUN, &[], |call| {
        let before = Live::optional(&call, "prev");
        let is_voice: Truth = call.get("transcribes")?;
        let chat: Value = call.get("chat")?;
        after(&call, before, is_voice, &chat).await
    }),
    Rule::flow(FINISHED, &[], |call| {
        Box::pin(async move {
            let chat: Value = call.get("chat")?;
            let last = async {
                let list = Live::argument(&call, "self").part("_tails").await?;
                let last = list.later("get", (&chat,)).await?;
                if let Some(last) = last
                    && last.same(&Live::argument(&call, "t")).await?
                {
                    list.later("pop", (&chat, ())).await?;
                }
                Ok(())
            };
            Some(Answer::result(last.await))
        })
    }),
    helper!("chat_ordered_work", |near, _call| async {
        let adapter = near.given("adapter");
        let fields = adapter.part("__dict__").await?;
        let new = near.made_by("gateway.platforms.helpers:ChatOrderedWork", (&adapter,));
        let new = new.await?;
        fields.make("setdefault", ("_chat_ordered_work", new)).await
    }
    .await),
    helper!("is_discord_channel_obfuscated", |near, _call| async {
        let channel = near.given("channel");
        let flags: Option<Value> = channel.known_field("flags.value").await?;
        let flags = flags.as_ref().and_then(Value::as_i64).unwrap_or_default();
        if flags & HIDDEN_CHANNEL != 0 {
            return Ok(true);
        }
        let name: Option<Value> = channel.known_field("name").await?;
        Ok(name.is_some_and(|name| name == HIDDEN_CHANNEL_NAME))
    }
    .await),
    helper!("consume_detached_handler_exception", |near, _call| async {
        let task = near.given("task");
        if task.call("cancelled", ()).await? {
            return Ok(());
        }
        if let Some(error) = task.make("exception", ()).await? {
            let log = near.other("gateway.platforms.helpers:logger");
            let text = "Detached fatal-error handler task failed: %s";
            let named = json!({"exc_info": &error});
            log.call_named::<()>("error", (text, &error), named).await?;
        }
        Ok(())
    }
    .await),
];

fn random() -> Done<u64> {
    let mut bytes = [0; size_of::<u64>()];
    match getrandom(&mut bytes, GetRandomFlags::empty()) {
        Ok(_) => Ok(u64::from_ne_bytes(bytes)),
        Err(error) => Err(HermesError::os(&error.into())),
    }
}

/// The method that the class of an object has. An object of a test has each method, but its class does not.
pub(super) async fn method_of_class<'a>(object: &Live<'a>, name: &str) -> Done<Option<Live<'a>>> {
    let class = object.made_by("builtins:type", (object,)).await?;
    method(class.as_ref(), name).await
}

/// The ids of the messages that came in the last minutes. An app can send a message a second time, for example after
/// a new connection.
struct Seen<'a> {
    this: Live<'a>,
}

impl<'a> Seen<'a> {
    fn of(near: &Live<'a>) -> Self {
        let this = near.given("self");
        Self { this }
    }

    async fn now(&self) -> Done<f64> {
        self.this.function("time:time", ()).await
    }

    /// The seconds until the gateway forgets an id. A chat app can keep them for all time.
    async fn limit(&self) -> Done<f64> {
        let limit: Value = self.this.field("_ttl").await?;
        Ok(seconds(&limit))
    }

    /// Whether the message came already. If not, the gateway knows it from now on.
    async fn is_second(&self, id: &Value) -> Done<bool> {
        if !is_true(id) {
            return Ok(false);
        }
        let now = self.now().await?;
        let limit = self.limit().await?;
        let messages = self.this.part("_seen").await?;
        if let Some(at) = messages.call::<Option<f64>>("get", (id,)).await? {
            if now - at < limit {
                return Ok(true);
            }
            messages.call::<Value>("pop", (id,)).await?;
        }
        messages.call::<()>("__setitem__", (id, now)).await?;
        let most: usize = self.this.field("_max_size").await?;
        if messages.length().await? > most {
            let mut rest = rows(&messages).await?;
            rest.retain(|Tuple { items: (_, at) }| *at > now - limit);
            if rest.len() > most {
                rest.sort_by(|one, other| one.items.1.total_cmp(&other.items.1));
                rest.drain(..rest.len() - most);
            }
            let rest = self.this.made_by("builtins:dict", (rest,)).await?;
            self.this.set("_seen", json!(rest)).await?;
        }
        Ok(false)
    }

    async fn has(&self, id: &Value) -> Done<bool> {
        if !is_true(id) {
            return Ok(false);
        }
        let messages = self.this.part("_seen").await?;
        let Some(at) = messages.call::<Option<f64>>("get", (id,)).await? else {
            return Ok(false);
        };
        if self.now().await? - at < self.limit().await? {
            return Ok(true);
        }
        messages.call::<Value>("pop", (id,)).await?;
        Ok(false)
    }

    /// Takes the ids of another list too, with their own times.
    async fn add(&self, other: &Live<'_>) -> Done<()> {
        let oldest = self.now().await? - self.limit().await?;
        let messages = self.this.part("_seen").await?;
        for row in rows(&other.part("_seen").await?).await? {
            let Tuple { items: (id, at) } = row;
            if at > oldest {
                messages.call::<Value>("setdefault", (id, at)).await?;
            }
        }
        Ok(())
    }
}

/// A time of the settings of an app, which can be endless.
fn seconds(value: &Value) -> f64 {
    let text = value.get("$float").unwrap_or(value);
    number(text).unwrap_or(f64::INFINITY)
}

async fn rows(messages: &Live<'_>) -> Done<Vec<Tuple<(Value, f64)>>> {
    let rows = messages.make("items", ()).await?;
    messages.function("builtins:list", (rows,)).await
}

/// Gives a new adapter the ids that the old one knows.
async fn keep_seen(near: &Live<'_>, old: &Live<'_>, new: &Live<'_>) -> Done<()> {
    let fields = must(near.made_by("builtins:vars", (old,)).await?)?;
    for name in near
        .function::<Vec<String>>("builtins:list", (&fields,))
        .await?
    {
        let before = fields.later("__getitem__", (&name,)).await?;
        let Some(before) = before else { continue };
        if !before.is_one_of(&[MODULE]).await? {
            continue;
        }
        if let Some(now) = new.child(&name).await?
            && now.is_one_of(&[MODULE]).await?
            && !now.same(&before).await?
        {
            now.call::<()>("absorb", (before,)).await?;
        }
    }
    Ok(())
}

/// Cancels a task and waits for its end, but not longer than `limit`. A task cannot wait for its own end.
async fn end_task(near: &Live<'_>, task: &Live<'_>, limit: Option<Value>) -> Done<bool> {
    if task.call("done", ()).await? {
        return Ok(true);
    }
    task.call::<Value>("cancel", ()).await?;
    let current = near.other("asyncio:current_task").later("", ()).await?;
    if let Some(current) = current
        && current.same(task).await?
    {
        return Ok(false);
    }
    let forget = near.other("agent.async_utils:consume_detached_task_result");
    let Some(limit) = limit.filter(|limit| !limit.is_null()) else {
        let all = near.other("asyncio:gather");
        let end = all.call_named::<Value>("", (task,), json!({"return_exceptions": true}));
        return match end.await {
            Err(error) if error.is_cancel() && !error.is("asyncio.exceptions:CancelledError") => {
                Err(error)
            }
            _ => Ok(true),
        };
    };
    let wait = near.other("asyncio:wait");
    let named = json!({"timeout": limit});
    let end = wait.make_named("", ([task],), named).await;
    task.call::<()>("add_done_callback", (forget,)).await?;
    end?;
    task.call("done", ()).await
}

/// Whether the writer of a message may see that the bot works on it. Hermes shows it before it knows if the writer
/// may use the bot, and a stranger must not see it.
async fn may_see_work(near: &Live<'_>, adapter: &Live<'_>, event: &Live<'_>) -> Done<Value> {
    let is_message = event.is_one_of(&["gateway.platforms.event:MessageEvent"]);
    if !is_message.await? || flag(event, "internal").await? {
        return Ok(json!(true));
    }
    let mut runner = adapter.child("gateway_runner").await?;
    if runner.is_none() {
        runner = adapter.child("_message_handler.__self__").await?;
    }
    let check = method(runner.as_ref(), "_is_user_authorized_for_source").await?;
    let source = event.child("source").await?;
    let (Some(source), Some(check)) = (source, check) else {
        return Ok(json!(true));
    };
    // The start and the end of the work have the same answer.
    let known: Option<Value> = event.known_field("_activity_authorized").await?;
    if let Some(known) = known.filter(|known| !known.is_null()) {
        return Ok(known);
    }
    let scope = method(runner.as_ref(), "_standalone_launch_scope").await?;
    let is_silent = method(runner.as_ref(), "_mute_drops").await?;
    let look = async {
        let Truth(may_use) = check.call("", (source,)).await?;
        let is_silent = match is_silent.filter(|_| may_use) {
            Some(is_silent) => is_silent.call::<Value>("", (event,)).await? == json!(true),
            None => false,
        };
        Ok(may_use && !is_silent)
    };
    let may_see = match &scope {
        Some(scope) => scope.within("", (), look).await,
        None => look.await,
    };
    let may_see = match except(may_see)? {
        Ok(may_see) => may_see,
        Err(error) => {
            tracing::debug!(
                "Activity authorization probe failed; keeping typing/reactions: {error}"
            );
            true
        }
    };
    let may_see = json!(may_see);
    near.function::<()>(
        "builtins:setattr",
        (event, "_activity_authorized", &may_see),
    )
    .await?;
    Ok(may_see)
}

/// The threads that the bot takes part in. It answers there without its name.
struct Threads<'a> {
    this: Live<'a>,
}

impl<'a> Threads<'a> {
    fn of(near: &Live<'a>) -> Self {
        let this = near.given("self");
        Self { this }
    }

    async fn has(&self, thread: &Value) -> Done<bool> {
        let look = async {
            let threads = self.this.part("_threads").await?;
            threads.call("__contains__", (thread,)).await
        };
        self.this.hold("_lock", look).await
    }

    /// Whether the thread is new, so that the file needs it.
    async fn remember(&self, thread: &Value) -> Done<bool> {
        let add = async {
            let threads = self.this.part("_threads").await?;
            if threads.call("__contains__", (thread,)).await? {
                return Ok(false);
            }
            threads.call::<()>("__setitem__", (thread, ())).await?;
            Ok(true)
        };
        self.this.hold("_lock", add).await
    }

    /// Writes the file. The lock of the list is free meanwhile, because the event loop needs it for each message.
    async fn save(&self) -> Done<()> {
        let this = &self.this;
        let write = async {
            let threads = this.hold("_lock", self.newest()).await?;
            let path: Value = this.call("_state_path", ()).await?;
            let write = this.other("gateway.platforms.helpers:atomic_json_write");
            let named = json!({"indent": null});
            write
                .call_named::<Value>("", (path, threads), named)
                .await?;
            Ok(())
        };
        this.hold("_io_lock", write).await
    }

    async fn newest(&self) -> Done<Vec<Value>> {
        let threads = self.this.part("_threads").await?;
        let mut list: Vec<Value> = self.this.function("builtins:list", (threads,)).await?;
        let most: usize = self.this.field("_max_tracked").await?;
        if list.len() > most {
            list.drain(..list.len() - most);
            let names = self.this.other("builtins:dict");
            let names = names.make("fromkeys", (&list,)).await?;
            self.this.set("_threads", json!(names)).await?;
        }
        Ok(list)
    }
}

/// Sends the parts of a text until one fails. Then the result says how many parts are in the chat, so nobody sends
/// them again.
async fn send_parts<'a>(near: &Live<'a>, send: &Live<'a>, parts: &[Value]) -> Done<Live<'a>> {
    let result = near.other("gateway.platforms.base:SendResult");
    let nothing = json!({"success": false, "error": "nothing to send"});
    let mut result = must(result.make_named("", (), nothing).await?)?;
    for (sent, part) in parts.iter().enumerate() {
        result = must(send.make("", (part,)).await?)?;
        if flag(&result, "success").await? {
            continue;
        }
        if sent > 0 {
            let known = result.child("raw_response").await?;
            let raw = match known {
                Some(known) if known.is_one_of(&["builtins:dict"]).await? => {
                    near.made_by("builtins:dict", (known,)).await?
                }
                _ => near.made_by("builtins:dict", ()).await?,
            };
            let raw = must(raw)?;
            let named = json!({
                "partial_overflow": true, "delivered_chunks": sent, "total_chunks": parts.len(),
            });
            raw.call_named::<()>("update", (), named).await?;
            result.set("raw_response", json!(raw)).await?;
        }
        break;
    }
    Ok(result)
}

/// The answer of the gateway: may the writer use the bot? A stranger must not spend the money of the owner on the
/// text of a voice message.
async fn may_use_bot(adapter: &Live<'_>, source: Option<&Live<'_>>) -> Done<bool> {
    let runner = adapter.child("gateway_runner").await?;
    let check = method(runner.as_ref(), "_is_user_authorized_for_source").await?;
    let (Some(source), Some(check)) = (source, check) else {
        return Ok(true);
    };
    adapter.call::<Value>("_canonicalize", (source,)).await?;
    let prepared = method(runner.as_ref(), "_authorize_source_prepared").await?;
    let Truth(may_use) = prepared.unwrap_or(check).call("", (source,)).await?;
    Ok(may_use)
}

/// Whether the command acts on work that runs now, such as `/stop`. It does not wait for the messages before it.
async fn is_urgent(near: &Live<'_>, written: &str) -> Done<bool> {
    let words = written.trim_start_matches(is_space);
    let first = words.split(is_space).next().unwrap_or_default();
    let Some(name) = first.strip_prefix('/') else {
        return Ok(false);
    };
    let name = name.split('@').next().unwrap_or_default();
    let command = near.made_by("hermes_cli.commands:resolve_command", (name,));
    let Some(command) = command.await? else {
        return Ok(false);
    };
    let name: Value = command.field("name").await?;
    let urgent = near.other("gateway.session_commands:_ESCAPE_HATCHES");
    urgent.call("__contains__", (name,)).await
}

/// A voice message in a group. Only its spoken words can call the bot.
struct Voice<'a> {
    near: Live<'a>,
    adapter: Option<Live<'a>>,
    source: Option<Live<'a>>,
}

impl Voice<'_> {
    /// The files, if somebody says the name of the bot in one of them. If not, the files go away.
    async fn with_name_of_bot(&self, files: Vec<Value>) -> Done<Vec<Value>> {
        let near = &self.near;
        let args = (&self.adapter, &self.source);
        let scope = near.other("gateway.platforms.helpers:_gate_stt_scope");
        let has_name = scope.within("", args, self.has_name(&files)).await;
        match except(has_name)? {
            Ok(true) => return Ok(files),
            Ok(false) => {}
            // The gateway drops a message without a profile anyway.
            Err(error) => {
                tracing::warn!("Spoken mention check could not enter the routed profile: {error}");
            }
        }
        let keep = near.given("keep");
        for file in files {
            if keep.call("__contains__", (&file,)).await? {
                continue;
            }
            // An old file that stays is no reason to stop.
            if let Some(path) = file.as_str() {
                drop(fs::remove_file(path));
            }
        }
        Ok(Vec::new())
    }

    async fn has_name(&self, files: &[Value]) -> Done<bool> {
        let near = &self.near;
        let runner = match &self.adapter {
            Some(adapter) => adapter.child("gateway_runner").await?,
            None => None,
        };
        let is_on = "gateway.run_inbound_transcription:stt_enabled_for_turn";
        let Truth(is_on) = near.function(is_on, (runner,)).await?;
        let is_on = is_on && self.may_use_bot().await? && {
            let is_on = near.other("speech.transcription.transcriber:is_stt_enabled");
            let Truth(is_on) = near.function("asyncio:to_thread", (is_on,)).await?;
            is_on
        };
        let mut texts = Vec::new();
        for file in files.iter().filter(|_| is_on) {
            let read = "gateway.run_inbound_transcription:transcribe_one_clip";
            let read: Done<Tuple<(Option<String>, Value)>> = near.function(read, (file,)).await;
            match except(read)? {
                Ok(Tuple { items: (text, _) }) => texts.push((file, text)),
                Err(error) => {
                    let file = str_of(file);
                    tracing::warn!("Spoken mention check could not transcribe {file}: {error}");
                }
            }
        }
        if !self.is_name_in(&texts).await? {
            return Ok(false);
        }
        let keep = near.other("gateway.run_inbound_transcription:remember_gate_transcript");
        for (file, text) in texts {
            if let Some(text) = text {
                keep.call::<Value>("", (file, text)).await?;
            }
        }
        Ok(true)
    }

    async fn may_use_bot(&self) -> Done<bool> {
        let may_use = "gateway.platforms.helpers:_sender_may_use_bot";
        let args = (&self.adapter, &self.source);
        self.near.function(may_use, args).await
    }

    async fn is_name_in(&self, texts: &[(&Value, Option<String>)]) -> Done<bool> {
        let names = self.near.given("patterns");
        for index in 0..names.length().await? {
            let name = must(names.item(index).await?)?;
            for text in texts.iter().filter_map(|(_, text)| text.as_ref()) {
                if !text.is_empty() && name.make("search", (text,)).await?.is_some() {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }
}

/// Starts the work for a message after the work for the earlier messages of its chat.
async fn in_order<'a>(near: &Live<'a>, chat: &Value, is_voice: &Value) -> Done<Option<Live<'a>>> {
    let this = near.given("self");
    let last = this.part("_tails").await?;
    let before = last.later("get", (chat,)).await?;
    let known = json!({
        "self": &this, "chat": chat, "work": near.given("work"), "prev": before,
        "transcribes": is_voice,
    });
    let run = must(near.callback(RUN, known, &[]).await?)?;
    let work = run.later("", ()).await?;
    let task = near.other("asyncio:create_task").later("", (work,)).await?;
    let task = must(task)?;
    last.call::<()>("__setitem__", (chat, &task)).await?;
    let known = json!({"self": &this, "chat": chat});
    let finished = near.callback(FINISHED, known, &["t"]).await?;
    task.call::<()>("add_done_callback", (finished,)).await?;
    let adapter = this.part("_adapter").await?;
    if let Some(tasks) = adapter.child("_background_tasks").await?
        && tasks.is_one_of(&["builtins:set"]).await?
    {
        tasks.call::<()>("add", (&task,)).await?;
        let forget = tasks.part("discard").await?;
        task.call::<()>("add_done_callback", (forget,)).await?;
    }
    Ok(Some(task))
}

/// The work for one message. Only a few voice messages become a text at the same time. An error must not stop the next
/// messages of the chat.
async fn after(call: &Call, before: Option<Live<'_>>, is_voice: Truth, chat: &Value) -> Done<()> {
    let this = Live::argument(call, "self");
    if let Some(before) = before
        && !before.call::<bool>("done", ()).await?
    {
        let wait = this.other("asyncio:wait");
        wait.make("", ([before],)).await?;
    }
    let work = Live::argument(call, "work");
    let Truth(is_voice) = is_voice;
    let done = if is_voice {
        this.hold("_slots", work.call::<Value>("", ())).await
    } else {
        work.call("", ()).await
    };
    if let Err(error) = except(done)? {
        let app: Option<Value> = this.known_field("_adapter.name").await?;
        let app = app.map_or_else(|| "?".to_owned(), |app| str_of(&app));
        let chat = str_of(chat);
        tracing::error!("[{app}] inbound work for chat {chat} failed: {error}");
    }
    Ok(())
}
