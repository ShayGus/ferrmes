//! Finds the chat for the result of a helper agent or of a program in the background. It is all of
//! `gateway/run_notifications_ownership.py` of Hermes.
//!
//! A result belongs to the session that started the work. That can be the session of a helper agent, which no person
//! sees. Then the way goes up over `_delegate_from`, and over nothing else, to the session of the person. When this
//! way is not clear, the result goes to no chat.

use std::collections::HashSet;

use serde_json::{Map, Value, json};

use super::{Result, caught, objects::shown, python_text::is_blank, values::is_true};
use crate::gateway::rules::{
    HermesError, Rule,
    live::Live,
    values::{AnyText, Dict, Tuple},
};

/// The most steps from a helper agent to its person. Real chains are much shorter.
const MOST_STEPS: usize = 16;
/// A chat that ended in one of these ways ended because the person wanted it.
/// It is `_USER_BOUNDARY_END_REASONS` of Hermes.
pub(super) const ENDED_BY_PERSON: [&str; 4] = [
    "session_reset",
    "user_exit",
    "session_switch",
    "new_session",
];

pub(super) const RULES: &[Rule] = &[
    plain!(
        "gateway.run_notifications_ownership:_delegate_parent",
        &[],
        |_call, config: Dict| parent_of(&config.0).unwrap_or_default().to_owned()
    ),
    flow!(
        "gateway.run_notifications_ownership:_is_execution_transcript",
        &[],
        |call, source: Value, created_source: Value| async {
            let config = Live::argument(call, "config");
            is_helper(&config, &source, &created_source).await
        }
    ),
    flow!(
        "gateway.run_notifications_ownership:_local_completion_card",
        &[],
        |call, evt: Dict| async { card(&Live::argument(call, "evt"), &evt.0).await }
    ),
    flow!(
        "gateway.run_notifications_ownership:GatewayNotificationOwnershipMixin._resolve_compression_lineage_target",
        &[],
        |call, pinned_session_id: String| async {
            let store = Live::argument(call, "store_aio");
            let entry = Live::optional(call, "session_entry");
            let (verdict, target) = after_compression(&store, entry, &pinned_session_id).await?;
            Ok(Tuple {
                items: (verdict, target),
            })
        }
    ),
    flow!(
        "gateway.run_notifications_ownership:GatewayNotificationOwnershipMixin._closed_local_target",
        &[],
        |call, pinned_session_id: Value| async {
            let store = Live::argument(call, "store_aio");
            let (entry, row) = ("entry", "pinned_row");
            let (Some(entry), Some(row)) = (Live::optional(call, entry), Live::optional(call, row))
            else {
                return Ok(Value::from(""));
            };
            closed_here(&store, &entry, pinned_session_id, row).await
        }
    ),
    flow!(
        "gateway.run_notifications_ownership:GatewayNotificationOwnershipMixin._lookup_completion_owner",
        &[],
        |call, session_id: Value, current_session_id: Value, session_key: Value| async {
            let search = Search {
                this: Live::argument(call, "self"),
                key: session_key,
                now: current_session_id,
                saved: None,
                proof: Value::Null,
            };
            Ok(search.run(session_id).await?.for_python())
        }
    ),
    flow!(
        "gateway.run_notifications_ownership:GatewayNotificationOwnershipMixin._taken_over_chat_verdict",
        &[],
        |call, session_key: Value, proof_route: Value, session_id: Value| async {
            let this = Live::argument(call, "self");
            let row = Live::argument(call, "row");
            let found = after_takeover(&this, &session_key, &proof_route, session_id, row).await?;
            Ok(found.for_python())
        }
    ),
    flow!(
        "gateway.run_notifications_ownership:GatewayNotificationOwnershipMixin._healed_owner_verdict",
        &[],
        |call, session_key: Value, proof_route: Value, session_id: Value| async {
            let this = Live::argument(call, "self");
            let row = Live::argument(call, "row");
            let found = after_repair(&this, &session_key, &proof_route, session_id, row).await?;
            Ok(found.for_python())
        }
    ),
    flow!(
        "gateway.run_notifications_ownership:GatewayNotificationOwnershipMixin._watch_pin_gone",
        &[],
        |call, evt: Dict, refusal: Value, log: bool| async {
            is_gone(&Live::argument(call, "self"), &evt.0, &refusal, log).await
        }
    ),
    flow!(
        "gateway.run_notifications_ownership:GatewayNotificationOwnershipMixin._resolve_async_delegation_session",
        &[],
        |call, pinned_session_id: Value, proven_session_id: Value, completion_ids: Value| async {
            let this = Live::argument(call, "self");
            let entry = Live::argument(call, "session_entry");
            let ids = names(&completion_ids);
            find_chat(&this, entry, pinned_session_id, &proven_session_id, &ids).await
        }
    ),
    flow!(
        "gateway.run_notifications_ownership:GatewayNotificationOwnershipMixin._requeue_uncertain_completion",
        &[],
        |call, verdict: String, completion_ids: Value| async {
            try_later(
                &Live::argument(call, "self"),
                &verdict,
                &names(&completion_ids),
            )
            .await
        }
    ),
];

