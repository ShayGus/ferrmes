//! One turn at a time for each saved conversation. Two chats can lead to the same conversation, for example after
//! `/resume` in another chat, and then the second turn waits for the end of the first one.

use serde_json::{Value, json};

use super::{Step, add_to, fields, fifo::shown};
use crate::gateway::rules::values::NEW;
use crate::gateway::{
    python::{number, repr},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    flow!("gateway.turn_lease:_holder_desc", |call| async {
        let (key, run) = name_of(Live::optional(call, "holder")).await?;
        Ok(Tuple { items: (key, run) })
    }),
    flow!(
        "gateway.turn_lease:TurnLeaseTimeoutError.__init__",
        |call, session_id: Value, owner_key: Value, generation: Value, wait_seconds: f64| async {
            let error = Live::argument(call, "self");
            let text = too_long(&session_id, &owner_key, &generation, wait_seconds);
            for (name, value) in [
                ("session_id", session_id),
                ("owner_key", owner_key),
                ("generation", generation),
                ("wait_seconds", wait_seconds.into()),
            ] {
                error.set(name, value).await?;
            }
            error
                .function::<()>("builtins:TimeoutError.__init__", (&error, text))
                .await
        }
    ),
    Rule::plain("gateway.turn_lease:TurnLeaseToken.__init__", &[], |call| {
        let mut answer = Answer::from(Value::Null).changes("self.released", false);
        for name in ["session_id", "owner_key", "generation", "lease"] {
            let value: Value = call.get(name)?;
            answer = answer.changes(&format!("self.{name}"), value);
        }
        Some(answer)
    }),
    plain!(
        "gateway.turn_lease:TurnLeaseToken.__repr__",
        &["session_id", "owner_key", "generation", "released"],
        |call| {
            let part = |name| call.need::<Value>(name).map(|value| repr(&value));
            format!(
                "TurnLeaseToken(session_id={}, owner_key={}, generation={}, released={})",
                part("session_id")?,
                part("owner_key")?,
                part("generation")?,
                part("released")?
            )
        }
    ),
    Rule::plain(
        "gateway.turn_lease:_SessionLease.__init__",
        &["time:time()"],
        |call| {
            let now: Value = call.need("time:time()")?;
            let lock = json!({(NEW.as_str()): "asyncio:Lock", "args": [], "named": {}});
            let answer = Answer::from(Value::Null).changes("self.lock", lock);
            let answer = answer.changes("self.holder", Value::Null);
            let answer = answer.changes("self.acquired_at", 0.0);
            let answer = answer.changes("self.last_used", now);
            Some(answer.changes("self.pending_acquires", 0))
        },
    ),
    flow!("gateway.turn_lease:_SessionLease.idle", |call| async {
        is_free(&Live::argument(call, "self")).await
    }),
    Rule::plain(
        "gateway.turn_lease:SessionTurnLeaseRegistry.__init__",
        &[],
        |call| {
            let limit: i64 = call.get("max_entries")?;
            let answer = Answer::from(Value::Null).changes("self._leases", json!({}));
            Some(answer.changes("self._max_entries", limit.max(1)))
        },
    ),
    flow!(
        "gateway.turn_lease:SessionTurnLeaseRegistry._get_or_create",
        |call, session_id: Value| async {
            let all = Live::argument(call, "self");
            let lease = if let Some(lease) = all.make("_leases.get", [&session_id]).await? {
                lease
            } else {
                all.call::<()>("_evict_idle", ()).await?;
                let lease = all
                    .other("gateway.turn_lease:_SessionLease")
                    .part_of("", ())
                    .await?;
                all.put("_leases", session_id, &lease).await?;
                lease
            };
            lease.set("last_used", now(&all).await?).await?;
            Ok(lease)
        }
    ),
    flow!(
        "gateway.turn_lease:SessionTurnLeaseRegistry._evict_idle",
        |call| async { evict(&Live::argument(call, "self")).await }
    ),
    flow!(
        "gateway.turn_lease:SessionTurnLeaseRegistry.acquire",
        |call, session_id: Value, owner_key: Value, generation: Value, timeout: Value| async {
            if !is_true(&session_id) {
                return Ok(None);
            }
            let wait = Wait {
                session: session_id,
                key: owner_key,
                run: generation,
                seconds: number(&timeout).filter(|seconds| *seconds > 0.0),
            };
            acquire(call, wait).await.map(Some)
        }
    ),
    flow!(
        "gateway.turn_lease:SessionTurnLeaseRegistry.rebind",
        |call, new_session_id: Value| async {
            let token = Live::optional(call, "token");
            rebind(&Live::argument(call, "self"), token, new_session_id).await
        }
    ),
    flow!(
        "gateway.turn_lease:SessionTurnLeaseRegistry.release",
        |call| async { release(Live::optional(call, "token")).await }
    ),
];

