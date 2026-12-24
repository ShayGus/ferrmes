//! A task that comes back in one chat after some time: `hermes_cli.heartbeat`.

use ferrmes_commands::function;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    goals::store::shared,
    held::{Held, as_dict, fields, fill, float, int},
    loose::{Float, dict, text},
    python::{json_dumps_utf8, pattern, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::plain,
        values::{Record, Set, Tuple},
    },
    step::{Step, except, read_each},
};
use std::sync::LazyLock;

const MODULE: &str = "hermes_cli.heartbeat";
const PREFIX: &str = "heartbeat:";

/// Reads arguments and calls a method of the manager.
macro_rules! method {
    ($name:literal, |$manager:ident $(, $param:ident: $type:ty)*| $work:expr) => {
        function!(concat!("hermes_cli.heartbeat:HeartbeatManager.", $name), |call| {
            $(let $param: $type = call.get(stringify!($param))?;)*
            let me = Live::argument(&call, "self");
            async {
                #[allow(unused_mut, reason = "some methods only read")]
                let mut $manager = Manager::read(me).await?;
                $work
            }
            .await
        })
    };
}

pub const RULES: &[Rule] = &[
    plain!(
        "hermes_cli.heartbeat:parse_interval",
        &[],
        |call, text: Option<String>| {
            seconds(&text.unwrap_or_default()).map(|time| if time < 60 { -1 } else { time })
        }
    ),
    plain!(
        "hermes_cli.heartbeat:interval_seconds",
        &[],
        |call, text: Option<String>| { seconds(&text.unwrap_or_default()) }
    ),
    plain!(
        "hermes_cli.heartbeat:format_interval",
        &[],
        |call, seconds: Float| short(cut(seconds.0))
    ),
    function!("hermes_cli.heartbeat:HeartbeatState.to_json", |call| {
        let state = fields(&Live::argument(&call, "self")).await.map(as_dict);
        state.map(|state| json_dumps_utf8(&state).unwrap_or_default())
    }),
    function!("hermes_cli.heartbeat:HeartbeatState.from_json", |call| {
        let raw: String = call.get("raw")?;
        from_json(&Live::argument(&call, "cls"), &raw).await
    }),
    function!("hermes_cli.heartbeat:HeartbeatState.is_due", |call| {
        let (state, now): (Record<Beat>, Option<Float>) = (call.get("self")?, call.get("now")?);
        let near = Live::name(&call, "hermes_cli.heartbeat:time.time");
        is_due(&near, &state.fields, now.map(|now| now.0)).await
    }),
    function!(
        "hermes_cli.heartbeat:HeartbeatState.render_prompt",
        |call| {
            let state: Record<Beat> = call.get("self")?;
            prompt(&Live::argument(&call, "self"), &state.fields).await
        }
    ),
    function!("hermes_cli.heartbeat:_get_session_db", |call| {
        let near = Live::name(&call, "hermes_cli.heartbeat:logger");
        async {
            match except(shared(&near).await)? {
                Ok(store) => Ok(store),
                Err(error) => {
                    let line = (
                        "HeartbeatManager: store bootstrap failed (%s)",
                        error.text(),
                    );
                    near.call::<()>("debug", line).await.map(|()| None)
                }
            }
        }
        .await
    }),
    function!("hermes_cli.heartbeat:load_heartbeat", |call| {
        let id: Option<String> = call.get("session_id")?;
        load(
            &Live::name(&call, "hermes_cli.heartbeat:HeartbeatState"),
            &id.unwrap_or_default(),
        )
        .await
    }),
    function!("hermes_cli.heartbeat:store_active_heartbeat_ids", |call| {
        active_ids(&Live::argument(&call, "db")).await
    }),
    function!("hermes_cli.heartbeat:store_has_active_heartbeat", |call| {
        let store = Live::argument(&call, "db");
        let ids = store.function::<Option<Set<String>>>(
            "hermes_cli.heartbeat:store_active_heartbeat_ids",
            [&store],
        );
        ids.await
            .map(|ids| ids.is_none_or(|ids| !ids.items.is_empty()))
    }),
    function!("hermes_cli.heartbeat:save_heartbeat", |call| {
        let id: Option<String> = call.get("session_id")?;
        save(&Live::argument(&call, "state"), &id.unwrap_or_default()).await
    }),
    function!("hermes_cli.heartbeat:HeartbeatManager.__init__", |call| {
        let id: Value = call.get("session_id")?;
        let me = Live::argument(&call, "self");
        async {
            me.set("session_id", &id).await?;
            let state = own(&me, "load_heartbeat").make("", [id]).await?;
            me.set("_state", state).await?;
            me.set("_last_claim", Value::Null).await
        }
        .await
    }),
    function!("hermes_cli.heartbeat:HeartbeatManager.state", |call| {
        Live::argument(&call, "self").child("_state").await
    }),
    method!("has_heartbeat", |manager| Ok(
        manager.is("active") || manager.is("paused")
    )),
    method!("is_active", |manager| Ok(manager.is("active"))),
    method!("status_line", |manager| manager.status_line().await),
    method!("set", |manager,
                    prompt: Option<String>,
                    interval_seconds: Value| {
        manager
            .start(&prompt.unwrap_or_default(), int(Some(&interval_seconds))?)
            .await
    }),
    method!("_set_status", |manager, status: String, reanchor: bool| {
        manager.change(&status, reanchor).await
    }),
    method!("pause", |manager| manager.change("paused", false).await),
    method!("resume", |manager| manager.change("active", true).await),
    method!("clear", |manager| {
        let is_cleared = manager.change("cleared", false).await?.is_some();
        manager.me.set("_state", Value::Null).await?;
        Ok(is_cleared)
    }),
    method!("due_prompt", |manager, now: Option<Float>| {
        let lock = own(&manager.me, "_CLAIM_LOCK");
        lock.hold("", manager.due(now.map(|now| now.0))).await
    }),
    method!("abandon_fire", |manager| manager.abandon().await),
    function!(
        "hermes_cli.heartbeat:migrate_heartbeat_to_session",
        |call| {
            let (old, new): (Option<String>, Option<String>) =
                (call.get("old_session_id")?, call.get("new_session_id")?);
            let near = Live::name(&call, "hermes_cli.heartbeat:HeartbeatState");
            move_beat(&near, &old.unwrap_or_default(), &new.unwrap_or_default()).await
        }
    ),
];

