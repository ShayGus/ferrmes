//! What happens when the last viewer leaves a chat. When the person closed it, the conversation ends, after the turn
//! that runs. When the viewer only went away, the chat waits for some time before it ends. A close that waits is in
//! the database too, so a restart does not lose it.

use serde_json::{Map, Value, json};
use uuid::Uuid;

use super::{NONE, Step, made, storage, tracked_write};
use crate::gateway::{
    commands::step::{is_a, reason},
    delivery::{caught, objects::shown},
    python::{json_dumps, number},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        macros::{flow, inner, plain},
        values::{Dict, Items, Object, Tuple, is_true, is_word},
    },
};

const REST: &str = ":_DRAIN_POLL_S";
const LONG_IDLE: &str = ":STARTUP_IDLE_S";
const CLOCK: &str = ":time.time()";
const GRACE: &str = "gateway.session_viewer_close:arm_detached_orphan_close.<locals>.grace";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_viewer_close:_physical_target",
        |call, session_id: Value| async {
            let owner = Live::argument(call, "authority");
            let store = storage(&owner).await?;
            let find = async {
                let receipt = store.part_of("bindings.receipt", [&session_id]);
                receipt.await?.field("current_target").await
            };
            match find.await {
                Err(error) if is_a(&owner, &error, NO_RECEIPT).await? => {
                    store.call::<Value>("lineage.tip", [session_id]).await
                }
                target => target,
            }
        }
    ),
    flow!(
        "gateway.session_viewer_close:_busy",
        |call, session_id: Value, target: Value| async {
            let store = storage(&Live::argument(call, "authority")).await?;
            store
                .call::<Value>("admissions.ledger_busy", (session_id, target))
                .await
        }
    ),
    Rule::plain(
        "gateway.session_viewer_close:_PendingClose.__init__",
        &[],
        |call| {
            let given = |name| call.get::<Value>(name);
            let (why, next, known) = (given("reason")?, given("reset_to")?, given("record")?);
            let record = if is_true(&known) {
                known
            } else {
                let mut content = Map::new();
                let id = Uuid::new_v4().simple().to_string();
                content.insert("op".to_owned(), id.into());
                content.insert("reason".to_owned(), why.clone());
                if is_true(&next) {
                    content.insert("reset_to".to_owned(), next.clone());
                }
                json_dumps(&content).ok()?.into()
            };
            let answer = Answer::from(Value::Null).changes("self.reason", why);
            let answer = answer.changes("self.reset_to", next);
            Some(answer.changes("self.record", record))
        },
    ),
    flow!(
        "gateway.session_viewer_close:_PendingClose.from_record",
        |call, record: Value| async {
            let content = record
                .as_str()
                .and_then(|text| serde_json::from_str(text).ok());
            let content: Option<Map<String, Value>> = content;
            let content = content.filter(|content| content.contains_key("reason"));
            let part = |name| content.as_ref().and_then(|content| content.get(name));
            // An old record is only the reason.
            let why = part("reason").unwrap_or(&record);
            let class = Live::argument(call, "cls");
            class.make("", (why, &record, part("reset_to"))).await
        }
    ),
    flow!(
        "gateway.session_viewer_close:close_viewer_session",
        |call, reason: String, reset_to: Value| async {
            let chat = Chat::of(call).await?;
            let Some(chat) = chat else {
                return Err(HermesError::new("builtins:KeyError", "session_id"));
            };
            chat.close(&reason, reset_to).await
        }
    ),
    flow!(
        "gateway.session_viewer_close:_store_and_settle",
        |call| async {
            let chat = Chat::given(call);
            chat.save_and_settle(&Live::argument(call, "close")).await
        }
    ),
    inner!(
        "gateway.session_viewer_close:_persist_close",
        |call, session_id: Value, record: Value| async {
            let owner = Live::argument(call, "authority");
            let epoch: Value = owner.field("epoch").await?;
            let named = json!({"session_id": session_id, "record": record});
            storage(&owner)
                .await?
                .call_named::<()>("runtime.store_viewer_close", [epoch], named)
                .await
        }
    ),
    inner!(
        "gateway.session_viewer_close:forget_persisted_close",
        |call, session_id: Value, record: Value| async {
            let owner = Live::argument(call, "authority");
            let epoch: Value = owner.field("epoch").await?;
            let named = json!({"session_id": session_id, "record": record});
            let store = storage(&owner).await?;
            let done = store.call_named("runtime.forget_viewer_close", [epoch], named);
            match done.await {
                Err(error) if is_a(&owner, &error, REFUSED).await? => {
                    let (session, why) = (shown(&session_id), reason(&error).unwrap_or_default());
                    tracing::info!("Stored close for {session} left in place: {why}");
                    Ok(Value::Bool(false))
                }
                done => done,
            }
        }
    ),
    inner!(
        "gateway.session_viewer_close:cancel_persisted_close",
        |call, session_id: Value| async {
            let owner = Live::argument(call, "authority");
            let store = storage(&owner).await?;
            let record: Value = store.call("runtime.viewer_close", [&session_id]).await?;
            if record.is_null() {
                return Ok(());
            }
            if let Some(close) = owner.make("pending_closes.get", [&session_id]).await?
                && close.field::<Value>("record").await? == record
            {
                return Ok(());
            }
            let known = (&owner, session_id, record);
            owner.function::<Value>(FORGET, known).await.map(drop)
        }
    ),
    inner!(
        "gateway.session_viewer_close:persisted_closes",
        |call| async {
            let store = storage(&Live::argument(call, "authority")).await?;
            let closes = store.make("runtime.viewer_closes", ()).await?;
            store.made_by("builtins:dict", [closes]).await
        }
    ),
    inner!(
        "gateway.session_viewer_close:rearm_persisted_closes",
        |call| async { rearm(&Live::argument(call, "authority")).await }
    ),
    inner!(
        "gateway.session_viewer_close:forget_finished_closes",
        |call| async {
            let owner = Live::argument(call, "authority");
            let epoch: Value = owner.field("epoch").await?;
            let store = storage(&owner).await?;
            let done = store.call("runtime.forget_finished_viewer_closes", [epoch]);
            match done.await {
                Err(error) if is_a(&owner, &error, REFUSED).await? => {
                    let why = reason(&error).unwrap_or_default();
                    tracing::info!("Finished stored closes left in place: {why}");
                    Ok(json!(0))
                }
                Ok(count) if is_true(&count) => {
                    let number = shown(&count);
                    tracing::info!(
                        "Dropped {number} stored close(s) whose session had already ended"
                    );
                    Ok(count)
                }
                done => done,
            }
        }
    ),
    plain!(
        "gateway.session_viewer_close:_seconds",
        &[],
        |call, raw: Value, default: Value| match number(&raw) {
            Some(seconds) if seconds == f64::INFINITY => return None,
            Some(seconds) => json!(seconds.max(0.0)),
            None => default,
        }
    ),
    plain!(
        "gateway.session_viewer_close:_section",
        &[],
        |call, config: Dict, key: String| part(&config.0, &key)
    ),
    inner!(
        "gateway.session_viewer_close:orphan_close_grace",
        |call, startup: Value| async {
            grace(&Live::argument(call, "authority"), is_true(&startup)).await
        }
    ),
    inner!(
        "gateway.session_viewer_close:orphan_candidate",
        |call, session_id: Value| async {
            let owner = Live::argument(call, "authority");
            match can_end(&owner, &session_id).await {
                Err(error) if is_a(&owner, &error, NO_RECEIPT).await? => Ok(false),
                done => done,
            }
        }
    ),
    flow!(
        "gateway.session_viewer_close:_call_later",
        |call, delay: Value| async {
            let known = (delay, Live::argument(call, "callback"));
            Live::argument(call, "loop").make("call_later", known).await
        }
    ),
    flow!("gateway.session_viewer_close:_retired", |call| async {
        is_going(&Live::argument(call, "authority")).await
    }),
    flow!(
        "gateway.session_viewer_close:arm_orphan_close",
        |call, session_id: Value, reason: Value, grace: Value| async {
            let owner = Live::argument(call, "authority");
            wait_for_viewer(&owner, &session_id, &reason, &grace).await
        }
    ),
    flow!(
        "gateway.session_viewer_close:arm_detached_orphan_close",
        |call, session_id: Value| async {
            let owner = Live::argument(call, "authority");
            let known = json!({"authority": owner, "session_id": session_id});
            let grace = owner.callback(GRACE, known, &[]).await?;
            let grace: Value = owner.function(TO_THREAD, [grace]).await?;
            let known = (&owner, session_id, "ws_orphan_reap", grace);
            owner.function::<()>(ARM, known).await
        }
    ),
    inner!(GRACE, |call, session_id: Value| async {
        let owner = Live::argument(call, "authority");
        let can_end = "gateway.session_viewer_close:orphan_candidate";
        if !owner
            .function::<bool>(can_end, (&owner, session_id))
            .await?
        {
            return Ok(json!(0));
        }
        owner.function(GRACE_OF, [&owner]).await
    }),
    Rule::flow("gateway.session_viewer_close:_idle_s", &[CLOCK], |call| {
        Box::pin(async move {
            let now: f64 = call.need(CLOCK)?;
            let session: Value = call.get("session_id")?;
            let owner = Live::argument(&call, "authority");
            let idle = async {
                let target: Value = owner.function(TARGET, (&owner, session)).await?;
                let store = storage(&owner).await?;
                let last: Value = store.call("sessions.last_active", [target]).await?;
                let last = last.as_f64().filter(|last| *last != 0.0);
                Ok::<_, HermesError>(last.map_or(0.0, |last| now - last))
            };
            crate::gateway::rules::macros::answer(idle.await)
        })
    }),
    flow!(
        "gateway.session_viewer_close:arm_startup_orphan_closes",
        |call| async {
            let owner = Live::argument(call, "authority");
            let known = (&owner, Live::argument(call, "session_ids"));
            let delays = "gateway.session_viewer_close:startup_orphan_delays";
            let delays: Dict = owner.function(delays, known).await?;
            for (session, delay) in delays.0 {
                let is_closed = "pending_closes.__contains__";
                if !owner.call::<bool>(is_closed, [&session]).await? {
                    let known = (&owner, session, "startup_orphan_reap", delay);
                    owner.function::<()>(ARM, known).await?;
                }
            }
            Ok(())
        }
    ),
    Rule::flow(
        "gateway.session_viewer_close:startup_orphan_delays",
        &[LONG_IDLE],
        |call| {
            Box::pin(async move {
                let long: f64 = call.need(LONG_IDLE)?;
                let Items(sessions): Items<String> = call.get("session_ids")?;
                let owner = Live::argument(&call, "authority");
                let delays = delays(&owner, sessions, long).await;
                crate::gateway::rules::macros::answer(delays)
            })
        },
    ),
    flow!(
        "gateway.session_viewer_close:cancel_orphan_close",
        |call, session_id: Value| async {
            cancel(&Live::argument(call, "authority"), &session_id).await
        }
    ),
    flow!(
        "gateway.session_viewer_close:_fire_orphan_close",
        |call, session_id: Value, reason: Value| async { fire(call, &session_id, &reason).await }
    ),
    flow!(
        "gateway.session_viewer_close:queue_close",
        |call, session_id: Value| async {
            let owner = Live::argument(call, "authority");
            let items = (
                session_id,
                Live::argument(call, "close"),
                Live::argument(call, "settle"),
            );
            owner
                .call::<()>("queued_closes.append", [Tuple { items }])
                .await?;
            let is_free = "operator:is_";
            let worker = made("builtins:getattr", &(&owner, "close_worker"));
            if owner.function(is_free, (worker, Value::Null)).await?
                || owner.call("close_worker.done", ()).await?
            {
                let work = made(
                    "gateway.session_viewer_close:_work_queued_closes",
                    &[&owner],
                );
                let worker = made("asyncio:create_task", &[work]);
                owner.set("close_worker", worker).await?;
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.session_viewer_close:resume_stored_close",
        |call, session_id: Value| async {
            let owner = Live::argument(call, "authority");
            resume(&owner, &session_id, &Live::argument(call, "rows")).await
        }
    ),
    flow!(
        "gateway.session_viewer_close:_work_queued_closes",
        &[REST],
        |call| async {
            let rest: Value = call.need(REST).unwrap_or_default();
            work(&Live::argument(call, "authority"), &rest).await
        }
    ),
    flow!(
        "gateway.session_viewer_close:settle_viewer_close",
        |call, session_id: Value| async {
            let owner = Live::argument(call, "authority");
            let Some(close) = owner.make("pending_closes.get", [&session_id]).await? else {
                return Ok(());
            };
            match Chat::of(call).await? {
                Some(chat) if !chat.live.is_on("subscribers").await? => chat.settle(&close).await,
                _ => {
                    let known = (session_id, Value::Null);
                    owner
                        .call::<Value>("pending_closes.pop", known)
                        .await
                        .map(drop)
                }
            }
        }
    ),
    flow!(
        "gateway.session_viewer_close:_resolve_abandoned_unknown",
        |call| async {
            let chat = Chat::given(call);
            chat.ends_lost_turns(&Live::argument(call, "close")).await
        }
    ),
    flow!(
        "gateway.session_viewer_close:_still_pending",
        |call| async {
            let chat = Chat::given(call);
            chat.still_closes(&Live::argument(call, "close")).await
        }
    ),
    flow!(
        "gateway.session_viewer_close:_requeue_if_busy",
        |call, target: Value| async {
            let chat = Chat::given(call);
            chat.close_again(&target, &Live::argument(call, "close"))
                .await
        }
    ),
    flow!(
        "gateway.session_viewer_close:_run_close_lifecycle",
        |call, target: Value, platform: Value, reason: Value, reset_to: Value| async {
            let end = End {
                target,
                app: platform,
                reason,
                next: reset_to,
            };
            let (owner, live) = (
                Live::argument(call, "authority"),
                Live::argument(call, "live"),
            );
            end.run(&owner, &live).await
        }
    ),
];

const REFUSED: &[&str] = &["persistence.core.errors:AuthorityRefusal"];
/// A chat that is not a chat of this computer has no receipt.
const NO_RECEIPT: &[&str] = &[
    "persistence.core.errors:AuthorityRefusal",
    "builtins:KeyError",
    "builtins:TypeError",
];
/// The viewer went away, or the gateway stopped. The person did not close the chat.
const NOBODY_CLOSED: [&str; 2] = ["ws_orphan_reap", "startup_orphan_reap"];
const TARGET: &str = "gateway.session_viewer_close:_physical_target";
const FORGET: &str = "gateway.session_viewer_close:forget_persisted_close";
const SETTLE: &str = "gateway.session_viewer_close:settle_viewer_close";
const ARM: &str = "gateway.session_viewer_close:arm_orphan_close";
const GRACE_OF: &str = "gateway.session_viewer_close:orphan_close_grace";
const TO_THREAD: &str = "asyncio:to_thread";
const TRACK: &str = "gateway.session_runtime_workers:track_mutation";

fn part(config: &Map<String, Value>, name: &str) -> Map<String, Value> {
    let part = config.get(name).and_then(Value::as_object);
    part.cloned().unwrap_or_default()
}

/// Stored history without an agent. It is never closed.
async fn is_mount(owner: &Live<'_>, live: &Live<'_>) -> Step<bool> {
    let is_mount = "gateway.session_history_mount:is_history_mount";
    let is_mount: Value = owner.function(is_mount, [live]).await?;
    Ok(is_true(&is_mount))
}

/// Whether the owner stops for good. The next start does the rest of the work.
async fn is_going(owner: &Live<'_>) -> Step<Value> {
    let retiring: Value = owner.field("retiring").await?;
    if is_true(&retiring) {
        return Ok(retiring);
    }
    owner.field("retired").await
}

/// After a start: the saved closes wait again. Returns the ids of their chats.
async fn rearm(owner: &Live<'_>) -> Step<Vec<String>> {
    let stored = "gateway.session_viewer_close:persisted_closes";
    let stored: Dict = owner.function(stored, [owner]).await?;
    let mut armed = Vec::new();
    for (session, record) in stored.0 {
        let Some(live) = owner.make("sessions.get", [&session]).await? else {
            continue;
        };
        if is_mount(owner, &live).await? {
            continue;
        }
        if live.is_on("subscribers").await? {
            let known = (owner, session, record);
            owner.function::<Value>(FORGET, known).await?;
            continue;
        }
        let close = "gateway.session_viewer_close:_PendingClose.from_record";
        let close = made(close, &[record]);
        owner
            .make("pending_closes.setdefault", (&session, close))
            .await?;
        armed.push(session);
    }
    Ok(armed)
}

/// For how many seconds a chat waits for a viewer. Zero is for ever.
async fn grace(owner: &Live<'_>, is_start: bool) -> Step<Value> {
    let standard = owner.other("hermes_cli.config_defaults:DEFAULT_CONFIG");
    let standard: Dict = standard.call("__getitem__", ["sessions"]).await?;
    let standard = standard.0.get("orphan_end_grace_s").cloned();
    let standard = standard.unwrap_or_default();
    let home = storage(owner).await?.part("scope.profile_dir").await?;
    let file = home.make("__truediv__", ["config.yaml"]).await?;
    let load = "hermes_cli.config_effective:load_user_config_effective";
    // The variables in the file are those of this profile.
    let scope = owner.other("gateway.session_local:profile_env_scope");
    let config: Dict = scope
        .within("", [&home], owner.function(load, [file]))
        .await?;
    let seconds = |raw: Option<&Value>| match raw.and_then(number) {
        Some(seconds) => json!(seconds.max(0.0)),
        None => standard.clone(),
    };
    let (sessions, dashboard) = (part(&config.0, "sessions"), part(&config.0, "dashboard"));
    if let Some(chosen) = sessions.get("orphan_end_grace_s") {
        return Ok(seconds(Some(chosen)));
    }
    let old = seconds(dashboard.get("ws_orphan_reap_grace_s"));
    let mut is_off = old.as_f64() == Some(0.0);
    if !is_off && is_start {
        let sweep = owner.other("utils:is_truthy_value");
        let sweep: Value = sweep
            .call_named(
                "",
                [dashboard.get("startup_orphan_sweep")],
                json!({"default": true}),
            )
            .await?;
        is_off = !is_true(&sweep);
    }
    Ok(if is_off { json!(0.0) } else { standard })
}

/// Whether it is a chat of this computer that has no end yet. The chat of an editor ends in its own way.
async fn can_end(owner: &Live<'_>, session: &Value) -> Step<bool> {
    let store = storage(owner).await?;
    let receipt = store.part_of("bindings.receipt", [session]).await?;
    let target: Value = receipt.field("current_target").await?;
    let row = store.make("sessions.get", [target]).await?;
    let source: Value = receipt.call("policy.get", ["source"]).await?;
    let Some(row) = row.filter(|_| source != "acp") else {
        return Ok(false);
    };
    Ok(row.field::<Value>("ended_at").await?.is_null())
}

/// Nobody closed the chat, and nobody looks at it. It ends after `grace` seconds, when no viewer comes back.
async fn wait_for_viewer(
    owner: &Live<'_>,
    session: &Value,
    why: &Value,
    grace: &Value,
) -> Step<()> {
    let live = owner.make("sessions.get", [session]).await?;
    let Some(live) = live.filter(|_| is_true(grace)) else {
        return Ok(());
    };
    if live.is_on("subscribers").await?
        || is_mount(owner, &live).await?
        || is_true(&is_going(owner).await?)
    {
        return Ok(());
    }
    cancel(owner, session).await?;
    let fire = Object::name("gateway.session_viewer_close:_fire_orphan_close");
    let fire = made("functools:partial", &(fire, owner, session, why));
    let clock = made("asyncio:get_running_loop", &NONE);
    let later = "gateway.session_viewer_close:_call_later";
    let timer = owner.made_by(later, (clock, grace, fire)).await?;
    owner.put("orphan_closes", session, timer).await
}

async fn cancel(owner: &Live<'_>, session: &Value) -> Step<()> {
    let known = (session, Value::Null);
    if let Some(timer) = owner.make("orphan_closes.pop", known).await? {
        timer.call::<()>("cancel", ()).await?;
    }
    Ok(())
}

/// How long each chat waits after a start. A client at this computer only comes back with its next message, so a chat
/// that was in use a short time ago waits longer.
async fn delays(owner: &Live<'_>, sessions: Vec<String>, long: f64) -> Step<Map<String, Value>> {
    let grace = owner.other(GRACE_OF);
    let grace: Value = grace
        .call_named("", [owner], json!({"startup": true}))
        .await?;
    let mut delays = Map::new();
    let Some(grace) = grace.as_f64().filter(|grace| *grace != 0.0) else {
        return Ok(delays);
    };
    for session in sessions {
        let can_end = "gateway.session_viewer_close:orphan_candidate";
        if owner.function(can_end, (owner, &session)).await? {
            let idle = "gateway.session_viewer_close:_idle_s";
            let idle: f64 = owner.function(idle, (owner, &session)).await?;
            delays.insert(session, grace.max(long - idle).into());
        }
    }
    Ok(delays)
}

/// No viewer came back in time. The turn that runs and the work in the background go on.
async fn fire(call: &Call, session: &Value, why: &Value) -> Step<()> {
    let owner = Live::argument(call, "authority");
    owner
        .call::<Value>("orphan_closes.pop", (session, Value::Null))
        .await?;
    let Some(live) = owner.make("sessions.get", [session]).await? else {
        return Ok(());
    };
    if live.is_on("subscribers").await?
        || owner.call("pending_closes.__contains__", [session]).await?
        || is_true(&is_going(&owner).await?)
    {
        return Ok(());
    }
    let close = owner.other("gateway.session_viewer_close:_PendingClose");
    let close = close.part_of("", [why]).await?;
    owner.put("pending_closes", session, &close).await?;
    let settle = Object::name("gateway.session_viewer_close:_store_and_settle");
    let known = (settle, &owner, session, live, &close);
    if why == "startup_orphan_reap" {
        let settle = made("functools:partial", &known);
        let queue = "gateway.session_viewer_close:queue_close";
        owner
            .function(queue, (&owner, session, close, settle))
            .await
    } else {
        // Nothing starts this close again when the queue of the closes stops, so it goes now.
        let settle = made("operator:call", &known);
        owner
            .other(TRACK)
            .later("", (&owner, settle))
            .await
            .map(drop)
    }
}

/// After a start: a saved close goes on. Messages that wait in the queue of the chat run first.
async fn resume(owner: &Live<'_>, session: &Value, rows: &Live<'_>) -> Step<()> {
    if !rows.is_true().await? {
        let close = owner
            .part_of("pending_closes.__getitem__", [session])
            .await?;
        let settle = made("functools:partial", &(Object::name(SETTLE), owner, session));
        let queue = "gateway.session_viewer_close:queue_close";
        return owner.function(queue, (owner, session, close, settle)).await;
    }
    let profile: Value = owner.field("profile_id").await?;
    let near = made("gateway.session_contract:SessionRef", &(profile, session));
    owner.call::<Value>("_schedule", [near]).await?;
    for row in rows.items().await? {
        if is_word(&row.field("status").await?, "unknown") {
            let settle = made(SETTLE, &(owner, session));
            owner.other(TRACK).later("", (owner, settle)).await?;
            break;
        }
    }
    Ok(())
}

/// Ends the chats of the queue one after the other. A start can find thousands of them, and the messages of people
/// must not wait behind all of them.
async fn work(owner: &Live<'_>, rest: &Value) -> Step<()> {
    let (queued, gateway) = (
        owner.part("queued_closes").await?,
        owner.part("runner").await?,
    );
    while queued.length().await? > 0 && !is_true(&is_going(owner).await?) {
        if gateway.is_on("_draining").await? || gateway.is_on("_restart_requested").await? {
            owner.function::<()>("asyncio:sleep", [rest]).await?;
            continue;
        }
        let next = queued.part_of("popleft", ()).await?;
        let session: Value = next.value(0).await?;
        let (Some(close), Some(settle)) = (next.item(1).await?, next.item(2).await?) else {
            continue;
        };
        let Some(now) = owner.make("pending_closes.get", [&session]).await? else {
            continue;
        };
        if !now.same(&close).await? {
            continue;
        }
        let tracked = made(TRACK, &(owner, made("operator:call", &[settle])));
        let done: Step<Value> = owner.function("asyncio:shield", [tracked]).await;
        if caught(done)?.is_err() {
            let session = shown(&session);
            tracing::error!("Viewer close of {session} failed");
        }
    }
    Ok(())
}

/// A chat that this gateway has in its memory.
struct Chat<'a> {
    owner: Live<'a>,
    session: Value,
    live: Live<'a>,
}