/// A list or a tuple of names.
fn names(value: &Value) -> Vec<Value> {
    let list = value.get("$tuple").unwrap_or(value);
    list.as_array().cloned().unwrap_or_default()
}

/// The session that started this helper agent.
fn parent_of(config: &Map<String, Value>) -> Option<&str> {
    let parent = config.get("_delegate_from")?.as_str()?;
    (!is_blank(parent)).then_some(parent)
}

async fn has_chat(config: &Live<'_>) -> Result<bool> {
    let has_chat = config.other("gateway.run_notifications_ownership:chat_owned");
    has_chat.says("", [config]).await
}

/// Whether a session without a parent is the work of a helper agent that no chat has.
async fn is_helper(config: &Live<'_>, source: &Value, created: &Value) -> Result<bool> {
    const HELPER: &str = "subagent";
    Ok(source == HELPER || (created == HELPER && !has_chat(config).await?))
}

/// The card that a program on this computer shows for a result.
async fn card(event: &Live<'_>, about: &Map<String, Value>) -> Result<Value> {
    const RENDERING: &str = "agent.completion_notices.rendering:";
    let write = async |name: &str, args: Value| {
        event
            .function::<Value>(&format!("{RENDERING}{name}"), args)
            .await
    };
    let name = about.get("type").cloned();
    let name = name.unwrap_or_else(|| "completion".into());
    let (kind, text) = match name.as_str() {
        Some("completion") => {
            let kind = event.other(&format!("{RENDERING}PROCESS_COMPLETE_DISPLAY_KIND"));
            let known = about.get("_display_text").filter(|text| is_true(text));
            let text = match known {
                Some(text) => text.clone(),
                None => write("process_completion_display_text", json!([[event]])).await?,
            };
            (kind.field("").await?, text)
        }
        Some("async_delegation") => (
            Value::from("async_delegation_complete"),
            write("async_delegation_display_text", json!([event])).await?,
        ),
        Some("heartbeat") => {
            let kind = "gateway.response_filters:INTERNAL_NOTIFICATION_DISPLAY_KIND";
            let text = write("heartbeat_display_text", json!([event])).await?;
            (event.other(kind).field("").await?, text)
        }
        _ => {
            let kinds = event.other(&format!("{RENDERING}WAKE_NOTICE_KINDS"));
            let Some(kind) = kinds.make("get", [&name]).await? else {
                return Ok(json!({}));
            };
            (
                kind.field("display_kind").await?,
                kind.call("title", [event]).await?,
            )
        }
    };
    Ok(json!({"display_kind": kind, "display_text": text}))
}

const DELIVER: &str = "deliver";
/// The proof is not there yet, so the result waits.
const RETRY: &str = "retry";
/// No chat gets the result.
const TERMINAL: &str = "terminal";

