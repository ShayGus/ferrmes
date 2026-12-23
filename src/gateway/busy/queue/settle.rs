//! The end of a turn: the result goes to the database, then to the viewers, and then to the chat app.

use serde_json::{Value, json};

use super::{
    Claim,
    batch::REFUSED,
    complete::{Turn, in_a_thread, result_of},
    ids,
    input::{field_is, read},
};
use crate::gateway::{
    busy::{NONE, Step, admission, made, storage},
    commands::step::{is_a, refusal},
    delivery::{caught, objects::shown, owner::is_store_failure},
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Object, Tuple, is_true},
    },
};

const RETRY: &str = ":_FULL_DISK_RETRY_S";
const LONGEST: &str = ":_FULL_DISK_RETRY_MAX_S";
const DELAYS: &str = ":_SETTLE_RETRY_DELAYS_S";

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    plain!(
        "gateway.session_settlement_recovery:_next_disk_full_wait",
        &[RETRY, LONGEST],
        |call, wait: f64| Waits::known(call)?.after(wait)
    ),
    flow!(
        "gateway.session_settlement_recovery:recover_failed_settlement",
        &[RETRY, LONGEST],
        |call| async { recover(&Claim::of(call), Waits::of(call)?).await }
    )
    .keeps(&["row"]),
    flow!(
        "gateway.session_settlement_recovery:_attempt",
        |call| async {
            let turn = Turn::of(call);
            let owner = &turn.claim.owner;
            owner
                .other("asyncio:shield")
                .later("", [turn.attempt()])
                .await
        }
    )
    .keeps(&["row", "captured", "settlement"]),
    flow!(
        "gateway.session_settlement_recovery:settle_with_retry",
        &[RETRY, LONGEST, DELAYS],
        |call| async {
            let delays: Option<Tuple<Vec<f64>>> = call.need(DELAYS);
            let delays = delays.map_or_default(|delays| delays.items);
            save(&Turn::of(call), &delays, Waits::of(call)?).await
        }
    )
    .keeps(&["row", "captured", "settlement"]),
    flow!(
        "gateway.session_settlement_recovery:_settle_when_space_returns",
        &[RETRY, LONGEST],
        |call| async { save_later(&Turn::of(call), Waits::of(call)?).await }
    )
    .keeps(&["row", "captured", "settlement"]),
    flow!(
        "gateway.session_settlement_recovery:_reply_row_committed",
        |call| async { is_reply_saved(Live::optional(call, "captured").as_ref()).await }
    )
    .keeps(&["captured"]),
    flow!(
        "gateway.session_settlement_recovery:full_disk_notice",
        |call| async {
            let captured = Live::optional(call, "captured");
            let owner = Live::argument(call, "authority");
            full_disk_notice(&owner, captured.as_ref()).await
        }
    )
    .keeps(&["captured"]),
    flow!(
        "gateway.session_settlement_recovery:_release_media",
        |call, admission_id: Value| async {
            let owner = Live::argument(call, "authority");
            let release = "gateway.session_ingress_media:release_admission_media";
            let work = async {
                let store = storage(&owner).await?;
                owner.function(release, (store, &admission_id)).await
            };
            if caught::<Value>(work.await)?.is_err() {
                let id = shown(&admission_id);
                tracing::error!("Terminal media cleanup failed for admission {id}");
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.session_settlement_recovery:hand_collection_to_drain",
        |call, admission_id: Value| async {
            let owner = Live::argument(call, "authority");
            if owner.child(OWED).await?.is_none() {
                owner.set(OWED, made("builtins:set", &NONE)).await?;
            }
            owner
                .call::<()>(&format!("{OWED}.add"), [admission_id])
                .await
        }
    ),
    flow!(
        "gateway.session_settlement_recovery:release_media_after_delivery",
        |call| async {
            let owner = Live::argument(call, "authority");
            release_media(&owner, &Live::argument(call, "row")).await
        }
    )
    .keeps(&["row"]),
    flow!(
        "gateway.session_settlement_recovery:_collect_queued_media",
        |call| async {
            let (owner, queue) = (
                Live::argument(call, "authority"),
                Live::argument(call, "queue"),
            );
            while queue.length().await? > 0 {
                let id: Value = queue.call("pop", [0]).await?;
                let release = Object::name("gateway.session_settlement_recovery:_release_media");
                owner
                    .function::<Value>("asyncio:to_thread", (release, &owner, id))
                    .await?;
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.session_settlement_recovery:settle_and_deliver",
        |call, response: Value, outcome: Value| async {
            settle(&Claim::of(call), response, outcome).await
        }
    )
    .keeps(&["row"]),
    flow!(
        "gateway.session_settlement_recovery:run_claimed_admission",
        |call| async { run(&Claim::of(call), Live::optional(call, "resume")).await }
    )
    .keeps(&["row"]),
];

/// The set of the turns whose files the end of the turn must remove.
const OWED: &str = "_drain_owned_collection";
const MODULE: &str = "gateway.session_settlement_recovery";

/// How long to wait for a full disk: two seconds at first, and then more.
#[derive(Clone, Copy)]
struct Waits {
    first: f64,
    longest: f64,
}

impl Waits {
    fn known(call: &Call) -> Option<Self> {
        Some(Self {
            first: call.need(RETRY)?,
            longest: call.need(LONGEST)?,
        })
    }

    fn of(call: &Call) -> Step<Self> {
        Self::known(call)
            .ok_or_else(|| HermesError::new("builtins:TypeError", "a wait must be a number"))
    }

    fn after(self, wait: f64) -> f64 {
        (wait * 2.0).max(self.first).min(self.longest)
    }
}

async fn sleep(any: &Live<'_>, seconds: f64) -> Step<()> {
    any.function("asyncio:sleep", [seconds]).await
}

/// Whether a later try can work: the database or the disk was not ready.
async fn is_storage(any: &Live<'_>, error: &HermesError) -> Step<bool> {
    Ok(is_store_failure(error) || is_a(any, error, &["builtins:OSError"]).await?)
}

async fn is_disk_full(any: &Live<'_>, error: &HermesError) -> Step<bool> {
    any.function("storage_errors:is_disk_full_error", [error])
        .await
}

/// `repr(error)`.
async fn repr_of(any: &Live<'_>, error: &HermesError) -> Step<String> {
    any.function("builtins:repr", [error]).await
}

/// A task that a stop of the gateway waits for.
fn tracked(owner: &Live<'_>, work: Value) -> Value {
    made(
        "gateway.session_runtime_workers:track_mutation",
        &(owner, work),
    )
}

/// The end of this turn is not known. The mark for it goes to the database as soon as that works. No answer is made
/// up for it.
async fn recover<'a>(claim: &Claim<'a>, waits: Waits) -> Step<Option<Live<'a>>> {
    let owner = &claim.owner;
    let (mut wait, mut is_known) = (waits.first, false);
    loop {
        let known = [json!(owner), json!(claim.row)];
        let mark = in_a_thread(&format!("{MODULE}:_mark_unknown"), &known);
        let write = owner.made_by("asyncio:shield", [tracked(owner, mark)]);
        let error = match write.await {
            Ok(done) => return Ok(done),
            Err(error) => error,
        };
        if !is_storage(owner, &error).await? {
            return Err(error);
        }
        if !is_disk_full(owner, &error).await? {
            sleep(owner, 1.0).await?;
            continue;
        }
        let id = claim.id().await?;
        if is_known {
            tracing::debug!(
                "Admission {id}: the disk is still full; the recovery stamp retries in {wait:.0}s"
            );
        } else {
            is_known = true;
            let longest = waits.longest;
            tracing::warn!(
                "Admission {id}: the disk is full; the recovery stamp retries with backoff up to {longest:.0}s \
                 until space is freed"
            );
        }
        sleep(owner, wait).await?;
        wait = waits.after(wait);
    }
}

impl Turn<'_> {
    /// One try to save the turn, in a thread. The task goes on when the caller ends.
    fn attempt(&self) -> Value {
        let Claim {
            owner,
            live,
            near,
            row,
        } = &self.claim;
        let known = [
            json!(owner),
            json!(live),
            json!(near),
            json!(row),
            self.response.clone(),
            self.outcome.clone(),
            json!(self.captured),
            json!(self.settlement),
        ];
        let commit = in_a_thread(&format!("{MODULE}:commit_and_publish"), &known);
        tracked(owner, commit)
    }

    async fn try_once(&self) -> Step<()> {
        let owner = &self.claim.owner;
        owner.function("asyncio:shield", [self.attempt()]).await
    }

    async fn is_settled(&self) -> Step<bool> {
        self.settlement.call("__contains__", ["settled"]).await
    }
}

