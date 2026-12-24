//! A task that repeats in one chat until it is done, the command `/loop`: `hermes_cli.loops`.

use ferrmes_commands::function;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::sync::LazyLock;

use crate::{
    goals::store::shared,
    heartbeat::{self, Beat},
    held::{Held, fill, int, plural},
    loose::{Float, to_text},
    python::{integer, pattern, quoted, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::plain,
        values::{Record, Tuple, is_true},
    },
    step::{Step, except, read_each},
};

const MODULE: &str = "hermes_cli.loops";
const PREFIX: &str = "loop:";

/// Reads arguments and calls a method of the manager.
macro_rules! method {
    ($name:literal, |$manager:ident $(, $param:ident: $type:ty)*| $work:expr) => {
        function!(concat!("hermes_cli.loops:LoopManager.", $name), |call| {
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
        "hermes_cli.loops:parse_interval_token",
        &[],
        |call, token: Option<String>| { interval(&token.unwrap_or_default()) }
    ),
    plain!("hermes_cli.loops:parse_loop_args", &[], |call,
                                                     text: Option<
        String,
    >| {
        Wish::parse(&text.unwrap_or_default())
    }),
    plain!(
        "hermes_cli.loops:format_interval",
        &[],
        |call, seconds: Float| short(seconds.0)
    ),
    function!("hermes_cli.loops:_loops_config", |call| {
        let load = Live::name(&call, "hermes_cli.config:load_config");
        let config = except(load.call::<Value>("", ()).await);
        config.map(
            |config| match config.unwrap_or_default().get_mut("loops").map(Value::take) {
                Some(Value::Object(section)) => section,
                _ => Map::new(),
            },
        )
    }),
    function!("hermes_cli.loops:_config_int", |call| {
        let (key, default, floor): (String, i64, i64) =
            (call.get("key")?, call.get("default")?, call.get("floor")?);
        setting(
            &Live::name(&call, "hermes_cli.loops:_loops_config"),
            &key,
            default,
            floor,
        )
        .await
    }),
    function!("hermes_cli.loops:min_interval_seconds", |call| {
        setting(
            &Live::name(&call, "hermes_cli.loops:_loops_config"),
            "min_interval_seconds",
            30,
            5,
        )
        .await
    }),
    function!("hermes_cli.loops:max_ticks_default", |call| {
        setting(
            &Live::name(&call, "hermes_cli.loops:_loops_config"),
            "max_ticks",
            100,
            0,
        )
        .await
    }),
    function!("hermes_cli.loops:self_paced_floor_seconds", |call| {
        setting(
            &Live::name(&call, "hermes_cli.loops:_loops_config"),
            "self_paced_floor_seconds",
            60,
            10,
        )
        .await
    }),
    function!("hermes_cli.loops:self_paced_ceiling_seconds", |call| {
        ceiling(&Live::name(&call, "hermes_cli.loops:_loops_config")).await
    }),
    Rule::plain("hermes_cli.loops:LoopState.cadence_label", &[], |call| {
        let state: Record<Loop> = call.get("self")?;
        crate::rules::Answer::of(&state.fields.cadence())
    }),
    function!("hermes_cli.loops:LoopState.remaining_label", |call| {
        let state: Record<Loop> = call.get("self")?;
        remaining(&Live::argument(&call, "self"), &state.fields).await
    }),
    plain!(
        "hermes_cli.loops:_meta_key",
        &[],
        |call, session_id: String| format!("{PREFIX}{session_id}")
    ),
    function!("hermes_cli.loops:_get_session_db", |call| {
        shared(&Live::name(&call, "hermes_cli.loops:logger")).await
    }),
    function!("hermes_cli.loops:_db_op", |call| {
        let label: String = call.get("label")?;
        let work = Live::argument(&call, "fn");
        async {
            match except(work.make("", ()).await)? {
                Ok(answer) => Ok(answer),
                Err(error) => {
                    failed(&work, &label, &error).await?;
                    Ok(work.given_or_none("default"))
                }
            }
        }
        .await
    }),
    function!("hermes_cli.loops:_parse_state", |call| {
        let (raw, id): (String, String) = (call.get("raw")?, call.get("session_id")?);
        parsed(&Live::name(&call, "hermes_cli.loops:LoopState"), &raw, &id).await
    }),
    function!("hermes_cli.loops:_load_raw", |call| {
        let id: Option<String> = call.get("session_id")?;
        let near = Live::name(&call, "hermes_cli.loops:LoopState");
        load(&near, &id.unwrap_or_default())
            .await
            .map(|items| Tuple { items })
    }),
    function!("hermes_cli.loops:load_loop", |call| {
        let id: Option<String> = call.get("session_id")?;
        load(
            &Live::name(&call, "hermes_cli.loops:LoopState"),
            &id.unwrap_or_default(),
        )
        .await
        .map(|(state, _)| state)
    }),
    function!("hermes_cli.loops:save_loop", |call| {
        let id: Option<String> = call.get("session_id")?;
        save(&Live::argument(&call, "state"), &id.unwrap_or_default()).await
    }),
    function!("hermes_cli.loops:clear_loop", |call| {
        let id: Option<String> = call.get("session_id")?;
        clear(
            &Live::name(&call, "hermes_cli.loops:LoopState"),
            &id.unwrap_or_default(),
        )
        .await
    }),
    function!("hermes_cli.loops:list_active_loops", |call| {
        active(&Live::name(&call, "hermes_cli.loops:LoopState")).await
    }),
    function!("hermes_cli.loops:store_has_active_loop", |call| {
        has_active(&Live::argument(&call, "db")).await
    }),
    function!("hermes_cli.loops:migrate_loop_to_session", |call| {
        let (old, new, reason): (Option<String>, Option<String>, String) = (
            call.get("old_session_id")?,
            call.get("new_session_id")?,
            call.get("reason")?,
        );
        let near = Live::name(&call, "hermes_cli.loops:LoopState");
        move_loop(
            &near,
            &old.unwrap_or_default(),
            &new.unwrap_or_default(),
            &reason,
        )
        .await
    }),
    plain!("hermes_cli.loops:_ticks_label", &[], |call, n: i64| ticks(
        n
    )),
    plain!(
        "hermes_cli.loops:_dash",
        &[],
        |call, reason: Option<String>| dash(reason.as_deref())
    ),
    plain!(
        "hermes_cli.loops:response_signals_complete",
        &[],
        |call, response: Option<String>| { is_complete(&response.unwrap_or_default()) }
    ),
    plain!(
        "hermes_cli.loops:_digest_response",
        &[],
        |call, response: Option<String>| { digest(&response.unwrap_or_default()) }
    ),
    function!("hermes_cli.loops:LoopManager.__init__", |call| {
        let id: Value = call.get("session_id")?;
        let me = Live::argument(&call, "self");
        async {
            me.set("session_id", id).await?;
            refresh(&me).await
        }
        .await
    }),
    function!("hermes_cli.loops:LoopManager.state", |call| {
        Live::argument(&call, "self").child("_state").await
    }),
    function!("hermes_cli.loops:LoopManager.refresh", |call| refresh(
        &Live::argument(&call, "self")
    )
    .await),
    method!("is_active", |manager| Ok(manager.is("active"))),
    method!("has_loop", |manager| Ok(manager.has_loop())),
    method!("_save", |manager| manager.save().await),
    method!("_save_claimed", |manager| manager.save_claimed().await),
    method!("owns_tick", |manager, claim: Option<String>| {
        let claim = claim.unwrap_or_default();
        Ok(!claim.is_empty()
            && manager.now().is_some_and(|state| {
                state.status == "active" && state.awaiting_response && state.queued_turn == claim
            }))
    }),
    method!("status_line", |manager| manager.status_line().await),
    method!("set", |manager,
                    prompt: Option<String>,
                    interval_seconds: Value,
                    times: Value,
                    until: Option<String>,
                    route: Option<Map<String, Value>>,
                    forever: bool,
                    later: bool| {
        let every = match &interval_seconds {
            Value::Null => None,
            value => Some(int(Some(value))?),
        };
        let wish = Wish {
            prompt: prompt.unwrap_or_default(),
            interval_seconds: every,
            times: int(Some(&times))?,
            until: until.unwrap_or_default(),
            error: None,
            forever,
            later,
        };
        manager.start(&wish, route.unwrap_or_default()).await
    }),
    method!("pause", |manager, reason: Option<String>| {
        if !manager.has_loop() {
            return Ok(None);
        }
        manager.change(|state| {
            state.status = "paused".to_owned();
            state.paused_reason = reason;
            state.release();
        });
        manager.save().await
    }),
    method!("resume", |manager| manager.resume().await),
    method!("clear", |manager| {
        if manager.now().is_none_or(|state| state.status == "cleared") {
            return Ok(false);
        }
        manager.change(|state| state.status = "cleared".to_owned());
        manager.save().await?;
        manager.me.set("_state", Value::Null).await?;
        Ok(true)
    }),
    method!("is_due", |manager, now: Option<Float>| manager
        .is_due(now.map(|now| now.0))
        .await),
    method!("fire_tick", |manager| manager.fire().await),
    method!("abandon_tick", |manager, keep_due: bool| manager
        .abandon(keep_due)
        .await),
    method!("_stop", |manager,
                      status: String,
                      reason: String,
                      message: String| {
        manager.stop(&status, reason, message).await
    }),
    method!("_claim_lost", |manager| Ok(manager.lost())),
    method!("complete_tick", |manager, last_response: Option<String>| {
        manager.complete(&last_response.unwrap_or_default()).await
    }),
    function!("hermes_cli.loops:goal_blocks_loop_tick", |call| {
        let id: Value = call.get("session_id")?;
        let class = Live::name(&call, "hermes_cli.goals:GoalManager");
        async {
            let work = async {
                let goals = class
                    .part_of_named("", (), json!({"session_id": id}))
                    .await?;
                Ok(goals.call::<bool>("is_active", ()).await?
                    && !goals.call::<bool>("is_waiting", ()).await?)
            };
            except(work.await).map(std::result::Result::unwrap_or_default)
        }
        .await
    }),
    function!("hermes_cli.loops:_pause_output", |call| pause_text(
        &Live::argument(&call, "mgr")
    )
    .await),
    function!("hermes_cli.loops:_resume_output", |call| resume_text(
        &Live::argument(&call, "mgr")
    )
    .await),
    function!("hermes_cli.loops:_saved_heartbeat_line", |call| {
        let state: Record<Beat> = call.get("hb")?;
        beat_line(&Live::argument(&call, "hb"), &state.fields).await
    }),
    function!("hermes_cli.loops:heartbeat_control_output", |call| {
        let word: String = call.get("word")?;
        beat_text(&Live::argument(&call, "heartbeat"), &word).await
    }),
    function!("hermes_cli.loops:_heartbeat_control", |call| {
        let word: String = call.get("word")?;
        control_beat(
            &Live::argument(&call, "mgr"),
            Live::optional(&call, "heartbeat"),
            &word,
        )
        .await
    }),
    function!("hermes_cli.loops:dispatch_loop_command", |call| {
        let (args, route): (Option<String>, Value) = (call.get("args")?, call.get("route")?);
        let args = args.unwrap_or_default();
        dispatch(
            &Live::argument(&call, "mgr"),
            strip(&args),
            route,
            Live::optional(&call, "heartbeat"),
        )
        .await
    }),
];

fn own<'a>(near: &Live<'a>, name: &str) -> Live<'a> {
    near.other(&format!("{MODULE}:{name}"))
}

