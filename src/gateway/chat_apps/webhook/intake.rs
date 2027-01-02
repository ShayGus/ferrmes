//! The way of a signed request into the queue of its chat. A request that comes again starts nothing.

use std::sync::Arc;

use ferrmes_channels::{Admission, MessageEvent, RawMessage, Recipient, WebhookDelivery};
use ferrmes_plugins::{PostAdmissionResult, PreDispatchResult};
use ferrmes_storage::{AdmissionIntent, AdmissionRow, NewAdmission};
use ferrmes_tools::json_fmt::{compact_ascii_json, sorted_ascii_json};
use ferrmes_types::Json;
use serde_json::{Map, Value, json};
use sha2::{Digest as _, Sha256};

use super::{
    super::{
        chats::{self, Place},
        live::Moment,
        pairing::hex,
        port::Port,
        queue::{self, CONFLICT},
        runner::Bot,
        turn::Turns,
    },
    end_chat,
};
use crate::gateway::{Gateway, plugin_hooks, storage::StorageError};

const ENVELOPE: &str = "native_text_v1";
/// Each message that this version of Hermes saves for a webhook has it. Older ones have their key from a header that no
/// signature covers.
const MARK: &str = "webhook_identity";
/// The time of each message, because a request that comes again must be equal to the first one.
const NO_TIME: &str = "1970-01-01T00:00:00+00:00";

/// Saves a delivery and starts its turn (`admit_producer`). The error is the reason of a refusal, in the words of Hermes.
pub(super) async fn admit(
    gateway: &Arc<Gateway>,
    bot: &Arc<Bot>,
    port: &Port,
    input: WebhookDelivery,
) -> Result<Admission, String> {
    bot.desk.wait_ready().await;
    if gateway.drain.is_cancelled() {
        // At its end, Hermes takes the connection away from the requests first.
        return Err(queue::NOT_FOUND.to_owned());
    }
    // The listener of a new connection opens before the gateway has it.
    let channel = bot.channel().ok_or("profile_mismatch")?;
    let destination = input.snapshot_destination(port)?;
    let now = bot.live.now();
    let mut event = input.event;
    let place = Place::of(gateway, &now, &event.source, false);
    let provenance = queue::provenance(gateway, &channel, &event.source)?;
    let mut envelope = queue::native_envelope(&place.route, &event, &[], Some(provenance));
    envelope.insert("timestamp".to_owned(), NO_TIME.into());
    envelope.insert("webhook_delivery".to_owned(), destination);
    envelope.insert("webhook_route".to_owned(), input.route_digest?.into());
    envelope.insert(MARK.to_owned(), 1.into());
    let mut payload = json!({"text": event.text, ENVELOPE: envelope});
    let principal = queue::principal_id(&event.source);

    let deliveries = &bot.desk.deliveries;
    let _turn = deliveries.turn.lock().await;
    if is_known(gateway, &now, &event, input.previous, &payload).await? {
        return Ok(Admission::Duplicate);
    }
    if gateway.drain.is_cancelled() || gateway.ownership.is_draining() {
        return Err("runtime_draining".to_owned());
    }

    let home = gateway.home.path();
    if plugin_hooks::has_hook(home, "pre_gateway_dispatch") {
        match plugin_hooks::pre_gateway_dispatch(gateway, &event).await {
            PreDispatchResult::Skip(_) => return Ok(Admission::Accepted),
            PreDispatchResult::Rewrite(new_text) => {
                let raw = match &event.raw {
                    RawMessage::Json(raw) => Some(raw),
                    _ => None,
                };
                let hash = fingerprint(&payload, raw);
                event.text.clone_from(&new_text);
                payload["text"] = Value::String(new_text.clone());
                payload[ENVELOPE]["event"]["text"] = Value::String(new_text);
                payload[ENVELOPE]["ingress_sha256"] = Value::String(hash);
            }
            PreDispatchResult::Allow => {}
        }
    }
    if plugin_hooks::has_hook(home, "post_gateway_admission")
        && let PostAdmissionResult::Handled(reply) =
            plugin_hooks::post_gateway_admission(home, &place.route, &event).await
    {
        if let Some(reply) = reply {
            let to = Recipient {
                chat_id: event.source.chat_id.clone(),
                ..Recipient::default()
            };
            drop(channel.send(&to, &reply).await);
        }
        return Ok(Admission::Accepted);
    }

    let (chat, _) = chats::route(gateway, &place, &event.source)
        .await
        .map_err(|problem| match problem {
            chats::ChatError::Storage(problem) => refusal(&problem),
            problem => format!("storage_unavailable: {problem}"),
        })?;
    let owner = gateway
        .storage
        .read(move |reader| reader.logical_owner(&chat))
        .await
        .map_err(|problem| refusal(&problem))?;
    let epoch = gateway.identity.epoch.into();
    let request = queue::request_id(&event);
    let (session, payload) = (owner.clone(), Json::from(payload));
    let admitted = gateway.storage.write(move |store| {
        Ok(store.admit_session_input(NewAdmission {
            epoch,
            principal_id: &principal,
            session_id: &session,
            request_id: &request,
            payload: &payload,
            intent: AdmissionIntent::Queue,
            api: None,
        }))
    });
    let (row, _) = admitted
        .await
        .map_err(|problem| refusal(&problem))?
        .map_err(|refusal| refusal.to_string())?;
    deliveries.wait_for(row.admission_id);

    let talk = bot.desk.talks.of(&place.route);
    if let Some(run) = talk.wake_or_begin_drain() {
        let turns = Turns {
            gateway: Arc::clone(gateway),
            bot: Arc::clone(bot),
            place,
            talk,
        };
        bot.desk.spawn(turns.drain(channel, run, owner));
    }
    Ok(Admission::Accepted)
}

