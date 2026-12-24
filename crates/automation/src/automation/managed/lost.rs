//! The end of a turn whose program got lost. Nobody knows then what the turn did, so its message gets the state
//! `unknown`, and a person decides.

use serde_json::{Value, json};

use super::{KEPT, found_in, value_at};
use crate::{
    access::{
        ask::{Done, is_a, must},
        dictionary::Dictionary,
    },
    automation::tools::{REFUSAL, kept, storage},
    busy::partial,
    python::str_of,
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{Object, Tuple, is_true},
    },
    turn::tools::{CANCELLED, attributes, tell},
};

const SETTLE: &str = "gateway.session_managed_worker:_settle_lost.<locals>.settle";
const SETTLED: &str = "gateway.session_managed_worker:_settle_lost.<locals>.settled";
const REFUSED: &str = "gateway.session_managed_worker:_settle_lost.<locals>.refused";
const RELEASE: &str = "gateway.session_managed_worker:_release_hold_write";
const WRITES: &str = "_hold_writes";

pub(in crate::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_managed_worker:_record_lost_attempt",
        |call, exc: HermesError, reason: Value| async {
            let Some(policy) = Live::optional(call, "policy") else {
                return Ok(None);
            };
            let scope = Live::optional(call, "scope");
            let owner = Live::argument(call, "authority");
            record(&owner, &policy, &exc, &reason, scope).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_managed_worker:_settle_lost",
        |call| async {
            let turn = Lost::new(call).await?;
            turn.settle(Live::optional(call, "recording")).await
        }
    )
    .keeps(KEPT),
    inner!(SETTLE, |call| async {
        let (owner, scope) = (
            Live::argument(call, "authority"),
            Live::argument(call, "scope"),
        );
        let lose = owner.other("gateway.session_worker_reservation:lose_admission_worker");
        let row = Live::argument(call, "row");
        lose.make("", (&owner, row, &scope)).await?;
        let holds = owner.other("gateway.session_detached_workers:read_hold_slots");
        let holds = holds.part_of("", [&owner]).await?;
        let id: Value = value_at(&scope, "execution_id").await?;
        holds.call::<Value>("get", [id]).await
    })
    .keeps(KEPT),
    flow!(SETTLED, |call, hold: Value, sid: Value| async {
        let owner = Live::argument(call, "authority");
        let pending = Live::optional(call, "pending");
        let scope = Live::argument(call, "scope");
        settled(&owner, &scope, pending, &sid, Dictionary::of(&hold)).await
    })
    .keeps(KEPT),
    inner!(REFUSED, |call| async {
        release(
            &Live::argument(call, "authority"),
            Live::argument(call, "key"),
            Live::optional(call, "pending"),
            Value::Null,
        )
        .await
    })
    .keeps(KEPT),
    flow!(
        "gateway.session_managed_worker:_hold_writes",
        |call| async { kept(&Live::argument(call, "authority"), WRITES, json!({})).await }
    )
    .keeps(KEPT),
    flow!(RELEASE, |call| async {
        let Some(pending) = Live::optional(call, "pending") else {
            return Ok(());
        };
        let writes = kept(&Live::argument(call, "authority"), WRITES, json!({})).await?;
        let key = Live::argument(call, "key");
        if let Some(now) = writes.make("get", [&key]).await?
            && now.same(&pending).await?
        {
            tell(&writes, "__delitem__", [&key]).await?;
        }
        if !pending.says("done.done", ()).await? {
            let error = Live::optional(call, "error");
            pending.make("done.set_result", [error]).await?;
        }
        Ok(())
    })
    .keeps(KEPT),
    flow!(
        "gateway.session_managed_worker:_carry_late_stop",
        |call| async {
            carry(
                &Live::argument(call, "authority"),
                &Live::argument(call, "scope"),
            )
            .await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_managed_worker:wait_for_hold_stop",
        |call, session_id: Value, generation: Value| async {
            let owner = Live::argument(call, "authority");
            let Some(writes) = owner.child(WRITES).await? else {
                return Ok(());
            };
            let key = Tuple {
                items: (&session_id, &generation),
            };
            let Some(pending) = writes.make("get", [key]).await? else {
                return Ok(());
            };
            if owner
                .call::<Value>("pending_stops.get", [&session_id])
                .await?
                != generation
            {
                return Ok(());
            }
            // The write takes this stop also when the queue of the chat forgets it before the end of the write.
            pending.set("stopped", true).await?;
            let done = pending.child("done").await?;
            let error: Option<HermesError> = owner.function("asyncio:shield", [done]).await?;
            error.map_or(Ok(()), Err)
        }
    )
    .keeps(KEPT),
];

/// Tells the task board that an attempt got lost. A stop and an old attempt are not a loss.
async fn record<'a>(
    owner: &Live<'a>,
    policy: &Live<'_>,
    error: &HermesError,
    reason: &Value,
    scope: Option<Live<'_>>,
) -> Done<Option<Live<'a>>> {
    let [card] = attributes(policy, ["kanban_json"]).await?;
    if !is_true(&card)
        || reason == "managed_worker_stopped"
        || reason == "stale_generation"
        || is_a(owner, error, &[CANCELLED]).await?
    {
        return Ok(None);
    }
    let pid: Value = match &scope {
        Some(scope) => scope.call("get", ["pid"]).await?,
        None => Value::Null,
    };
    let note = Object::name("gateway.session_kanban:record_worker_loss");
    let named = json!({"pid": pid, "bound": scope.is_some()});
    let note = partial(owner, (note, policy, reason), named).await?;
    let work = owner.other("asyncio:to_thread").later("", [note]).await?;
    let track = owner.other("gateway.session_runtime_workers:track_mutation");
    track.later("", (owner, work)).await
}