fn own<'a>(near: &Live<'a>, name: &str) -> Live<'a> {
    near.other(&format!("{MODULE}:{name}"))
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "Python cuts the number in the same way"
)]
fn cut(time: f64) -> i64 {
    time as i64
}

/// The seconds of a time such as `10m` or `every 2 hours`.
pub fn seconds(text: &str) -> Option<i64> {
    static TIME: LazyLock<Regex> = LazyLock::new(|| {
        pattern(
            r"(?i)^\s*(?:every\s+)?(\d+(?:\.\d+)?)\s*(s|sec|secs|seconds?|m|min|mins|minutes?|h|hr|hrs|hours?|d|days?)\s*$",
        )
    });
    let found = TIME.captures(text)?;
    let unit = match found[2].to_lowercase().chars().next()? {
        's' => 1.0,
        'm' => 60.0,
        'h' => 3600.0,
        _ => 86400.0,
    };
    found[1].parse::<f64>().ok().map(|count| cut(count * unit))
}

/// The time in its largest whole unit, such as `10m`.
fn short(time: i64) -> String {
    let units = [(86400, "d"), (3600, "h"), (60, "m"), (1, "s")];
    let unit = units.into_iter().find(|(unit, _)| time % unit == 0);
    unit.map_or_default(|(unit, name)| format!("{}{name}", time / unit))
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Beat {
    pub prompt: String,
    pub interval_seconds: i64,
    pub status: String,
    pub created_at: f64,
    pub last_fired_at: f64,
    pub fire_count: i64,
}

impl Beat {
    /// The last time that it came, or the time of its start.
    pub fn last(&self) -> f64 {
        if self.last_fired_at == 0.0 {
            self.created_at
        } else {
            self.last_fired_at
        }
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "a time between two beats is short"
    )]
    pub fn interval(&self) -> f64 {
        self.interval_seconds as f64
    }
}