async fn time(near: &Live<'_>) -> Step<f64> {
    near.function::<Float>("hermes_cli.loops:time.time", ())
        .await
        .map(|time| time.0)
}

async fn failed(near: &Live<'_>, label: &str, error: &HermesError) -> Step<()> {
    own(near, "logger")
        .call("debug", ("LoopManager: %s failed: %s", label, error.text()))
        .await
}

/// The seconds of a time such as `1h30m`. A number alone is a word of the prompt.
fn interval(token: &str) -> Option<i64> {
    static TIME: LazyLock<Regex> =
        LazyLock::new(|| pattern(r"(?i)^(?:(\d+)h)?(?:(\d+)m)?(?:(\d+)s)?$"));
    let token = strip(token);
    let total = match TIME.captures(token).filter(|_| !token.is_empty()) {
        Some(parts) => {
            let part = |place| {
                parts
                    .get(place)
                    .map_or(Some(0), |part| part.as_str().parse::<i64>().ok())
            };
            part(1)? * 3600 + part(2)? * 60 + part(3)?
        }
        None if token.contains(crate::python::is_space) => return None,
        None => heartbeat::seconds(token)?,
    };
    (total > 0).then_some(total)
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "Python makes the same number"
)]
fn rounded(time: f64) -> i64 {
    time.round_ties_even().max(0.0) as i64
}

