//! Brings the chats of the clients back at the start of the gateway. Threads read the database, and one step on the
//! thread that serves all chats shows the result.

use serde_json::{Map, Value, json};

use super::super::{
    loose::to_text,
    step::{Step, new, read, reason},
};
use super::restore::{
    Proof, Ready, Seen, has_unknown, ids, is_refused, is_unfinished, prepare, profile_name,
    publish, seen, waiting,
};
use crate::gateway::rules::{
    HermesError, Rule,
    live::Live,
    values::{Tuple, is_true},
};

pub(super) const RULES: &[Rule] = &[
    function!(PREPARE, |call| {
        let authority = Live::argument(&call, "authority");
        prepare_all(&authority, call.get("schedule")?).await
    }),
    function!("gateway.session_local_startup:_stopping", |call| {
        is_ending(&Live::argument(&call, "authority")).await
    }),
    function!(APP, |call| {
        let app = app(&Live::argument(&call, "authority")).await;
        app.map(|app| json!(app))
    }),
    function!(PUBLISH, |call| {
        let authority = Live::argument(&call, "authority");
        let snapshot = Before {
            sessions: Live::argument(&call, "before"),
            app: Live::optional(&call, "adapter"),
            closes: Live::argument(&call, "previous_closes"),
            viewers: call.get("viewers")?,
        };
        let bundle = Live::argument(&call, "bundle");
        is_shown(&authority, &bundle, &snapshot, call.get("schedule")?).await
    }),
    function!(OPERATION, |call| {
        let authority = Live::argument(&call, "authority");
        read_all(&authority, call.get("schedule")?, call.get("initial")?).await
    })
    .in_step(),
    function!("gateway.session_local_startup:_prepare_joined", |call| {
        let authority = Live::argument(&call, "authority");
        let read = joined(&authority, call.get("schedule")?, call.get("initial")?).await;
        read.map(|read| json!(read))
    })
    .in_step(),
    function!(
        "gateway.session_local_startup:recover_local_sessions_async",
        |call| {
            let authority = Live::argument(&call, "authority");
            let scope = authority.other("gateway.session_authorities:async_owner_scope");
            let work = recover(&authority, call.get("schedule")?, call.get("initial")?);
            let recovered = scope.within("", [&authority], work).await;
            recovered.map(|()| Value::Null)
        }
    )
    .in_step(),
];

const PREPARE: &str = "gateway.session_local_startup:_prepare";
const APP: &str = "gateway.session_local_startup:_adapter";
const PUBLISH: &str = "gateway.session_local_startup:_publish";
const OPERATION: &str = "gateway.session_local_startup:_prepare_operation";
/// The seconds before each new try. The last one is for all later tries.
const DELAYS: [f64; 4] = [0.0, 0.5, 2.0, 5.0];

fn of_closed<'a>(any: &Live<'a>, name: &str) -> Live<'a> {
    any.other(&format!("gateway.session_viewer_close:{name}"))
}

/// The refusal of one chat must not stop the others.
fn log_refusal(id: &Value, error: HermesError) -> Step<()> {
    let Some(why) = reason(&error) else {
        return Err(error);
    };
    tracing::warn!("Local session {} paused: {why}", to_text(id));
    Ok(())
}

// ---- What the threads read ----

/// All chats with their receipts, the messages that wait, the closes that did not end, and the chats that miss steps
/// of a compression.
async fn prepare_all(authority: &Live<'_>, starts: bool) -> Step<Value> {
    let store = authority.part("runner.session_store").await?;
    let (mut chats, mut waits) = (Map::new(), Map::new());
    let (mut alone, mut unfinished) = (Vec::new(), Vec::new());
    for id in ids(authority).await? {
        let look = async {
            let ready = prepare(authority, &id, false).await?;
            let items = (ready.to_python(), ready.prove(authority, &store).await?);
            chats.insert(to_text(&id), json!(Tuple { items }));
            let rows = waiting(authority, &id).await?;
            let is_unknown = has_unknown(&rows).await?;
            waits.insert(to_text(&id), json!(rows));
            Ok(is_unknown)
        };
        match look.await {
            Ok(true) => {}
            Ok(false) => alone.push(id),
            Err(error) if is_unfinished(&error) => unfinished.push(id),
            Err(error) if is_refused(&error) => {}
            Err(error) => log_refusal(&id, error)?,
        }
    }
    let (mut closes, mut delays) = (json!({}), json!({}));
    if starts {
        let of = of_closed(authority, "persisted_closes");
        closes = json!(of.make("", [authority]).await?);
        let of = of_closed(authority, "startup_orphan_delays");
        delays = json!(of.make("", (authority, alone)).await?);
    }
    let items = (chats, waits, closes, delays, unfinished);
    Ok(json!(Tuple { items }))
}