/// Whether the delivery came before, also to an older version of Hermes. Its chat ends then, if it can.
async fn is_known(
    gateway: &Gateway,
    now: &Moment,
    event: &MessageEvent,
    previous: Option<(String, String)>,
    payload: &Value,
) -> Result<bool, String> {
    let raw = match &event.raw {
        RawMessage::Json(raw) => Some(raw),
        _ => None,
    };
    let principal = queue::principal_id(&event.source);
    let known = match &*event.message_id {
        "" => Vec::new(),
        id => saved(gateway, &principal, id).await?,
    };
    let mut known = known.into_iter();
    if let Some(row) = known.next() {
        if known.next().is_some() || !is_same(&row, payload.clone(), raw) {
            return Err(CONFLICT.to_owned());
        }
        end_chat(gateway, row)
            .await
            .map_err(|problem| refusal(&problem))?;
        return Ok(true);
    }
    let Some((chat, id)) = previous else {
        return Ok(false);
    };
    let mut source = event.source.clone();
    source.chat_id = chat;
    let mut older = saved(gateway, &queue::principal_id(&source), &id).await?;
    let Some(row) = older.pop().filter(|_| older.is_empty()) else {
        return Ok(false);
    };
    let Some(retained) = envelope_of(&row).filter(|envelope| !envelope.contains_key(MARK)) else {
        return Ok(false);
    };
    let mut keyed = payload.clone();
    keyed[ENVELOPE]["source"]["chat_id"] = retained["source"]["chat_id"].clone();
    keyed[ENVELOPE]["event"]["message_id"] = retained["event"]["message_id"].clone();
    keyed[ENVELOPE]["route"] = Place::of(gateway, now, &source, false).route.into();
    let is_it = is_same(&row, keyed, raw);
    if is_it {
        end_chat(gateway, row)
            .await
            .map_err(|problem| refusal(&problem))?;
    }
    Ok(is_it)
}

async fn saved(
    gateway: &Gateway,
    principal: &str,
    request: &str,
) -> Result<Vec<AdmissionRow>, String> {
    let (principal, request) = (principal.to_owned(), request.to_owned());
    let storage = &gateway.storage;
    let rows = storage.read(move |reader| reader.admissions_of_request(&principal, &request));
    rows.await.map_err(|problem| refusal(&problem))
}

fn refusal(problem: &StorageError) -> String {
    format!("storage_unavailable: {}", problem.log_message())
}

fn envelope_of(row: &AdmissionRow) -> Option<Map<String, Value>> {
    let payload = serde_json::from_str::<Value>(row.payload.as_str()).ok()?;
    payload.get(ENVELOPE)?.as_object().cloned()
}

/// Whether the saved `row` is this delivery. What an older version did not save yet does not count (`_same_delivery`).
pub(super) fn is_same(row: &AdmissionRow, mut payload: Value, raw: Option<&Value>) -> bool {
    let Ok(retained) = serde_json::from_str::<Value>(row.payload.as_str()) else {
        return false;
    };
    let (Some(older), Some(envelope)) = (
        retained[ENVELOPE].as_object(),
        payload.get_mut(ENVELOPE).and_then(Value::as_object_mut),
    ) else {
        return false;
    };
    if !older.contains_key(MARK) {
        envelope.remove(MARK);
    }
    // A plugin of Hermes changed the delivery before it was saved, so only the hash tells what came.
    let hash = older.get("ingress_sha256");
    if hash.is_none()
        && !older.contains_key("webhook_delivery")
        && !older.contains_key("webhook_route")
    {
        envelope.remove("webhook_delivery");
        envelope.remove("webhook_route");
        if !older.contains_key("provenance") {
            envelope.remove("provenance");
        }
    }
    let is_it = |payload: &Value| match hash {
        Some(hash) => *hash == fingerprint(payload, raw),
        None => retained == *payload,
    };
    is_it(&payload) || {
        // An older version saved that the message may give commands.
        payload[ENVELOPE]["event"]["allow_gateway_control"] = true.into();
        is_it(&payload)
    }
}

/// `ingress_fingerprint` in `gateway/session_ingress_media.py`, for a message without files.
fn fingerprint(payload: &Value, raw: Option<&Value>) -> String {
    let received = raw.map_or_else(
        || payload.clone(),
        |raw| json!({"payload": payload, "raw_message": raw}),
    );
    let text = compact_ascii_json(&sorted_ascii_json(&Json::from(received)));
    hex(&Sha256::digest(text))
}
