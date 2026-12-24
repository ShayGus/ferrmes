//! The pauses of a chat. Telegram refuses calls that come too fast, and it wants a longer wait for each one that comes
//! during the wait. So nothing goes to a chat before the end of its pause.
//!
//! The pauses are also in a file of the profile, so that a new start does not forget them.

use std::{io::ErrorKind, path::PathBuf};

use serde_json::{Map, Value, json};

use super::{
    ADAPTER, Done,
    adapter::Adapter,
    ids,
    sent::{Sent, flooded},
};
use crate::gateway::{
    delivery::caught,
    python::{number, parse},
    rules::{
        Rule,
        live::Live,
        macros::{flow, for_python},
        values::{Dict, HermesPath, Object, Truth, to_text},
    },
};

const MODULE: &str = "plugins.platforms.telegram.telegram_flood_cooldown";
const WRITE: &str =
    "plugins.platforms.telegram.telegram_flood_cooldown:_schedule_persist.<locals>._flush";
/// The clock of the event loop.
const CLOCK: &str = "asyncio:get_running_loop().time()";
const TIME: &str = ":time.time()";

/// The end of each pause, by chat.
const PAUSES: &str = "_telegram_send_cooldown_until";
const IS_READ: &str = "_telegram_send_cooldown_loaded";
const IS_NEW: &str = "_telegram_send_cooldown_dirty";
const WRITER: &str = "_telegram_send_cooldown_flush";
const TYPING_PAUSES: &str = "_telegram_typing_cooldown_until";
const TYPING_TIMES: &str = "_telegram_typing_last_sent";
/// The time after which the next message can go to a chat.
const SLOTS: &str = "_telegram_chat_outbound_slot_until";
/// The times of the last drafts and signs that the bot writes, by chat.
const SMALL_CALLS: &str = "_telegram_ai_action_calls";

/// The seconds between two messages in one chat.
const SLOT: &str = "_telegram_chat_outbound_slot_secs";
const USUAL_SLOT: &str = ":_TELEGRAM_CHAT_OUTBOUND_BUDGET_SECS";

/// The longest pause for one refusal. The delivery ledger waits for a longer one.
const LONGEST: f64 = 300.0;
/// The seconds between two signs that the bot writes, also with many sessions in one chat.
const BETWEEN_SIGNS: f64 = 2.0;
/// Telegram counts drafts and signs together: so many in so many seconds.
const BUDGETS: [(f64, usize); 2] = [(5.0, 20), (30.0, 40)];
const LONGEST_BUDGET: f64 = 30.0;

fn text(value: &Value) -> Done<String> {
    to_text(value).ok_or_else(for_python)
}

/// The name of a chat in these lists: `str(normalize_telegram_chat_id(chat))`.
fn key(chat: &Value) -> Done<String> {
    text(&ids::chat(chat).ok_or_else(for_python)?)
}

impl<'a> Adapter<'a> {
    fn clock(&self, name: &str) -> Done<f64> {
        self.outside(name).ok_or_else(for_python)
    }

    /// A dictionary of the adapter. It is new if the adapter does not have it.
    async fn times(&self, name: &str) -> Done<Map<String, Value>> {
        if let Some(Dict(times)) = self.setting(name) {
            return Ok(times);
        }
        self.it
            .call::<()>("__dict__.setdefault", (name, json!({})))
            .await?;
        Ok(Map::new())
    }

    async fn forget_time(&self, name: &str, key: &str) -> Done<()> {
        self.it
            .call(&format!("{name}.pop"), (key, None::<()>))
            .await
    }

    /// The file with the pauses of this bot. The token stays in Python, and only the public number comes from there.
    async fn file_of_pauses(&self) -> Done<Option<PathBuf>> {
        let Some(HermesPath { path }) = self.setting("_update_receipt_dir") else {
            return Ok(None);
        };
        let bot: Option<String> = self
            .it
            .function(&format!("{MODULE}:_bot_id"), [&self.it])
            .await?;
        Ok(bot.map(|bot| path.join(format!("telegram_flood_cooldown_{bot}.json"))))
    }

