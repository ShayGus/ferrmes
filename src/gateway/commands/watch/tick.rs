//! One look at everything that can change. A look that costs much time waits longer for the next one.

use serde_json::{Value, json};

use super::{files::or_nothing, runner, server};
use crate::gateway::{
    commands::step::{Step, except},
    rules::{Rule, live::Live},
};

pub(super) const RULES: &[Rule] = &[
    function!("tui_gateway.change_watcher:_update_probe_backoff", |call| {
        let any = Live::name(&call, "tui_gateway.server:_change_backoff");
        let (event, every, cost): (String, f64, f64) = (
            call.get("event")?,
            call.get("base_interval")?,
            call.get("elapsed")?,
        );
        wait_next(&any, &event, every, cost, call.get("changed")?).await
    }),
    function!("tui_gateway.change_watcher:_due_watch_interval", |call| {
        let any = Live::name(&call, "tui_gateway.server:_change_backoff");
        wait(&any, &call.get::<String>("event")?, call.get("interval")?).await
    }),
    function!("tui_gateway.change_watcher:_process_watch_event", |call| {
        let sign = Live::argument(&call, "sig_fn");
        let look = Look {
            event: call.get("event")?,
            every: call.get("interval")?,
            tell: Live::argument(&call, "payload_fn"),
            compare: Live::optional(&call, "diff_fn"),
            sign,
        };
        look.work(&Clock::Function(Live::argument(&call, "clock")))
            .await
    }),
    function!(
        "tui_gateway.change_watcher:_broadcast_watched_changes",
        |call| {
            let any = Live::name(&call, "tui_gateway.server:_CHANGE_WATCHES");
            let clock = match call.get::<Option<f64>>("now")? {
                Some(now) => Clock::Fixed(now),
                None => Clock::Function(Live::name(&call, "time:monotonic")),
            };
            all(&any, &clock).await
        }
    ),
    function!(
        "tui_gateway.change_watcher:_push_approval_mode_changes",
        |call| { approvals(&Live::name(&call, "sys:modules")).await }
    ),
];

/// A look rests for this many times its own cost.
const REST: f64 = 20.0;
const LONGEST_REST: f64 = 60.0;

/// How long the look can wait while nothing changes. The others do not wait longer.
fn longest_wait(event: &str) -> Option<f64> {
    (event == "skills.changed").then_some(30.0)
}

/// A burst of changes gives one message in this time.
fn between_messages(event: &str) -> f64 {
    match event {
        "sessions.changed" => 2.0,
        "platforms.changed" => 5.0,
        "groups.changed" => 1.0,
        _ => 0.0,
    }
}

async fn wait_next(
    any: &Live<'_>,
    event: &str,
    every: f64,
    cost: f64,
    is_new: bool,
) -> Step<Value> {
    let waits = server(any, "_change_backoff");
    let next = match longest_wait(event) {
        None => every,
        Some(longest) => {
            let rest = (cost.max(0.0) * REST).min(LONGEST_REST);
            let next = if is_new {
                every
            } else {
                let old: f64 = waits.call("get", (event, every)).await?;
                (every.max(old) * 2.0).min(longest)
            };
            every.max(rest).max(next)
        }
    };
    waits.put("", event, next).await?;
    Ok(Value::Null)
}

/// How long to wait after the last look.
async fn wait(any: &Live<'_>, event: &str, every: f64) -> Step<f64> {
    if server(any, "_change_checked_at")
        .call("__contains__", [event])
        .await?
    {
        let wait: f64 = server(any, "_change_backoff")
            .call("get", (event, every))
            .await?;
        return Ok(every.max(wait));
    }
    Ok(every)
}

enum Clock<'a> {
    Fixed(f64),
    Function(Live<'a>),
}

impl Clock<'_> {
    async fn now(&self) -> Step<f64> {
        match self {
            Self::Fixed(now) => Ok(*now),
            Self::Function(clock) => clock.call("", ()).await,
        }
    }
}

