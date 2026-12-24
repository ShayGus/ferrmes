//! Which open chats of the older terminal server can end: nobody looks at them, and nothing works in them.

use serde_json::{Value, json};
use tracing::{debug, info};

use super::{files::or_nothing, server, sessions_of_program};
use crate::gateway::{
    commands::step::{Step, except},
    rules::{
        Rule,
        live::Live,
        values::{Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "tui_gateway.session_reaper:_session_has_pending_flush",
        |call| {
            match Live::optional(&call, "session") {
                Some(session) => unsaved(&session).await.map(|found| found.is_some()),
                None => Ok(false),
            }
        }
    ),
    function!(
        "tui_gateway.session_reaper:_flush_session_messages",
        |call| {
            match Live::optional(&call, "session") {
                Some(session) => save(&session).await,
                None => Ok(false),
            }
        }
    ),
    function!(
        "tui_gateway.session_reaper:_reaper_session_snapshot",
        |call| {
            let any = Live::name(&call, "tui_gateway.server:_sessions");
            let sessions = sessions_of_program(&any).await;
            sessions.map(|all| json!(all.iter().map(|(_, session)| session).collect::<Vec<_>>()))
        }
    ),
    function!("tui_gateway.session_reaper:_flush_dirty_sessions", |call| {
        let any = Live::name(&call, "tui_gateway.server:_reaper_session_snapshot");
        save_all(&any, call.get("now")?).await
    }),
    function!("tui_gateway.session_reaper:_transport_is_dead", |call| {
        match Live::optional(&call, "transport") {
            Some(client) => is_gone(&client).await,
            None => Ok(false),
        }
    }),
    function!(
        "tui_gateway.session_reaper:_session_is_lru_evictable",
        |call| {
            let session = Live::argument(&call, "session");
            is_free(&call.get::<String>("sid")?, &session).await
        }
    ),
    function!("tui_gateway.session_reaper:_sessions_quiescent", |call| {
        let any = Live::name(&call, "tui_gateway.server:_session_is_lru_evictable");
        is_quiet(&any, call.get("exclude")?).await
    }),
    function!("tui_gateway.session_reaper:_session_is_reapable", |call| {
        let session = Live::argument(&call, "session");
        can_end(&call.get::<String>("sid")?, &session).await
    }),
    function!("tui_gateway.session_reaper:_session_is_evictable", |call| {
        let session = Live::argument(&call, "session");
        is_old(&call.get::<String>("sid")?, &session, call.get("now")?).await
    }),
    function!("tui_gateway.session_reaper:_reap_idle_sessions", |call| {
        end_old(&Live::name(&call, "tui_gateway.server:_sessions")).await
    }),
    function!(
        "tui_gateway.session_reaper:_reap_idle_sessions.<locals>.<lambda>",
        |call| {
            let (id, session) = (call.get::<String>("vs")?, Live::argument(&call, "session"));
            let now = session.function("time:time", ()).await;
            match now {
                Ok(now) => is_old_by_name(&id, &session, now).await,
                Err(error) => Err(error),
            }
        }
    ),
    function!(
        "tui_gateway.session_reaper:_repair_missing_ws_orphan_reaps",
        |call| { repair(&Live::name(&call, "tui_gateway.server:_sessions")).await }
    ),
    function!(
        "tui_gateway.session_reaper:_session_lease_is_idle",
        |call| {
            let session = Live::argument(&call, "session");
            holds_for_nothing(&call.get::<String>("sid")?, &session, call.get("now")?).await
        }
    ),
    function!(
        "tui_gateway.session_reaper:_release_idle_session_leases",
        |call| {
            let any = Live::name(&call, "tui_gateway.server:_session_lease_is_idle");
            release(&any, call.get("now")?).await
        }
    ),
    function!(
        "tui_gateway.session_reaper:_reclaim_orphaned_leases",
        |call| {
            let any = Live::name(&call, "tui_gateway.server:_own_live_lease_ids");
            reclaim(&any).await.map(|()| Value::Null)
        }
    ),
    function!("tui_gateway.session_reaper:_max_live_sessions", |call| {
        let any = Live::name(&call, "tui_gateway.server:_load_cfg");
        or_nothing(most(&any)).await.map(|most| most.unwrap_or(0))
    }),
    function!("tui_gateway.session_reaper:_enforce_session_cap", |call| {
        cap(&Live::name(&call, "tui_gateway.server:_max_live_sessions")).await
    }),
    function!(
        "tui_gateway.session_reaper:_enforce_session_cap.<locals>.over_cap",
        |call| { is_over(&Live::name(&call, "tui_gateway.server:_max_live_sessions")).await }
    ),
    function!(
        "tui_gateway.session_reaper:_enforce_session_cap.<locals>.<lambda>",
        |call| {
            let (id, session) = (call.get::<String>("vs")?, Live::argument(&call, "session"));
            server(&session, "_session_is_reapable")
                .call::<bool>("", (id, &session))
                .await
        }
    ),
    function!(
        "tui_gateway.session_reaper:_pending_release_closes",
        |call| {
            let any = Live::name(&call, "tui_gateway.server:_cache_expiry_lock");
            any.hold("", async {
                server(&any, "_cache_expiry_releasing").length().await
            })
            .await
        }
    ),
    function!(
        "tui_gateway.session_reaper:_cache_expiry_candidates",
        |call| { due(&Live::name(&call, "tui_gateway.server:_cache_expiry_lock")).await }
    ),
    function!("tui_gateway.session_reaper:_cache_expiry_tick", |call| {
        start(&Live::name(
            &call,
            "tui_gateway.server:_cache_expiry_candidates",
        ))
        .await
    }),
];

async fn get(session: &Live<'_>, name: &str) -> Step<Value> {
    session.call("get", [name]).await
}

/// The question of a function of Hermes about a chat.
async fn asks(session: &Live<'_>, name: &str, args: Value) -> Step<bool> {
    let answer = server(session, name).call("", args).await?;
    Ok(is_true(&answer))
}

/// The time in a field, or 0.
async fn time_of(session: &Live<'_>, name: &str) -> Step<f64> {
    let time = get(session, name).await?;
    Ok(time.as_f64().unwrap_or(0.0))
}

/// The agent and its messages, if the agent can save them.
async fn unsaved<'a>(session: &Live<'a>) -> Step<Option<(Live<'a>, Live<'a>)>> {
    let is_chat = session.other("builtins:dict");
    if !session
        .function("builtins:isinstance", (session, is_chat))
        .await?
    {
        return Ok(None);
    }
    let Some(agent) = session.make("get", ["agent"]).await? else {
        return Ok(None);
    };
    if agent.child("_persist_session").await?.is_none() {
        return Ok(None);
    }
    let messages = agent.child("_session_messages").await?;
    match messages {
        Some(messages) if messages.is_true().await? => Ok(Some((agent, messages))),
        _ => Ok(None),
    }
}