impl<'a> Chat<'a> {
    async fn of(call: &'a Call) -> Step<Option<Self>> {
        let session: Value = call.get("session_id").unwrap_or_default();
        let owner = Live::argument(call, "authority");
        let live = owner.make("sessions.get", [&session]).await?;
        Ok(live.map(|live| Self {
            owner,
            session,
            live,
        }))
    }

    /// The same for a function that has it as an argument.
    fn given(call: &'a Call) -> Self {
        Self {
            owner: Live::argument(call, "authority"),
            session: call.get("session_id").unwrap_or_default(),
            live: Live::argument(call, "live"),
        }
    }

    /// Runs a function that works with the database in another thread.
    async fn in_thread<T: serde::de::DeserializeOwned>(
        &self,
        function: &str,
        what: impl serde::Serialize,
    ) -> Step<T> {
        let known = (Object::name(function), &self.owner, &self.session, what);
        self.owner.function(TO_THREAD, known).await
    }

    async fn target(&self) -> Step<Value> {
        self.owner
            .function(TARGET, (&self.owner, &self.session))
            .await
    }

    async fn still_closes(&self, close: &Live<'_>) -> Step<bool> {
        if self.live.is_on("subscribers").await? {
            return Ok(false);
        }
        let now = self.owner.make("pending_closes.get", [&self.session]);
        match now.await? {
            Some(now) => now.same(close).await,
            None => Ok(false),
        }
    }