async fn time(near: &Live<'_>) -> Step<f64> {
    near.function::<Float>("hermes_cli.heartbeat:time.time", ())
        .await
        .map(|time| time.0)
}

async fn is_due(near: &Live<'_>, beat: &Beat, now: Option<f64>) -> Step<bool> {
    if beat.status != "active" || beat.prompt.is_empty() || beat.interval_seconds <= 0 {
        return Ok(false);
    }
    let now = match now {
        Some(now) => now,
        None => time(near).await?,
    };
    Ok(now - beat.last() >= beat.interval())
}

async fn prompt(near: &Live<'_>, beat: &Beat) -> Step<String> {
    let template: String = own(near, "HEARTBEAT_PROMPT_TEMPLATE").field("").await?;
    Ok(fill(
        &template,
        &[
            ("interval", &short(beat.interval_seconds)),
            ("prompt", &beat.prompt),
        ],
    ))
}

async fn from_json<'a>(class: &Live<'a>, raw: &str) -> Step<Option<Live<'a>>> {
    let data: Value = class
        .function("hermes_cli.heartbeat:json.loads", [raw])
        .await?;
    let data = dict(&data).ok_or_else(|| {
        let text = format!(
            "'{}' object has no attribute 'get'",
            crate::python::class_name(&data)
        );
        HermesError::new("builtins:AttributeError", text)
    })?;
    let status = data.get("status").map_or_default(text);
    let named = json!({
        "prompt": data.get("prompt").map_or_default(text),
        "interval_seconds": int(data.get("interval_seconds"))?,
        "status": if status.is_empty() { "active".to_owned() } else { status },
        "created_at": float(data.get("created_at"))?,
        "last_fired_at": float(data.get("last_fired_at"))?,
        "fire_count": int(data.get("fire_count"))?,
    });
    class.make_named("", (), named).await
}

async fn load<'a>(near: &Live<'a>, id: &str) -> Step<Option<Live<'a>>> {
    if id.is_empty() {
        return Ok(None);
    }
    let Some(store) = own(near, "_get_session_db").make("", ()).await? else {
        return Ok(None);
    };
    let raw = match except(
        store
            .call::<Option<String>>("state_meta.get", [format!("{PREFIX}{id}")])
            .await,
    )? {
        Ok(raw) => raw.filter(|raw| !raw.is_empty()),
        Err(error) => {
            let line = ("HeartbeatManager: get_meta failed: %s", error.text());
            own(near, "logger").call::<()>("debug", line).await?;
            None
        }
    };
    let Some(raw) = raw else {
        return Ok(None);
    };
    match except(
        own(near, "HeartbeatState")
            .part_of("from_json", [raw])
            .await,
    )? {
        Ok(beat) => {
            let status: String = beat.field("status").await?;
            Ok((status != "cleared").then_some(beat))
        }
        Err(error) => {
            let text = "HeartbeatManager: could not parse stored heartbeat for %s: %s";
            own(near, "logger")
                .call::<()>("warning", (text, id, error.text()))
                .await?;
            Ok(None)
        }
    }
}

