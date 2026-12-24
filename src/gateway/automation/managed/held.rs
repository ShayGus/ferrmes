//! A program that lived longer than its gateway, and that nobody could look at. Its turn waits, and the gateway looks
//! again some times. Only a clear answer ends the wait: the program runs, or it is gone.

use serde_json::{Value, json};

use super::{KEPT, chat_of, lost::is_draining, value_at};
use crate::gateway::{
    access::{
        ask::{Done, is_a, must},
        dictionary::Dictionary,
    },
    automation::tools::{REFUSAL, off_loop, refusal, storage},
    busy::{made, partial},
    python::{number, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{Items, Object, Tuple, is_word},
    },
    turn::tools::{attributes, sleep, spawn},
};

const LOOP: &str = "gateway.session_detached_workers:_run_unverified_check_loop";
const FAILED: &str = "gateway.session_detached_workers:_log_hold_check_failure";
const WAKE_LATER: &str = "gateway.session_detached_workers:_wake_released.<locals>.wake";
const HOLDS: &str = "gateway.session_detached_workers:read_hold_slots";
const CHECKS: &str = "_detached_hold_checks";
const OFFSETS: &str = "gateway.session_detached_workers:UNVERIFIED_CHECK_OFFSETS_S";

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_detached_workers:_owner_stopping",
        |call| async { is_stopping(&Live::argument(call, "authority")).await }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_detached_workers:_wake_released",
        |call, session_id: Value| async {
            wake(&Live::argument(call, "authority"), &session_id).await
        }
    )
    .keeps(KEPT),
    inner!(WAKE_LATER, |call, session_id: Value| async {
        let owner = Live::argument(call, "authority");
        if !is_stopping(&owner).await? {
            owner.make("wake_after_worker", [session_id]).await?;
        }
        Ok(())
    })
    .keeps(KEPT),
    flow!(
        "gateway.session_detached_workers:_unverified_check_due_times",
        |call, hold: Dictionary| async {
            let near = Live::name(call, OFFSETS);
            due_times(&near, &hold).await.map(|items| Tuple { items })
        }
    ),
    flow!(LOOP, |call, hold: Dictionary, manual: bool| async {
        let owner = Live::argument(call, "authority");
        let done = check(&owner, &hold, manual).await;
        let forget = format!("{CHECKS}.pop");
        let args = (hold.value("execution_id"), Value::Null);
        owner.later(&forget, args).await?;
        done
    })
    .keeps(KEPT),
    flow!(
        "gateway.session_detached_workers:_warn_hold_outlived_checks",
        |_call, hold: Dictionary| async {
            warn(&hold);
            Ok(())
        }
    ),
    flow!(HOLDS, |call| async {
        let owner = Live::argument(call, "authority");
        let rows = storage(&owner).await?;
        let epoch: Value = owner.field("epoch").await?;
        let named = json!({"epoch": epoch});
        let find = "worker_executions.detached_holds";
        let rows: Items<Dictionary> = rows.call_named(find, (), named).await?;
        let mut holds = Dictionary::default();
        for hold in rows.0 {
            holds.set(hold.value("execution_id"), hold.into());
        }
        Ok(holds)
    })
    .keeps(KEPT),
    flow!(
        "gateway.session_detached_workers:project_held_turns",
        |call, holds: Dictionary| async {
            let sid = chat_of(&Live::argument(call, "ref")).await?;
            show(&Live::argument(call, "rows"), &holds, &sid).await
        }
    )
    .keeps(&["ref", "rows"]),
    flow!(
        "gateway.session_detached_workers:recheck_held_turn",
        |call, params: Dictionary| async {
            let link = Live::argument(call, "connection");
            recheck(&link, &Live::argument(call, "ref"), &params).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_detached_workers:schedule_unverified_checks",
        |call| async { schedule(&Live::argument(call, "authority")).await }
    )
    .keeps(KEPT),
    flow!(FAILED, |call| async {
        let task = Live::argument(call, "task");
        if task.says("cancelled", ()).await? {
            return Ok(());
        }
        let error: Option<HermesError> = task.call("exception", ()).await?;
        if let Some(error) = error {
            tracing::error!(
                "Detached-worker hold check died; that hold is not re-checked again until the next gateway start: \
                 {error}"
            );
        }
        Ok(())
    })
    .keeps(KEPT),
];

