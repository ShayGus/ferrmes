//! Messages that people wrote while the gateway was off. The owner of the bot chooses if it answers them after a start.

use std::cmp::Ordering;

use serde::de::IgnoredAny;
use serde_json::{Map, Value, json};

use super::settings::window;
use crate::{
    apps::text::text_of,
    commands::{
        function,
        loose::Float,
        step::{Step, except, is_a},
    },
    python::{NoValue, number, parse, str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Set, Tuple},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.matrix.adapter_catch_up:persistent_sync_store",
        |call| { careful_store(&Live::argument(&call, "store_dir")).await }
    ),
    flow!(SAVE, |call| async {
        save_place(&Live::argument(call, "store")).await
    }),
    function!(
        "plugins.platforms.matrix.adapter_catch_up:load_since",
        |call| {
            let user: Value = call.get("user_id")?;
            saved_place(&Live::argument(&call, "store_dir"), &user).await?
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter_catch_up:resolve_catch_up_window",
        |call| {
            let extra = Live::argument(&call, "extra");
            extra
                .call::<Value>("get", ("catch_up_window_seconds", 0))
                .await
                .map(|value| window(&value))
        }
    ),
    Rule::plain(
        "plugins.platforms.matrix.adapter_catch_up:_joined_since_checkpoint",
        &[],
        |call| {
            let (event, user): (Value, String) = (call.get("event")?, call.get("user_id")?);
            Some(is_new_here(&event, &user, call.get("saved_at")?).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.matrix.adapter_catch_up:select_catch_up_ids",
        &[],
        |call| {
            let limits = Limits {
                start: call.get("startup_ts")?,
                window: call.get("window")?,
                cap: call.get("cap")?,
                saved_at: call.get("saved_at")?,
                user: call.get("user_id")?,
            };
            Some(json!(missed(&call.get("sync_data")?, &limits)).into())
        },
    ),
    function!(
        "plugins.platforms.matrix.adapter_catch_up:_rate_limited",
        |call| { is_told_to_wait(&Live::argument(&call, "exc")).await }
    ),
    function!(
        "plugins.platforms.matrix.adapter_catch_up:_cursor_rejected",
        |call| { is_refused(&Live::argument(&call, "exc")).await }
    ),
    function!(
        "plugins.platforms.matrix.adapter_catch_up:MatrixCatchUp.start_connect",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                me.call::<IgnoredAny>("_exempt.clear", ()).await?;
                me.set("_skips", none_left_out()).await
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter_catch_up:MatrixCatchUp.take_exemption",
        |call| {
            let event: Value = call.get("event_id")?;
            let me = Live::argument(&call, "self");
            async {
                let is_missed: bool = me.call("_exempt.__contains__", [&event]).await?;
                if is_missed {
                    me.call::<IgnoredAny>("_exempt.discard", [event]).await?;
                }
                Step::Ok(is_missed)
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter_catch_up:MatrixCatchUp.count_skip",
        |call| {
            let age: f64 = call.get("age")?;
            let me = Live::argument(&call, "self");
            async {
                let skips: Skips = me.field("_skips").await?;
                let (count, oldest, newest) = skips.items;
                let items = json!([count + 1, oldest.0.max(age), newest.0.min(age)]);
                me.set("_skips", json!({"$tuple": items})).await
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter_catch_up:MatrixCatchUp.report_initial_sync",
        |call| {
            let has_keys: Value = call.get("encrypted")?;
            let me = Live::argument(&call, "self");
            async {
                me.call::<IgnoredAny>("_log_skips", ["initial sync"])
                    .await?;
                me.set("_backlog_open", has_keys).await
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter_catch_up:MatrixCatchUp.flush_backlog",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                if me.field("_backlog_open").await? {
                    me.set("_backlog_open", false).await?;
                    me.call::<IgnoredAny>("_log_skips", ["decrypted backlog"])
                        .await?;
                }
                Step::Ok(())
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter_catch_up:MatrixCatchUp._log_skips",
        |call| {
            let phase: String = call.get("phase")?;
            let me = Live::argument(&call, "self");
            async {
                let skips: Skips = me.field("_skips").await?;
                tell_left_out(&phase, &skips, me.field("window").await?);
                me.set("_skips", none_left_out()).await
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter_catch_up:MatrixCatchUp.prepare_store",
        |call| {
            let is_receiver: bool = call.get("inbound")?;
            prepare(&Live::argument(&call, "self"), is_receiver).await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter_catch_up:MatrixCatchUp.initial_sync",
        |call| { start(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.matrix.adapter_catch_up:MatrixCatchUp._since_sync",
        |call| { read_from(&Live::argument(&call, "self")).await }
    ),
];

const FILE: &str = "plugins.platforms.matrix.adapter_catch_up:";
/// The seconds before each new try.
const WAITS: [u32; 3] = [2, 4, 8];
/// How many missed messages the bot answers after a start.
const MOST: usize = 100;

/// How many messages were left out, and the ages of the oldest and of the newest one.
type Skips = Tuple<(u64, Float, Float)>;

fn none_left_out() -> Value {
    json!({"$tuple": [0, 0.0, {"$float": "inf"}]})
}

fn tell_left_out(phase: &str, skips: &Skips, window: i64) {
    let (count, oldest, newest) = &skips.items;
    if *count == 0 {
        return;
    }
    // The person who reads this line can switch the answers on, so it names the setting.
    let remedy = if window != 0 {
        format!(
            "those outside catch_up_window_seconds ({window}s), before the saved sync checkpoint, or over the replay cap were not delivered"
        )
    } else {
        "any sent while the gateway was offline were not delivered; set platforms.matrix.extra.catch_up_window_seconds to answer them after a restart".to_owned()
    };
    tracing::warn!(
        "Matrix: {phase} skipped {count} message(s) older than startup (oldest {:.0}s, newest {:.0}s before); {remedy}",
        oldest.0.trunc(),
        newest.0.trunc()
    );
}

/// The place in the messages where the last gateway stopped, and when it saved it.
async fn saved_place(folder: &Live<'_>, user: &Value) -> Option<Step<Option<Value>>> {
    let work = async {
        let file = folder.part_of("__truediv__", ["sync_token.json"]).await?;
        file.call_named::<String>("read_text", (), json!({"encoding": "utf-8-sig"}))
            .await
    };
    let content = match work.await {
        Ok(content) => content,
        Err(error) => {
            return match is_a(folder, &error, &["builtins:OSError", "builtins:ValueError"]).await {
                Ok(true) => Some(Ok(None)),
                Ok(false) => Some(Err(error)),
                Err(error) => Some(Err(error)),
            };
        }
    };
    let content = match parse(&content) {
        Ok(content) => content,
        Err(NoValue::OnlyPython) => return None,
        Err(_) => return Some(Ok(None)),
    };
    let token = content.get("next_batch").and_then(Value::as_str);
    let token = token.filter(|token| !token.is_empty() && content.get("user_id") == Some(user));
    let time = content.get("saved_at").filter(|time| time.is_number());
    Some(Ok(token
        .zip(time)
        .map(|(token, time)| json!({"$tuple": [token, time]}))))
}

/// `event["unsigned"]["prev_content"]` and the like. Python takes an empty dictionary for each part that is missing.
fn part<'a>(value: &'a Value, path: &[&str]) -> Option<&'a Value> {
    path.iter().try_fold(value, |value, name| value.get(name))
}

fn time_of(event: &Value) -> f64 {
    event
        .get("origin_server_ts")
        .and_then(number)
        .unwrap_or_default()
        / 1000.0
}

/// Whether two user names are the same.
fn is_same(name: &str, other: &str) -> bool {
    strip(name).to_lowercase() == strip(other).to_lowercase()
}

/// Whether the bot came into the room after the saved place.
fn is_new_here(event: &Value, user: &str, saved_at: f64) -> bool {
    let membership = |path| part(event, path).and_then(Value::as_str);
    event
        .get("type")
        .is_some_and(|kind| kind == "m.room.member")
        && is_same(&event.get("state_key").map_or_default(str_of), user)
        && membership(&["content", "membership"]) == Some("join")
        && membership(&["unsigned", "prev_content", "membership"]) != Some("join")
        && time_of(event) >= saved_at - 5.0
}

struct Limits {
    start: f64,
    window: f64,
    cap: usize,
    saved_at: f64,
    user: String,
}

/// The messages that the bot answers after a start. The clock of this computer can be some seconds wrong.
fn missed(data: &Value, limits: &Limits) -> Set<String> {
    let mut chosen: Vec<(f64, String)> = Vec::new();
    let (mut with_gaps, mut is_over) = (Vec::new(), false);
    let oldest = (limits.start - limits.window).max(limits.saved_at - 5.0);
    let none = Map::new();
    let rooms = part(data, &["rooms", "join"]).and_then(Value::as_object);
    for (room, data) in rooms.unwrap_or(&none) {
        if part(data, &["timeline", "limited"]).is_some_and(crate::python::is_true) {
            with_gaps.push(room.as_str());
        }
        let list = |path| part(data, path).and_then(Value::as_array);
        let events = list(&["timeline", "events"]).map_or(&[][..], Vec::as_slice);
        let state = list(&["state", "events"]).map_or(&[][..], Vec::as_slice);
        let mut all = events.iter().chain(state);
        if all.any(|event| is_new_here(event, &limits.user, limits.saved_at)) {
            continue;
        }
        let mut found: Vec<(f64, String)> = events
            .iter()
            .filter_map(|event| {
                let (kind, id) = (text_of(event.get("type")), text_of(event.get("event_id")));
                let time = time_of(event);
                let is_missed = ["m.room.message", "m.room.encrypted"].contains(&kind.as_str())
                    && !id.is_empty()
                    && !is_same(&text_of(event.get("sender")), &limits.user)
                    && oldest <= time
                    && time < limits.start - 5.0;
                is_missed.then_some((time, id))
            })
            .collect();
        is_over |= found.len() > limits.cap;
        found.sort_by(newest_first);
        found.truncate(limits.cap);
        chosen.append(&mut found);
    }
    if !with_gaps.is_empty() {
        tracing::info!(
            "Matrix: limited catch-up timelines (gaps not recovered): {}",
            with_gaps.join(", ")
        );
    }
    if is_over || chosen.len() > MOST {
        tracing::info!(
            "Matrix: catch-up overflow; keeping newest {} per room and {MOST} overall",
            limits.cap
        );
    }
    chosen.sort_by(newest_first);
    chosen.truncate(MOST);
    Set {
        items: chosen.into_iter().map(|(_, id)| id).collect(),
        is_frozen: false,
    }
}

fn newest_first(one: &(f64, String), other: &(f64, String)) -> Ordering {
    other.0.total_cmp(&one.0).then_with(|| other.1.cmp(&one.1))
}

/// Whether the server says that the bot asks too often.
async fn is_told_to_wait(error: &Live<'_>) -> Step<bool> {
    let status: Option<Value> = error.known_field("http_status").await?;
    if status.is_some_and(|status| status == 429) {
        return Ok(true);
    }
    let reason: Option<Value> = error.known_field("errcode").await?;
    let reason = reason.as_ref().and_then(Value::as_str);
    Ok(reason.is_some_and(|reason| reason.to_uppercase() == "M_LIMIT_EXCEEDED"))
}

/// Whether the server does not know the saved place any more.
async fn is_refused(error: &Live<'_>) -> Step<bool> {
    if error.is_one_of(&["builtins:ValueError"]).await? {
        return Ok(true);
    }
    let status: Option<Value> = error.known_field("http_status").await?;
    let is_no = status
        .and_then(|status| status.as_i64())
        .is_some_and(|status| (400..500).contains(&status));
    Ok(is_no && !is_told_to_wait(error).await?)
}

/// The class of the library that knows how far the bot read.
const PLACE: &str = "mautrix.client.state_store:MemorySyncStore";
const SAVE: &str = "plugins.platforms.matrix.adapter_catch_up:persistent_sync_store.<locals>.PersistentSyncStore.put_next_batch";

/// The place in the list of all events, which goes into a file before the bot sees the events.
async fn careful_store<'a>(folder: &Live<'a>) -> Step<Live<'a>> {
    let store = folder.other(PLACE).part_of("", ()).await?;
    let known = json!({"store": store, "store_dir": folder, "user_id": folder.given("user_id")});
    for flag in ["_checkpoint_failed", "_checkpoint_unlink_failed"] {
        store.set(flag, false).await?;
    }
    let save = store.callback(SAVE, known, &["token"]).await?;
    store.set("put_next_batch", save).await?;
    Ok(store)
}

/// Saves how far the bot read. A problem with the file does not stop the bot.
async fn save_place(store: &Live<'_>) -> Step<()> {
    let token: Value = store.given("token").field("").await?;
    if token == store.call::<Value>("get_next_batch", ()).await? {
        return Ok(());
    }
    let file = store
        .given("store_dir")
        .part_of("__truediv__", ["sync_token.json"])
        .await?;
    let path = async || store.function::<String>("builtins:str", [&file]).await;
    let write = async {
        let new = file.part_of("with_suffix", [".tmp"]).await?;
        let place = json!({
            "user_id": store.given("user_id"),
            "next_batch": token,
            "saved_at": store.function::<f64>(&format!("{FILE}time.time"), ()).await?,
        });
        let place: String = store
            .function(&format!("{FILE}json.dumps"), [place])
            .await?;
        new.call_named::<IgnoredAny>("write_text", [place], json!({"encoding": "utf-8"}))
            .await?;
        store
            .function::<IgnoredAny>(&format!("{FILE}replace"), (new, &file))
            .await?;
        Step::Ok(())
    };
    if let Err(error) = write.await {
        if !is_a(store, &error, &["builtins:OSError"]).await? {
            return Err(error);
        }
        let named = json!({"missing_ok": true});
        if let Err(error) = file.call_named::<IgnoredAny>("unlink", (), named).await {
            if !is_a(store, &error, &["builtins:OSError"]).await? {
                return Err(error);
            }
            if !store.is_on("_checkpoint_unlink_failed").await? {
                tracing::error!(
                    "Matrix: could not remove stale catch-up checkpoint {}; a restart may repeat up to 100 messages",
                    path().await?
                );
            }
            store.set("_checkpoint_unlink_failed", true).await?;
        }
        if !store.is_on("_checkpoint_failed").await? {
            tracing::warn!(
                "Matrix: could not save catch-up checkpoint {}; catch-up after a restart is skipped until a \
                 checkpoint is saved again",
                path().await?
            );
        }
        store.set("_checkpoint_failed", true).await?;
    } else {
        for flag in ["_checkpoint_failed", "_checkpoint_unlink_failed"] {
            store.set(flag, false).await?;
        }
    }
    store
        .other(&format!("{PLACE}.put_next_batch"))
        .run("", (store, token))
        .await
}

/// Gives the library a place to save how far the bot read. An adapter that only sends leaves the saved place alone.
async fn prepare(me: &Live<'_>, is_receiver: bool) -> Step<()> {
    let is_active = is_receiver && me.field::<i64>("window").await? != 0;
    me.set("active", is_active).await?;
    let folder = me.given("store_dir");
    if is_active {
        let store = me
            .other(&format!("{FILE}persistent_sync_store"))
            .part_of("", (folder, me.given("user_id")))
            .await?;
        return me.given("client").set("sync_store", store).await;
    }
    if !is_receiver {
        return Ok(());
    }
    let file = folder.part_of("__truediv__", ["sync_token.json"]).await?;
    let work = async {
        if file.call("exists", ()).await? {
            file.call::<IgnoredAny>("unlink", ()).await?;
        }
        Step::Ok(())
    };
    if let Err(error) = work.await {
        if !is_a(me, &error, &["builtins:OSError"]).await? {
            return Err(error);
        }
        tracing::warn!(
            "Matrix: could not remove disabled catch-up checkpoint {} (re-enabling catch-up may repeat messages): {}",
            me.function::<String>("builtins:str", [&file]).await?,
            me.function::<String>("builtins:str", [&error]).await?
        );
    }
    Ok(())
}

/// The first answer of the server after a start: from the saved place, or without the missed messages.
async fn start(me: &Live<'_>) -> Step<Value> {
    let (client, rooms) = (me.given("client"), me.given("joined_rooms"));
    let user = me.given("user_id");
    let place: Option<Tuple<(String, f64)>> = if me.field("active").await? {
        me.function(&format!("{FILE}load_since"), (me.given("store_dir"), &user))
            .await?
    } else {
        None
    };
    let data = match &place {
        Some(place) => me.make("_since_sync", (&client, &place.items.0)).await?,
        None => None,
    };
    let (Some(data), Some(place)) = (data, place) else {
        let named = json!({"timeout": 10_000, "full_state": true});
        let data = client.make_named("sync", (), named).await?;
        if let Some(data) = &data
            && data.is_one_of(&["builtins:dict"]).await?
        {
            rooms.call::<IgnoredAny>("clear", ()).await?;
        }
        return Ok(json!(data));
    };
    rooms.call::<IgnoredAny>("clear", ()).await?;
    let work = async {
        let known = client.part_of("get_joined_rooms", ()).await?;
        rooms.call::<IgnoredAny>("update", [known]).await
    };
    if let Err(error) = except(work.await)? {
        tracing::warn!(
            "Matrix: could not list joined rooms after the catch-up sync (quiet rooms are added when they next sync): {}",
            error.text()
        );
    }
    let named = json!({"saved_at": place.items.1, "user_id": user});
    let args = (
        &data,
        me.given("startup_ts"),
        me.field::<Value>("window").await?,
    );
    let missed = me
        .other(&format!("{FILE}select_catch_up_ids"))
        .part_of_named("", args, named)
        .await?;
    me.set("_exempt", missed).await?;
    Ok(json!(data))
}

/// Reads from the saved place, with some new tries. `None` is a place that the bot cannot use.
async fn read_from(me: &Live<'_>) -> Step<Value> {
    let named = json!({"since": me.given("token"), "timeout": 10_000, "full_state": true});
    let client = me.given("client");
    let mut waits = WAITS.iter();
    loop {
        let work = async {
            let data = client.make_named("sync", (), named.clone()).await?;
            match data {
                Some(data) if data.is_one_of(&["builtins:dict"]).await? => Ok(json!(data)),
                _ => Err(HermesError::new(
                    "builtins:ValueError",
                    "unexpected sync response type",
                )),
            }
        };
        let error = match except(work.await)? {
            Ok(data) => return Ok(data),
            Err(error) => error,
        };
        let ask = async |name: &str| {
            me.function::<bool>(&format!("{FILE}{name}"), [&error])
                .await
        };
        if ask("_cursor_rejected").await? {
            tracing::warn!(
                "Matrix: saved catch-up cursor rejected; falling back to initial sync: {}",
                error.text()
            );
            return Ok(Value::Null);
        }
        let Some(wait) = waits.next() else {
            if ask("_rate_limited").await? {
                let text = "Matrix catch-up sync still rate-limited; the saved cursor is kept and the reconnect retries it";
                return Err(
                    HermesError::new(&format!("{FILE}CatchUpRateLimited"), text).because(&error)
                );
            }
            tracing::warn!(
                "Matrix: catch-up sync failed {} times; falling back to initial sync, so messages sent while the gateway was offline are not replayed: {}",
                WAITS.len() + 1,
                error.text()
            );
            return Ok(Value::Null);
        };
        tracing::info!(
            "Matrix: catch-up sync failed ({}); retrying in {wait}s",
            error.text()
        );
        me.function::<IgnoredAny>(&format!("{FILE}sleep"), [wait])
            .await?;
    }
}
