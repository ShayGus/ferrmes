//! Makes the history of a quiet chat shorter just before the provider forgets it. This is the second part of
//! `gateway/run_watchers.py` of Hermes.
//!
//! A provider keeps a long text for some minutes, and it is cheap in that time. A summary at the end of it costs less
//! than the whole text at the next message. Only one job works for a chat, and it holds the place of the next answer.

use serde_json::{Value, json};

use super::objects::{known_state, pairs, state, things, values};
use crate::gateway::{
    commands::{
        loose::split_lines,
        step::{Step, except, log_error},
    },
    python::{is_true, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{Set, Tuple},
    },
};

const MODULE: &str = "gateway.run_watchers";
const NOW: &str = "gateway.run_watchers:time.time";
const ASIDE: &str = "gateway.run_watchers:asyncio.to_thread";
const NO_AGENT_YET: &str = "gateway.run:_AGENT_PENDING_SENTINEL";
const IDLE_DUE: &str = "gateway.run_watchers:idle_due";
const IDLE: &str = "idle";
const JOBS: &str = "_cache_expiry_jobs";
const SLOTS: &str = "_cache_expiry_slots";
const HANDOFF: &str = "_cache_expiry_handoff";
const SETTLED: &str = "_cache_expiry_scan_settled";
const RELEASES: &str = "_pending_cache_releases";
/// The summaries at one time. Each of them sends a whole chat to the model.
const MOST: u8 = 3;

const START: &str = "gateway.run_watchers:\
    GatewaySessionWatchersMixin._compact_idle_sessions_before_cache_expiry.<locals>.start";
const FORGET: &str = "gateway.run_watchers:\
    GatewaySessionWatchersMixin._compact_idle_sessions_before_cache_expiry.<locals>.<lambda>";
const RELEASE: &str =
    "gateway.run_watchers:GatewaySessionWatchersMixin._release_once.<locals>._release";

/// A method of the gateway. The work gets the gateway itself.
macro_rules! method {
    ($name:literal, |$runner:ident $(, $param:ident: $type:ty)*| $work:expr) => {
        flow!(concat!("gateway.run_watchers:", $name), |call $(, $param: $type)*| async {
            let $runner = &Live::argument(call, "self");
            $work.await
        })
    };
}