/// Answers the stops that wait for the write about a program that nobody could look at.
async fn release(
    owner: &Live<'_>,
    key: impl serde::Serialize,
    pending: Option<Live<'_>>,
    error: Value,
) -> Done<()> {
    owner
        .function(RELEASE, (owner, json!(key), pending, error))
        .await
}

/// Writes a late stop to the row of the program. The answer is the error that kept it from that.
async fn carry(owner: &Live<'_>, scope: &Live<'_>) -> Done<Option<HermesError>> {
    let rows = storage(owner).await?.part("worker_executions").await?;
    let wanted = ["epoch", "execution_id", "generation"];
    let mut named = Dictionary::default();
    for name in wanted {
        named.put(name, value_at::<Value>(scope, name).await?);
    }
    let write = rows.part("record_hold_stop").await?;
    let write = partial(owner, [write], named.clone().into()).await?;
    match owner.made_by("asyncio:to_thread", [write]).await {
        Err(error) if is_a(owner, &error, &[REFUSAL]).await? => {
            let (id, reason) = (named.value("execution_id"), error.field("reason"));
            tracing::warn!(
                "A Stop for held worker {} was not stored ({}): a restart before it reattaches drops it",
                str_of(&id),
                str_of(reason)
            );
            Ok(Some(error))
        }
        done => done.map(|_| None),
    }
}

/// What follows the write, in the task of the write. So it also runs when the turn itself is gone.
async fn settled(
    owner: &Live<'_>,
    scope: &Live<'_>,
    pending: Option<Live<'_>>,
    chat: &Value,
    hold: Option<Dictionary>,
) -> Done<()> {
    let generation: Value = value_at(scope, "generation").await?;
    let mut hold = hold;
    let mut error = Value::Null;
    let carried = async {
        if let (Some(hold), Some(pending)) = (&mut hold, &pending)
            && hold.value("stop_generation") != generation
            && (pending.is_on("stopped").await?
                || owner.call::<Value>("pending_stops.get", [chat]).await? == generation)
        {
            hold.put("stop_generation", generation.clone());
            let carry = "gateway.session_managed_worker:_carry_late_stop";
            error = owner.function(carry, (owner, scope)).await?;
        }
        Ok(())
    };
    let carried: Done<()> = carried.await;
    let key = Tuple {
        items: (chat, &generation),
    };
    release(owner, key, pending, error).await?;
    carried?;
    // The gateway could not look at this program, so the turn is not lost yet. The gateway looks again some times.
    let Some(hold) = hold else {
        return Ok(());
    };
    if owner.is_on("retiring").await? || is_draining(owner).await? {
        return Ok(());
    }
    let id = hold.value("execution_id");
    owner.put("detached_hold_slots", id, hold).await?;
    let check = owner.other("gateway.session_detached_workers:schedule_unverified_checks");
    check.make("", [owner]).await.map(drop)
}

