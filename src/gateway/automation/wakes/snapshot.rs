//! The row in the database for a message of the gateway. The same message always gives the same row.

use serde_json::{Value, json};

use super::{
    super::tools::refusal,
    cards,
    route::{self, entry_for, is_app_of, is_detached},
};
use crate::gateway::{
    access::{ask::Done, dictionary::Dictionary},
    python::str_of,
    rules::{
        Rule,
        live::Live,
        macros::flow,
        values::{Object, Tuple, is_true, is_word, members},
    },
    turn::tools::attributes,
};

const LOCAL_ROW: &str = "gateway.session_automation:snapshot_local_automation";
const LOCAL_PLACE: &str = "gateway.session_automation:_local_automation_owner";
const OWN: &[&str] = &["authority", "adapter", "event", "entry"];
/// The time of a message of the gateway. The real time changes when it comes again, and then the row would be another
/// one.
const NO_TIME: &str = "1970-01-01T00:00:00+00:00";
/// What a part of the gateway can say about its message. Some of it only helps to find errors, and the row does not
/// have it.
const KNOWN: [&str; 15] = [
    "gateway_session_key",
    "gateway_session_id",
    "automation_identities",
    "turn_author",
    "notification_origin",
    "original_trigger_message_id",
    "notification_category",
    "display_kind",
    "display_text",
    "gateway_proven_session_id",
    "gateway_completion_ids",
    "heartbeat_tick",
    "completion_wakes_parent",
    "completion_resumes_parent",
    "requester_user_id",
];

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_automation:snapshot_automation",
        |call, identity: Value| async {
            let owner = Live::argument(call, "authority");
            snapshot(&owner, &Live::argument(call, "event"), identity).await
        }
    )
    .keeps(OWN),
    flow!(LOCAL_ROW, |call, identity: Value| async {
        let owner = Live::argument(call, "authority");
        let entry = Live::argument(call, "entry");
        let row = local(&owner, &Live::argument(call, "event"), identity, &entry).await?;
        Ok(Tuple {
            items: (row, entry),
        })
    })
    .keeps(OWN),
];

/// Whether the event is a plain text that the gateway made.
async fn is_plain(event: &Live<'_>, identity: &Value, data: &Dictionary) -> Done<bool> {
    let names = [
        "internal",
        "message_type",
        "text",
        "media_urls",
        "prompt_response",
    ];
    let [is_internal, kind, text, files, answer] = attributes(event, names).await?;
    let app: Value = event.field("source.platform").await?;
    let is_known = |key: &Value| {
        let key = key.as_str().unwrap_or_default();
        KNOWN.contains(&key) || key == "plugin_card"
    };
    Ok(is_true(&is_internal)
        && is_word(&kind, "text")
        && text.is_string()
        && is_true(identity)
        && !is_true(&files)
        && !is_true(&answer)
        && !is_word(&app, "api_server")
        && data.0.iter().all(|(key, _)| is_known(key))
        && !event.says("is_command", ()).await?)
}

/// The parts of a row that both kinds of chats have.
async fn add_more(event: &Live<'_>, data: &Dictionary, row: &mut Dictionary) -> Done<()> {
    if let Some(all) = data.some("automation_identities").and_then(members) {
        let mut all: Vec<String> = all.iter().map(str_of).collect();
        all.sort_unstable();
        all.dedup();
        row.put("identities", all);
    }
    let [beat] = attributes(event, ["_heartbeat_session_id"]).await?;
    if is_true(&beat) {
        row.put("heartbeat", beat);
    }
    Ok(())
}