async fn save(session: &Live<'_>) -> Step<bool> {
    let Some((agent, messages)) = unsaved(session).await? else {
        return Ok(false);
    };
    // A login needs a program of the user and can take 30 seconds. To save the messages, nobody needs a login.
    let named = json!({"hydrate_secrets": false});
    let scope = server(session, "_session_profile_runtime_scope");
    let saved = scope
        .within_named("", [session], named, async {
            agent.call::<Value>("_persist_session", [messages]).await
        })
        .await;
    match except(saved)? {
        Ok(_) => Ok(true),
        Err(error) => {
            debug!("incremental session flush failed: {error}");
            Ok(false)
        }
    }
}

/// Saves the messages of each chat that does not work. The turn of a working chat saves its messages itself.
async fn save_all(find: &Live<'_>, now: Option<f64>) -> Step<usize> {
    let every: f64 = server(find, "_INCREMENTAL_FLUSH_INTERVAL_S")
        .field("")
        .await?;
    if every <= 0.0 {
        return Ok(0);
    }
    let now = match now {
        Some(now) => now,
        None => find.function("time:monotonic", ()).await?,
    };
    let sessions = find.part_of("", ()).await?;
    let mut count = 0;
    for index in 0..sessions.length().await? {
        let Some(session) = sessions.item(index).await? else {
            continue;
        };
        let is_chat = session.other("builtins:dict");
        if !session
            .function("builtins:isinstance", (&session, is_chat))
            .await?
            || is_true(&get(&session, "running").await?)
        {
            continue;
        }
        let last = time_of(&session, "_last_incremental_flush").await?;
        if last != 0.0 && now - last < every {
            continue;
        }
        let save = server(find, "_flush_session_messages");
        count += usize::from(save.call::<bool>("", [&session]).await?);
        session.put("", "_last_incremental_flush", now).await?;
    }
    Ok(count)
}