/// Whether the gateway stops now.
pub(super) async fn is_draining(owner: &Live<'_>) -> Done<bool> {
    let run = owner.part("runner").await?;
    let [stops] = attributes(&run, ["_draining"]).await?;
    Ok(is_true(&stops))
}

/// A turn whose program got lost.
struct Lost<'a> {
    owner: Live<'a>,
    row: Live<'a>,
    scope: Live<'a>,
    /// The chat, when the program can still run.
    chat: Value,
    generation: Value,
}

impl<'a> Lost<'a> {
    async fn new(call: &'a Call) -> Done<Self> {
        let (row, scope) = (Live::argument(call, "row"), Live::argument(call, "scope"));
        let may_run: Value = scope.call("get", ["require_exit"]).await?;
        let chat = if is_true(&may_run) {
            value_at(&row, "target_session_id").await?
        } else {
            Value::Null
        };
        Ok(Self {
            owner: Live::argument(call, "authority"),
            generation: value_at(&scope, "generation").await?,
            row,
            scope,
            chat,
        })
    }

    fn key(&self) -> Value {
        json!(Tuple {
            items: (&self.chat, &self.generation)
        })
    }

    /// The note for the task board comes first, because the board looks at the lost program as soon as the message has
    /// its state. A busy board holds this up for a short time only.
    async fn settle(&self, note: Option<Live<'_>>) -> Done<()> {
        let owner = &self.owner;
        let mut pending = None;
        if !self.chat.is_null() {
            // A stop that comes during the write waits for it.
            let clock = owner.other("asyncio:get_running_loop");
            let clock = clock.part_of("", ()).await?;
            let done = clock.later("create_future", ()).await?;
            let write = owner.other("gateway.session_managed_worker:_HoldWrite");
            let write = write.part_of("", [done]).await?;
            let writes = kept(owner, WRITES, json!({})).await?;
            writes.put("", self.key(), &write).await?;
            pending = Some(write);
        }
        let noted = async {
            if let Some(note) = note {
                let limit = Object::name("gateway.session_managed_worker:LOSS_RECORD_WAIT_S");
                let wait = owner.other("asyncio:wait");
                wait.make_named("", ([note],), json!({"timeout": limit}))
                    .await?;
            }
            Ok(())
        };
        let noted = noted.await;
        self.write(pending).await?;
        noted
    }

    async fn write(&self, pending: Option<Live<'_>>) -> Done<()> {
        let owner = &self.owner;
        if !self.chat.is_null()
            && found_in(owner, "pending_stops", &self.chat).await? == self.generation
        {
            self.scope
                .put("", "stop_generation", &self.generation)
                .await?;
        }
        let task = owner.other("asyncio:current_task").later("", ()).await?;
        let cancels = async || match &task {
            Some(task) => task.call::<Option<u64>>("cancelling", ()).await,
            None => Ok(None),
        };
        let before = cancels().await?;
        let known = json!({"authority": owner, "row": self.row, "scope": self.scope});
        let settle = must(owner.callback(SETTLE, known, &[]).await?)?;
        let known = json!({
            "authority": owner, "scope": self.scope, "pending": pending, "sid": self.chat,
        });
        let settled = owner.callback(SETTLED, known, &["hold"]).await?;
        let known = json!({"authority": owner, "key": self.key(), "pending": pending});
        let refused = owner.callback(REFUSED, known, &["_exc"]).await?;
        let write = owner.other("gateway.session_runtime_workers:tracked_write");
        let named = json!({"refused": refused});
        let done = write.make_named("", (owner, settle, settled), named).await;
        match done {
            Err(error) if is_a(owner, &error, &[CANCELLED]).await? => {
                // Somebody cancelled the write itself, and not this turn.
                if before.is_some() && cancels().await? == before {
                    release(owner, self.key(), pending, Value::Null).await?;
                }
                Err(error)
            }
            done => done.map(drop),
        }
    }
}