/// Whether the profile or the whole gateway stops now.
async fn is_stopping(owner: &Live<'_>) -> Done<bool> {
    Ok(owner.is_on("retiring").await? || is_draining(owner).await?)
}

/// Lets the queue of a chat go on. A turn of the chat that runs now can have the old state, so the queue also goes on
/// again after its end.
async fn wake(owner: &Live<'_>, chat: &Value) -> Done<()> {
    if let Some(live) = owner.make("sessions.get", [chat]).await?
        && let Some(task) = live.child("task").await?
        && !task.says("done", ()).await?
    {
        let known = json!({"authority": owner, "session_id": chat});
        let again = owner.callback(WAKE_LATER, known, &["_task"]).await?;
        task.make("add_done_callback", [again]).await?;
    }
    owner.make("wake_after_worker", [chat]).await.map(drop)
}

fn seconds(hold: &Dictionary, key: &str) -> f64 {
    number(&hold.value(key)).unwrap_or_default()
}

async fn due_times(near: &Live<'_>, hold: &Dictionary) -> Done<Vec<f64>> {
    let offsets: Items<f64> = near
        .function("builtins:list", [Object::name(OFFSETS)])
        .await?;
    let first = seconds(hold, "first_detected_at");
    let end = seconds(hold, "check_deadline_at");
    let times = offsets.0.into_iter().map(|offset| first + offset);
    let times = times.filter(|time| *time <= end + 1e-6);
    Ok(times.map(|time| time.min(end)).collect())
}

async fn now(near: &Live<'_>) -> Done<f64> {
    near.function("time:time", ()).await
}

/// Looks at the program at the given times. Only one look at a time runs for each program.
async fn check(owner: &Live<'_>, hold: &Dictionary, is_manual: bool) -> Done<Option<Value>> {
    let store = storage(owner).await?;
    let id = hold.value("execution_id");
    let times = if is_manual {
        vec![now(owner).await?]
    } else {
        due_times(owner, hold).await?
    };
    for time in times {
        if is_stopping(owner).await? {
            return Ok(None);
        }
        let wait = time - now(owner).await?;
        if wait > 0.0 {
            sleep(owner, wait).await?;
        }
        if is_stopping(owner).await? {
            return Ok(None);
        }
        let epoch: Value = owner.field("epoch").await?;
        let look = store
            .part("worker_executions.recheck_detached_hold")
            .await?;
        let named = json!({"epoch": epoch, "execution_id": id});
        let thread = owner.other("asyncio:to_thread");
        let found = match thread.part_of_named("", [look], named).await {
            Err(error) if is_a(owner, &error, &[REFUSAL]).await? => {
                tracing::warn!(
                    "Detached-worker hold recheck for {} refused: {}",
                    str_of(&id),
                    str_of(error.field("reason"))
                );
                return Ok(None);
            }
            found => found?,
        };
        // A gateway that began to stop during the look starts nothing. The next gateway reads what the look wrote.
        if is_stopping(owner).await? {
            return Ok(None);
        }
        let status: Value = found.field("status").await?;
        let reservation = found.child("reservation").await?;
        match (status.as_str().unwrap_or_default(), reservation) {
            ("alive", Some(record)) => {
                return go_on(owner, &store, hold, &record)
                    .await
                    .map(|is_known| is_known.then_some(status));
            }
            ("dead", _) => {
                gone(owner, &hold.value("target_session_id")).await?;
                return Ok(Some(status));
            }
            ("missing", _) => return Ok(None),
            _ if is_manual => return Ok(Some(status)),
            _ => {
                if found.is_on("check_window_expired").await? {
                    warn(hold);
                    return Ok(Some(status));
                }
            }
        }
    }
    Ok(None)
}