/// Whether nobody is at the other end. Some clients can look at one chat, and then all of them must be gone.
async fn is_gone(client: &Live<'_>) -> Step<bool> {
    if client
        .same(&server(client, "_detached_ws_transport"))
        .await?
    {
        return Ok(true);
    }
    let many = server(client, "FanoutTransport");
    if client
        .function("builtins:isinstance", (client, many))
        .await?
    {
        let all = client.part_of("transports", ()).await?;
        let all = super::list_of(client, all).await?;
        for index in 0..all.length().await? {
            let one = all.item(index).await?;
            if !server(client, "_transport_is_dead").call("", [one]).await? {
                return Ok(false);
            }
        }
        return Ok(true);
    }
    Ok(client.known_field("_closed").await? == Some(Value::Bool(true)))
}

/// Whether the agent of the chat still starts.
async fn starts(session: &Live<'_>) -> Step<bool> {
    match session.make("get", ["agent_ready"]).await? {
        Some(ready) => Ok(!ready.call::<bool>("is_set", ()).await?),
        None => Ok(false),
    }
}

/// Whether the chat has no work, no question and no client.
async fn is_free(id: &str, session: &Live<'_>) -> Step<bool> {
    if is_true(&get(session, "running").await?)
        || asks(session, "_session_pending_kind", json!([id])).await?
        || asks(
            session,
            "_session_has_active_delegations",
            json!([id, session]),
        )
        .await?
        || (starts(session).await? && !is_true(&get(session, "lazy").await?))
    {
        return Ok(false);
    }
    let client = session.make("get", ["transport"]).await?;
    asks(session, "_transport_is_dead", json!([client])).await
}