/// The session that goes on with a session after a compression, when this chat still has it.
async fn after_compression(
    store: &Live<'_>,
    entry: Option<Live<'_>>,
    pinned: &str,
) -> Result<(&'static str, Option<Value>)> {
    let look = async {
        let wait = Ok((RETRY, None));
        let target: Value = store.call("lineage.tip", [pinned]).await?;
        if !is_true(&target) || target == pinned {
            return wait;
        }
        let Some(tip) = store.make("sessions.get", [&target]).await? else {
            return wait;
        };
        if tip.is_on("ended_at").await? {
            return wait;
        }
        let deliver = Ok((DELIVER, Some(target.clone())));
        let Some(entry) = &entry else { return deliver };
        let now: Value = entry.field("session_id").await?;
        if now == pinned || now == target {
            return deliver;
        }
        // After more than one compression, the chat can still name an old session of the same line.
        let Some(row) = store.make("sessions.get", [&now]).await? else {
            return wait;
        };
        if row.is_on("ended_at").await? && ended_with(&row, "compression").await? {
            let tip: Value = store.call("lineage.tip", [&now]).await?;
            if !is_true(&tip) || tip == now {
                return wait;
            }
            if tip == target {
                return deliver;
            }
        }
        let now = shown(&now);
        tracing::warn!(
            "Async-delegation completion for compression lineage {pinned} -> {} does not own current route {now}; \
             dropping injection.",
            shown(&target),
        );
        Ok((TERMINAL, None))
    };
    Ok(caught(look.await)?.unwrap_or_else(|_| {
        tracing::debug!("Async-delegation compression ownership lookup failed for {pinned}");
        (RETRY, None)
    }))
}

async fn ended_with(row: &Live<'_>, reason: &str) -> Result<bool> {
    Ok(row.field::<Value>("end_reason").await? == reason)
}

/// The closed session of a chat on this computer that still gets the note about a result, or an empty text.
async fn closed_here(
    store: &Live<'_>,
    entry: &Live<'_>,
    pinned: Value,
    row: Live<'_>,
) -> Result<Value> {
    let none = || Ok(Value::from(""));
    let platform: Value = entry.field("platform").await?;
    if platform["v"] != "local" {
        return none();
    }
    let now: Value = entry.field("session_id").await?;
    let (mut target, mut row) = (pinned, Some(row));
    if let Some(old) = &row
        && ended_with(old, "compression").await?
    {
        let look = async {
            let tip: Value = store.call("lineage.tip", [&target]).await?;
            let is_same = tip == now;
            let row = if is_same {
                store.make("sessions.get", [&tip]).await?
            } else {
                None
            };
            Ok((tip, row))
        };
        match look.await {
            Ok(found) => (target, row) = found,
            Err(error) if is_store_failure(&error) => {
                let target = shown(&target);
                tracing::debug!("Closed local tip lookup failed for {target}");
                return none();
            }
            Err(error) => return Err(error),
        }
    }
    let Some(row) = row.filter(|_| target == now) else {
        return none();
    };
    if !row.is_on("ended_at").await? || ended_with(&row, "compression").await? {
        return none();
    }
    Ok(target)
}

/// It is `persistence.STORE_FAILURES` of Hermes.
pub(in crate::gateway) fn is_store_failure(error: &HermesError) -> bool {
    [
        "TransientStoreError",
        "PermanentStoreError",
        "StoreUnavailable",
        "StoreReplaced",
        // The kinds of these four.
        "StoreContention",
        "DiskFull",
        "RecentBrowseTimeout",
        "CorruptStoreError",
        "StoreQuarantined",
        "MalformedSchema",
        "SearchIndexCorrupt",
        "DeclarativeDrift",
        "DeletedWalGeneration",
    ]
    .contains(&error.class_name())
}

/// What the search says: whether a chat gets the result, the session and its row in the database.
struct Found<'a> {
    verdict: &'static str,
    session: Value,
    row: Option<Live<'a>>,
}

impl<'a> Found<'a> {
    fn for_python(self) -> Tuple<(&'static str, Value, Option<Live<'a>>)> {
        Tuple {
            items: (self.verdict, self.session, self.row),
        }
    }
}

/// The way from the session of a result to the session of a person.
struct Search<'a> {
    this: Live<'a>,
    /// The key of the chat.
    key: Value,
    /// The session that the chat has now, until the way goes past it.
    now: Value,
    /// The old session of a helper agent that the chat still names. Hermes checks the chat as it is saved, so a good
    /// result names this session and not the owner.
    saved: Option<(Value, Live<'a>)>,
    /// The same session, for the proof that Hermes gives the chat back to its owner.
    proof: Value,
}