/// Saves the turn, with some more tries when the database is not ready. After a write that worked there is no other
/// try. A refusal goes to the caller at once.
async fn save(turn: &Turn<'_>, delays: &[f64], waits: Waits) -> Step<()> {
    let owner = &turn.claim.owner;
    for delay in delays.iter().map(Some).chain([None]) {
        let Err(error) = turn.try_once().await else {
            return Ok(());
        };
        if !is_storage(owner, &error).await? || turn.is_settled().await? {
            return Err(error);
        }
        let Some(delay) = delay else {
            if is_disk_full(owner, &error).await? {
                break;
            }
            return Err(error);
        };
        let (id, error) = (turn.claim.id().await?, repr_of(owner, &error).await?);
        tracing::warn!(
            "Settlement of admission {id} deferred by storage ({error}); retrying in {delay:.1}s"
        );
        sleep(owner, *delay).await?;
    }
    Box::pin(save_later(turn, waits)).await
}

/// Whether the agent itself saved the answer in the history.
async fn is_reply_saved(captured: Option<&Live<'_>>) -> Step<bool> {
    let Some(result) = result_of(captured).await? else {
        return Ok(false);
    };
    let saved: Value = result.call("get", ["persisted_turn"]).await?;
    Ok(saved
        .get("final_assistant_row_id")
        .is_some_and(|id| !id.is_null()))
}