async fn is_quiet(free: &Live<'_>, without: Option<String>) -> Step<bool> {
    for (id, session) in sessions_of_program(free).await? {
        if Some(&id) != without.as_ref() && !free.call::<bool>("", (id, session)).await? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Whether nothing will wake the chat later, such as a loop or a program in the background.
async fn sleeps(session: &Live<'_>) -> Step<bool> {
    let args = || json!([session]);
    Ok(
        !asks(session, "_session_owns_live_wakeup_schedule", args()).await?
            && !asks(
                session,
                "_session_owns_pending_process_notification",
                args(),
            )
            .await?,
    )
}

async fn can_end(id: &str, session: &Live<'_>) -> Step<bool> {
    Ok(
        asks(session, "_session_is_lru_evictable", json!([id, session])).await?
            && sleeps(session).await?,
    )
}

async fn is_old(id: &str, session: &Live<'_>, now: f64) -> Step<bool> {
    let least: f64 = server(session, "_SESSION_TTL_S").field("").await?;
    for name in ["last_active", "created_at"] {
        if now - time_of(session, name).await? <= least {
            return Ok(false);
        }
    }
    asks(session, "_session_is_reapable", json!([id, session])).await
}

async fn is_old_by_name(id: &str, session: &Live<'_>, now: f64) -> Step<bool> {
    asks(session, "_session_is_evictable", json!([id, session, now])).await
}

/// Ends the chat, after its last work if it has some. `asks` says at that moment whether it still can end.
async fn end(
    session: &Live<'_>,
    id: &str,
    reason: &str,
    of: &str,
    still: Option<Live<'_>>,
) -> Step<()> {
    let mut named = json!({"end_reason": reason});
    if let Some(still) = still {
        named["still_due"] = json!(still);
    }
    let later = server(session, "_compact_then_close");
    if later.make_named("", (id, session), named).await?.is_some() {
        return Ok(());
    }
    let name = format!("tui_gateway.session_reaper:{of}.<locals>.<lambda>");
    let can = session
        .callback(&name, json!({"vs": id}), &["session"])
        .await?;
    let named = json!({"end_reason": reason, "predicate": can});
    server(session, "_close_session_by_id")
        .call_named::<Value>("", [id], named)
        .await?;
    Ok(())
}

/// The regular look at all open chats.
async fn end_old(sessions: &Live<'_>) -> Step<Value> {
    let any = sessions;
    let now: f64 = any.function("time:time", ()).await?;
    let save = server(any, "_flush_dirty_sessions");
    if let Err(error) = except(save.call::<Value>("", ()).await)? {
        debug!("periodic incremental session flush failed: {error}");
    }
    let mut old = Vec::new();
    for (id, session) in sessions_of_program(any).await? {
        if is_old_by_name(&id, &session, now).await? {
            old.push(id);
        }
    }
    for id in old {
        if let Some(session) = sessions.make("get", [&id]).await? {
            end(&session, &id, "idle_timeout", "_reap_idle_sessions", None).await?;
        }
    }
    for work in ["_repair_missing_ws_orphan_reaps", "_enforce_session_cap"] {
        server(any, work).call::<Value>("", ()).await?;
    }
    let release = server(any, "_release_idle_session_leases");
    match except(release.call::<usize>("", [now]).await)? {
        Ok(0) => {}
        Ok(count) => info!("Released {count} idle Desktop active-session lease(s)"),
        Err(error) => debug!("idle lease release failed: {error}"),
    }
    server(any, "_reclaim_orphaned_leases")
        .call::<Value>("", ())
        .await?;
    if !server(any, "_sessions_quiescent")
        .call::<bool>("", ())
        .await?
    {
        debug!("idle reaper periodic trim deferred: a session is busy or attached");
        return Ok(Value::Null);
    }
    let named = json!({"reason": "idle reaper periodic trim"});
    let trim = any.other("hermes_cli.mem_trim:trim_memory_when_idle");
    if let Err(error) = except(trim.make_named("", (), named).await)? {
        debug!("idle reaper memory trim failed: {error}");
    }
    Ok(Value::Null)
}

/// A chat without a client and without a timer for its end gets the timer now.
async fn repair(sessions: &Live<'_>) -> Step<Value> {
    let any = sessions;
    if any
        .other("tui_gateway.server:_WS_ORPHAN_REAP_GRACE_S")
        .field::<f64>("")
        .await?
        <= 0.0
    {
        return Ok(Value::Null);
    }
    let mut gone = Vec::new();
    for (_, session) in sessions_of_program(any).await? {
        if let Some(client) = session.make("get", ["transport"]).await?
            && !client.same(&server(any, "_detached_ws_transport")).await?
            && asks(any, "_transport_is_dead", json!([client])).await?
        {
            gone.push(client);
        }
    }
    for client in gone {
        server(any, "_close_sessions_for_transport")
            .call::<Value>("", [client])
            .await?;
    }
    let timers = server(any, "_pending_ws_reaps");
    for (id, session) in sessions_of_program(any).await? {
        if asks(any, "_ws_session_is_detached", json!([session])).await?
            && !timers.call::<bool>("__contains__", [&id]).await?
        {
            server(any, "_schedule_ws_orphan_reap")
                .call::<Value>("", [id])
                .await?;
        }
    }
    Ok(Value::Null)
}

/// After these seconds without use, an open chat of the Desktop app does not block the other clients.
const RELEASE_AFTER: f64 = 600.0;

async fn holds_for_nothing(id: &str, session: &Live<'_>, now: f64) -> Step<bool> {
    let Some(lease) = session.make("get", ["active_session_lease"]).await? else {
        return Ok(false);
    };
    let flag = async |name: &str, other: bool| {
        let found = lease.known_field::<Value>(name).await?;
        Step::Ok(found.map_or(other, |found| is_true(&found)))
    };
    if !flag("track_liveness", false).await?
        || !flag("enabled", true).await?
        || now - time_of(session, "last_active").await? <= RELEASE_AFTER
        || is_true(&get(session, "running").await?)
        || is_true(&get(session, "_compute_host_turn_id").await?)
        || asks(
            session,
            "_session_holds_transcript_claim",
            json!([session, now]),
        )
        .await?
        || starts(session).await?
        || asks(session, "_session_pending_kind", json!([id])).await?
        || asks(
            session,
            "_session_has_active_delegations",
            json!([id, session]),
        )
        .await?
    {
        return Ok(false);
    }
    sleeps(session).await
}

/// Gives back the right to write of each chat that nobody uses.
async fn release(idle: &Live<'_>, now: Option<f64>) -> Step<usize> {
    let now = match now {
        Some(now) => now,
        None => idle.function("time:time", ()).await?,
    };
    let mut count = 0;
    for (id, session) in sessions_of_program(idle).await? {
        if session
            .make("get", ["active_session_lease"])
            .await?
            .is_none()
            || !idle.call::<bool>("", (&id, &session, now)).await?
        {
            continue;
        }
        // A writer that came after the first look must not lose the right in the middle of its work.
        let work = async {
            if is_true(&get(&session, "_finalized").await?)
                || !idle.call::<bool>("", (&id, &session, now)).await?
                || !asks(&session, "_release_active_session_slot", json!([session])).await?
            {
                return Ok(0);
            }
            session.put("", "_lease_idle_released", &id).await?;
            Ok(1)
        };
        count += match session.make("get", ["history_lock"]).await? {
            Some(lock) => lock.hold("", work).await?,
            None => work.await?,
        };
    }
    Ok(count)
}

/// Tells the list of the open chats which of them still belong to this program.
async fn reclaim(own: &Live<'_>) -> Step<()> {
    let old = server(own, "_reap_stale_deferred_leases");
    if let Err(error) = except(old.make("", ()).await)? {
        debug!("stale deferred lease sweep failed: {error}");
    }
    let work = async {
        let living = own.make("", ()).await?;
        let release = "hermes_cli.active_sessions:release_orphaned_leases";
        own.function::<Value>(release, [living]).await
    };
    match except(work.await)? {
        Ok(count) if is_true(&count) => {
            info!("Reclaimed {count} orphaned active-session lease(s)");
        }
        Ok(_) => {}
        Err(error) => debug!("orphaned lease reclaim failed: {error}"),
    }
    Ok(())
}

/// The setting `max_live_sessions`. 0 is no limit.
async fn most(load: &Live<'_>) -> Step<i64> {
    let config: Value = load.call("", ()).await?;
    let own = config.get("max_live_sessions").filter(|own| !own.is_null());
    let most = own.or_else(|| config.get("gateway")?.get("max_live_sessions"));
    let named = json!({"key": "max_live_sessions"});
    let most: Option<i64> = load
        .other("hermes_cli.active_sessions:coerce_max_concurrent_sessions")
        .call_named("", [most], named)
        .await?;
    Ok(most.unwrap_or(0))
}

async fn is_over(most: &Live<'_>) -> Step<bool> {
    let lock = server(most, "_sessions_lock");
    lock.hold("", async {
        let most_now: i64 = most.call("", ()).await?;
        let count: i64 = server(most, "_sessions").call("__len__", ()).await?;
        let ending: i64 = server(most, "_pending_release_closes").call("", ()).await?;
        Ok(most_now > 0 && count - ending > most_now)
    })
    .await
}

/// Ends the chats that nobody used for the longest time, until their number is right.
async fn cap(most: &Live<'_>) -> Step<Value> {
    let limit: i64 = most.call("", ()).await?;
    let count: i64 = server(most, "_sessions").call("__len__", ()).await?;
    if limit <= 0 || count <= limit {
        return Ok(Value::Null);
    }
    let mut old = Vec::new();
    for (id, session) in sessions_of_program(most).await? {
        if asks(&session, "_session_is_reapable", json!([id, session])).await? {
            old.push((time_of(&session, "last_active").await?, id, session));
        }
    }
    old.sort_by(|(a, ..), (b, ..)| a.total_cmp(b));
    for (_, id, session) in old {
        if !is_over(most).await? {
            break;
        }
        let still = "tui_gateway.session_reaper:_enforce_session_cap.<locals>.over_cap";
        let still = most.callback(still, json!({}), &[]).await?;
        end(&session, &id, "lru_evict", "_enforce_session_cap", still).await?;
    }
    Ok(Value::Null)
}

/// The chats whose saved input at the model provider ends soon, and what to do with each.
async fn due(lock: &Live<'_>) -> Step<Value> {
    let live = sessions_of_program(lock).await?;
    let busy = lock.hold(
        "",
        super::list_of(lock, server(lock, "_cache_expiry_in_flight")),
    );
    let busy: Vec<String> = busy.await?.field("").await?;
    let mut picked = Vec::new();
    for (id, session) in live {
        let Some(agent) = session.make("get", ["agent"]).await? else {
            continue;
        };
        let Some(warmer) = agent.child("_prompt_cache_warmer").await? else {
            continue;
        };
        if busy.contains(&id)
            || is_true(&get(&session, "running").await?)
            || is_true(&get(&session, "_closing").await?)
            || asks(&session, "_session_uses_compute_host", json!([session])).await?
        {
            continue;
        }
        let scope = server(lock, "_session_profile_runtime_scope");
        let action = scope.within("", [&session], warmer.call::<Value>("claim_edge", ()));
        let action = action.await?;
        if is_true(&action) {
            picked.push(json!(Tuple {
                items: (id, session, action)
            }));
        }
    }
    Ok(picked.into())
}

/// Starts the work for each of these chats.
async fn start(find: &Live<'_>) -> Step<Value> {
    let found = find.part_of("", ()).await?;
    let mut works = Vec::new();
    for index in 0..found.length().await? {
        let Some(one) = found.item(index).await? else {
            continue;
        };
        let (id, session, action): (Value, _, Value) =
            (one.value(0).await?, one.item(1).await?, one.value(2).await?);
        let lock = server(find, "_cache_expiry_lock");
        let busy = server(find, "_cache_expiry_in_flight");
        lock.hold("", busy.call::<Value>("add", [&id])).await?;
        let job = server(find, "_cache_expiry_job");
        let submit = server(find, "_cache_expiry_submit");
        works.push(json!(submit.later("", (job, id, session, action)).await?));
    }
    Ok(works.into())
}