    /// The last viewer closed the chat. Its work in the background stops now, and the chat ends after the turn.
    async fn close(&self, why: &str, next: Value) -> Step<()> {
        let Self {
            owner,
            session,
            live,
        } = self;
        if live.is_on("subscribers").await? || is_mount(owner, live).await? {
            return Ok(());
        }
        let (route, profile): (Value, Value) =
            (live.field("route").await?, owner.field("profile_id").await?);
        let mut parents = vec![session.clone()];
        let target = self.target().await?;
        if target != *session {
            parents.push(target);
        }
        let place = Tuple {
            items: (profile, session),
        };
        let items = &parents;
        let named = json!({"session_key": route, "parent_session_ids": Tuple { items }});
        owner
            .other("agent.subagents.background:refuse_for_session")
            .call_named::<Value>("", [place], named)
            .await?;
        for parent in &parents {
            let named = json!({
                "session_key": route, "parent_session_id": parent,
                "reason": format!("viewer_close:{why}"),
            });
            owner
                .other("agent.subagents.background:interrupt_for_session")
                .call_named::<Value>("", (), named)
                .await?;
        }
        let close = owner.other("gateway.session_viewer_close:_PendingClose");
        let named = json!({"reset_to": next});
        let close = close.part_of_named("", [why], named).await?;
        owner.put("pending_closes", session, &close).await?;
        self.save_and_settle(&close).await
    }