impl<'a> Search<'a> {
    fn deliver(&self, session: Value, row: Live<'a>) -> Found<'a> {
        let (session, row) = self.saved.clone().unwrap_or((session, row));
        Found {
            verdict: DELIVER,
            session,
            row: Some(row),
        }
    }

    /// Where the search goes from a session that a compression ended.
    async fn after_compression(
        &self,
        store: &Live<'a>,
        session: &Value,
        parent: Option<&Value>,
    ) -> Result<Next> {
        let tip: Value = store.call("aio.lineage.tip", [session]).await?;
        if tip != self.now {
            return Ok(Next::Up);
        }
        let Some(tip) = store.make("aio.sessions.get", [&self.now]).await? else {
            return Ok(Next::Deliver);
        };
        if !is_row_of_helper(&tip).await? {
            return Ok(Next::Deliver);
        }
        let config: Dict = tip.field("model_config").await?;
        Ok(match parent {
            // This session has lost its parent, so the next turn goes back to the parent of the old one.
            Some(parent) if parent_of(&config.0).is_none() => Next::Past(parent.clone()),
            _ => Next::Now,
        })
    }

    async fn run(mut self, mut session: Value) -> Result<Found<'a>> {
        let end = |verdict, session, row| {
            Ok(Found {
                verdict,
                session,
                row,
            })
        };
        let Some(store) = self.this.child("persistence").await? else {
            return end(RETRY, session, None);
        };
        let mut seen = HashSet::new();
        for step in 0..=MOST_STEPS {
            if !seen.insert(session.to_string()) {
                return end(TERMINAL, session, None);
            }
            let row = store.make("aio.sessions.get", [&session]).await;
            let Ok(row) = caught(row)? else {
                let shown = shown(&session);
                tracing::debug!("Completion ownership lookup failed for {shown}");
                return end(RETRY, session, None);
            };
            let Some(row) = row else {
                return end(TERMINAL, session, None);
            };
            // The end of a chat by its person counts at each step.
            let reason: Value = row.field("end_reason").await?;
            let is_ended_by_person = ENDED_BY_PERSON.iter().any(|known| reason == *known);
            if is_ended_by_person && row.is_on("ended_at").await? {
                let (key, proof) = (&self.key, &self.proof);
                let found = after_takeover(&self.this, key, proof, session.clone(), row.clone());
                let found = found.await?;
                return Ok(if found.verdict == DELIVER {
                    self.deliver(session, row)
                } else {
                    found
                });
            }
            let settings = row.part("model_config").await?;
            let config: Dict = settings.field("").await?;
            let parent = parent_of(&config.0).filter(|_| step < MOST_STEPS);
            let parent = parent.map(Value::from);
            if session == self.now {
                if !is_row_of_helper(&row).await? {
                    return Ok(self.deliver(session, row));
                }
                // The chat names a session of a helper by mistake. The next turn goes back to the parent.
                let Some(parent) = parent else {
                    return end(TERMINAL, session, Some(row));
                };
                self.proof = session.clone();
                self.saved = Some((std::mem::replace(&mut session, parent), row));
                self.now = "".into();
                continue;
            }
            // A session that went on as the session of the chat belongs to the chat.
            if is_true(&self.now) && reason == "compression" {
                let next = self.after_compression(&store, &session, parent.as_ref());
                match caught(next.await)? {
                    Ok(Next::Up) => {}
                    Ok(Next::Deliver) => return Ok(self.deliver(session, row)),
                    Ok(Next::Now) => {
                        session = self.now.clone();
                        continue;
                    }
                    Ok(Next::Past(parent)) => {
                        self.saved = Some((std::mem::replace(&mut session, parent), row));
                        self.now = "".into();
                        continue;
                    }
                    Err(_) => {
                        let shown = shown(&session);
                        tracing::debug!("Completion compression lookup failed for {shown}");
                        return end(RETRY, session, None);
                    }
                }
            }
            if is_true(&self.proof) && parent_of(&config.0).is_some() && has_chat(&settings).await?
            {
                // Hermes goes back only over sessions of helpers, so it stops at one that a chat has.
                let (key, proof) = (&self.key, &self.proof);
                let found = after_repair(&self.this, key, proof, session.clone(), row.clone());
                let found = found.await?;
                return Ok(if found.verdict == DELIVER {
                    self.deliver(session, row)
                } else {
                    found
                });
            }
            if !config.0.contains_key("_delegate_from") {
                let source: Value = row.field("source").await?;
                let created: Value = row.field("created_source").await?;
                if is_helper(&settings, &source, &created).await? {
                    return end(TERMINAL, session, Some(row));
                }
                return Ok(self.deliver(session, row));
            }
            let Some(parent) = parent else {
                return end(TERMINAL, session, None);
            };
            session = parent;
        }
        end(TERMINAL, session, None)
    }
}

