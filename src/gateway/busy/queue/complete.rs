//! What the viewers of a chat see at the end of a turn, and the write of that end into the database.

use serde_json::{Map, Value, json};

use super::{
    Claim, ids,
    unattended::{INTERRUPTED, is_unattended},
};
use crate::gateway::{
    busy::{Step, made, values},
    delivery::{caught, filters::is_silent_turn, objects::shown},
    python::{str_of, strip},
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Dict, Object, Tuple, is_true},
    },
};

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    plain!(
        "gateway.session_settlement_recovery:_local_viewer_streamed_final",
        &[],
        |call, response: Value, captured_result: Dict| {
            json!(streamed_text(&response, &captured_result.0))
        }
    ),
    flow!(
        "gateway.session_settlement_recovery:completion_payload",
        |call, response: Value| async {
            let settled = Live::argument(call, "settled");
            let outcome = settled.call("__getitem__", ["outcome"]).await?;
            let ended = Ended::of(Live::optional(call, "captured")).await?;
            ended
                .payload(&Live::argument(call, "row"), &outcome, response)
                .await
        }
    )
    .keeps(&["row", "settled", "captured"]),
    flow!(
        "gateway.session_settlement_recovery:_publish_completion",
        |call, response: Value, unsaved: Value| async {
            let outcome = Live::argument(call, "settled");
            let outcome = outcome.call("__getitem__", ["outcome"]).await?;
            let unsaved = unsaved.as_str().filter(|text| !text.is_empty());
            let captured = Live::optional(call, "captured");
            let claim = Claim::of(call);
            let mut end = claim.end(&outcome, &response, captured, unsaved).await?;
            for name in ["text", "content"] {
                // A refusal is a text with a reason, and Python keeps both.
                if end.get(name) == Some(&response) {
                    end.insert(name.to_owned(), json!(Object::argument("response")));
                }
            }
            claim.send(end).await
        }
    )
    .keeps(&["row", "settled", "captured"]),
    flow!(
        "gateway.session_settlement_recovery:owner_stop_notice",
        |call, outcome: Value| async {
            let captured = Live::optional(call, "captured");
            let row: Option<Dict> = call.get("row").unwrap_or_default();
            let row = row.map(|row| row.0);
            stop_notice(captured.as_ref(), &outcome, row.as_ref()).await
        }
    )
    .keeps(&["captured"]),
    flow!(
        "gateway.session_settlement_recovery:gateway_refusal_boundary",
        |call, outcome: Value| async {
            let captured = Live::optional(call, "captured");
            let refused = refused_by_gateway(captured.as_ref(), &outcome).await?;
            Ok(refused.map(|items| Tuple { items }))
        }
    )
    .keeps(&["captured"]),
    flow!(
        "gateway.session_settlement_recovery:_transfers",
        |call| async {
            let live = Live::optional(call, "live");
            let owner = Live::argument(call, "authority");
            handed(&owner, live.as_ref(), &Live::argument(call, "row")).await
        }
    )
    .keeps(&["row"]),
    flow!(
        "gateway.session_settlement_recovery:_mark_unknown",
        |call| async {
            let owner = Live::argument(call, "authority");
            let row = Live::argument(call, "row");
            let [session, id, run]: [Value; 3] =
                values(&row, &["target_session_id", "admission_id", "generation"]).await?;
            // The text that went into the turn never runs again. A text that the turn did not get goes back to the queue.
            let live = owner.make("sessions.get", [session]).await?;
            let transfers = handed(&owner, live.as_ref(), &row).await?;
            let named = json!({
                "epoch": owner.field::<Value>("epoch").await?, "admission_id": id,
                "generation": run, "transfers": transfers,
            });
            let store = crate::gateway::busy::storage(&owner).await?;
            store.make_named("admissions.mark_unknown", (), named).await
        }
    )
    .keeps(&["row"]),
    flow!(
        "gateway.session_settlement_recovery:commit_and_publish",
        |call| async { Turn::of(call).commit().await }
    )
    .keeps(&["row", "captured", "settlement"]),
    flow!(
        "gateway.session_settlement_recovery:publish_terminal",
        |call, response: Value, shown: Value| async {
            let settled = Live::argument(call, "settled");
            let outcome = settled.call("__getitem__", ["outcome"]).await?;
            let captured = Live::optional(call, "captured");
            publish_end(call, &outcome, response, captured, is_true(&shown)).await
        }
    )
    .keeps(&["row", "settled", "captured"]),
];