/// The program runs, so its turn goes on in this gateway. The answer is `false` when the gateway stops.
async fn go_on(
    owner: &Live<'_>,
    store: &Live<'_>,
    hold: &Dictionary,
    record: &Live<'_>,
) -> Done<bool> {
    let id: Value = value_at(record, "admission_id").await?;
    let find = store.part("admissions.get").await?;
    let thread = owner.other("asyncio:to_thread");
    let named = json!({"admission_id": id});
    let admission = thread.make_named("", [find], named).await?;
    if is_stopping(owner).await? {
        return Ok(false);
    }
    let Some(admission) = admission else {
        return Ok(true);
    };
    let wanted = ["status", "owner_epoch", "generation"];
    let [status, epoch, generation] = attributes(&admission, wanted).await?;
    if !is_word(&status, "started")
        || epoch != owner.field::<Value>("epoch").await?
        || generation != value_at::<Value>(record, "generation").await?
    {
        return Ok(true);
    }
    let row = "gateway.session_detached_workers:_resume_row";
    let row = off_loop(owner, row, vec![json!(store), json!(admission)]).await?;
    let row = must(row)?;
    if is_stopping(owner).await? {
        return Ok(false);
    }
    let generation: Value = value_at(&row, "generation").await?;
    if hold.value("stop_generation") == generation {
        row.put("", "stop_generation", generation).await?;
    }
    let sid: Value = value_at(&row, "target_session_id").await?;
    let slot = Tuple {
        items: (row, record),
    };
    owner.put("detached_resume_slots", sid, slot).await?;
    let start = "gateway.session_detached_workers:start_reserved_resume_slots";
    owner.other(start).make("", [owner]).await?;
    Ok(true)
}

/// The program is gone, so its turn is a lost one. The queue goes on with a turn that no person asked for. A turn of a
/// person waits for the decision of the person, and the viewers see that the person can decide now.
async fn gone(owner: &Live<'_>, chat: &Value) -> Done<()> {
    let wake = "gateway.session_detached_workers:_wake_released";
    owner.other(wake).make("", (owner, chat)).await?;
    if owner.says("sessions.__contains__", [chat]).await? {
        let of = "gateway.session_detached_workers:SessionRef";
        let profile: Value = owner.field("profile_id").await?;
        let of = made(of, &(profile, chat));
        owner.make("_publish_pending", [of]).await?;
    }
    Ok(())
}

fn warn(hold: &Dictionary) {
    let [chat, pid] = ["target_session_id", "pid"].map(|key| str_of(&hold.value(key)));
    tracing::warn!(
        "Session {chat} is held: its detached worker (pid {pid}) could not be verified alive or gone, so the turn and \
         every message queued behind it wait and /discard is refused while it may still run. Do not stop an \
         unverified process: pid {pid} may have been reused. Restore process inspection, then restart the gateway to \
         recheck the worker."
    );
}

/// Shows until when the gateway looks at the program. It shows nothing about the program itself.
async fn show(rows: &Live<'_>, holds: &Dictionary, chat: &Value) -> Done<()> {
    let holds = holds.0.iter().filter_map(|(_, hold)| Dictionary::of(hold));
    let holds = holds.filter(|hold| hold.value("target_session_id") == *chat);
    let holds: Vec<_> = holds.collect();
    if holds.is_empty() {
        return Ok(());
    }
    let known: Items<Dictionary> = rows.function("builtins:list", [rows]).await?;
    for hold in holds {
        let id = hold.value("admission_id");
        let head = known.0.iter().find(|row| row.value("admission_id") == id);
        let Some(head) = head else {
            continue;
        };
        let (first, end) = (
            hold.value("first_detected_at"),
            hold.value("check_deadline_at"),
        );
        let start = seconds(&hold, "first_detected_at").max(now(rows).await?);
        let left = (seconds(&hold, "check_deadline_at") - start).max(0.0);
        let window = rows.other("gateway.session_detached_workers:DetachedHoldWindow");
        let window = window.part_of("", (first, end, left)).await?;
        for (place, row) in known.0.iter().enumerate() {
            if is_word(&row.value("status"), "unknown")
                && row.value("owner_epoch") == head.value("owner_epoch")
                && row.value("generation") == hold.value("generation")
            {
                let row = rows.part_of("__getitem__", [place]).await?;
                row.put("", "detached_hold", &window).await?;
            }
        }
    }
    Ok(())
}