pub(super) const RULES: &[Rule] = &[
    method!(
        "GatewaySessionWatchersMixin._cache_expiry_due_keys",
        |runner, skip: AnyGroup| async { due(runner, &skip.0).await }
    ),
    flow!(
        "gateway.run_watchers:GatewaySessionWatchersMixin._claim_cache_edge",
        |call, releasing: Value| async {
            let Some(agent) = Live::optional(call, "agent") else {
                return Ok(Value::Null);
            };
            match agent.child("_prompt_cache_warmer").await? {
                Some(warmer) => {
                    let how = json!({"releasing": releasing});
                    warmer.call_named("claim_edge", (), how).await
                }
                None => Ok::<_, HermesError>(Value::Null),
            }
        }
    ),
    method!(
        "GatewaySessionWatchersMixin._compact_idle_sessions_before_cache_expiry",
        |runner| async {
            let jobs = state(runner, JOBS, json!({})).await?;
            slots(runner).await?;
            state(runner, HANDOFF, json!({})).await?;
            let settled = runner.other("gateway.run_watchers:asyncio.Event");
            let settled = settled.part_of("", ()).await?;
            runner.set(SETTLED, &settled).await?;
            let work = async {
                let busy = runner.other("builtins:set").part_of("", [jobs]).await?;
                let find = runner.part("_cache_expiry_due_keys").await?;
                let due = runner.other(ASIDE).make("", (find, busy)).await?;
                let known = json!({"self": runner, "due": due});
                let start = runner.callback(START, known, &[]).await?;
                if let Some(start) = start {
                    start.call::<Value>("", ()).await?;
                }
                Ok(())
            };
            let done = work.await;
            settled.call::<Value>("set", ()).await?;
            done
        }
    ),
    // One step for the event loop of Python: a chat that leaves the memory now can start its own job.
    inner!(START, |call| async {
        let runner = Live::argument(call, "self");
        let jobs = state(&runner, JOBS, json!({})).await?;
        let slots = slots(&runner).await?;
        for due in things(&Live::argument(call, "due")).await? {
            let (key, agent) = (due.value::<Value>(0).await?, due.item(1).await?);
            let action: Value = due.value(2).await?;
            if jobs.call("__contains__", [&key]).await? {
                let handoff = state(&runner, HANDOFF, json!({})).await?;
                handoff.call::<Value>("__setitem__", (key, action)).await?;
                continue;
            }
            let job = (&key, agent, &slots, action);
            let job = runner.later("_compact_before_cache_expiry", job).await?;
            let start = "gateway.run_watchers:asyncio.create_task";
            begin(&runner, &jobs, &key, start, job, None).await?;
        }
        Ok::<_, HermesError>(())
    }),
    inner!(FORGET, |call, key: Value| async {
        let jobs = Live::argument(call, "jobs");
        jobs.make("pop", (key, Value::Null)).await?;
        Ok::<_, HermesError>(())
    }),
    method!(
        "GatewaySessionWatchersMixin._compact_before_cache_expiry",
        |runner, key: Value, action: Value| async {
            let agent = runner.given("live_agent");
            let claimed: Option<Value> = agent.known_field("session_id").await?;
            let claimed = claimed.unwrap_or_default();
            let slots = runner.given("slots");
            let work = async {
                let work = compact(runner, &key, &agent, &claimed, &action);
                if let Err(error) = except(work.await)? {
                    let key = str_of(&key);
                    let text =
                        format!("Cache-expiry compaction failed for {key}: {}", error.text());
                    log_error(runner, MODULE, "warning", &text, &error).await?;
                }
                Ok(())
            };
            slots.hold("", work).await
        }
    ),
    method!(
        "GatewaySessionWatchersMixin._cache_expiry_route",
        |runner, key: Value| async {
            let store = runner.child("session_store").await?;
            let owner = runner
                .other("gateway.session_detached:_route_authority")
                .make("", (runner, &store, &key))
                .await?;
            let Some(owner) = owner else {
                let entry = match store {
                    Some(store) => store.make("lookup_by_session_key", [key]).await?,
                    None => {
                        return Err(super::super::commands::step::wrong("lookup_by_session_key"));
                    }
                };
                return Ok(Tuple {
                    items: (None, entry, Value::Null),
                });
            };
            let entry = runner
                .made_by("gateway.session_detached:route_entry", (&owner, key))
                .await?;
            let of: Value = match &entry {
                Some(entry) => {
                    let id: Value = entry.field("session_id").await?;
                    owner.call("logical_owner", [id]).await?
                }
                None => Value::Null,
            };
            Ok::<_, HermesError>(Tuple {
                items: (Some(owner), entry, of),
            })
        }
    ),
    method!(
        "GatewaySessionWatchersMixin._compact_claimed_session",
        |runner, key: Value, action: Value| async {
            let (entry, agent) = (runner.given("entry"), runner.given("live_agent"));
            if is_running(runner, &key).await? {
                return Ok(());
            }
            let id: Value = entry.field("session_id").await?;
            let history = runner
                .make("async_session_store.load_transcript", [&id])
                .await?;
            let least: usize = runner
                .other("agent.conversation_compression_manual:MIN_MESSAGES")
                .field("")
                .await?;
            let Some(history) = history else {
                return Ok(());
            };
            if history.length().await? < least || is_running(runner, &key).await? {
                return Ok(());
            }
            if action == "offload" {
                let offload = runner.other("agent.turn_proactive_prune:offload_cold_history");
                let after = runner
                    .other(ASIDE)
                    .make("", (offload, agent, &history, id))
                    .await?;
                let is_same = match &after {
                    Some(after) => after.same(&history).await?,
                    None => false,
                };
                if !is_same {
                    tracing::info!("Cache-expiry offload: session={}", str_of(&key));
                }
                return Ok(());
            }
            if action == IDLE {
                runner
                    .call::<Value>("_compact_idle_session", (key, entry, agent, history))
                    .await?;
                return Ok(());
            }
            let trigger: Value = runner
                .other("agent.prompt_cache_lifecycle:TRIGGER")
                .field("")
                .await?;
            shorten(runner, &entry, &history, trigger, &agent).await?;
            tracing::info!("Cache-expiry compaction: session={}", str_of(&key));
            Ok::<_, HermesError>(())
        }
    ),
    method!(
        "GatewaySessionWatchersMixin._compact_idle_session",
        |runner, key: Value| async {
            let (entry, agent) = (runner.given("entry"), runner.given("live_agent"));
            let history = runner.given("history");
            let name = str_of(&key);
            let is_admitted = runner.other("gateway.run_watchers:idle_admitted");
            let is_admitted: Value = runner
                .function(ASIDE, (is_admitted, &agent, &history))
                .await?;
            if !is_true(&is_admitted) {
                tracing::debug!(
                    "Background idle compaction skipped (idle gates refuse): session={name}"
                );
                return Ok(());
            }
            // The job can wait behind other summaries, and somebody can write in that time.
            let has_input = "gateway.run_watchers:has_buffered_input";
            if is_running(runner, &key).await?
                || is_true(&runner.function(has_input, (runner, &key)).await?)
            {
                return Ok(());
            }
            let reply = shorten(runner, &entry, &history, IDLE.into(), &agent).await?;
            let after: Value = runner
                .function("gateway.run_watchers:idle_policy_seconds", [agent])
                .await?;
            let reply = if is_true(&reply) {
                str_of(&reply)
            } else {
                String::new()
            };
            let lines = split_lines(&reply);
            let reply = lines[..lines.len().min(2)].join(" | ");
            tracing::info!(
                "Background idle compaction: session={name} idle_after={after}s result={reply}"
            );
            Ok::<_, HermesError>(())
        }
    )
    .keeps(&["history"]),
    method!(
        "GatewaySessionWatchersMixin._compact_then_release",
        |runner, key: Value| async {
            let Some(agent) = runner.given("agent").child("").await? else {
                return Ok(false);
            };
            if agent.same(&runner.other(NO_AGENT_YET)).await? {
                return Ok(false);
            }
            if agent.child("_prompt_cache_warmer").await?.is_none() {
                let after = "gateway.run_watchers:idle_policy_seconds";
                let after: f64 = runner.function(after, [&agent]).await?;
                if after <= 0.0 {
                    return Ok(false);
                }
            }
            let Some(events) = runner.child("_gateway_loop").await? else {
                return Ok(false);
            };
            let is_running: Option<Value> = runner.known_field("_running").await?;
            if is_true(&events.call("is_closed", ()).await?)
                || !is_running.as_ref().is_some_and(is_true)
            {
                return Ok(false);
            }
            let release = runner.part_of("_release_once", (&key, &agent)).await?;
            let decide = runner.part("_decide_compact_then_release").await?;
            let later = events
                .make("call_soon_threadsafe", (decide, key, agent, &release))
                .await;
            match later {
                Err(error) if error.is("builtins:RuntimeError") => {
                    release.call::<Value>("", ()).await?;
                }
                later => {
                    later?;
                }
            }
            Ok::<_, HermesError>(true)
        }
    ),
    method!(
        "GatewaySessionWatchersMixin._release_once",
        |runner, key: Value| async {
            let all = state(runner, RELEASES, json!({})).await?;
            let lock = runner.other("gateway.run_watchers:threading.Lock");
            let lock = lock.part_of("", ()).await?;
            let lock = state(runner, "_pending_cache_releases_lock", lock).await?;
            // The function finds itself in this dictionary, because it must see if a newer one took its place.
            let itself = runner.other("builtins:dict").part_of("", ()).await?;
            let known = json!({
                "self": runner, "key": key, "agent": runner.given("agent"), "pending": all, "lock": lock,
                "itself": itself,
            });
            let release = runner.callback(RELEASE, known, &[]).await?;
            itself.put("", "release", &release).await?;
            if let Some(previous) = all.make("get", [&key]).await? {
                previous.call::<Value>("", ()).await?;
            }
            lock.hold("", async {
                let set = (key, &release);
                all.call::<Value>("__setitem__", set).await
            })
            .await?;
            Ok::<_, HermesError>(release)
        }
    ),
    inner!(RELEASE, |call, key: Value| async {
        let runner = Live::argument(call, "self");
        let (all, itself) = (runner.given("pending"), runner.given("itself"));
        let lock = runner.given("lock");
        let is_mine = lock.hold("", async {
            let open = all.make("get", [&key]).await?;
            let mine = itself.part_of("get", ["release"]).await?;
            let is_mine = match open {
                Some(open) => open.same(&mine).await?,
                None => false,
            };
            if is_mine {
                all.call::<Value>("__delitem__", [&key]).await?;
            }
            Ok(is_mine)
        });
        if !is_mine.await? {
            return Ok(());
        }
        let name: String = str_of(&key).chars().take(24).collect();
        let name = format!("agent-cache-release-{name}");
        let args = Tuple {
            items: (runner.given("agent"), &key),
        };
        runner
            .make_named(
                "_spawn_release_thread",
                (runner.part("_commit_then_release_soft").await?, args, name),
                json!({"inline_fallback": true, "session_key": key}),
            )
            .await?;
        Ok::<_, HermesError>(())
    }),
    method!(
        "GatewaySessionWatchersMixin._decide_compact_then_release",
        |runner, key: Value| async {
            let release = runner.given("release");
            let jobs = state(runner, JOBS, json!({})).await?;
            if jobs.call("__contains__", [&key]).await? {
                release.call::<Value>("", ()).await?;
                return Ok(());
            }
            let job = (&key, runner.given("agent"));
            let job = runner.later("_compact_then_release_job", job).await?;
            let start = "gateway.run_watchers:asyncio.ensure_future";
            // Python calls the release also for a job that ends before its first step.
            begin(runner, &jobs, &key, start, job, Some(&release)).await
        }
    ),
    method!(
        "GatewaySessionWatchersMixin._compact_then_release_job",
        |runner, key: Value| async {
            let agent = runner.given("agent");
            let claim = async {
                let now: f64 = runner.function(NOW, ()).await?;
                let is_due: Value = runner
                    .function(IDLE_DUE, (runner, &key, &agent, now))
                    .await?;
                if is_true(&is_due) {
                    return Ok(IDLE.into());
                }
                let claim = runner.part("_claim_cache_edge").await?;
                runner
                    .other(ASIDE)
                    .call_named("", (claim, &agent), json!({"releasing": true}))
                    .await
            };
            let mut action: Value = match except(claim.await)? {
                Ok(action) => action,
                Err(error) => {
                    let key = str_of(&key);
                    let text = format!("release-time compaction check failed for {key}");
                    log_error(runner, MODULE, "debug", &text, &error).await?;
                    return Ok(());
                }
            };
            // The search for due chats can have the claim already. It hands the chat over at its end.
            if action.is_null()
                && let Some(settled) = known_state(runner, SETTLED).await?
            {
                settled.call::<Value>("wait", ()).await?;
            }
            let handoff = state(runner, HANDOFF, json!({})).await?;
            let given: Value = handoff.call("pop", (&key, Value::Null)).await?;
            if !is_true(&action) {
                action = given;
            }
            if action.is_null() {
                return Ok(());
            }
            let slots = slots(runner).await?;
            runner
                .call::<Value>("_compact_before_cache_expiry", (key, agent, slots, action))
                .await?;
            Ok::<_, HermesError>(())
        }
    ),
];