/// The text of an answer that the chat app does not get again, because the viewers read it while it was written.
fn streamed_text<'a>(response: &Value, result: &'a Map<String, Value>) -> Option<&'a str> {
    let is_muted = result.get("_notification_reply_muted").is_some_and(is_true);
    let is_silent = result.get("silenced") == Some(&Value::Bool(true));
    if !response.is_null() || is_muted || is_silent {
        return None;
    }
    let text = result.get("final_response")?;
    let is_empty = text.as_str()?.is_empty() || is_silent_turn(&json!(result), text);
    text.as_str().filter(|_| !is_empty)
}

/// Whether the value is a dictionary of Python.
fn is_dictionary(value: &Value) -> bool {
    value.as_object().is_some_and(|content| {
        let first = content.keys().next();
        first.is_none_or(|name| name == "$map" || !name.starts_with('$'))
    })
}

/// The fields of a result that the end of a turn needs. The messages of the turn are large, and they stay in Python.
const FIELDS: &[&str] = &[
    "silenced",
    "error_surface",
    "provider",
    "model",
    "local_viewer",
    "response_previewed",
    "response_transformed",
    "warning",
    "unsaved",
    "billing_block",
    "failure_reason",
    "last_reasoning",
    "response_reused",
    "persisted_turn",
    "_notification_reply_muted",
    "final_response",
    "failed",
    "turn_exit_reason",
];

/// The result of a turn as the gateway saw it.
struct Ended<'a> {
    captured: Option<Live<'a>>,
    result: Option<Live<'a>>,
    known: Map<String, Value>,
}

impl<'a> Ended<'a> {
    async fn of(captured: Option<Live<'a>>) -> Step<Self> {
        let result = result_of(captured.as_ref()).await?;
        let mut known = Map::new();
        if let Some(result) = &result {
            let found: Vec<Value> = values(result, FIELDS).await?;
            let found = FIELDS.iter().zip(found);
            known = found
                .filter(|(_, value)| !value.is_null())
                .map(|(name, value)| ((*name).to_owned(), value))
                .collect();
        }
        Ok(Self {
            captured,
            result,
            known,
        })
    }

    fn text(&self, name: &str) -> Option<&str> {
        self.known.get(name)?.as_str()
    }

    fn full_text(&self, name: &str) -> Option<&str> {
        self.text(name).filter(|text| !text.is_empty())
    }

    fn is_on(&self, name: &str) -> bool {
        self.known.get(name).is_some_and(is_true)
    }

    fn dictionary(&self, name: &str) -> Option<&Value> {
        self.known.get(name).filter(|value| is_dictionary(value))
    }

    /// The card for an error. The gateway can have its own, and else it is the one that the terminal program shows.
    async fn card(&self, near: &Live<'_>, has_failed: bool) -> Step<Option<Value>> {
        if let Some(card) = self.dictionary("error_surface") {
            return Ok(Some(card.clone()));
        }
        if !has_failed {
            return Ok(None);
        }
        let name = |name| {
            let name = self.known.get(name).filter(|name| is_true(name));
            name.map_or_default(str_of)
        };
        let named = json!({"provider": name("provider"), "model": name("model")});
        let empty = json!({});
        let build = near.other("agent.error_surface:build_error_surface_from_result");
        let card: Value = match &self.result {
            Some(result) => build.call_named("", [result], named).await?,
            None => build.call_named("", [empty], named).await?,
        };
        Ok(Some(card).filter(is_dictionary))
    }