/// The time in all its units, such as `1m30s`.
fn short(time: f64) -> String {
    let time = rounded(time);
    let (hours, minutes, seconds) = (time / 3600, time / 60 % 60, time % 60);
    let mut text = String::new();
    if hours > 0 {
        text += &format!("{hours}h");
    }
    if minutes > 0 {
        text += &format!("{minutes}m");
    }
    if seconds > 0 || text.is_empty() {
        text += &format!("{seconds}s");
    }
    text
}

#[expect(
    clippy::cast_precision_loss,
    reason = "a time between two runs is short"
)]
fn float(time: i64) -> f64 {
    time as f64
}

/// What a person typed after `/loop`.
#[derive(Clone, Default, Serialize)]
struct Wish {
    interval_seconds: Option<i64>,
    prompt: String,
    times: i64,
    until: String,
    error: Option<String>,
    /// Without a limit of runs.
    forever: bool,
    /// The first run comes after the first wait.
    later: bool,
}

impl Wish {
    fn parse(text: &str) -> Self {
        static FOREVER: LazyLock<Regex> = LazyLock::new(|| pattern(r"(^|\s)--forever(\s|$)"));
        static LATER: LazyLock<Regex> = LazyLock::new(|| pattern(r"(^|\s)--later(\s|$)"));
        static TIMES: LazyLock<Regex> = LazyLock::new(|| pattern(r"\s--times\s+(\S+)"));
        static UNTIL: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?s)\s--until\s+(.+)$"));
        let mut wish = Self::default();
        let mut raw = strip(text).to_owned();
        if raw.is_empty() {
            return Self {
                error: Some("empty".to_owned()),
                ..wish
            };
        }
        let flag = |raw: &mut String, flag: &Regex| {
            let known = raw.clone();
            while let Some(found) = flag.captures(raw) {
                // The space after the word can be the start of the next one, so it stays.
                let after = found.get(2).map_or("", |space| space.as_str());
                let whole = found.get(0).map_or(0..0, |whole| whole.range());
                *raw = format!("{} {after}{}", &raw[..whole.start], &raw[whole.end..]);
            }
            *raw = strip(raw).to_owned();
            *raw != known
        };
        wish.forever = flag(&mut raw, &FOREVER);
        wish.later = flag(&mut raw, &LATER);
        let known = Self {
            forever: wish.forever,
            later: wish.later,
            ..Self::default()
        };
        if let Some(found) = TIMES.captures(&raw) {
            let Some(times) = integer(&found[1]).filter(|times| *times >= 1) else {
                let error = format!(
                    "--times expects a positive integer, got {}",
                    quoted(&found[1])
                );
                return Self {
                    error: Some(error),
                    ..known
                };
            };
            wish.times = times;
            let whole = found.get(0).map_or(0..0, |whole| whole.range());
            raw = strip(&format!("{}{}", &raw[..whole.start], &raw[whole.end..])).to_owned();
        }
        if let Some(found) = UNTIL.captures(&raw) {
            strip(&found[1]).clone_into(&mut wish.until);
            let start = found.get(0).map_or(0, |whole| whole.start());
            raw = strip(&raw[..start]).to_owned();
        }
        let split = |text: &str| {
            let text = text.trim_start_matches(crate::python::is_space);
            let (word, rest) = text
                .split_once(crate::python::is_space)
                .unwrap_or((text, ""));
            (
                word.to_owned(),
                rest.trim_start_matches(crate::python::is_space).to_owned(),
            )
        };
        let (mut word, mut rest) = split(&raw);
        if word.to_lowercase() == "every" && !rest.is_empty() {
            raw = rest;
            (word, rest) = split(&raw);
        }
        wish.interval_seconds = interval(&word);
        wish.prompt = if wish.interval_seconds.is_some() {
            strip(&rest).to_owned()
        } else {
            raw
        };
        if wish.prompt.is_empty() {
            let error = "missing prompt (usage: /loop [interval] <prompt>)".to_owned();
            return Self {
                error: Some(error),
                ..known
            };
        }
        wish
    }
}

/// A whole number in `loops` of the settings.
async fn setting(config: &Live<'_>, key: &str, default: i64, floor: i64) -> Step<i64> {
    let config = except(config.call::<Map<String, Value>>("", ()).await)?.unwrap_or_default();
    let known = config
        .get(key)
        .map(|value| crate::python::whole_number(value).ok_or(()));
    Ok(match known {
        Some(Ok(number)) => number.max(floor),
        Some(Err(())) => default,
        None => default.max(floor),
    })
}