async fn is_ending(authority: &Live<'_>) -> Step<bool> {
    let Tuple { items }: Tuple<Vec<Value>> = read(authority, &["retiring", "retired"]).await?;
    if items.iter().any(is_true) {
        return Ok(true);
    }
    match authority.child("runner._draining").await? {
        Some(ends) => ends.is_true().await,
        None => Ok(false),
    }
}

/// The place of these chats among the chat apps, if there is one already.
async fn app<'a>(authority: &Live<'a>) -> Step<Option<Live<'a>>> {
    let name = profile_name(authority).await?;
    let runner = authority.part("runner").await?;
    let apps = if name.is_null() {
        runner.child("adapters").await?
    } else {
        match runner.child("_profile_adapters").await? {
            Some(all) => all.make("get", [name]).await?,
            None => None,
        }
    };
    match apps {
        Some(apps) => {
            let local = apps.other("gateway.config:Platform.LOCAL");
            apps.make("get", [local]).await
        }
        None => Ok(None),
    }
}

/// Everything that the threads read, after the missing steps of a compression are in the receipts.
async fn read_all(authority: &Live<'_>, starts: bool, is_first: bool) -> Step<Value> {
    let in_thread = authority.other("asyncio:to_thread");
    if is_first {
        // No client knows this owner yet. A chat that comes back must not take the place of an older message.
        for (slots, read) in [
            ("detached_resume_slots", "read_resume_slots"),
            ("detached_hold_slots", "read_hold_slots"),
        ] {
            let read = format!("gateway.session_detached_workers:{read}");
            let read = in_thread.make("", (authority.other(&read), authority));
            let read = read.await?;
            let slots = authority.part(slots).await?;
            slots.call::<Value>("update", [read]).await?;
        }
    }
    let of_adoption = |name: &str| format!("gateway.session_local_adoption:{name}");
    let tracked = json!({"tracked": !is_first});
    let adopt = authority.other(&of_adoption("adopt_local_compressions"));
    let adopt = adopt.call_named::<Value>("", [authority], tracked.clone());
    adopt.await?;
    let forget = of_closed(authority, "forget_finished_closes");
    in_thread.call::<Value>("", (forget, authority)).await?;
    let mut failed: Vec<Value> = Vec::new();
    while !is_ending(authority).await? {
        let bundle = in_thread.part_of("", (authority.other(PREPARE), authority, starts));
        let bundle = bundle.await?;
        let mut unfinished: Vec<Value> = bundle.value(4).await?;
        unfinished.retain(|id| !failed.contains(id));
        if unfinished.is_empty() {
            return Ok(json!(bundle));
        }
        for id in unfinished {
            let adopt = authority.other(&of_adoption("adopt_before_restore"));
            let adopted = adopt.call_named::<bool>("", (authority, &id), tracked.clone());
            if !adopted.await? {
                failed.push(id);
            }
        }
    }
    let none = json!({});
    let items = (&none, &none, &none, &none, json!([]));
    Ok(json!(Tuple { items }))
}

/// Reads in a task of its own, so that a cancel does not stop a write in the middle.
async fn joined<'a>(authority: &Live<'a>, starts: bool, is_first: bool) -> Step<Option<Live<'a>>> {
    let work = authority.other(OPERATION);
    let work = work.later("", (authority, starts, is_first)).await?;
    let task = if is_first {
        let start = authority.other("asyncio:create_task");
        start.later("", [work]).await?
    } else {
        let start = authority.other("gateway.session_runtime_workers:track_mutation");
        start.later("", (authority, work)).await?
    };
    let task = task.ok_or_else(|| HermesError::new("builtins:TypeError", "there is no task"))?;
    let shield = authority.other("asyncio:shield");
    let read = shield.make("", [&task]).await;
    if let Err(error) = &read
        && error.is_cancel()
        && is_first
    {
        // Nobody else knows this task, and it uses the database. So its end comes first.
        while !task.call::<bool>("done", ()).await? {
            if let Err(error) = shield.make("", [&task]).await
                && !error.is_cancel()
            {
                tracing::error!(
                    "Local recovery preparation failed while joining a cancelled build: {}",
                    error.text()
                );
                break;
            }
        }
        if !task.call::<bool>("cancelled", ()).await? {
            // Python complains about an error of a task that nobody reads.
            task.later("exception", ()).await?;
        }
    }
    read
}