async fn now(any: &Live<'_>) -> Step<f64> {
    any.function("time:time", ()).await
}

/// The chat and the run that have the conversation now.
async fn name_of(holder: Option<Live<'_>>) -> Step<(Value, Value)> {
    match holder {
        Some(holder) => fields(&holder, &["owner_key", "generation"]).await,
        None => Ok(("?".into(), "?".into())),
    }
}

fn too_long(session: &Value, key: &Value, run: &Value, seconds: f64) -> String {
    let (session, key, run) = (shown(session), shown(key), shown(run));
    format!(
        "turn lease wait timed out after {seconds:.0}s on session {session} for routing key {key} (gen {run})"
    )
}

/// Whether nobody has the conversation, and nobody waits for it.
async fn is_free(lease: &Live<'_>) -> Step<bool> {
    Ok(lease.child("holder").await?.is_none()
        && !lease.call::<bool>("lock.locked", ()).await?
        && lease.field::<i64>("pending_acquires").await? == 0)
}

/// Forgets the oldest free ones, so that a new one has a place. One that is in use always stays.
async fn evict(all: &Live<'_>) -> Step<()> {
    let limit: usize = all.field("_max_entries").await?;
    let count: usize = all.call("_leases.__len__", ()).await?;
    let Some(too_many) = (count + 1).checked_sub(limit).filter(|count| *count > 0) else {
        return Ok(());
    };
    let names = all.part_of("_leases.keys", ()).await?;
    let names: Vec<Value> = all.function("builtins:list", [names]).await?;
    let mut free = Vec::new();
    for name in names {
        let lease = all.part_of("_leases.__getitem__", [&name]).await?;
        if lease.is_on("idle").await? {
            free.push((lease.field::<f64>("last_used").await?, name));
        }
    }
    free.sort_by(|(one, _), (other, _)| one.total_cmp(other));
    for (_, name) in free.into_iter().take(too_many) {
        all.call::<Value>("_leases.pop", (name, Value::Null))
            .await?;
    }
    Ok(())
}

/// A turn that wants a conversation.
struct Wait {
    session: Value,
    key: Value,
    run: Value,
    /// How long it waits. Without a number, it is the time that Hermes has for this.
    seconds: Option<f64>,
}

/// Waits until the conversation is free, and gives it to this turn. After the time is over, the turn does not run.
async fn acquire(call: &Call, wait: Wait) -> Step<Live<'_>> {
    let all = Live::argument(call, "self");
    let seconds = if let Some(seconds) = wait.seconds {
        seconds
    } else {
        let seconds = all.other("gateway.turn_lease:DEFAULT_LEASE_WAIT");
        seconds.field("").await?
    };
    let lease = all.part_of("_get_or_create", [&wait.session]).await?;
    let token = all
        .other("gateway.turn_lease:TurnLeaseToken")
        .part_of_named(
            "",
            (&wait.session, &wait.key, &wait.run),
            json!({"lease": lease}),
        )
        .await?;
    let (session, key, run) = (shown(&wait.session), shown(&wait.key), shown(&wait.run));
    if lease.call::<bool>("lock.locked", ()).await? {
        let (other, other_run) = name_of(lease.child("holder").await?).await?;
        let (other, other_run) = (shown(&other), shown(&other_run));
        let since: f64 = lease.field("acquired_at").await?;
        let time = if since == 0.0 {
            -1.0
        } else {
            now(&all).await? - since
        };
        tracing::warn!(
            "turn lease contention on session {session}: routing key {key} (gen {run}) waiting behind in-flight turn \
             held by routing key {other} (gen {other_run}, held {time:.0}s) — two routing keys are mapped to one \
             session_id (#64934); serializing this turn behind the previous turn's flush"
        );
    }
    // The end of a turn opens the lock a moment before the next one gets it. This number says that somebody waits.
    add_to(&lease, "pending_acquires").await?;
    let locking = lease.later("lock.acquire", ()).await?;
    let locked: Step<Value> = all
        .other("asyncio:wait_for")
        .call_named("", [locking], json!({"timeout": seconds}))
        .await;
    if let Err(error) = &locked
        && error.is("builtins:TimeoutError")
    {
        let (other, other_run) = name_of(lease.child("holder").await?).await?;
        let (other, other_run) = (shown(&other), shown(&other_run));
        tracing::error!(
            "turn lease wait timed out after {seconds:.0}s on session {session} (waiter: routing key {key} gen {run}; \
             holder: routing key {other} gen {other_run}) — failing closed: refusing to run this turn UNSERIALIZED \
             against the still-held lease"
        );
    }
    let waiting: i64 = lease.field("pending_acquires").await?;
    lease.set("pending_acquires", waiting - 1).await?;
    match locked {
        Err(error) if error.is("builtins:TimeoutError") => {
            let text = too_long(&wait.session, &wait.key, &wait.run, seconds);
            let class = "gateway.turn_lease:TurnLeaseTimeoutError";
            return Err(HermesError::new(class, text)
                .with("session_id", wait.session)
                .with("owner_key", wait.key)
                .with("generation", wait.run)
                .with("wait_seconds", seconds));
        }
        locked => locked?,
    };
    lease.set("holder", &token).await?;
    let time = now(&all).await?;
    lease.set("last_used", time).await?;
    lease.set("acquired_at", time).await?;
    Ok(token)
}