async fn floor(near: &Live<'_>) -> Step<i64> {
    near.function("hermes_cli.loops:self_paced_floor_seconds", ())
        .await
}

async fn ceiling(config: &Live<'_>) -> Step<i64> {
    let floor = floor(config).await?;
    setting(config, "self_paced_ceiling_seconds", floor.max(900), floor).await
}

/// The state of a loop, as the database has it.
#[derive(Clone, Deserialize, Serialize)]
struct Loop {
    prompt: String,
    status: String,
    mode: String,
    interval_seconds: f64,
    current_delay: f64,
    times: i64,
    until: String,
    max_ticks: i64,
    ticks_fired: i64,
    created_at: f64,
    last_fired_at: f64,
    next_due_at: f64,
    awaiting_response: bool,
    last_response_digest: String,
    paused_reason: Option<String>,
    last_stop_reason: Option<String>,
    queued_turn: String,
}

impl Loop {
    fn cadence(&self) -> String {
        if self.mode != "self_paced" {
            return format!("every {}", short(self.interval_seconds));
        }
        if self.current_delay == 0.0 {
            return "self-paced".to_owned();
        }
        format!("self-paced, currently {}", short(self.current_delay))
    }

    /// No turn works for this loop now.
    fn release(&mut self) {
        self.awaiting_response = false;
        self.queued_turn = String::new();
    }

    /// The wait before the next run, or 0.
    fn delay(&self) -> f64 {
        if self.current_delay == 0.0 {
            self.interval_seconds
        } else {
            self.current_delay
        }
    }
}

async fn remaining(near: &Live<'_>, state: &Loop) -> Step<String> {
    if state.status != "active" {
        return Ok(String::new());
    }
    let rest = state.next_due_at - time(near).await?;
    Ok(if rest <= 0.0 {
        "due now".to_owned()
    } else {
        format!("next in {}", short(rest))
    })
}

fn ticks(count: i64) -> String {
    format!("{count} tick{}", if count == 1 { "" } else { "s" })
}

fn dash(reason: Option<&str>) -> String {
    reason
        .filter(|reason| !reason.is_empty())
        .map_or_default(|reason| format!(" — {reason}"))
}

/// Whether the agent said on a line of its own that the task is done.
fn is_complete(response: &str) -> bool {
    static DONE: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?im)^\s*LOOP_COMPLETE\s*[.!]?\s*$"));
    DONE.is_match(response)
}

/// The digest of an answer without its times, to see whether something changed.
fn digest(response: &str) -> String {
    static NOISE: LazyLock<[Regex; 4]> = LazyLock::new(|| {
        [
            pattern(r"\d{1,2}:\d{2}(:\d{2})?"),
            pattern(r"\d{4}-\d{2}-\d{2}"),
            pattern(r"\b\d+(\.\d+)?\s*(s|sec|secs|seconds|m|min|mins|minutes|h|hr|hrs|hours)\b"),
            pattern(r"\s+"),
        ]
    });
    let mut text = strip(response).to_lowercase();
    for (place, noise) in NOISE.iter().enumerate() {
        text = noise
            .replace_all(&text, if place == 3 { " " } else { "" })
            .into_owned();
    }
    base16ct::lower::encode_string(&Sha256::digest(text))
}

async fn store<'a>(near: &Live<'a>) -> Step<Option<Live<'a>>> {
    own(near, "_get_session_db").make("", ()).await
}

async fn parsed<'a>(near: &Live<'a>, raw: &str, id: &str) -> Step<Option<Live<'a>>> {
    match except(own(near, "LoopState").part_of("from_json", [raw]).await)? {
        Ok(state) => Ok(Some(state)),
        Err(error) => {
            if !id.is_empty() {
                let text = "LoopManager: could not parse stored loop for %s: %s";
                own(near, "logger")
                    .call::<()>("warning", (text, id, error.text()))
                    .await?;
            }
            Ok(None)
        }
    }
}

/// The loop of a chat, and its text in the database, by which a later write sees whether it is still the same.
async fn load<'a>(near: &Live<'a>, id: &str) -> Step<(Option<Live<'a>>, Option<String>)> {
    if id.is_empty() {
        return Ok((None, None));
    }
    let Some(store) = store(near).await? else {
        return Ok((None, None));
    };
    let raw: Option<String> = match except(
        store
            .call("state_meta.get", [format!("{PREFIX}{id}")])
            .await,
    )? {
        Ok(raw) => raw,
        Err(error) => {
            failed(near, "get_meta", &error).await?;
            None
        }
    };
    let state = match raw.as_ref().filter(|raw| !raw.is_empty()) {
        Some(raw) => parsed(near, raw, id).await?,
        None => None,
    };
    Ok((state, raw))
}

async fn save(state: &Live<'_>, id: &str) -> Step<()> {
    if id.is_empty() {
        return Ok(());
    }
    let Some(store) = store(state).await? else {
        let warn = state.other("hermes_cli.goals.manager:_warn_dropped_write");
        return warn.call("", ("LoopManager", "loop", id)).await;
    };
    let write = async {
        let text: String = state.call("to_json", ()).await?;
        store
            .call::<Value>("state_meta.set", (format!("{PREFIX}{id}"), text))
            .await
    };
    if let Err(error) = except(write.await)? {
        failed(state, "set_meta", &error).await?;
    }
    Ok(())
}

async fn clear(near: &Live<'_>, id: &str) -> Step<()> {
    let Some(state) = own(near, "load_loop").make("", [id]).await? else {
        return Ok(());
    };
    state.set("status", "cleared").await?;
    own(near, "save_loop").call("", (id, state)).await
}