// ---- What the clients see ----

/// The chats as they were before the threads started.
struct Before<'a> {
    sessions: Live<'a>,
    app: Option<Live<'a>>,
    closes: Live<'a>,
    viewers: Map<String, Value>,
}

struct Chat<'a> {
    id: Value,
    ready: Ready<'a>,
    proof: Proof,
}

async fn is_same(one: Option<&Live<'_>>, other: Option<&Live<'_>>) -> Step<bool> {
    match (one, other) {
        (Some(one), Some(other)) => one.same(other).await,
        (one, other) => Ok(one.is_none() && other.is_none()),
    }
}

/// Shows the chats. `false` means that somebody changed the list, or has its lock: then the threads read again,
/// because nothing waits here.
async fn is_shown<'a>(
    authority: &Live<'a>,
    bundle: &Live<'a>,
    before: &Before<'a>,
    starts: bool,
) -> Step<bool> {
    let app = authority.other(APP).make("", [authority]).await?;
    let is_other = before.app.is_some() && !is_same(app.as_ref(), before.app.as_ref()).await?;
    if is_ending(authority).await? || is_other {
        return Ok(true);
    }
    if let Some(app) = &app {
        let owner = app.child("authority").await?;
        if !is_same(owner.as_ref(), Some(authority)).await? {
            return Ok(true);
        }
    }
    let store = authority.part("runner.session_store").await?;
    let now = json!({"blocking": false});
    if !store.call_named::<bool>("_lock.acquire", (), now).await? {
        return Ok(false);
    }
    let shown = show(authority, bundle, before, &store).await;
    store.call::<Value>("_lock.release", ()).await?;
    let Some(shown) = shown? else {
        return Ok(false);
    };
    if starts {
        for id in shown {
            go_on(authority, bundle, before, &id).await?;
        }
    }
    Ok(true)
}

/// The chats that the clients can see now. `None` means that the list changed.
async fn show<'a>(
    authority: &Live<'a>,
    bundle: &Live<'a>,
    before: &Before<'a>,
    store: &Live<'a>,
) -> Step<Option<Vec<Value>>> {
    let found = bundle.part_of("__getitem__", [0]).await?;
    let ids: Vec<Value> = found.function("builtins:list", [&found]).await?;
    let mut chats = Vec::with_capacity(ids.len());
    for id in ids {
        let chat = found.part_of("__getitem__", [&id]).await?;
        let ready = Ready::of_python(&chat.part_of("__getitem__", [0]).await?).await?;
        let proof: Proof = chat.value(1).await?;
        let now: Seen = seen(store, ready.route()).await?;
        if now != proof.items.0 {
            return Ok(None);
        }
        chats.push(Chat { id, ready, proof });
    }
    let mut shown = Vec::with_capacity(chats.len());
    for Chat { id, ready, proof } in chats {
        let was = before.sessions.make("get", [&id]).await?;
        if was.is_some() {
            // Somebody opened or deleted the chat in the meantime.
            let now = authority.make("sessions.get", [&id]).await?;
            if !is_same(now.as_ref(), was.as_ref()).await? {
                continue;
            }
        }
        match publish(authority, &id, &ready, Some(&proof)).await {
            Ok(_) => shown.push(id),
            Err(error) => log_refusal(&id, error)?,
        }
    }
    Ok(Some(shown))
}