    /// The content of `message.complete`.
    async fn payload(
        &self,
        row: &Live<'_>,
        outcome: &Value,
        response: Value,
    ) -> Step<Map<String, Value>> {
        let keys = ["admission_id", "submission_ids", "request_id"];
        let [id, sent, request]: [Value; 3] = values(row, &keys).await?;
        let is_stopped = outcome == "interrupted";
        let status = match outcome.as_str() {
            Some("completed") => "complete",
            Some("interrupted") => "interrupted",
            _ => "error",
        };
        let mut end = Map::new();
        let mut add = |name: &str, value: Value| end.insert(name.to_owned(), value);
        // The words of the interface: a Stop is `cancelled` for a client.
        let shown_outcome = if is_stopped {
            "cancelled".into()
        } else {
            outcome.clone()
        };
        let mut text = if self.known.get("silenced") == Some(&Value::Bool(true)) {
            "".into()
        } else {
            response.clone()
        };
        let is_local = self.is_on("local_viewer");
        if is_local && let Some(streamed) = streamed_text(&response, &self.known) {
            text = streamed.into();
        }
        let has_text = is_true(&text);
        add("text", text.clone());
        add("content", text);
        add("admission_id", id);
        add("outcome", shown_outcome);
        add("status", status.into());
        if let Some(card) = self.card(row, status == "error").await? {
            add("error_surface", card);
        }
        if is_local {
            for name in ["response_previewed", "response_transformed"] {
                if self.is_on(name) {
                    add(name, true.into());
                }
            }
            if let Some(warning) = self.full_text("warning") {
                add("warning", warning.into());
            }
            if let Some(text) = self.text("unsaved") {
                add("unsaved", text.into());
            }
            if let Some(block) = self.dictionary("billing_block") {
                add("billing", block.clone());
            }
            if let Some(reason) = self.full_text("failure_reason") {
                add("failure_reason", reason.into());
            }
            let thoughts = self.text("last_reasoning").map(strip);
            if let Some(thoughts) = thoughts.filter(|text| !text.is_empty()) {
                add("reasoning", thoughts.into());
            }
        }
        // The turn gives an answer again that the viewer has already.
        if has_text && self.is_on("response_reused") {
            add("response_reused", true.into());
        }
        if let Some(captured) = &self.captured {
            let usage: Value = captured.call("get", ["session_usage"]).await?;
            if is_dictionary(&usage) {
                let shown = "gateway.session_usage:tui_usage";
                add("usage", captured.function(shown, [usage]).await?);
            }
        }
        if let Some(saved) = self.dictionary("persisted_turn") {
            // With these a viewer knows which saved rows it shows already.
            let mut saved = saved.as_object().cloned().unwrap_or_default();
            let first = items_of(&sent).first().cloned();
            saved.insert("submission_id".to_owned(), first.unwrap_or(request));
            add("persisted_turn", saved.into());
        }
        Ok(end)
    }
}

/// The things in a list or a tuple of Python. A null has none.
pub(super) fn items_of(value: &Value) -> &[Value] {
    let items = value.get("$tuple").unwrap_or(value);
    items.as_array().map_or(&[], Vec::as_slice)
}

/// `(captured or {}).get('result')`.
pub(super) async fn result_of<'a>(captured: Option<&Live<'a>>) -> Step<Option<Live<'a>>> {
    match captured {
        Some(captured) => captured.make("get", ["result"]).await,
        None => Ok(None),
    }
}

const RESTART: &str = "gateway.run:_INTERRUPT_REASON_GATEWAY_RESTART";
const SHUTDOWN: &str = "gateway.run:_INTERRUPT_REASON_GATEWAY_SHUTDOWN";

/// The text for a turn that ended because the gateway stopped. The turn itself has the cause, so a Stop of a person
/// stays a Stop of a person also when the gateway stops a moment later.
pub(super) async fn stop_notice(
    captured: Option<&Live<'_>>,
    outcome: &Value,
    row: Option<&Map<String, Value>>,
) -> Step<Option<Value>> {
    if outcome != "interrupted" {
        return Ok(None);
    }
    let Some(result) = result_of(captured).await? else {
        return Ok(None);
    };
    let cause: Value = result.call("get", ["interrupt_message"]).await?;
    if !cause.is_string() {
        return Ok(None);
    }
    let notice = "gateway.session_settlement_recovery:RESTART_INTERRUPT_NOTICE";
    let other = "gateway.session_settlement_recovery:SHUTDOWN_INTERRUPT_NOTICE";
    for (reason, notice) in [(RESTART, notice), (SHUTDOWN, other)] {
        if result.other(reason).field::<Value>("").await? == cause {
            // Nobody can send the message of a program again.
            let is_unattended = row.is_some_and(is_unattended);
            let notice = if is_unattended { INTERRUPTED } else { notice };
            return result.other(notice).field("").await;
        }
    }
    Ok(None)
}