/// The text for the person: what a full disk did to this answer.
async fn full_disk_notice(owner: &Live<'_>, captured: Option<&Live<'_>>) -> Step<String> {
    let home = storage(owner).await?.part("scope.profile_dir").await?;
    let home: String = owner
        .function("hermes_constants:display_hermes_home", [home])
        .await?;
    // From Hermes (MIT, see test-kit/HERMES-LICENSE).
    Ok(if is_reply_saved(captured).await? {
        format!(
            "The disk holding {home} is full, so Hermes could not record how this turn ended. \
             The reply is in the session history; Hermes will record the rest once some disk space is free."
        )
    } else {
        format!(
            "The disk holding {home} is full, so this reply was not saved to the session history. \
             Free some disk space before you send another message."
        )
    })
}

/// The disk is full. The viewers get the answer now, with a text that it is not saved. The gateway keeps the turn and
/// saves it when there is space again, and then the next message runs.
async fn save_later(turn: &Turn<'_>, waits: Waits) -> Step<()> {
    let claim = &turn.claim;
    let Claim {
        owner, live, near, ..
    } = claim;
    let id = claim.id().await?;
    let longest = waits.longest;
    tracing::warn!(
        "Admission {id}: the disk is full; its reply is shown unsaved and settlement retries with backoff up to \
         {longest:.0}s until space is freed"
    );
    let prepared = turn.settlement.part_of("__getitem__", ["prepared"]).await?;
    let outcome: Value = prepared.value(0).await?;
    let stored = prepared.part_of("__getitem__", [1]).await?;
    let result = stored.part_of("__getitem__", ["result"]).await?;
    let captured = turn.captured.as_ref();
    let notice = full_disk_notice(owner, captured).await?;
    // A viewer that did not see the end reads the text here. It stays in the saved result only when the answer is lost.
    let dict = owner.other("builtins:dict");
    let with_notice = json!({"storage_warning": notice});
    let shown_result = dict.part_of_named("", [&result], with_notice).await?;
    let with_result = json!({"result": shown_result});
    let shown_end = dict.part_of_named("", [&stored], with_result).await?;
    if !is_reply_saved(captured).await? {
        result.put("", "storage_warning", &notice).await?;
    }
    let rows = claim.rows().await?;
    let publish = async {
        claim
            .publish(
                &outcome,
                turn.response.clone(),
                turn.captured.clone(),
                Some(&notice),
            )
            .await?;
        turn.settlement.put("", "shown", true).await?;
        for (id, row) in &rows {
            let ended = json!({"status": "terminal", "outcome": outcome});
            let row = dict.part_of_named("", [row], ended).await?;
            let items = (row, &shown_end);
            live.put("shown", id, Tuple { items }).await?;
        }
        Ok(())
    };
    live.hold("event_stream.lock", publish).await?;
    if is_open(owner, near, live).await? {
        // The viewers do not list it as a running turn any more.
        owner.call::<()>("_publish_pending", [near]).await?;
    }
    // The viewers know this end, so each error of the storage waits here. It never becomes an unknown end.
    let mut wait = waits.first;
    loop {
        sleep(owner, wait).await?;
        let Err(error) = turn.try_once().await else {
            return Ok(());
        };
        if !is_storage(owner, &error).await? || turn.is_settled().await? {
            return Err(error);
        }
        wait = waits.after(wait);
        let error = repr_of(owner, &error).await?;
        tracing::debug!(
            "Settlement of admission {id} still deferred by storage ({error}); retrying in {wait:.0}s"
        );
    }
}