/// A set, a tuple or another group of keys.
#[derive(serde::Deserialize)]
#[serde(from = "Group")]
struct AnyGroup(Vec<Value>);

#[derive(serde::Deserialize)]
#[serde(untagged)]
enum Group {
    Set(Set<Value>),
    Items(crate::gateway::rules::values::Items<Value>),
}

impl From<Group> for AnyGroup {
    fn from(group: Group) -> Self {
        match group {
            Group::Set(set) => Self(set.items),
            Group::Items(items) => Self(items.0),
        }
    }
}

async fn slots<'a>(runner: &Live<'a>) -> Step<Live<'a>> {
    let slots = runner.other("gateway.run_watchers:asyncio.Semaphore");
    let slots = slots.part_of("", [MOST]).await?;
    state(runner, SLOTS, slots).await
}

async fn is_running(runner: &Live<'_>, key: &Value) -> Step<bool> {
    let is_running: Value = runner.call("_is_session_running", [key]).await?;
    Ok(is_true(&is_running))
}

/// Starts a job as a task of the gateway. The list of the jobs forgets it at its end.
async fn begin(
    runner: &Live<'_>,
    jobs: &Live<'_>,
    key: &Value,
    start: &str,
    job: Option<Live<'_>>,
    at_end: Option<&Live<'_>>,
) -> Step<()> {
    let task = runner.other(start).later("", [job]).await?;
    let task = runner.later("_retain_background_task", [task]).await?;
    jobs.call::<Value>("__setitem__", (key, &task)).await?;
    let Some(task) = task else {
        return Ok(());
    };
    let known = json!({"jobs": jobs, "key": key});
    let forget = runner.callback(FORGET, known, &[]).await?;
    task.call::<Value>("add_done_callback", [forget]).await?;
    if let Some(at_end) = at_end {
        task.call::<Value>("add_done_callback", [at_end]).await?;
    }
    Ok(())
}