/// Starts the waiting messages of a chat, and finishes a close that did not end.
async fn go_on<'a>(
    authority: &Live<'a>,
    bundle: &Live<'a>,
    before: &Before<'a>,
    id: &Value,
) -> Step<()> {
    let part = async |index: usize| bundle.part_of("__getitem__", [index]).await;
    let rows = part(1).await?.part_of("__getitem__", [id]).await?;
    if rows.length().await? > 0 && !has_unknown(&rows).await? {
        let chat = authority.other("gateway.session_contract:SessionRef");
        let profile: Value = authority.field("profile_id").await?;
        let chat = chat.part_of("", (profile, id)).await?;
        authority.call::<Value>("_schedule", [chat]).await?;
    }
    let live = authority.part_of("sessions.__getitem__", [id]).await?;
    let clients = before.viewers.get(&to_text(id)).cloned();
    if live.field::<Value>("viewer_revision").await? != clients.unwrap_or_else(|| 0.into()) {
        // A client opened the chat in the meantime, and that ends the close.
        return Ok(());
    }
    let record = part(2).await?.make("get", [id]).await?;
    if let Some(record) = record {
        finish_close(authority, before, id, &live, &record, &rows).await?;
    }
    let delay: Option<Value> = part(3).await?.call("get", [id]).await?;
    let Some(delay) = delay else {
        return Ok(());
    };
    for closes in ["pending_closes", "orphan_closes"] {
        let closes = authority.part(closes).await?;
        if closes.call("__contains__", [id]).await? {
            return Ok(());
        }
    }
    let watch = of_closed(authority, "arm_orphan_close");
    let args = (authority, id, "startup_orphan_reap", delay);
    watch.call::<Value>("", args).await.map(|_| ())
}

async fn finish_close<'a>(
    authority: &Live<'a>,
    before: &Before<'a>,
    id: &Value,
    live: &Live<'a>,
    record: &Live<'a>,
    rows: &Live<'a>,
) -> Step<()> {
    let is_view = "gateway.session_history_mount:is_history_mount";
    if is_true(&authority.function(is_view, [live]).await?) {
        return Ok(());
    }
    if live.part("subscribers").await?.is_true().await? {
        let in_thread = authority.other("asyncio:to_thread");
        let forget = of_closed(authority, "forget_persisted_close");
        let work = in_thread.later("", (forget, authority, id, record)).await?;
        let track = authority.other("gateway.session_runtime_workers:track_mutation");
        return track.later("", (authority, work)).await.map(|_| ());
    }
    let now = authority.make("pending_closes.get", [id]).await?;
    let was = before.closes.make("get", [id]).await?;
    if is_same(now.as_ref(), was.as_ref()).await? {
        let close = of_closed(authority, "_PendingClose.from_record");
        let close = close.part_of("", [record]).await?;
        let add = authority.make("pending_closes.setdefault", (id, close));
        add.await?;
        let resume = of_closed(authority, "resume_stored_close");
        resume.call::<Value>("", (authority, id, rows)).await?;
    }
    Ok(())
}

/// Reads and shows, until both see the same list. It never gives up, or else messages that wait would stay there.
async fn recover(authority: &Live<'_>, starts: bool, is_first: bool) -> Step<()> {
    let copy = async |of: &str| {
        let of = authority.part(of).await?;
        of.other("builtins:dict").part_of("", [of]).await
    };
    let mut tries = 0;
    while !is_ending(authority).await? {
        let sessions = copy("sessions").await?;
        let app = authority.other(APP).make("", [authority]).await?;
        let closes = copy("pending_closes").await?;
        let ids: Vec<Value> = sessions.function("builtins:list", [&sessions]).await?;
        let get = new("operator:attrgetter", ["viewer_revision"], json!({}));
        let get = new(
            "builtins:map",
            (get, sessions.part_of("values", ()).await?),
            json!({}),
        );
        let clients: Vec<Value> = sessions.function("builtins:list", [get]).await?;
        let viewers: Map<_, _> = ids.iter().map(to_text).zip(clients).collect();
        let read = "gateway.session_local_startup:_prepare_joined";
        let read = authority.other(read);
        let bundle = read.part_of("", (authority, starts, is_first));
        let args = (
            authority,
            bundle.await?,
            sessions,
            app,
            closes,
            viewers,
            starts,
        );
        if authority.function(PUBLISH, args).await? {
            return Ok(());
        }
        let delay = DELAYS[tries.min(DELAYS.len() - 1)];
        tries += 1;
        if tries == DELAYS.len() {
            let profile = to_text(&authority.field("profile_id").await?);
            tracing::warn!(
                "Local startup recovery for {profile} re-prepared {tries} times (routes kept changing); retrying \
                 every {delay:.0}s"
            );
        }
        if delay > 0.0 {
            let sleep =
                authority.function::<Value>("gateway.session_local_startup:asyncio.sleep", [delay]);
            sleep.await?;
        }
    }
    Ok(())
}