/// Whether the chat is still the same one in this gateway. A person can delete it while the gateway waits.
async fn is_open(owner: &Live<'_>, near: &Live<'_>, live: &Live<'_>) -> Step<bool> {
    match crate::gateway::busy::live_chat(owner, near).await? {
        Some(now) => now.same(live).await,
        None => Ok(false),
    }
}

/// How far the end of a turn is.
struct End {
    is_settled: bool,
    /// A person threw the unknown turn away while the gateway tried to save it. Nobody gets an answer.
    is_discarded: bool,
    response: Value,
}

/// Saves a turn and sends its answer, also when the task that waits for it ends. `false` means that the queue of the
/// chat must wait for a person.
async fn settle(claim: &Claim<'_>, response: Value, outcome: Value) -> Step<bool> {
    let owner = &claim.owner;
    let id: Value = claim.row.call("__getitem__", ["admission_id"]).await?;
    let mut end = End {
        is_settled: false,
        is_discarded: false,
        response,
    };
    let result = Box::pin(settle_and_send(claim, &id, &outcome, &mut end)).await;
    // The files of the messages go at the very end. A person who solved an unknown turn can leave this work here.
    let has = format!("{OWED}.__contains__");
    let is_owed = match owner.child(OWED).await? {
        Some(_) => owner.call(&has, [&id]).await?,
        None => false,
    };
    if is_owed {
        owner.call::<()>(&format!("{OWED}.discard"), [&id]).await?;
    }
    if end.is_settled || is_owed {
        let release = format!("{MODULE}:release_media_after_delivery");
        owner.function::<()>(&release, (owner, &claim.row)).await?;
    }
    result
}