type Due<'a> = Tuple<(Value, Live<'a>, Value)>;

/// The quiet chats with work, and the kind of it. `skip` has the chats with an open job.
async fn due<'a>(runner: &Live<'a>, skip: &[Value]) -> Step<Vec<Due<'a>>> {
    let Some(cache) = runner.child("_agent_cache").await? else {
        return Ok(Vec::new());
    };
    let Some(lock) = runner.child("_agent_cache_lock").await? else {
        return Ok(Vec::new());
    };
    let read = async {
        let keys = values(&cache).await?;
        let mut entries = pairs(&cache).await?;
        entries.retain(|(key, _)| !skip.contains(key));
        Ok((keys, entries))
    };
    let (items, entries) = lock.hold("", read).await?;
    let live = Set {
        items,
        is_frozen: false,
    };
    runner
        .function::<Value>("gateway.run_watchers:forget_stretches", (runner, live))
        .await?;
    let now: f64 = runner.function(NOW, ()).await?;
    let mut due = Vec::new();
    for (key, entry) in entries {
        let agent = runner
            .made_by("gateway.run_agent_cache:_tuple_agent", [entry])
            .await?;
        let Some(agent) = agent else {
            continue;
        };
        if agent.same(&runner.other(NO_AGENT_YET)).await? || is_running(runner, &key).await? {
            continue;
        }
        // The rule of the chat goes first. Else the end of the time at the provider takes this turn, and the summary
        // waits for the next one.
        let is_idle: Value = runner
            .function(IDLE_DUE, (runner, &key, &agent, now))
            .await?;
        let action: Value = if is_true(&is_idle) {
            IDLE.into()
        } else {
            runner.call("_claim_cache_edge", [&agent]).await?
        };
        if is_true(&action) {
            due.push(Tuple {
                items: (key, agent, action),
            });
        }
    }
    Ok(due)
}