/// The text and the card for a turn that the gateway itself refused.
pub(super) async fn refused_by_gateway(
    captured: Option<&Live<'_>>,
    outcome: &Value,
) -> Step<Option<(Value, Value)>> {
    if outcome != "failed" {
        return Ok(None);
    }
    let Some(result) = result_of(captured).await? else {
        return Ok(None);
    };
    let [card, error]: [Value; 2] = values(&result, &["error_surface", "error"]).await?;
    let has_text = error.as_str().is_some_and(|error| !error.is_empty());
    if !is_dictionary(&card) || !has_text {
        return Ok(None);
    }
    let details = json!({"error": error, "error_surface": card});
    Ok(Some((error, details)))
}

/// The texts that went into this turn while it ran, with a mark for those that the agent got.
async fn handed<'a>(
    owner: &Live<'a>,
    live: Option<&Live<'_>>,
    row: &Live<'_>,
) -> Step<Option<Live<'a>>> {
    let Some(live) = live else {
        return Ok(None);
    };
    let [session, run]: [Value; 2] = values(row, &["target_session_id", "generation"]).await?;
    let transfers = owner.other("gateway.session_queued_controls:steer_transfers");
    let work = transfers.make("", (owner, session, run));
    live.hold("event_stream.lock", work).await
}

impl<'a> Claim<'a> {
    /// Tells the viewers that the turn ended. The caller has the lock of the event stream, and nothing here writes to
    /// the database. `unsaved` is the text for an answer that is not saved because the disk is full.
    pub(super) async fn publish(
        &self,
        outcome: &Value,
        response: Value,
        captured: Option<Live<'a>>,
        unsaved: Option<&str>,
    ) -> Step<()> {
        let end = self.end(outcome, &response, captured, unsaved).await?;
        self.send(end).await
    }

    async fn send(&self, end: Map<String, Value>) -> Step<()> {
        let session: Value = self.near.field("session_id").await?;
        self.live.call("event_stream.publish", (session, end)).await
    }

    /// Closes the open questions of the turn, and gives the content of its last event.
    async fn end(
        &self,
        outcome: &Value,
        response: &Value,
        captured: Option<Live<'a>>,
        unsaved: Option<&str>,
    ) -> Step<Map<String, Value>> {
        let session: Value = self.near.field("session_id").await?;
        let clean = self
            .live
            .call::<Value>("controls.snapshot", (&session, Value::Null));
        if caught(clean.await)?.is_err() {
            let id = self.id().await?;
            tracing::error!("Terminal control cleanup failed for admission {id}");
        }
        let ended = Ended::of(captured).await?;
        let mut end = ended.payload(&self.row, outcome, response.clone()).await?;
        if let Some(unsaved) = unsaved {
            end.insert("warning".to_owned(), unsaved.into());
            end.insert("failure_reason".to_owned(), "disk_full".into());
        }
        if outcome == "interrupted" && !end.get("warning").is_some_and(is_true) {
            let row: Dict = self.row.field("").await?;
            let notice = stop_notice(ended.captured.as_ref(), outcome, Some(&row.0)).await?;
            if let Some(notice) = notice.filter(is_true) {
                end.insert("warning".to_owned(), notice);
            }
        }
        Ok(end)
    }

    pub(super) async fn id(&self) -> Step<String> {
        let id: Value = self.row.call("__getitem__", ["admission_id"]).await?;
        Ok(shown(&id))
    }
}

/// A turn that ran, with its answer.
pub(super) struct Turn<'a> {
    pub(super) claim: Claim<'a>,
    pub(super) response: Value,
    pub(super) outcome: Value,
    pub(super) captured: Option<Live<'a>>,
    /// What the tries to save it have done: a dictionary with `prepared`, `settled`, `response` and `shown`.
    pub(super) settlement: Live<'a>,
}

impl<'a> Turn<'a> {
    pub(super) fn of(call: &'a Call) -> Self {
        Self {
            claim: Claim::of(call),
            response: call.get("response").unwrap_or_default(),
            outcome: call.get("outcome").unwrap_or_default(),
            captured: Live::optional(call, "captured"),
            settlement: Live::argument(call, "settlement"),
        }
    }