async fn settle_and_send(
    claim: &Claim<'_>,
    id: &Value,
    outcome: &Value,
    end: &mut End,
) -> Step<bool> {
    let Claim {
        owner, live, row, ..
    } = claim;
    let result = save_or_mark(claim, id, outcome, end).await;
    let reset = clear(claim, id, end).await?;
    if let Some(answer) = result? {
        return Ok(answer);
    }
    let route: Value = live.field("route").await?;
    owner
        .call::<()>("_run_deferred_reset", (route, reset))
        .await?;
    owner
        .function::<()>("gateway.session_ingress:deliver_settled", (owner, id))
        .await?;
    fire_post_delivery(owner, id).await?;
    for other in ids(row).await?.iter().skip(1) {
        // Only the first message gets the answer. The adapters that wait for the others go on.
        owner.call::<()>("native_waiters.discard", [other]).await?;
        owner.call::<()>("take_admission_raw", [other]).await?;
        drop_producer(owner, other).await?;
        owner
            .call::<()>("_resolve_settled_waiter", (other, Value::Null))
            .await?;
    }
    owner
        .call::<()>("_resolve_settled_waiter", (id, &end.response))
        .await?;
    Ok(true)
}

async fn fire_post_delivery(owner: &Live<'_>, id: &Value) -> Step<()> {
    let fire = "gateway.session_ingress:fire_post_delivery";
    owner.function(fire, (owner, id)).await
}

async fn drop_producer(owner: &Live<'_>, id: &Value) -> Step<()> {
    let drop = "gateway.session_producer_lifecycle:drop_producer_turn";
    owner.function(drop, (owner, id)).await
}

/// Saves the turn and publishes that the chat is free.
async fn save_and_free(
    claim: &Claim<'_>,
    id: &Value,
    outcome: &Value,
    settlement: &Live<'_>,
    end: &mut End,
) -> Step<()> {
    let Claim {
        owner,
        live,
        near,
        row,
    } = claim;
    let captured = owner.make("pending_results.get", [id]).await?;
    let save = owner.other("gateway.session_settlement_recovery:settle_with_retry");
    let response = &end.response;
    let known = (
        owner, live, near, row, response, outcome, captured, settlement,
    );
    let saved: Step<()> = save.call("", known).await;
    if settlement.call("__contains__", ["settled"]).await? {
        end.is_settled = true;
        end.response = settlement.call("__getitem__", ["response"]).await?;
        owner
            .call::<Value>("pending_results.pop", (id, Value::Null))
            .await?;
    }
    saved?;
    if is_open(owner, near, live).await? {
        owner.call::<()>("_publish_pending", [near]).await?;
    }
    Ok(())
}

/// Saves the turn. When that does not work, the turn is marked as unknown. A value is the answer of [`settle`] for a
/// turn that ends here.
async fn save_or_mark(
    claim: &Claim<'_>,
    id: &Value,
    outcome: &Value,
    end: &mut End,
) -> Step<Option<bool>> {
    let Claim {
        owner, live, row, ..
    } = claim;
    let settlement = owner.other("builtins:dict").part_of("", ()).await?;
    let saved = save_and_free(claim, id, outcome, &settlement, end).await;
    if caught(saved)?.is_ok() {
        return Ok(None);
    }
    let name = shown(id);
    tracing::error!("Settlement or publication of admission {name} failed");
    let all = ids(row).await?;
    let forget = async {
        for id in &all {
            live.call::<Value>("shown.pop", (id, Value::Null)).await?;
        }
        Ok(())
    };
    live.hold("event_stream.lock", forget).await?;
    if end.is_settled {
        return Ok(None);
    }
    let has_failed = outcome == "failed";
    let kept = json!({
        "result": {"final_response": end.response, "failed": has_failed}, "usage": {},
    });
    let kept = owner
        .part_of("pending_results.setdefault", (id, kept))
        .await?;
    let is_shown: Value = settlement.call("get", ["shown"]).await?;
    let is_shown = is_true(&is_shown);
    if is_shown {
        // When a person ends the unknown turn later, the viewers do not get its end again.
        kept.put("", "shown", true).await?;
    }
    let recover = "gateway.session_settlement_recovery:recover_failed_settlement";
    if let Err(error) = owner.function::<Value>(recover, (owner, row)).await {
        if is_a(owner, &error, REFUSED).await? {
            // Another gateway has the chat now.
            pause(claim).await?;
            return Ok(Some(false));
        }
        return Err(error);
    }
    read_end(claim, id, is_shown, end).await
}