/// A person asks for one more look after the last one.
async fn recheck(link: &Live<'_>, chat: &Live<'_>, params: &Dictionary) -> Done<Value> {
    let owner = link.part("authority").await?;
    let actor = link.part("actor").await?;
    owner
        .make("authorize", (&actor, chat, "session:control"))
        .await?;
    let need = |key: &str| {
        let value = params.named(key).cloned();
        value.ok_or_else(|| HermesError::new("builtins:KeyError", key))
    };
    let (id, generation) = (need("admission_id")?, need("execution_generation")?);
    owner.make("receipt", (&actor, chat, &id)).await?;
    let group = owner.other("gateway.session_queue_batch:unknown_group");
    let args = (storage(&owner).await?, chat, id, &generation);
    let old = || refusal("stale_generation");
    let group = group.make("", args).await?.ok_or_else(old)?;
    if !group.is_true().await? {
        return Err(old());
    }
    let holds: Dictionary = {
        let find = Object::name(HOLDS);
        owner.function("asyncio:to_thread", (find, &owner)).await?
    };
    let sid = chat_of(chat).await?;
    let first = group.part_of("__getitem__", [0]).await?;
    let head: Value = first.field("admission_id").await?;
    let mut holds = holds.0.iter().filter_map(|(_, hold)| Dictionary::of(hold));
    let hold = holds.find(|hold| {
        hold.value("target_session_id") == sid
            && hold.value("admission_id") == head
            && hold.value("generation") == generation
    });
    let hold = hold.ok_or_else(old)?;
    if now(&owner).await? < seconds(&hold, "check_deadline_at") {
        return Err(old());
    }
    let id = hold.value("execution_id");
    let checks = owner.part(CHECKS).await?;
    let task = match checks.later("get", [&id]).await? {
        Some(task) => task,
        None => start(&owner, &checks, &hold, true).await?,
    };
    // The look goes on when the person closes the window.
    let status: Value = owner.function("asyncio:shield", [task]).await?;
    if status.is_null() {
        return Err(old());
    }
    Ok(json!({"status": status}))
}

async fn start<'a>(
    owner: &Live<'a>,
    checks: &Live<'_>,
    hold: &Dictionary,
    is_manual: bool,
) -> Done<Live<'a>> {
    let task = if is_manual {
        let check = Object::name(LOOP);
        let check = partial(owner, (check, owner, hold), json!({"manual": true})).await?;
        spawn(&check, "", ()).await?
    } else {
        spawn(&owner.other(LOOP), "", (owner, hold)).await?
    };
    checks.put("", hold.value("execution_id"), &task).await?;
    let failed = Object::name(FAILED);
    task.make("add_done_callback", [failed]).await?;
    Ok(task)
}

/// Starts one look for each program that waits for it.
async fn schedule(owner: &Live<'_>) -> Done<()> {
    let (slots, checks) = (
        owner.part("detached_hold_slots").await?,
        owner.part(CHECKS).await?,
    );
    let time = now(owner).await?;
    let holds = made("operator:methodcaller", &["values"]);
    let holds = made("operator:call", &(holds, &slots));
    let holds: Items<Dictionary> = owner.function("builtins:list", [holds]).await?;
    for hold in holds.0 {
        let id = hold.value("execution_id");
        if let Some(task) = checks.later("get", [&id]).await?
            && !task.says("done", ()).await?
        {
            continue;
        }
        if time >= seconds(&hold, "check_deadline_at") {
            warn(&hold);
        } else {
            start(owner, &checks, &hold, false).await?;
        }
        forget(&slots, &id).await?;
    }
    Ok(())
}

async fn forget(slots: &Live<'_>, id: &Value) -> Done<()> {
    slots
        .call::<Value>("pop", (id, Value::Null))
        .await
        .map(drop)
}