    async fn save_and_settle(&self, close: &Live<'_>) -> Step<()> {
        let record: Value = close.field("record").await?;
        let save = "gateway.session_viewer_close:_persist_close";
        self.in_thread::<()>(save, &record).await?;
        if !self.still_closes(close).await? {
            // A viewer came back during the write. Only the record of this close goes away.
            return self.in_thread::<Value>(FORGET, record).await.map(drop);
        }
        let known = (&self.owner, &self.session);
        self.owner.function(SETTLE, known).await
    }

    /// Ends the chat when nothing runs and nothing waits there. A viewer can come back during each step.
    async fn settle(&self, close: &Live<'_>) -> Step<()> {
        let Self {
            owner,
            session,
            live,
        } = self;
        let known = (owner, session, live, close);
        let ends = "gateway.session_viewer_close:_resolve_abandoned_unknown";
        if !owner.function::<bool>(ends, known).await? {
            return Ok(());
        }
        let target = self.target().await?;
        if self.is_busy(&target).await? {
            return Ok(());
        }
        let stamp = live.part("event_stream.execution").await?;
        let read = storage(owner).await?.part("sessions.get").await?;
        let row = owner.made_by(TO_THREAD, (read, &target)).await?;
        if !self.still_closes(close).await? {
            return Ok(());
        }
        // Nothing waits between the check and this step, so only one caller ends the chat.
        owner
            .call::<()>("pending_closes.__delitem__", [session])
            .await?;
        let (why, next, record): (Value, Value, Value) =
            super::fields(close, &["reason", "reset_to", "record"]).await?;
        let end = Object::name("gateway.session_acp_lifecycle:end_idle_viewer_session");
        let end = made("functools:partial", &(end, owner, session, &why));
        let reopen = Object::name("gateway.session_acp_lifecycle:reopen_if_reattached");
        let reopen = made("functools:partial", &(reopen, owner, session));
        let is_ended: Value = tracked_write(owner, end, json!({"then": reopen})).await?;
        if !is_true(&is_ended) {
            let known = (owner, session, live, target, close);
            let again = "gateway.session_viewer_close:_requeue_if_busy";
            return owner.function(again, known).await;
        }
        self.in_thread::<Value>(FORGET, record).await?;
        if live.is_on("subscribers").await? {
            return Ok(());
        }
        let mut app = match row {
            Some(row) => row.field("source").await?,
            None => Value::Null,
        };
        if !is_true(&app) {
            app = match live.child("source").await? {
                Some(source) if source.is_true().await? => source.field("platform.value").await?,
                _ => "".into(),
            };
        }
        owner
            .function::<Value>("gateway.session_vault_prompt:release_unlocks", [session])
            .await?;
        let known = (owner, live, &target, app, why, next);
        let run = "gateway.session_viewer_close:_run_close_lifecycle";
        owner.function::<()>(run, known).await?;
        if !live.is_on("subscribers").await? {
            live.call::<()>("event_stream.release", ()).await?;
        }
        let retire = "gateway.session_retirement:retire_closed";
        let known = (owner, session, live, target, stamp);
        owner.function::<Value>(retire, known).await.map(drop)
    }