/// A person can end the unknown turn while the mark is written, and a write can be there although it gave an error. So
/// what the database has counts.
async fn read_end(
    claim: &Claim<'_>,
    id: &Value,
    is_shown: bool,
    end: &mut End,
) -> Step<Option<bool>> {
    let Claim {
        owner,
        live,
        near,
        row,
    } = claim;
    let store = storage(owner).await?;
    let now = read(admission(&store, id).await?.as_ref()).await?;
    let now = now.ok_or_else(super::complete::no_row)?;
    if field_is(&now, "status", "unknown") {
        let retain = "gateway.session_ingress:retain_unsettled_delivery";
        owner.function::<()>(retain, (owner, id)).await?;
        owner.call::<()>("_publish_pending", [near]).await?;
        pause(claim).await?;
        return Ok(Some(false));
    }
    let result = "gateway.session_results:admission_result";
    let captured = owner.made_by(result, (store, id)).await?;
    let take = async {
        owner
            .call::<Value>("pending_results.pop", (id, Value::Null))
            .await?;
        end.is_settled = true;
        if let Some(captured) = &captured {
            let result = captured.part_of("__getitem__", ["result"]).await?;
            let response: Value = result.call("get", ["final_response"]).await?;
            end.response = Some(response).filter(is_true).unwrap_or_else(|| "".into());
        } else {
            owner
                .call::<Value>("pending_deliveries.pop", (id, Value::Null))
                .await?;
            let waiter = owner.later("waiters.pop", (id, Value::Null)).await?;
            if let Some(waiter) = waiter
                && !waiter.call::<bool>("done", ()).await?
            {
                let error = refusal("unknown_execution");
                waiter.call::<()>("set_exception", [error]).await?;
            }
            end.is_discarded = true;
        }
        Ok(())
    };
    live.hold("event_stream.lock", take).await?;
    if end.is_discarded {
        return Ok(Some(true));
    }
    let publish = owner.other("gateway.session_settlement_recovery:publish_terminal");
    let known = (owner, near, row, now, &end.response, captured);
    let named = json!({"shown": is_shown});
    publish.call_named::<()>("", known, named).await?;
    Ok(None)
}

async fn pause(claim: &Claim<'_>) -> Step<()> {
    let known = (&claim.near, "unknown_execution");
    claim.owner.call("_pause", known).await
}

/// Removes the marks of the running turn. It returns the work that waited for its end.
async fn clear<'a>(claim: &Claim<'a>, id: &Value, end: &End) -> Step<Option<Live<'a>>> {
    let Claim {
        owner,
        live,
        near,
        row,
    } = claim;
    let has_answer = end.is_settled && !end.is_discarded;
    let work = async {
        // Later changes must not have the number of this run. A viewer would throw them away.
        live.set("event_stream.execution", json!({})).await?;
        let last = if has_answer {
            live.child("event_stream.turn_segments").await?
        } else {
            None
        };
        live.set("event_stream.settled_turn", last).await?;
        live.set("event_stream.turn_segments", Value::Null).await
    };
    live.hold("event_stream.lock", work).await?;
    let session: Value = near.field("session_id").await?;
    for marks in [
        "pending_stops",
        "pending_stop_causes",
        "pending_steers",
        "adopted",
    ] {
        owner
            .call::<Value>(&format!("{marks}.pop"), (&session, Value::Null))
            .await?;
    }
    let run: Value = row.call("__getitem__", ["generation"]).await?;
    let publish = "gateway.session_queued_controls:publish_transfers";
    owner.function::<()>(publish, (owner, near, run)).await?;
    if !has_answer {
        owner
            .call::<Value>("pending_deliveries.pop", (id, Value::Null))
            .await?;
        drop_producer(owner, id).await?;
        fire_post_delivery(owner, id).await?;
    }
    let replies = "gateway.session_ingress:waiter_replies";
    let replies = owner.other(replies).part_of("", [owner]).await?;
    replies.call::<Value>("pop", (id, Value::Null)).await?;
    take_reset(owner, live).await
}