async fn snapshot<'a>(
    owner: &Live<'a>,
    event: &Live<'a>,
    identity: Value,
) -> Done<Tuple<(Value, Live<'a>)>> {
    let data: Dictionary = event.field("metadata").await?;
    if !is_plain(event, &identity, &data).await? {
        return Err(refusal("invalid_params"));
    }
    let shown = cards::all(event, &data).await?;
    let run = owner.part("runner").await?;
    let entry = entry_for(&run, event, owner).await?;
    let source = event.part("source").await?;
    let app: Value = source.field("platform").await?;
    if is_word(&app, "local") || is_detached(&source).await? {
        let args = (owner, Object::argument("adapter"), event, identity, &entry);
        return Ok(Tuple {
            items: owner
                .other(LOCAL_ROW)
                .call::<Tuple<(Value, Value)>>("", args)
                .await
                .map(|row| (row.items.0, entry))?,
        });
    }
    let [chat, key] = attributes(&entry, ["session_id", "session_key"]).await?;
    let chat: Value = owner.call("logical_owner", [chat]).await?;
    let asker = data.value("requester_user_id");
    let Some(proof) = route::proof(owner, &entry, &asker).await? else {
        return Err(refusal("not_found"));
    };
    let text: Value = event.field("text").await?;
    let proof = Dictionary::or_empty(Some(&proof));
    // The app checks the proof again. The files of the old message are gone, and it does not need them.
    let mut known = proof.clone();
    known.take("media");
    let known = json!({"text": text, "native_text_v1": known});
    let old = owner
        .other(route::NATIVE)
        .part_of("", (known, &run))
        .await?;
    let place = old.child("source").await?;
    let now: Value = run
        .call("session_store._generate_session_key", [&place])
        .await?;
    let app = event.given("adapter");
    if now != key || !is_app_of(&run, Some(&app), place.as_ref()).await? {
        return Err(refusal("admission_conflict"));
    }
    let mut from = proof.value("provenance");
    let mut place = proof.part("source");
    // The answer must not point at the old message of the person.
    place.take("message_id");
    if Dictionary::or_empty(Some(&from)).has("relay") {
        // The seal of the relay is about this place, so it needs a new one.
        let seal = "gateway.session_ingress_context:reseal_relay";
        from = owner.function(seal, (app, &place, from)).await?;
    }
    let mut job = Dictionary::default();
    job.put("identity", identity.clone());
    job.put("owner", chat);
    job.update(shown);
    let mut more = Dictionary::default();
    add_more(event, &data, &mut more).await?;
    job.update(more);
    let row = json!({
        "text": text,
        "native_text_v1": {
            "source": place,
            "route": key,
            "timestamp": NO_TIME,
            "event": {"message_id": identity},
            "provenance": from,
            "automation": job,
        },
    });
    Ok(Tuple {
        items: (row, entry),
    })
}

/// The row for a chat of the desktop or the terminal.
async fn local(
    owner: &Live<'_>,
    event: &Live<'_>,
    identity: Value,
    entry: &Live<'_>,
) -> Done<Value> {
    let args = (owner, Object::argument("adapter"), event, entry);
    let place = owner.other(LOCAL_PLACE).part_of("", args).await?;
    let chat: Value = place
        .part_of("__getitem__", [0])
        .await?
        .field("session_id")
        .await?;
    let [route, target] = attributes(entry, ["session_key", "session_id"]).await?;
    let mut row = Dictionary::default();
    row.put("identity", identity);
    row.put("owner", chat);
    row.put("route", route);
    row.put("target", target);
    let data: Dictionary = event.field("metadata").await?;
    row.update(cards::all(event, &data).await?);
    // The first one is a failure that the chat must see also when nobody looks. With the second one the chat goes on.
    for (word, name) in [
        ("completion_wakes_parent", "wakes_parent"),
        ("completion_resumes_parent", "resumes_parent"),
    ] {
        match data.named(word) {
            None => {}
            Some(Value::Bool(true)) => row.put(name, true),
            Some(_) => return Err(refusal("invalid_params")),
        }
    }
    let author = data.value("turn_author");
    if !author.is_null() {
        let read = "agent.turn_author:parse_turn_author";
        let author: Value = owner.function(read, [author]).await?;
        if author.is_null() {
            return Err(refusal("invalid_params"));
        }
        row.put("turn_author", author);
    }
    add_more(event, &data, &mut row).await?;
    let text: Value = event.field("text").await?;
    Ok(json!({"text": text, "local_automation_v1": row}))
}