async fn rows(store: &Live<'_>) -> Step<Vec<(String, Option<String>)>> {
    let rows = store.part_of("state_meta.list_prefix", [PREFIX]).await?;
    let rows: Vec<Tuple<(String, Option<String>)>> = read_each(&rows, &["key", "value"]).await?;
    let rows = rows.into_iter().map(|row| {
        let (key, value) = row.items;
        (
            key.strip_prefix(PREFIX).unwrap_or_default().to_owned(),
            value.filter(|value| !value.is_empty()),
        )
    });
    Ok(rows.collect())
}

/// The active loops of all chats.
async fn active<'a>(near: &Live<'a>) -> Step<Vec<Tuple<(String, Live<'a>)>>> {
    let Some(store) = store(near).await? else {
        return Ok(Vec::new());
    };
    let rows = match except(rows(&store).await)? {
        Ok(rows) => rows,
        Err(error) => {
            failed(near, "list_meta_prefix", &error).await?;
            Vec::new()
        }
    };
    let mut active = Vec::new();
    for (id, raw) in rows {
        let Some(raw) = raw.filter(|_| !id.is_empty()) else {
            continue;
        };
        if let Some(state) = parsed(near, &raw, "").await?
            && state.field::<Value>("status").await? == "active"
        {
            active.push(Tuple { items: (id, state) });
        }
    }
    Ok(active)
}