/// The answer of [`Search::after_compression`].
enum Next {
    /// To its parent, as from each other session.
    Up,
    Deliver,
    /// To the session that the chat has now.
    Now,
    /// To this parent, and the chat can still name the session.
    Past(Value),
}

/// Whether no person can write in this session.
async fn is_row_of_helper(row: &Live<'_>) -> Result<bool> {
    let about = json!({
        "model_config": row.child("model_config").await?,
        "created_source": row.field::<Value>("created_source").await?,
    });
    let is_helper = row.other("gateway.run_notifications_ownership:is_delegate_child_row");
    is_helper.says("", [about]).await
}

/// A chat that a person ended. When a helper took the chat, it is still the owner, if the next turn gives it back.
async fn after_takeover<'a>(
    this: &Live<'a>,
    key: &Value,
    proof: &Value,
    session: Value,
    row: Live<'a>,
) -> Result<Found<'a>> {
    if !is_true(proof) || !ended_with(&row, "session_switch").await? {
        return Ok(Found {
            verdict: TERMINAL,
            session,
            row: Some(row),
        });
    }
    after_repair(this, key, proof, session, row).await
}

/// Whether the next turn gives the chat from a helper back to this session.
async fn after_repair<'a>(
    this: &Live<'a>,
    key: &Value,
    proof: &Value,
    session: Value,
    row: Live<'a>,
) -> Result<Found<'a>> {
    let store = this.part("session_store").await?;
    let entry = if is_true(key) {
        store.make("_entries.get", [key]).await?
    } else {
        None
    };
    // A chat that is on hold starts with a new session.
    if let Some(entry) = entry
        && store.says("_route_reset_reason", [entry]).await?
    {
        return Ok(Found {
            verdict: TERMINAL,
            session,
            row: Some(row),
        });
    }
    let owner = "async_session_store._poisoned_route_owner";
    let Ok(owner) = caught(this.call::<Value>(owner, (key, proof)).await)? else {
        let proof = shown(proof);
        tracing::debug!("Completion takeover proof failed for {proof}");
        return Ok(Found {
            verdict: RETRY,
            session,
            row: None,
        });
    };
    Ok(Found {
        verdict: if owner == session { DELIVER } else { TERMINAL },
        session,
        row: Some(row),
    })
}

/// Whether the session of a refused message is gone for good. Then no later try can help.
async fn is_gone(
    this: &Live<'_>,
    event: &Map<String, Value>,
    refusal: &Value,
    does_log: bool,
) -> Result<bool> {
    let known = |name: &str| event.get(name).filter(|value| is_true(value)).map(shown);
    let pinned = known("parent_session_id").unwrap_or_default();
    let pinned = super::python_text::strip(&pinned);
    if pinned.is_empty() {
        return Ok(false);
    }
    let key = known("session_key").unwrap_or_default();
    let found = this
        .part_of("_classify_completion_owner", (pinned, &key))
        .await?;
    if found.value::<Value>(0).await? != TERMINAL {
        return Ok(false);
    }
    if !does_log {
        return Ok(true);
    }
    let now: Value = this.call("session_store.peek_session_id", [&key]).await?;
    let now = if is_true(&now) {
        shown(&now)
    } else {
        "<none>".to_owned()
    };
    tracing::warn!(
        "Dropping {} notification of process {}: pinned session {pinned} is permanently gone (closed at a user \
         boundary such as /new, or no longer an owner); the route now runs {now} and refuses it ({}). Output remains \
         available via process(action='log').",
        known("type").unwrap_or_else(|| "watch".to_owned()),
        known("session_id").unwrap_or_else(|| "<unknown>".to_owned()),
        shown(refusal),
    );
    Ok(true)
}