/// Works for one chat under the profile that it belongs to.
async fn compact(
    runner: &Live<'_>,
    key: &Value,
    agent: &Live<'_>,
    claimed: &Value,
    action: &Value,
) -> Step<()> {
    let find = runner.part("_cache_expiry_route").await?;
    let route = runner.other(ASIDE).part_of("", (find, key)).await?;
    let (owner, entry) = (route.item(0).await?, route.item(1).await?);
    let Some(entry) = entry else {
        return Ok(());
    };
    let Some(origin) = entry.child("origin").await? else {
        return Ok(());
    };
    // After `/new`, the key belongs to another chat.
    if entry.field::<Value>("session_id").await? != *claimed {
        return Ok(());
    }
    let work = async {
        let live = match owner {
            Some(owner) => {
                let id: Value = route.value(2).await?;
                owner.make("sessions.get", [id]).await?
            }
            None => None,
        };
        let work = runner.call::<Value>("_compact_claimed_session", (key, &entry, agent, action));
        match live {
            // The next message waits here, so it starts with the shorter history.
            Some(live) => live.hold("claim_gate", work).await,
            None => work.await,
        }
    };
    runner
        .within("_profile_scope_for_source", [origin], work)
        .await?;
    Ok(())
}

/// Makes the summary as the command `/compress` does.
async fn shorten(
    runner: &Live<'_>,
    entry: &Live<'_>,
    history: &Live<'_>,
    trigger: Value,
    agent: &Live<'_>,
) -> Step<Value> {
    let request = runner.other("agent.conversation_compression_manual:CompressRequest");
    let request = request.part_of("", ()).await?;
    let origin = entry.child("origin").await?;
    runner
        .call_named(
            "_run_manual_compression",
            (origin, entry, history, request),
            json!({"trigger": trigger, "session_agent": agent}),
        )
        .await
}