    /// The end of each pause. The first call takes those of the last run from the file.
    async fn pauses(&self) -> Done<Map<String, Value>> {
        let mut pauses = self.times(PAUSES).await?;
        if self.is(IS_READ, false) {
            return Ok(pauses);
        }
        self.it.set(IS_READ, true).await?;
        let Some(path) = self.file_of_pauses().await? else {
            return Ok(pauses);
        };
        let saved = match tokio::fs::read(&path).await {
            Ok(content) => saved_pauses(&content),
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(pauses),
            Err(_) => None,
        };
        let Some(saved) = saved else {
            tracing::warn!(
                "[Telegram] Ignoring unreadable flood windows at {}",
                path.display()
            );
            return Ok(pauses);
        };
        let (now, clock) = (self.clock(TIME)?, self.clock(CLOCK)?);
        for (chat, end) in saved {
            // A clock that went back must not make hours out of some minutes.
            let left = (end - now).min(LONGEST);
            if left <= 0.0 {
                continue;
            }
            let end = pauses
                .get(&chat)
                .and_then(number)
                .unwrap_or_default()
                .max(clock + left);
            self.it.put(PAUSES, &chat, end).await?;
            tracing::warn!(
                "[Telegram] Flood window for chat {chat} carried over from the previous run ({left:.0}s left)"
            );
            pauses.insert(chat, end.into());
        }
        Ok(pauses)
    }

    /// The seconds until the chat takes messages again.
    async fn pause_left(&self, chat: &Value) -> Done<Option<f64>> {
        let chat = key(chat)?;
        let pauses = self.pauses().await?;
        let Some(end) = pauses.get(&chat).and_then(number) else {
            return Ok(None);
        };
        let left = end - self.clock(CLOCK)?;
        if left > 0.0 {
            return Ok(Some(left));
        }
        self.forget_time(PAUSES, &chat).await?;
        Ok(None)
    }

    /// Starts the pause that Telegram wants.
    async fn pause_chat(&self, chat: &Value, wait: &Value) -> Done<Sent> {
        let (chat, seconds) = (key(chat)?, number(wait).ok_or_else(for_python)?);
        self.pauses().await?;
        // As in Python, `min` and `max` keep the first of two values when one of them is no number.
        let seconds = if LONGEST < seconds { LONGEST } else { seconds };
        let seconds = if seconds > 1.0 { seconds } else { 1.0 };
        self.it
            .put(PAUSES, chat, self.clock(CLOCK)? + seconds)
            .await?;
        self.write_pauses_later().await?;
        Ok(flooded(wait))
    }

    /// Starts the task that writes the file, if none runs. A task that runs writes the new state too.
    async fn write_pauses_later(&self) -> Done<()> {
        let Some(path) = self.file_of_pauses().await? else {
            return Ok(());
        };
        self.it.set(IS_NEW, true).await?;
        if let Some(writer) = self.it.later("__dict__.get", [WRITER]).await?
            && !writer.call::<Truth>("done", ()).await?.0
        {
            return Ok(());
        }
        let known = json!({"adapter": self.it, "path": HermesPath { path }});
        let work = self
            .it
            .callback(WRITE, known, &[])
            .await?
            .ok_or_else(for_python)?;
        let work = work.later("", ()).await?;
        let clock = self
            .it
            .other("asyncio:get_running_loop")
            .part_of("", ())
            .await?;
        let named = json!({"name": "telegram-flood-window-persist"});
        let task = clock.later_named("create_task", [work], named).await?;
        self.it.set(WRITER, task).await
    }

    /// Whether a draft or a sign can go out now, and the seconds until then. It takes one place of the budget.
    async fn take_small_call(&self, chat: &Value) -> Done<f64> {
        let (chat, now) = (key(chat)?, self.clock(CLOCK)?);
        self.times(SMALL_CALLS).await?;
        let all = self.it.part(SMALL_CALLS).await?;
        let new = self.it.other("collections:deque").part_of("", ()).await?;
        let calls = all.part_of("setdefault", (&chat, new)).await?;
        let list =
            async |calls: &Live<'a>| calls.function::<Vec<f64>>("builtins:list", [calls]).await;
        let mut times = list(&calls).await?;
        let old = times
            .iter()
            .take_while(|time| now - **time >= LONGEST_BUDGET)
            .count();
        for _ in 0..old {
            calls.call::<Value>("popleft", ()).await?;
        }
        times.drain(..old);
        let waits = BUDGETS.iter().filter(|(_, most)| times.len() >= *most);
        let wait = waits
            .map(|(seconds, most)| times[times.len() - most] + seconds - now)
            .fold(0.0, f64::max);
        if wait > 0.0 {
            return Ok(wait);
        }
        calls.call::<()>("append", [now]).await?;
        let chats: Vec<String> = self.it.function("builtins:list", [&all]).await?;
        for other in chats.into_iter().filter(|other| *other != chat) {
            let newest = list(&all.part_of("__getitem__", [&other]).await?)
                .await?
                .pop();
            if newest.is_none_or(|time| now - time >= LONGEST_BUDGET) {
                all.call::<()>("__delitem__", [other]).await?;
            }
        }
        Ok(0.0)
    }