/// Whether there is an active loop. A row that Rust cannot read counts as one.
async fn has_active(store: &Live<'_>) -> Step<bool> {
    for (id, raw) in rows(store).await? {
        let state = match raw {
            Some(raw) => parsed(store, &raw, &id).await?,
            None => None,
        };
        let Some(state) = state else {
            return Ok(true);
        };
        if state.field::<Value>("status").await? == "active" {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Gives a loop to the chat that goes on for another one, and ends it in the old one.
async fn move_loop(near: &Live<'_>, old: &str, new: &str, reason: &str) -> Step<bool> {
    if old.is_empty() || new.is_empty() || old == new {
        return Ok(false);
    }
    let work = async {
        let load = own(near, "load_loop");
        let Some(state) = load.make("", [old]).await? else {
            return Ok(false);
        };
        if state.field::<Value>("status").await? == "cleared"
            || load.make("", [new]).await?.is_some()
        {
            return Ok(false);
        }
        own(near, "save_loop")
            .call::<Value>("", (new, state))
            .await?;
        own(near, "clear_loop").call::<Value>("", [old]).await?;
        let reason = if reason.is_empty() {
            "rotation"
        } else {
            reason
        };
        let line = ("LoopManager: migrated loop %s -> %s (%s)", old, new, reason);
        own(near, "logger").call::<()>("debug", line).await?;
        Ok(true)
    };
    match except(work.await)? {
        Ok(is_moved) => Ok(is_moved),
        Err(error) => {
            failed(near, "loop migration", &error).await?;
            Ok(false)
        }
    }
}

async fn refresh(me: &Live<'_>) -> Step<()> {
    let id: Option<String> = me.field("session_id").await?;
    let known = own(me, "_load_raw").part_of("", [id]).await?;
    me.set("_state", known.item(0).await?).await?;
    me.set("_raw", known.value::<Value>(1).await?).await
}

struct Manager<'a> {
    me: Live<'a>,
    state: Option<Held<'a, Loop>>,
}

impl<'a> Manager<'a> {
    async fn read(me: Live<'a>) -> Step<Self> {
        let state = Held::of(&me, "_state").await?;
        Ok(Self { me, state })
    }

    fn now(&self) -> Option<&Loop> {
        self.state.as_ref().map(|state| &state.now)
    }

    fn change(&mut self, work: impl FnOnce(&mut Loop)) {
        if let Some(state) = &mut self.state {
            work(&mut state.now);
        }
    }

    fn is(&self, status: &str) -> bool {
        self.now().is_some_and(|state| state.status == status)
    }

    fn has_loop(&self) -> bool {
        self.is("active") || self.is("paused")
    }

    async fn save(&mut self) -> Step<Option<Live<'a>>> {
        let Some(state) = &mut self.state else {
            return Err(HermesError::new("builtins:AssertionError", ""));
        };
        state.write().await?;
        let id: Value = self.me.field("session_id").await?;
        own(&self.me, "save_loop")
            .call::<Value>("", (id, &state.live))
            .await?;
        let raw: String = state.live.call("to_json", ()).await?;
        self.me.set("_raw", raw).await?;
        Ok(Some(state.live.clone()))
    }

    /// Writes the loop only if the row is still the one that this manager read. Otherwise it reads the row again.
    async fn save_claimed(&mut self) -> Step<bool> {
        let Some(state) = &mut self.state else {
            return Ok(false);
        };
        state.write().await?;
        let store = store(&self.me).await?;
        let new: String = state.live.call("to_json", ()).await?;
        let known: Option<String> = self.me.field("_raw").await?;
        let (Some(store), Some(known)) = (store, known) else {
            return Ok(false);
        };
        let id: Option<String> = self.me.field("session_id").await?;
        let key = format!("{PREFIX}{}", id.unwrap_or_default());
        let is_written = match except(
            store
                .call::<Value>("state_meta.replace", (key, known, &new))
                .await,
        )? {
            Ok(is_written) => is_true(&is_written),
            Err(error) => {
                failed(&self.me, "replace_meta", &error).await?;
                false
            }
        };
        if is_written {
            self.me.set("_raw", new).await?;
        } else {
            refresh(&self.me).await?;
            self.state = Held::of(&self.me, "_state").await?;
        }
        Ok(is_written)
    }

    async fn status_line(&self) -> Step<String> {
        let Some(state) = self.now().filter(|state| state.status != "cleared") else {
            return Ok("No loop set. Start one with /loop [interval] <prompt>.".to_owned());
        };
        let fired = ticks(state.ticks_fired);
        let mut limits = if state.times != 0 {
            vec![format!("{}/{} runs", state.ticks_fired, state.times)]
        } else if state.max_ticks != 0 {
            vec![format!("{}/{} budget", state.ticks_fired, state.max_ticks)]
        } else if state.ticks_fired != 0 {
            vec!["no limit".to_owned(), fired.clone()]
        } else {
            vec!["no limit".to_owned()]
        };
        if !state.until.is_empty() {
            limits.push(format!("until: {}", state.until));
        }
        let meta = format!("{}, {}", state.cadence(), limits.join(", "));
        let prompt = &state.prompt;
        Ok(match state.status.as_str() {
            "active" => {
                let next = if state.awaiting_response {
                    "wakeup running".to_owned()
                } else {
                    remaining(&self.me, state).await?
                };
                format!("↻ Loop (active, {meta}, {next}): {prompt}")
            }
            "paused" => format!(
                "⏸ Loop (paused, {meta}{}): {prompt}",
                dash(state.paused_reason.as_deref())
            ),
            "done" => format!(
                "✓ Loop finished ({fired}{}): {prompt}",
                dash(state.last_stop_reason.as_deref())
            ),
            status => format!("Loop ({status}, {meta}): {prompt}"),
        })
    }

    async fn start(&mut self, wish: &Wish, route: Map<String, Value>) -> Step<Option<Live<'a>>> {
        let prompt = strip(&wish.prompt);
        if prompt.is_empty() {
            return Err(HermesError::new(
                "builtins:ValueError",
                "loop prompt is empty",
            ));
        }
        let now = time(&self.me).await?;
        let (mode, interval, delay) = match wish.interval_seconds {
            Some(every) => {
                let least: i64 = own(&self.me, "min_interval_seconds").call("", ()).await?;
                let every = float(every.max(least));
                ("interval", every, every)
            }
            None => ("self_paced", 0.0, float(floor(&self.me).await?)),
        };
        let most: i64 = if wish.forever {
            0
        } else {
            own(&self.me, "max_ticks_default").call("", ()).await?
        };
        let named = json!({
            "prompt": prompt,
            "mode": mode,
            "interval_seconds": interval,
            "current_delay": delay,
            "times": wish.times.max(0),
            "until": strip(&wish.until),
            "max_ticks": most,
            "created_at": now,
            "next_due_at": if wish.later { now + delay } else { now },
            "route": route,
            // Runs of the older `/heartbeat` come without a sound.
            "quiet": wish.forever && wish.later,
        });
        let state = own(&self.me, "LoopState")
            .part_of_named("", (), named)
            .await?;
        self.me.set("_state", &state).await?;
        self.state = Some(Held::read(state).await?);
        self.save().await
    }

    async fn resume(&mut self) -> Step<Option<Live<'a>>> {
        let Some(delay) = self
            .now()
            .filter(|state| state.status != "cleared")
            .map(Loop::delay)
        else {
            return Ok(None);
        };
        let delay = if delay == 0.0 {
            float(floor(&self.me).await?)
        } else {
            delay
        };
        let now = time(&self.me).await?;
        self.change(|state| {
            state.status = "active".to_owned();
            state.paused_reason = None;
            state.release();
            state.next_due_at = now + delay.min(5.0);
        });
        self.save().await
    }

    async fn is_due(&self, now: Option<f64>) -> Step<bool> {
        let Some(state) = self
            .now()
            .filter(|state| state.status == "active" && !state.awaiting_response)
        else {
            return Ok(false);
        };
        let now = match now {
            Some(now) => now,
            None => time(&self.me).await?,
        };
        Ok(now >= state.next_due_at)
    }

    /// Takes a run that is due and gives its message. Only one of the drivers gets it.
    async fn fire(&mut self) -> Step<Option<String>> {
        if !self.is_due(None).await? {
            return Ok(None);
        }
        let now = time(&self.me).await?;
        let claim: String = own(&self.me, "uuid.uuid4")
            .part_of("", ())
            .await?
            .field("hex")
            .await?;
        let delay = self.now().map_or(0.0, Loop::delay);
        let delay = if delay == 0.0 {
            float(floor(&self.me).await?)
        } else {
            delay
        };
        self.change(|state| {
            state.ticks_fired += 1;
            state.last_fired_at = now;
            state.awaiting_response = true;
            state.queued_turn = claim;
            // If the program ends during the turn, the loop is not due at once.
            state.next_due_at = now + delay;
        });
        let Some(state) = self.now().cloned() else {
            return Ok(None);
        };
        if !self.save_claimed().await? {
            return Ok(None);
        }
        let prompt = strip(&state.prompt);
        if prompt.starts_with('/') {
            return Ok(Some(prompt.to_owned()));
        }
        let cadence = if state.mode == "interval" {
            format!(", {}", state.cadence())
        } else {
            ", self-paced".to_owned()
        };
        let template = if state.until.is_empty() {
            "WAKEUP_PROMPT_TEMPLATE"
        } else {
            "WAKEUP_PROMPT_WITH_UNTIL_TEMPLATE"
        };
        let template: String = own(&self.me, template).field("").await?;
        let number = state.ticks_fired.to_string();
        let values = [
            ("tick", number.as_str()),
            ("cadence", &cadence),
            ("prompt", &state.prompt),
            ("until", &state.until),
        ];
        Ok(Some(fill(&template, &values)))
    }

    /// The turn of a run did not start.
    async fn abandon(&mut self, stays_due: bool) -> Step<()> {
        if !self.now().is_some_and(|state| state.awaiting_response) {
            return Ok(());
        }
        self.change(|state| {
            state.release();
            state.ticks_fired = (state.ticks_fired - 1).max(0);
            if stays_due {
                state.next_due_at = state.last_fired_at;
            }
        });
        self.save_claimed().await.map(drop)
    }

    fn lost(&self) -> Value {
        self.idle("tick claim lost")
    }

    fn idle(&self, reason: &str) -> Value {
        let status = self.now().map(|state| &state.status);
        json!({"status": status, "stopped": false, "reason": reason, "message": ""})
    }

    async fn stop(&mut self, status: &str, reason: String, message: String) -> Step<Value> {
        if self.state.is_none() {
            return Ok(self.lost());
        }
        self.change(|state| {
            state.status = status.to_owned();
            let field = if status == "done" {
                &mut state.last_stop_reason
            } else {
                &mut state.paused_reason
            };
            *field = Some(reason.clone());
        });
        if !self.save_claimed().await? {
            return Ok(self.lost());
        }
        Ok(json!({"status": status, "stopped": true, "reason": reason, "message": message}))
    }

    /// Looks at the answer of a run and says what comes next.
    async fn complete(&mut self, response: &str) -> Step<Value> {
        let Some(mut state) = self.now().filter(|state| state.awaiting_response).cloned() else {
            return Ok(self.idle("no tick in flight"));
        };
        self.change(Loop::release);
        state.release();
        let now = time(&self.me).await?;
        let count = ticks(state.ticks_fired);
        if is_complete(response) {
            let reason = "agent signaled the task is complete".to_owned();
            return self
                .stop(
                    "done",
                    reason,
                    format!("✓ Loop finished after {count} — task complete."),
                )
                .await;
        }
        if !state.until.is_empty() && !strip(response).is_empty() {
            let judge = self.me.function::<Tuple<Vec<Value>>>(
                "hermes_cli.goals:judge_goal",
                (&state.until, response),
            );
            let (verdict, reason) = match except(judge.await)? {
                Ok(judged) => {
                    let word = |place: usize| judged.items.get(place).map_or_default(to_text);
                    (word(0), word(1))
                }
                Err(error) => (
                    "continue".to_owned(),
                    format!("judge unavailable: {}", error.class_name()),
                ),
            };
            match verdict.as_str() {
                "done" => {
                    let message = format!("✓ Loop finished after {count} — {reason}");
                    return self
                        .stop("done", format!("stop condition met: {reason}"), message)
                        .await;
                }
                "blocked" | "needs_user" | "needs_external" => {
                    let reason = format!("stop condition judged unachievable: {reason}");
                    let message = format!(
                        "⏸ Loop paused — {reason}. /loop resume to keep going, /loop stop to end it."
                    );
                    return self.stop("paused", reason, message).await;
                }
                _ => {}
            }
        }
        let (fired, times, most) = (state.ticks_fired, state.times, state.max_ticks);
        if times != 0 && fired >= times {
            let message = format!("✓ Loop finished — ran {times}/{times} times.");
            return self
                .stop(
                    "done",
                    format!("completed the requested {times} runs"),
                    message,
                )
                .await;
        }
        if most != 0 && fired >= most {
            let message = format!(
                "⏸ Loop paused — {fired}/{most} ticks used (loops.max_ticks). /loop resume to keep going, /loop stop \
                 to end it."
            );
            return self
                .stop(
                    "paused",
                    format!("tick budget exhausted ({fired}/{most})"),
                    message,
                )
                .await;
        }
        if state.mode == "self_paced" {
            // The wait grows while nothing changes.
            let sum = digest(response);
            let floor = floor(&self.me).await?;
            state.current_delay = if sum == state.last_response_digest {
                let most: i64 = own(&self.me, "self_paced_ceiling_seconds")
                    .call("", ())
                    .await?;
                (state.current_delay.max(float(floor)) * 2.0).min(float(most))
            } else {
                float(floor)
            };
            state.last_response_digest = sum;
        } else {
            state.current_delay = state.interval_seconds;
        }
        state.next_due_at = now + state.current_delay;
        self.change(|known| *known = state);
        if !self.save_claimed().await? {
            return Ok(self.lost());
        }
        Ok(json!({"status": "active", "stopped": false, "reason": "loop continues", "message": ""}))
    }
}