    /// Saves the turn, and then tells the viewers. The write runs without the lock of the event stream, because another
    /// process can keep the database for a long time. Until the viewers know of the end, `live.settling` makes the
    /// readers see a turn that still runs.
    async fn commit(&self) -> Step<()> {
        let Claim {
            owner, live, row, ..
        } = &self.claim;
        let known = self.settlement.make("get", ["prepared"]).await?;
        let prepared = match known {
            Some(prepared) if prepared.is_true().await? => prepared,
            _ => {
                let prepare = owner.other("gateway.session_results:prepare_result");
                let known = (row, &self.response, &self.outcome, &self.captured);
                prepare.part_of("", known).await?
            }
        };
        self.settlement.put("", "prepared", &prepared).await?;
        let rows = self.claim.rows().await?;
        let ids = ids(row).await?;
        let settling: Vec<_> = rows.iter().map(|(id, row)| (id, row)).collect();
        let mark = live.call::<()>("settling.update", [settling]);
        live.hold("event_stream.lock", mark).await?;
        let transfers = handed(owner, Some(live), row).await?;
        let result = self.finish(&prepared, transfers, &ids).await;
        if result.is_err() {
            let clear = async {
                for id in &ids {
                    live.call::<Value>("settling.pop", (id, Value::Null))
                        .await?;
                }
                Ok(())
            };
            live.hold("event_stream.lock", clear).await?;
        }
        result
    }

    async fn finish(
        &self,
        prepared: &Live<'a>,
        transfers: Option<Live<'a>>,
        ids: &[Value],
    ) -> Step<()> {
        let Claim {
            owner, live, row, ..
        } = &self.claim;
        let store = crate::gateway::busy::storage(owner).await?;
        let named = json!({
            "epoch": owner.field::<Value>("epoch").await?, "row": row, "response": self.response,
            "outcome": self.outcome, "result": self.captured, "prepared": prepared,
            "transfers": transfers,
        });
        let finish = owner.other("gateway.session_results:finish_result");
        let done = finish.part_of_named("", [store], named).await?;
        let settled = done.item(0).await?;
        let response: Value = done.value(1).await?;
        self.settlement.put("", "settled", &settled).await?;
        self.settlement.put("", "response", &response).await?;
        let publish = async {
            for id in ids {
                live.call::<Value>("settling.pop", (id, Value::Null))
                    .await?;
                // From here on the saved rows answer the readers.
                live.call::<Value>("shown.pop", (id, Value::Null)).await?;
            }
            // With a full disk the viewers saw the end already.
            let shown: Value = self.settlement.call("get", ["shown"]).await?;
            if !is_true(&shown) {
                let settled = settled.ok_or_else(no_row)?;
                let outcome = settled.call("__getitem__", ["outcome"]).await?;
                self.claim
                    .publish(&outcome, response, self.captured.clone(), None)
                    .await?;
            }
            Ok(())
        };
        live.hold("event_stream.lock", publish).await
    }
}

/// Python gives this error for a row that is not there.
pub(super) fn no_row() -> HermesError {
    HermesError::new(
        "builtins:TypeError",
        "'NoneType' object is not subscriptable",
    )
}

/// Tells the viewers of an end that is saved, and then that the chat waits for the next message.
async fn publish_end(
    call: &Call,
    outcome: &Value,
    response: Value,
    captured: Option<Live<'_>>,
    is_shown: bool,
) -> Step<()> {
    let (owner, near) = (
        Live::argument(call, "authority"),
        Live::argument(call, "ref"),
    );
    let session: Value = near.field("session_id").await?;
    let live = owner.part_of("sessions.__getitem__", [session]).await?;
    let claim = Claim {
        owner,
        live,
        near,
        row: Live::argument(call, "row"),
    };
    let publish = async {
        if is_shown {
            Ok(())
        } else {
            claim.publish(outcome, response, captured, None).await
        }
    };
    claim.live.hold("event_stream.lock", publish).await?;
    claim.owner.call("_publish_pending", [&claim.near]).await
}

/// The Hermes module of the end of a turn.
pub(super) const MODULE: &str = "gateway.session_settlement_recovery";

/// The work of `asyncio.to_thread(function, *args)`, that Python does when it gets this value.
pub(super) fn in_a_thread(function: &str, args: &[Value]) -> Value {
    let mut all = vec![json!(Object::name(function))];
    all.extend_from_slice(args);
    made(&format!("{MODULE}:asyncio.to_thread"), &all)
}