/// The chat entry that gets a result, or `None`. It never changes a chat that the person moved to something else.
async fn find_chat<'a>(
    this: &Live<'a>,
    entry: Live<'a>,
    pinned: Value,
    proven: &Value,
    ids: &[Value],
) -> Result<Option<Live<'a>>> {
    let Some(store) = this.child("persistence").await? else {
        tracing::warn!(
            "Async-delegation completion has no session database; dropping injection (#55578 fail-closed)."
        );
        return Ok(None);
    };
    let now: Value = entry.field("session_id").await?;
    if is_true(proven) && *proven == now {
        // The check before this one has the proof already.
        return Ok(Some(entry));
    }
    let key: Value = entry.field("session_key").await?;
    // A `/stop` or a `/new` in the meantime wins.
    let turn: Value = this.call("_current_session_run_generation", [&key]).await?;
    let found = this
        .part_of("_lookup_completion_owner", (pinned, &now, &key))
        .await?;
    let verdict: String = found.value(0).await?;
    let pinned: Value = found.value(1).await?;
    let Some(row) = found.item(2).await?.filter(|_| verdict == DELIVER) else {
        try_later(this, &verdict, ids).await?;
        return Ok(None);
    };
    let mut target = pinned.clone();
    let mut is_after_compression = false;
    if row.is_on("ended_at").await? {
        let AnyText(reason) = row.field("end_reason").await?;
        let session = shown(&pinned);
        if ENDED_BY_PERSON.contains(&&*reason) {
            tracing::warn!(
                "Async-delegation completion pinned to user-closed session {session} (end_reason='{reason}'); \
                 dropping injection instead of resurrecting it (#55578 fail-closed)."
            );
            return Ok(None);
        }
        if reason != "compression" {
            // The session ended because nobody wrote, so the chat is still the right one.
            let reason = if reason.is_empty() { "idle" } else { &reason };
            tracing::info!(
                "Async-delegation completion pinned to {reason}-ended session {session}; retargeting to the chat's \
                 current session {}.",
                shown(&now)
            );
            return Ok(Some(entry));
        }
        is_after_compression = true;
        let store = store.part("aio").await?;
        let next = "_resolve_compression_lineage_target";
        let next = this.part_of(next, (store, &entry, &pinned)).await?;
        let verdict: String = next.value(0).await?;
        target = next.value(1).await?;
        if verdict != DELIVER || target.is_null() {
            try_later(this, &verdict, ids).await?;
            return Ok(None);
        }
    }
    let now: Value = entry.field("session_id").await?;
    if target == now {
        return Ok(Some(entry));
    }
    let chat = shown(&key);
    if !this.says("_is_session_run_current", (&key, turn)).await? {
        tracing::warn!(
            "Async-delegation completion for routing key {chat} was invalidated while resolving pinned session {}; \
             leaving the route on {} and dropping injection.",
            shown(&pinned),
            shown(&now)
        );
        return Ok(None);
    }
    let store = this.part("async_session_store").await?;
    let switched = if is_after_compression {
        let to = (&key, &now, &target);
        store.make("advance_compression_session", to).await?
    } else {
        // A chat with a new session in the meantime wins.
        let expected = json!({"expected_session_id": now});
        let to = (&key, &target);
        store.make_named("switch_session", to, expected).await?
    };
    let target = shown(&target);
    if switched.is_none() {
        tracing::warn!(
            "Async-delegation completion could not bind routing key {chat} to owning session {target} (route moved \
             or unknown); dropping injection."
        );
        return Ok(None);
    }
    tracing::info!(
        "Pinned async-delegation completion to owning session {target} (was {}) for routing key {chat} (#57498)",
        shown(&now)
    );
    Ok(switched)
}

/// Puts the results back in the queue when the proof was not there yet.
async fn try_later(this: &Live<'_>, verdict: &str, ids: &[Value]) -> Result<()> {
    if verdict != RETRY || ids.is_empty() {
        return Ok(());
    }
    let forget = async {
        for id in ids {
            let key = Tuple {
                items: ("async_delegation", id, ""),
            };
            let pop = "_completion_deliveries_delivered.pop";
            this.call::<Value>(pop, (key, Value::Null)).await?;
        }
        Ok(())
    };
    this.hold("_completion_delivery_lock", forget).await?;
    let queue = "terminal_backends.process_registry:process_registry.completion_queue";
    let queue = this.other(queue);
    let again = this.other("agent.subagents.background:requeue_admitted_completion");
    let asyncio = this.other("gateway.run_notifications_ownership:asyncio");
    for id in ids {
        let name = shown(id);
        let work = asyncio.call::<Value>("to_thread", (&again, id, &queue));
        let is_back = if let Ok(is_back) = caught(work.await)? {
            is_true(&is_back)
        } else {
            tracing::debug!("Could not requeue admitted completion {name}");
            false
        };
        let what = if is_back {
            "offered again"
        } else {
            "not offered again (result remains queryable)"
        };
        tracing::warn!(
            "Async-delegation completion {name}: owner not confirmed after admission; {what}."
        );
    }
    Ok(())
}