    /// Whether the sign that the bot writes can go out now. It never takes the place of a message.
    async fn may_show_typing(&self, chat: &Value) -> Done<bool> {
        let (key, written, now) = (key(chat)?, text(chat)?, self.clock(CLOCK)?);
        if self.is_typing_in_pause(&written, now).await? {
            return Ok(false);
        }
        let near = &self.it;
        if near
            .call::<Option<f64>>("_send_flood_cooldown_remaining", [chat])
            .await?
            .is_some()
            || near
                .call::<f64>("_chat_outbound_slot_remaining", [chat])
                .await?
                > 0.0
        {
            return Ok(false);
        }
        let times = self.times(TYPING_TIMES).await?;
        let is_recent = |time: &Value| number(time).is_some_and(|time| now - time < BETWEEN_SIGNS);
        if times.get(&key).is_some_and(is_recent) {
            return Ok(false);
        }
        let budget = "plugins.platforms.telegram.telegram_typing_gate:claim_ai_action";
        if near.function::<f64>(budget, (near, chat)).await? > 0.0 {
            return Ok(false);
        }
        for (old, _) in times
            .iter()
            .filter(|(old, time)| !is_recent(time) && **old != key)
        {
            self.forget_time(TYPING_TIMES, old).await?;
        }
        near.put(TYPING_TIMES, key, now).await?;
        Ok(true)
    }

    /// Whether the sign waits after a fault.
    async fn is_typing_in_pause(&self, chat: &str, now: f64) -> Done<bool> {
        let pauses = self.times(TYPING_PAUSES).await?;
        let Some(end) = pauses.get(chat).and_then(number) else {
            return Ok(false);
        };
        if now < end {
            return Ok(true);
        }
        self.forget_time(TYPING_PAUSES, chat).await?;
        Ok(false)
    }

    /// The seconds until the next message can go to the chat.
    async fn slot_left(&self, chat: &Value) -> Done<f64> {
        let chat = key(chat)?;
        let slots = self.times(SLOTS).await?;
        let Some(end) = slots.get(&chat).and_then(number) else {
            return Ok(0.0);
        };
        let left = end - self.clock(CLOCK)?;
        if left <= 0.0 {
            self.forget_time(SLOTS, &chat).await?;
        }
        Ok(left.max(0.0))
    }

    async fn take_slot(&self, chat: &Value) -> Done<()> {
        self.times(SLOTS).await?;
        let seconds: f64 = self
            .setting(SLOT)
            .or_else(|| self.outside(USUAL_SLOT))
            .ok_or_else(for_python)?;
        self.it
            .put(SLOTS, key(chat)?, self.clock(CLOCK)? + seconds.max(0.0))
            .await
    }

    /// Waits for the files that are not complete, before another program or adapter reads them.
    async fn finish_writes(&self) -> Done<()> {
        for (writer, label) in [
            ("_update_receipt_flush", "update-receipt flush"),
            (WRITER, "flood-window flush"),
        ] {
            let Some(writer) = self.it.later("__dict__.get", [writer]).await? else {
                continue;
            };
            if writer.call::<Truth>("done", ()).await?.0 {
                continue;
            }
            // The write goes on if the stop of the adapter ends first.
            let writer = self.it.other("asyncio:shield").later("", [writer]).await?;
            let limit = Object::name(&format!("{ADAPTER}:_DISCONNECT_STEP_TIMEOUT"));
            self.it
                .call::<Value>("_await_disconnect_step", (writer, limit, label))
                .await?;
        }
        Ok(())
    }
}

/// The end of each pause in the content of the file. `None` means that the file has another form.
fn saved_pauses(content: &[u8]) -> Option<Vec<(String, f64)>> {
    let content = std::str::from_utf8(content).ok()?;
    let saved = parse(content.trim_start_matches('\u{feff}')).ok()?;
    let saved = saved.as_object()?.get("until").and_then(Value::as_object);
    let pauses = saved.into_iter().flatten();
    Some(
        pauses
            .filter_map(|(chat, end)| {
                Some((
                    chat.clone(),
                    if end.is_boolean() { None } else { end.as_f64() }?,
                ))
            })
            .collect(),
    )
}