async fn pause_text(loops: &Live<'_>) -> Step<String> {
    let state = loops
        .make_named("pause", (), json!({"reason": "user-paused"}))
        .await?;
    let Some(state) = state else {
        return Ok("No loop set.".to_owned());
    };
    let prompt = to_text(&state.field("prompt").await?);
    Ok(format!(
        "⏸ Loop paused: {prompt}\nUse /loop resume to continue."
    ))
}

async fn resume_text(loops: &Live<'_>) -> Step<String> {
    let Some(state) = loops.make("resume", ()).await? else {
        return Ok("No loop to resume.".to_owned());
    };
    let (cadence, prompt): (String, Value) = (
        state.call("cadence_label", ()).await?,
        state.field("prompt").await?,
    );
    Ok(format!("▶ Loop resumed ({cadence}): {}", to_text(&prompt)))
}

fn is_stop(word: &str) -> bool {
    ["stop", "clear", "cancel", "off"].contains(&word)
}

async fn stop_text(thing: &Live<'_>) -> Step<String> {
    let is_cleared: bool = thing.call("clear", ()).await?;
    Ok(if is_cleared {
        "✓ Loop stopped."
    } else {
        "No active loop."
    }
    .to_owned())
}

/// A heartbeat from an older version, shown as the loop that it is now.
async fn beat_line(near: &Live<'_>, beat: &Beat) -> Step<String> {
    let every = format!("every {}, no limit", short(beat.interval()));
    let fired = if beat.fire_count == 0 {
        String::new()
    } else {
        format!(", {}", ticks(beat.fire_count))
    };
    if beat.status == "active" {
        let next = (beat.last() + beat.interval() - time(near).await?)
            .trunc()
            .max(0.0);
        return Ok(format!(
            "↻ Loop (active, {every}{fired}, next in {}): {}",
            short(next),
            beat.prompt
        ));
    }
    Ok(format!(
        "⏸ Loop ({}, {every}{fired}): {}",
        beat.status, beat.prompt
    ))
}