    async fn is_busy(&self, target: &Value) -> Step<bool> {
        let is_busy = "gateway.session_viewer_close:_busy";
        Ok(is_true(&self.in_thread(is_busy, target).await?))
    }

    /// A lost turn holds the queue until a person decides. A person who closes the chat decided, so the turn ends as
    /// interrupted. `false` means that the chat stays open.
    async fn ends_lost_turns(&self, close: &Live<'_>) -> Step<bool> {
        let Self { owner, session, .. } = self;
        let read = storage(owner).await?.part("admissions.list").await?;
        let named = json!({"session_id": session});
        let rows = owner.other(TO_THREAD);
        let rows = rows.part_of_named("", [read], named).await?;
        let mut lost = Vec::new();
        for row in rows.items().await? {
            let (status, id, run): (Value, Value, Value) =
                super::fields(&row, &["status", "admission_id", "generation"]).await?;
            if is_word(&status, "unknown") {
                lost.push((id, run));
            }
        }
        if lost.is_empty() {
            return Ok(true);
        }
        let why: Value = close.field("reason").await?;
        if NOBODY_CLOSED.iter().any(|name| why == *name) {
            return Ok(false);
        }
        let profile: Value = owner.field("profile_id").await?;
        let near = made("gateway.session_contract:SessionRef", &(profile, session));
        let chat = shown(session);
        for (id, run) in lost {
            if !self.still_closes(close).await? {
                return Ok(false);
            }
            let known = (&near, &id, run);
            let done = owner.make("resolve_unknown_as_owner", known).await;
            let id = shown(&id);
            if let Err(error) = done {
                if !is_a(owner, &error, REFUSED).await? {
                    return Err(error);
                }
                let why = reason(&error).unwrap_or_default();
                tracing::warn!("Unknown turn {id} on closed session {chat} left paused: {why}");
                return Ok(false);
            }
            tracing::info!(
                "Unknown turn {id} resolved interrupted: its session {chat} was closed by its last viewer"
            );
        }
        self.still_closes(close).await
    }