/// Takes the reset of the chat that waited for the end of the turn. No later turn finds it.
async fn take_reset<'a>(owner: &Live<'a>, live: &Live<'_>) -> Step<Option<Live<'a>>> {
    let route: Value = live.field("route").await?;
    owner
        .make("deferred_resets.pop", (route, Value::Null))
        .await
}

/// Removes the files of these messages, one message after the other. Each of them can read the whole history, so one
/// task does it for all.
async fn release_media(owner: &Live<'_>, row: &Live<'_>) -> Step<()> {
    let waiting = "_media_release_queue";
    if owner.child(waiting).await?.is_none() {
        owner.set(waiting, made("builtins:list", &NONE)).await?;
    }
    let queue = owner.part(waiting).await?;
    queue.call::<()>("extend", [ids(row).await?]).await?;
    let task = owner.other("builtins:getattr");
    let task = task
        .later("", (owner, "_media_release_task", Value::Null))
        .await?;
    let is_running = match task {
        Some(task) => !task.call::<bool>("done", ()).await?,
        None => false,
    };
    if !is_running {
        let collect = made(&format!("{MODULE}:_collect_queued_media"), &(owner, queue));
        owner
            .set("_media_release_task", tracked(owner, collect))
            .await?;
    }
    Ok(())
}

/// Runs a message of the queue, and then saves its end. `false` means that the queue must wait.
async fn run(claim: &Claim<'_>, resume: Option<Live<'_>>) -> Step<bool> {
    let Claim {
        owner,
        live,
        near,
        row,
    } = claim;
    let id: Value = row.call("__getitem__", ["admission_id"]).await?;
    let known = (owner, near, live, row);
    let turn = async {
        let named = json!({"resume": resume});
        let work = owner.call_named("_execute_claimed", (near, live, row), named);
        let done: Tuple<(Value, Value)> = work.await?;
        Ok(done.items)
    };
    let scope = owner.other("gateway.run_plugin_injection:admission_turn_scope");
    let done = scope.within("", known, turn).await;
    let is_unknown = matches!(&done, Ok((_, outcome)) if outcome == "settled_unknown");
    let mut stop = None;
    if done.is_err() || is_unknown {
        // Nothing is saved for this turn, and it never runs again. So its reset must not wait for a later one.
        take_reset(owner, live).await?;
        stop = is_unknown.then_some(true);
    }
    let done = match done {
        Err(error) if error.class_name() != "ManagedWorkerHandedOff" => {
            // The next gateway does it for a worker that it takes over.
            let after = fire_post_delivery(owner, &id).await;
            if after.is_ok() && error.class_name() == "ManagedExecutionUnknown" {
                stop = Some(false);
            }
            Err(after.err().unwrap_or(error))
        }
        done => done,
    };
    // Also for a message that failed before its turn began.
    owner.call::<()>("take_admission_raw", [&id]).await?;
    if let Some(answer) = stop {
        return Ok(answer);
    }
    let (response, outcome) = done?;
    let known = (owner, live, near, row, response, outcome);
    let settle = made(&format!("{MODULE}:settle_and_deliver"), &known);
    let track = owner.other("gateway.session_runtime_workers:track_mutation");
    let delivery = track.later("", (owner, settle)).await?;
    let wait = || owner.function::<bool>("asyncio:shield", [&delivery]);
    match wait().await {
        Err(error) if error.class_name() == "CancelledError" => {
            // The next message waits until the saved answer is on its way.
            if caught(wait().await)?.is_err() {
                let id = shown(&id);
                tracing::error!("Delivery of admission {id} failed after its drain was cancelled");
            }
            Err(error)
        }
        done => done,
    }
}