async fn beat_text(beats: &Live<'_>, word: &str) -> Step<String> {
    match word {
        "pause" => match beats.make("pause", ()).await? {
            Some(beat) => {
                let prompt = to_text(&beat.field("prompt").await?);
                Ok(format!(
                    "⏸ Loop paused: {prompt}\nUse /loop resume to continue."
                ))
            }
            None => Ok("No loop set.".to_owned()),
        },
        "resume" => match beats.make("resume", ()).await? {
            Some(beat) => {
                let beat = Held::<Beat>::read(beat).await?.now;
                Ok(format!(
                    "▶ Loop resumed (every {}): {}",
                    short(beat.interval()),
                    beat.prompt
                ))
            }
            None => Ok("No loop to resume.".to_owned()),
        },
        word if is_stop(word) => stop_text(beats).await,
        word => Err(HermesError::new("builtins:KeyError", word)),
    }
}

/// Uses a word such as `pause` for the heartbeat of the chat, if the chat has no loop.
async fn control_beat(
    loops: &Live<'_>,
    beats: Option<Live<'_>>,
    word: &str,
) -> Step<Option<Value>> {
    let Some(beats) = beats else {
        return Ok(None);
    };
    if !beats.call::<bool>("has_heartbeat", ()).await? {
        return Ok(None);
    }
    let has_loop: bool = loops.call("has_loop", ()).await?;
    if word.is_empty() || word == "status" {
        let mut lines = Vec::new();
        if has_loop {
            lines.push(loops.call::<String>("status_line", ()).await?);
        }
        lines.push(
            own(loops, "_saved_heartbeat_line")
                .call("", [beats.part("state").await?])
                .await?,
        );
        return Ok(Some(json!({"output": lines.join("\n"), "created": false})));
    }
    let is_known = word == "pause" || word == "resume" || is_stop(word);
    if !is_known || has_loop {
        return Ok(None);
    }
    if word == "resume"
        && let Some(state) = loops.child("state").await?
        && state.field::<Value>("status").await? != "cleared"
    {
        return Ok(None);
    }
    let output = beat_text(&beats, word).await?;
    Ok(Some(
        json!({"output": output, "created": false, "heartbeat": word}),
    ))
}

/// The command `/loop` in all places where a person can type it.
async fn dispatch(
    loops: &Live<'_>,
    arg: &str,
    route: Value,
    beats: Option<Live<'_>>,
) -> Step<Value> {
    let word = arg.to_lowercase();
    let is_help = ["help", "--help", "-h"].contains(&word.as_str());
    if is_help || is_stop(&word) || ["", "status", "pause", "resume"].contains(&word.as_str()) {
        if let Some(answer) = control_beat(loops, beats, &word).await? {
            return Ok(answer);
        }
        let output = match word.as_str() {
            "" | "status" => loops.call("status_line", ()).await?,
            "pause" => pause_text(loops).await?,
            "resume" => resume_text(loops).await?,
            _ if is_help => own(loops, "LOOP_HELP").field("").await?,
            _ => stop_text(loops).await?,
        };
        return Ok(json!({"output": output, "created": false}));
    }
    let wish = Wish::parse(arg);
    if let Some(error) = &wish.error {
        let output = if error == "empty" {
            "Usage: /loop [interval] <prompt> — see /loop help.".to_owned()
        } else {
            format!("/loop: {error}")
        };
        return Ok(json!({"output": output, "created": false}));
    }
    let had_loop: bool = loops.call("has_loop", ()).await?;
    let named = json!({
        "interval_seconds": wish.interval_seconds,
        "times": wish.times,
        "until": wish.until,
        "route": route,
        "forever": wish.forever,
        "later": wish.later,
    });
    let state = match loops.part_of_named("set", [&wish.prompt], named).await {
        Ok(state) => Held::<Loop>::read(state).await?.now,
        Err(error) if error.is("builtins:ValueError") => {
            return Ok(json!({"output": format!("/loop: {}", error.text()), "created": false}));
        }
        Err(error) => return Err(error),
    };
    let mut lines = vec![format!(
        "↻ Loop set ({}): {}",
        state.cadence(),
        state.prompt
    )];
    if had_loop {
        lines.push("(replaced the previous loop for this session)".to_owned());
    }
    if wish
        .interval_seconds
        .is_some_and(|every| float(every) < state.interval_seconds)
    {
        let every = short(state.interval_seconds);
        lines.push(format!(
            "(interval raised to the {every} minimum — loops.min_interval_seconds)"
        ));
    }
    if state.mode == "self_paced" {
        let most: i64 = own(loops, "self_paced_ceiling_seconds")
            .call("", ())
            .await?;
        lines.push(format!(
            "Self-paced: first check in {}; backs off up to {} while nothing changes.",
            short(state.current_delay),
            short(float(most))
        ));
    }
    if let Ok(times @ 1..) = usize::try_from(state.times) {
        lines.push(format!("Runs {times} time{}, then stops.", plural(times)));
    }
    if !state.until.is_empty() {
        lines.push(format!("Stops when: {}", state.until));
    }
    if state.times == 0 && state.max_ticks != 0 {
        lines.push(format!(
            "Backstop budget: {} ticks (loops.max_ticks; 0 = unlimited).",
            state.max_ticks
        ));
    } else if state.times == 0 {
        lines.push("No run limit: runs until /loop stop.".to_owned());
    }
    let first = if state.next_due_at <= state.created_at {
        "fires now, then on the cadence above".to_owned()
    } else {
        format!("in {}", short(state.next_due_at - state.created_at))
    };
    lines.push(format!(
        "First wakeup {first}. Controls: /loop status · pause · resume · stop."
    ));
    Ok(json!({"output": lines.join("\n"), "created": true}))
}