    /// The database refused the end. When a new message came in, the close waits for it.
    async fn close_again(&self, target: &Value, close: &Live<'_>) -> Step<()> {
        let Self {
            owner,
            session,
            live,
        } = self;
        let is_busy = self.is_busy(target).await?;
        let has_other: bool = owner.call("pending_closes.__contains__", [session]).await?;
        if !is_busy {
            if !has_other {
                let record: Value = close.field("record").await?;
                self.in_thread::<Value>(FORGET, record).await?;
            }
            return Ok(());
        }
        if has_other || live.is_on("subscribers").await? {
            return Ok(());
        }
        owner.put("pending_closes", session, close).await?;
        owner.function(SETTLE, (owner, session)).await
    }
}

/// The end of a conversation at this computer.
struct End {
    target: Value,
    app: Value,
    reason: Value,
    /// The chat that the client opened in its place, for `/new`.
    next: Value,
}

impl End {
    /// The memory of the agent is saved, its programs stop, and the plugins hear about it.
    async fn run(&self, owner: &Live<'_>, live: &Live<'_>) -> Step<()> {
        let gateway = owner.part("runner").await?;
        let (route, target): (Value, _) = (live.field("route").await?, &self.target);
        if let Some(evict) = gateway.child("_evict_cached_agent_at_boundary").await? {
            evict.call::<Value>("", [&route]).await?;
        }
        if let Some(release) = gateway.child("_run_release_in_profile_scope").await? {
            let stop = Object::name("tools.computer_use.tool:release_computer_use_session");
            let known = (release, stop, Tuple { items: [target] }, &route);
            let done: Step<Value> = owner.function(TO_THREAD, known).await;
            if caught(done)?.is_err() {
                let target = shown(target);
                tracing::warn!("Failed to release computer_use for closed session {target}");
            }
        }
        let Some(finalize) = gateway.child("_finalize_session_off_loop").await? else {
            return Ok(());
        };
        let named = json!({
            "session_id": target, "platform": self.app, "reason": self.reason, "session_key": route,
        });
        let messages: Value = finalize.call_named("", (), named).await?;
        if is_true(&messages) {
            let target = shown(target);
            tracing::info!("Session-end plugin message(s) for {target} dropped: no viewer");
        }
        let is_new = self.reason == "new_session" || is_true(&self.next);
        let reset = gateway.child("_reset_session_off_loop").await?;
        let Some(reset) = reset.filter(|_| is_new) else {
            return Ok(());
        };
        let mut next = self.next.clone();
        if owner.call("sessions.__contains__", [&next]).await? {
            next = owner.function(TARGET, (owner, next)).await?;
        }
        let named = json!({
            "session_key": route, "session_id": next, "reason": "new_session", "platform": self.app,
            "old_session_id": target, "new_session_id": next,
        });
        reset.call_named::<Value>("", (), named).await.map(drop)
    }
}