/// The conversation got a new id during the turn, because its text became shorter. The turn keeps it under both ids.
async fn rebind(all: &Live<'_>, token: Option<Live<'_>>, new: Value) -> Step<bool> {
    let Some(token) = token else {
        return Ok(false);
    };
    let (is_over, old, key, run): (bool, Value, Value, Value) = fields(
        &token,
        &["released", "session_id", "owner_key", "generation"],
    )
    .await?;
    if is_over || !is_true(&new) || new == old {
        return Ok(false);
    }
    let lease = token.part("lease").await?;
    if !holds(&token, &lease).await? {
        return Ok(false);
    }
    if let Some(other) = all.make("_leases.get", [&new]).await?
        && !other.same(&lease).await?
        && !other.is_on("idle").await?
    {
        let (other, other_run) = name_of(other.child("holder").await?).await?;
        let (old, new, key, run) = (shown(&old), shown(&new), shown(&key), shown(&run));
        let (other, other_run) = (shown(&other), shown(&other_run));
        tracing::warn!(
            "turn lease rebind blocked: session {old} rotated to {new} mid-turn (holder: routing key {key} gen {run}) \
             but the target session's lease is already live (holder: routing key {other} gen {other_run}) — keeping \
             the lease on the old id; transcript writes on {new} may interleave (#64934 rotation-alias edge)"
        );
        return Ok(false);
    }
    all.put("_leases", &new, &lease).await?;
    lease.set("last_used", now(all).await?).await?;
    token.set("session_id", new).await?;
    Ok(true)
}

async fn holds(token: &Live<'_>, lease: &Live<'_>) -> Step<bool> {
    match lease.child("holder").await? {
        Some(holder) => holder.same(token).await,
        None => Ok(false),
    }
}

/// Gives the conversation back. Returns `false` when this turn did not have it any more.
async fn release(token: Option<Live<'_>>) -> Step<bool> {
    let Some(token) = token else {
        return Ok(false);
    };
    if token.field("released").await? {
        return Ok(false);
    }
    token.set("released", true).await?;
    let lease = token.part("lease").await?;
    if !holds(&token, &lease).await? {
        let (session, key, run): (Value, Value, Value) =
            fields(&token, &["session_id", "owner_key", "generation"]).await?;
        let (session, key, run) = (shown(&session), shown(&key), shown(&run));
        tracing::debug!(
            "turn lease release skipped on session {session}: token (key {key} gen {run}) is not the current holder"
        );
        return Ok(false);
    }
    lease.set("holder", Value::Null).await?;
    lease.set("acquired_at", 0.0).await?;
    lease.set("last_used", now(&token).await?).await?;
    if lease.call("lock.locked", ()).await? {
        lease.call::<()>("lock.release", ()).await?;
    }
    Ok(true)
}