/// The chats with an active heartbeat, or nothing when one of the rows is unclear.
async fn active_ids(store: &Live<'_>) -> Step<Option<Set<String>>> {
    let rows = store.part_of("state_meta.list_prefix", [PREFIX]).await?;
    let rows: Vec<Tuple<(String, String)>> = read_each(&rows, &["key", "value"]).await?;
    let mut items = Vec::new();
    for row in rows {
        let (key, value) = row.items;
        let beat = own(store, "HeartbeatState")
            .part_of("from_json", [value])
            .await;
        let status = match beat {
            Ok(beat) => beat.field::<Value>("status").await?,
            Err(error) => {
                let unclear = [
                    "AttributeError",
                    "TypeError",
                    "ValueError",
                    "OverflowError",
                    "JSONDecodeError",
                ];
                if unclear.contains(&error.class_name()) {
                    return Ok(None);
                }
                return Err(error);
            }
        };
        if status == "active" {
            items.push(key.strip_prefix(PREFIX).unwrap_or_default().to_owned());
        }
    }
    Ok(Some(Set {
        items,
        is_frozen: false,
    }))
}

async fn save(beat: &Live<'_>, id: &str) -> Step<()> {
    if id.is_empty() {
        return Ok(());
    }
    let Some(store) = own(beat, "_get_session_db").make("", ()).await? else {
        let warn = beat.other("hermes_cli.goals.manager:_warn_dropped_write");
        return warn.call("", ("HeartbeatManager", "heartbeat", id)).await;
    };
    let write = async {
        let text: String = beat.call("to_json", ()).await?;
        store
            .call::<Value>("state_meta.set", (format!("{PREFIX}{id}"), text))
            .await
    };
    if let Err(error) = except(write.await)? {
        let line = ("HeartbeatManager: set_meta failed: %s", error.text());
        own(beat, "logger").call::<()>("debug", line).await?;
    }
    Ok(())
}

struct Manager<'a> {
    me: Live<'a>,
    beat: Option<Held<'a, Beat>>,
}

impl<'a> Manager<'a> {
    async fn read(me: Live<'a>) -> Step<Self> {
        let beat = Held::of(&me, "_state").await?;
        Ok(Self { me, beat })
    }

    fn is(&self, status: &str) -> bool {
        self.beat
            .as_ref()
            .is_some_and(|beat| beat.now.status == status)
    }