struct Look<'a> {
    event: String,
    every: f64,
    sign: Live<'a>,
    tell: Live<'a>,
    compare: Option<Live<'a>>,
}

impl Look<'_> {
    /// A look that fails must never stop the others.
    async fn work(&self, clock: &Clock<'_>) -> Step<Value> {
        let (any, event) = (&self.sign, self.event.as_str());
        let start = clock.now().await?;
        let state = except(self.sign.make("", ()).await)?;
        let end = clock.now().await?;
        server(any, "_change_checked_at")
            .put("", event, end)
            .await?;
        let is_new = match state {
            Ok(state) => self.compare_and_tell(&json!(state), end).await?,
            Err(_) => false,
        };
        wait_next(any, event, self.every, end - start, is_new).await
    }

    /// Whether the next look must come soon.
    async fn compare_and_tell(&self, state: &Value, now: f64) -> Step<bool> {
        let (any, event) = (&self.sign, self.event.as_str());
        let states = server(any, "_change_sigs");
        if !states.call("__contains__", [event]).await? {
            // The first look tells nobody, so that a start gives no storm of messages.
            let is_list = any.function("builtins:isinstance", (state, any.other("builtins:dict")));
            if event == "sessions.changed" && is_list.await? {
                let seed = server(any, "_seed_sessions_fingerprints");
                or_nothing(seed.call::<Value>("", [state])).await?;
            }
            states.put("", event, state).await?;
            return Ok(true);
        }
        let old = json!(states.make("__getitem__", [event]).await?);
        if any.function("operator:eq", (state, &old)).await? {
            return Ok(false);
        }
        let times = server(any, "_change_broadcast_at");
        let pause = between_messages(event);
        if pause != 0.0 {
            let last: f64 = times.call("get", (event, -pause)).await?;
            if now - last < pause {
                // The old state stays, so the message comes when the time is over.
                return Ok(true);
            }
        }
        let told = match &self.compare {
            Some(compare) => compare.make("", (&old, state)).await,
            None => self.tell.make("", ()).await,
        };
        let Ok(told) = except(told)? else {
            return Ok(true);
        };
        states.put("", event, state).await?;
        let Some(told) = told else { return Ok(false) };
        times.put("", event, now).await?;
        if event == "skills.changed" {
            let note = "tui_gateway.command_discovery:note_skills_changed";
            any.function::<Value>(note, ()).await?;
        }
        let send = server(any, "_broadcast_global_event");
        or_nothing(send.make("", (event, told))).await?;
        Ok(true)
    }
}

async fn all(watches: &Live<'_>, clock: &Clock<'_>) -> Step<Value> {
    let events: Vec<String> = watches.function("builtins:list", [watches]).await?;
    for event in events {
        let watch = watches.part_of("__getitem__", [&event]).await?;
        let every: f64 = watch.value(0).await?;
        let (now, wait) = (clock.now().await?, wait(watches, &event, every).await?);
        let last = server(watches, "_change_checked_at");
        let last: f64 = last.call("get", (&event, -wait)).await?;
        if now - last < wait {
            continue;
        }
        let compare = if watch.length().await? > 3 {
            watch.item(3).await?
        } else {
            None
        };
        let (Some(sign), Some(tell)) = (watch.item(1).await?, watch.item(2).await?) else {
            continue;
        };
        let look = Look {
            event,
            every,
            sign,
            tell,
            compare,
        };
        look.work(clock).await?;
    }
    let approvals = server(watches, "_push_approval_mode_changes");
    or_nothing(approvals.call::<Value>("", ())).await?;
    Ok(Value::Null)
}

/// The chats of a profile show at once that its rule for questions changed.
async fn approvals(modules: &Live<'_>) -> Step<Value> {
    if let Some(runner) = runner(modules).await? {
        let look = "gateway.session_approval_mode:poll_approval_modes";
        modules.function::<Value>(look, [runner]).await?;
    }
    Ok(Value::Null)
}
