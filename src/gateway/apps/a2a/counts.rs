//! What the agent counts: the turns of a conversation, the requests of another agent, and what happened.

use std::{
    collections::{HashMap, VecDeque},
    sync::{LazyLock, Mutex, MutexGuard, PoisonError},
};

use serde_json::{Map, Value, json};

use crate::gateway::{
    commands::step::{Step, new},
    python::whole_number,
    rules::{Answer, Call, Rule, live::Live, macros::flow},
};

const NOW: &str = "time:time()";
const TURNS: &str = "_turns";
const BUCKETS: &str = "_buckets";
const MOST_REQUESTS: &str = "$env:A2A_RATE_LIMIT";

/// A conversation without a message for an hour starts again.
const LONGEST_REST: f64 = 3600.0;
/// The limit is for the requests of a minute.
const WINDOW: f64 = 60.0;

/// The numbers of the object that counts what happened. They all start with 0.
const COUNTERS: [&str; 9] = [
    "inbound_total",
    "outbound_total",
    "streams_started",
    "push_sent",
    "push_failed",
    "tasks_completed",
    "tasks_failed",
    "anti_loop_triggers",
    "rate_limit_triggers",
];

pub(in crate::gateway) const RULES: &[Rule] = &[
    Rule::plain(
        "plugins.platforms.a2a.protocol:TurnTracker.__init__",
        &[],
        |_| Some(Answer::from(Value::Null).changes("self._turns", add())),
    ),
    Rule::plain(
        "plugins.platforms.a2a.protocol:TurnTracker.track",
        &[TURNS, NOW],
        |call| {
            let (now, talk) = (call.need(NOW)?, call.get("context_id")?);
            Some(counts().turns(call, TURNS)?.track(talk, now).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.a2a.protocol:TurnTracker.reset",
        &[TURNS],
        |call| {
            let talk: String = call.get("context_id")?;
            counts().turns(call, TURNS)?.all.remove(&talk);
            Some(Value::Null.into())
        },
    ),
    Rule::plain(
        "plugins.platforms.a2a.protocol:RateLimiter.__init__",
        &[],
        |_| Some(Answer::from(Value::Null).changes("self._buckets", add())),
    ),
    Rule::plain(
        "plugins.platforms.a2a.protocol:RateLimiter.allow",
        &[BUCKETS, NOW, MOST_REQUESTS],
        |call| {
            let (now, who) = (call.need(NOW)?, call.get("identity")?);
            let most = call.maybe::<Value>(MOST_REQUESTS).ok()?;
            let most = most.as_ref().and_then(whole_number).unwrap_or(60);
            let most = usize::try_from(most).unwrap_or(1).max(1);
            Some(counts().turns(call, BUCKETS)?.may(who, now, most).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.a2a.protocol:Metrics.__init__",
        &[NOW],
        |call| {
            let latest = new("collections:deque", [json!([])], json!({"maxlen": 100}));
            let answer = Answer::from(Value::Null)
                .changes("self._start_time", call.need::<Value>(NOW)?)
                .changes("self._latencies", latest);
            Some(COUNTERS.iter().fold(answer, |answer, name| {
                answer.changes(&format!("self.{name}"), 0)
            }))
        },
    ),
    flow!(
        "plugins.platforms.a2a.protocol:Metrics.record_latency",
        |call, seconds: Value| async {
            let metrics = Live::argument(call, "self");
            metrics.call::<()>("_latencies.append", [seconds]).await
        }
    ),
    flow!(
        "plugins.platforms.a2a.protocol:Metrics.avg_latency",
        |call| async { average(&Live::argument(call, "self")).await }
    ),
    flow!(
        "plugins.platforms.a2a.protocol:Metrics.snapshot",
        |call| async { snapshot(&Live::argument(call, "self")).await }
    ),
];

/// The time in seconds that the last 100 tasks needed, as a mean value.
async fn average(metrics: &Live<'_>) -> Step<f64> {
    let latest = metrics.part("_latencies").await?;
    let latest: Vec<f64> = metrics.function("builtins:list", [latest]).await?;
    let sum: f64 = latest.iter().sum();
    let count = u32::try_from(latest.len()).unwrap_or(u32::MAX);
    Ok(if count == 0 {
        0.0
    } else {
        sum / f64::from(count)
    })
}

async fn snapshot(metrics: &Live<'_>) -> Step<Map<String, Value>> {
    let now: f64 = metrics.function("time:time", ()).await?;
    let start: f64 = metrics.field("_start_time").await?;
    let mut all = Map::new();
    all.insert("uptime_seconds".to_owned(), round(now - start).into());
    for name in COUNTERS {
        all.insert(name.to_owned(), metrics.field(name).await?);
    }
    let average = round(average(metrics).await? * 1000.0);
    all.insert("avg_latency_ms".to_owned(), average.into());
    Ok(all)
}

/// `round(number, 1)`.
fn round(number: f64) -> f64 {
    format!("{number:.1}").parse().unwrap_or(number)
}

/// The counts of this program, by their numbers. The Python object of a count has the number.
#[derive(Default)]
struct Counts {
    all: HashMap<u64, Count>,
    last: u64,
}

/// What one object counts. A counter of turns uses the first list, and a limit of requests uses the second.
#[derive(Default)]
struct Count {
    /// The number of the turns and the time of the last one.
    all: HashMap<String, (u64, f64)>,
    requests: HashMap<String, VecDeque<f64>>,
}

fn add() -> u64 {
    let mut counts = counts();
    counts.last += 1;
    let number = counts.last;
    counts.all.insert(number, Count::default());
    number
}

fn counts() -> MutexGuard<'static, Counts> {
    static COUNTS: LazyLock<Mutex<Counts>> = LazyLock::new(Mutex::default);
    COUNTS.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Counts {
    fn turns(&mut self, call: &Call, field: &str) -> Option<&mut Count> {
        self.all.get_mut(&call.need(field)?)
    }
}

impl Count {
    fn track(&mut self, talk: String, now: f64) -> u64 {
        self.all.retain(|_, (_, last)| now - *last <= LONGEST_REST);
        let (turns, last) = self.all.entry(talk).or_insert((0, now));
        (*turns, *last) = (*turns + 1, now);
        *turns
    }

    fn may(&mut self, who: String, now: f64, most: usize) -> bool {
        let times = self.requests.entry(who).or_default();
        while times.front().is_some_and(|time| now - time > WINDOW) {
            times.pop_front();
        }
        let is_free = times.len() < most;
        if is_free {
            times.push_back(now);
        }
        is_free
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_conversation_that_rests_an_hour_starts_again() {
        let mut turns = Count::default();
        assert_eq!(turns.track("a".to_owned(), 0.0), 1);
        assert_eq!(turns.track("a".to_owned(), 3600.0), 2);
        assert_eq!(turns.track("b".to_owned(), 7201.0), 1);
        assert_eq!(turns.track("a".to_owned(), 7202.0), 1);
    }

    #[test]
    fn a_minute_takes_only_so_many_requests_of_one_agent() {
        let mut limit = Count::default();
        assert!(limit.may("a".to_owned(), 0.0, 2));
        assert!(limit.may("a".to_owned(), 1.0, 2));
        assert!(!limit.may("a".to_owned(), 60.0, 2));
        assert!(limit.may("b".to_owned(), 60.0, 2));
        assert!(limit.may("a".to_owned(), 60.5, 2));
    }
}