    async fn save(&mut self) -> Step<Option<Live<'a>>> {
        let Some(beat) = &mut self.beat else {
            return Ok(None);
        };
        beat.write().await?;
        let id: Value = self.me.field("session_id").await?;
        own(&self.me, "save_heartbeat")
            .call::<Value>("", (id, &beat.live))
            .await?;
        Ok(Some(beat.live.clone()))
    }

    async fn status_line(&self) -> Step<String> {
        let Some(Held { now: beat, .. }) = &self.beat else {
            return Ok(
                "No heartbeat. Set one with /heartbeat every <interval> <prompt>.".to_owned(),
            );
        };
        let every = short(beat.interval_seconds);
        let fired = if beat.fire_count == 0 {
            String::new()
        } else {
            format!(", fired {}×", beat.fire_count)
        };
        if beat.status == "active" {
            let next = cut(beat.last() + beat.interval() - time(&self.me).await?).max(0);
            return Ok(format!(
                "♥ Heartbeat (every {every}, next in ~{next}s{fired}): {}",
                beat.prompt
            ));
        }
        let icon = if beat.status == "paused" { "⏸ " } else { "" };
        Ok(format!(
            "{icon}Heartbeat ({}, every {every}{fired}): {}",
            beat.status, beat.prompt
        ))
    }

    async fn start(&mut self, prompt: &str, interval: i64) -> Step<Option<Live<'a>>> {
        let prompt = strip(prompt);
        if prompt.is_empty() {
            return Err(HermesError::new(
                "builtins:ValueError",
                "heartbeat prompt is empty",
            ));
        }
        if interval < 60 {
            return Err(HermesError::new(
                "builtins:ValueError",
                "interval must be at least 60s",
            ));
        }
        let named = json!({
            "prompt": prompt,
            "interval_seconds": interval,
            "status": "active",
            "created_at": time(&self.me).await?,
        });
        let beat = own(&self.me, "HeartbeatState")
            .part_of_named("", (), named)
            .await?;
        self.me.set("_state", &beat).await?;
        self.beat = Some(Held::read(beat).await?);
        self.save().await
    }

    async fn change(&mut self, status: &str, is_new: bool) -> Step<Option<Live<'a>>> {
        if self.beat.is_none() {
            return Ok(None);
        }
        let lock = own(&self.me, "_CLAIM_LOCK");
        let work = async {
            let now = if is_new {
                Some(time(&self.me).await?)
            } else {
                None
            };
            if let Some(beat) = &mut self.beat {
                beat.now.status = status.to_owned();
                beat.now.last_fired_at = now.unwrap_or(beat.now.last_fired_at);
            }
            self.save().await
        };
        lock.hold("", work).await
    }

    /// The row in the database, and whether it is still the one that this manager knows.
    async fn stored(&self, known: &Beat) -> Step<(Option<Live<'a>>, bool)> {
        let id: Value = self.me.field("session_id").await?;
        let Some(stored) = own(&self.me, "load_heartbeat").make("", [id]).await? else {
            return Ok((None, false));
        };
        let beat = Held::<Beat>::read(stored).await?;
        #[expect(clippy::float_cmp, reason = "the same time is the same beat")]
        let is_same = beat.now.last_fired_at == known.last_fired_at;
        let is_same =
            is_same && beat.now.fire_count == known.fire_count && beat.now.status == "active";
        Ok((Some(beat.live), is_same))
    }

    /// The prompt if it is time for it. Only one of the drivers gets it.
    async fn due(&mut self, now: Option<f64>) -> Step<Option<String>> {
        let Some(known) = self.beat.as_ref().map(|beat| beat.now.clone()) else {
            return Ok(None);
        };
        if !is_due(&self.me, &known, now).await? {
            return Ok(None);
        }
        let (stored, is_same) = self.stored(&known).await?;
        if !is_same {
            self.me.set("_state", stored).await?;
            return Ok(None);
        }
        let claim = Tuple {
            items: (known.last_fired_at, known.fire_count),
        };
        self.me.set("_last_claim", claim).await?;
        let now = match now {
            Some(now) => now,
            None => time(&self.me).await?,
        };
        if let Some(beat) = &mut self.beat {
            beat.now.last_fired_at = now;
            beat.now.fire_count += 1;
        }
        self.save().await?;
        prompt(&self.me, &known).await.map(Some)
    }

    /// The turn of the last beat did not start, so the beat is due again.
    async fn abandon(&mut self) -> Step<bool> {
        let claim: Option<Tuple<(f64, i64)>> = self.me.field("_last_claim").await?;
        let (Some(claim), Some(known)) = (claim, self.beat.as_ref().map(|beat| beat.now.clone()))
        else {
            return Ok(false);
        };
        if !self.stored(&known).await?.1 {
            return Ok(false);
        }
        if let Some(beat) = &mut self.beat {
            (beat.now.last_fired_at, beat.now.fire_count) = claim.items;
        }
        self.me.set("_last_claim", Value::Null).await?;
        self.save().await.map(|_| true)
    }
}

/// Gives a heartbeat to the chat that goes on for another one.
async fn move_beat(near: &Live<'_>, old: &str, new: &str) -> Step<bool> {
    if old.is_empty() || new.is_empty() || old == new {
        return Ok(false);
    }
    let work = async {
        let (load, save) = (own(near, "load_heartbeat"), own(near, "save_heartbeat"));
        let Some(beat) = load.make("", [old]).await? else {
            return Ok(false);
        };
        if load.make("", [new]).await?.is_some() {
            return Ok(false);
        }
        save.call::<Value>("", (new, &beat)).await?;
        beat.set("status", "cleared").await?;
        save.call::<Value>("", (old, beat)).await?;
        Ok(true)
    };
    match except(work.await)? {
        Ok(is_moved) => Ok(is_moved),
        Err(error) => {
            let line = ("HeartbeatManager: migration failed: %s", error.text());
            own(near, "logger").call::<()>("debug", line).await?;
            Ok(false)
        }
    }
}