/// The task that writes the pauses into the file. Each round takes the newest state.
async fn write_pauses(adapter: &Live<'_>, path: &Value) -> Done<()> {
    let path = serde_json::from_value::<HermesPath>(path.clone())
        .map_err(|_| for_python())?
        .path;
    while adapter
        .known_field::<Truth>(IS_NEW)
        .await?
        .is_some_and(|is_new| is_new.0)
    {
        adapter.set(IS_NEW, false).await?;
        let running = adapter
            .other("asyncio:get_running_loop")
            .part_of("", ())
            .await?;
        let running: f64 = running.call("time", ()).await?;
        let now: f64 = adapter.function(&format!("{MODULE}:time.time"), ()).await?;
        let Dict(pauses) = adapter.field(PAUSES).await?;
        let pauses = pauses
            .into_iter()
            .filter_map(|(chat, end)| Some((chat, number(&end)? - running)));
        let left: Map<String, Value> = pauses
            .filter(|(_, left)| *left > 0.0)
            .map(|(chat, left)| (chat, (now + left).into()))
            .collect();
        let work = async {
            let home = path.parent().map(|home| HermesPath {
                path: home.to_owned(),
            });
            adapter
                .function::<()>("hermes_constants:mkdir_under_hermes_home", [home])
                .await?;
            let write = Object::name("utils:atomic_json_write");
            let file = HermesPath { path: path.clone() };
            let args = (write, file, json!({"until": left}));
            adapter
                .other("asyncio:to_thread")
                .call_named::<()>("", args, json!({"indent": null}))
                .await
        };
        if caught(work.await)?.is_err() {
            tracing::warn!(
                "[Telegram] Failed to persist flood windows to {}",
                path.display()
            );
        }
    }
    Ok(())
}

macro_rules! of_the_chat {
    ($on:literal) => {
        &[
            concat!($on, "_telegram_send_cooldown_until"),
            concat!($on, "_telegram_send_cooldown_loaded"),
            concat!($on, "_update_receipt_dir"),
            CLOCK,
            TIME,
        ]
    };
}

pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.telegram.telegram_flood_cooldown:_windows",
        of_the_chat!(".adapter."),
        |call| async {
            let adapter = Adapter::given(call);
            adapter.pauses().await?;
            adapter.it.part(PAUSES).await
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_flood_cooldown:_schedule_persist",
        &[".adapter._update_receipt_dir"],
        |call| async { Adapter::given(call).write_pauses_later().await }
    ),
    flow!(WRITE, |call, path: Value| async {
        write_pauses(&Live::argument(call, "adapter"), &path).await
    }),
    flow!(
        "plugins.platforms.telegram.telegram_flood_cooldown:land_persisted_state",
        |call| async { Adapter::given(call).finish_writes().await }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_flood_cooldown:TelegramFloodCooldownMixin._record_send_flood_cooldown",
        of_the_chat!(""),
        |call, chat_id: Value, wait: Value| async {
            Adapter::of(call).pause_chat(&chat_id, &wait).await
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_flood_cooldown:TelegramFloodCooldownMixin._send_flood_cooldown_remaining",
        of_the_chat!(""),
        |call, chat_id: Value| async { Adapter::of(call).pause_left(&chat_id).await }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_draft_budget:claim_ai_action",
        &[".adapter._telegram_ai_action_calls", CLOCK],
        |call, chat_id: Value| async { Adapter::given(call).take_small_call(&chat_id).await }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_typing_gate:typing_may_fire",
        &[
            ".adapter._telegram_typing_cooldown_until",
            ".adapter._telegram_typing_last_sent",
            CLOCK
        ],
        |call, chat_id: Value| async { Adapter::given(call).may_show_typing(&chat_id).await }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_typing_gate:_typing_in_cooldown",
        &[".adapter._telegram_typing_cooldown_until", CLOCK],
        |call, chat_id: Value| async {
            let adapter = Adapter::given(call);
            adapter
                .is_typing_in_pause(&text(&chat_id)?, adapter.clock(CLOCK)?)
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._chat_outbound_slot_remaining",
        &[SLOTS, CLOCK],
        |call, chat_id: Value| async { Adapter::of(call).slot_left(&chat_id).await }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._hold_chat_outbound_slot",
        &[SLOTS, SLOT, USUAL_SLOT, CLOCK],
        |call, chat_id: Value| async { Adapter::of(call).take_slot(&chat_id).await }
    ),
];
