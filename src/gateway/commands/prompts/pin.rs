//! The texts of the system prompt from the last message of a person. A turn that starts by itself uses the same ones,
//! also after a restart, so that the cache of the model stays good.

use serde_json::{Map, Value, json};

use super::super::step::{Step, new};
use crate::gateway::rules::{HermesError, Rule, live::Live, values::Tuple};

pub(super) const RULES: &[Rule] = &[
    function!("gateway.session_prompt_pin:sanitize_prompt_pin", |call| {
        Ok(json!(clean(&call.get("pin")?)))
    }),
    function!(
        "gateway.session_prompt_pin:SessionPromptPinMixin.set_prompt_pin",
        |call| {
            let store = Live::argument(&call, "self");
            let pin = clean(&call.get("pin")?);
            let (key, chat): (Value, Value) =
                (call.get("session_key")?, call.get("expected_session_id")?);
            set(&store, key, pin, &chat).await
        }
    ),
    function!(PREPARE, |call| {
        let entry = Live::argument(&call, "entry");
        let next = prepare(&entry, &call.get("pin")?, &call.get("chat")?).await;
        next.map(|items| json!(Tuple { items }))
    }),
    function!(PUBLISH, |call| {
        let entry = Live::argument(&call, "current");
        is_set(&entry, call.get("pin")?, &call.get("chat")?).await
    }),
    function!(
        "gateway.session_prompt_pin:SessionPromptPinMixin.get_prompt_pin",
        |call| {
            let store = Live::argument(&call, "self");
            get(
                &store,
                &call.get("session_key")?,
                &call.get("expected_session_id")?,
            )
            .await
        }
    ),
];

const PREPARE: &str =
    "gateway.session_prompt_pin:SessionPromptPinMixin.set_prompt_pin.<locals>._prepare";
const PUBLISH: &str =
    "gateway.session_prompt_pin:SessionPromptPinMixin.set_prompt_pin.<locals>._publish";

type Pin = Map<String, Value>;

/// The pin with only its known fields. A pin that does not say if it hides private data is of no use.
fn clean(pin: &Value) -> Option<Pin> {
    let of = |name: &str| pin.get(name).cloned().unwrap_or_default();
    let is_text = |name: &str| of(name).is_string();
    let is_text_or_none = |name: &str| of(name).is_null() || is_text(name);
    let is_good = pin.is_object()
        && of("version") == 1
        && of("context_key")
            .as_str()
            .is_some_and(|key| !key.is_empty())
        && is_text("context_prompt")
        && of("redact_pii").is_boolean()
        && is_text_or_none("channel_prompt")
        && is_text_or_none("parent_chat_id");
    let names = [
        "version",
        "context_key",
        "context_prompt",
        "redact_pii",
        "channel_prompt",
        "parent_chat_id",
    ];
    let fields = names.into_iter().map(|name| (name.to_owned(), of(name)));
    is_good.then(|| fields.collect())
}

/// Whether the entry is still the one of the turn. Another chat must not get the texts of the old one.
async fn is_of(entry: &Live<'_>, chat: &Value) -> Step<bool> {
    Ok(chat.is_null() || entry.field::<Value>("session_id").await? == *chat)
}

async fn set(store: &Live<'_>, key: Value, pin: Option<Pin>, chat: &Value) -> Step<Value> {
    let Some(pin) = pin else {
        return Ok(false.into());
    };
    let known = json!({"pin": pin, "chat": chat});
    let prepare = store.callback(PREPARE, known.clone(), &["entry"]).await?;
    let publish = store
        .callback(PUBLISH, known, &["current", "state"])
        .await?;
    let write = "_persist_entry_candidate";
    store.call(write, (key, prepare, publish)).await
}

/// The store writes the new entry first, and then the gateway uses it.
async fn prepare(
    entry: &Live<'_>,
    pin: &Value,
    chat: &Value,
) -> Step<(&'static str, Value, Value)> {
    if !is_of(entry, chat).await? {
        return Ok(("abort", Value::Null, Value::Null));
    }
    if entry.field::<Value>("prompt_pin").await? == *pin {
        return Ok(("noop", Value::Null, Value::Null));
    }
    let next = new("dataclasses:replace", [entry], json!({"prompt_pin": pin}));
    let fields = "gateway.session:SessionEntry.to_dict";
    Ok(("write", entry.function(fields, [next]).await?, Value::Null))
}

async fn is_set(entry: &Live<'_>, pin: Value, chat: &Value) -> Step<bool> {
    let is_same = is_of(entry, chat).await?;
    if is_same {
        entry.set("prompt_pin", pin).await?;
    }
    Ok(is_same)
}

async fn get(store: &Live<'_>, key: &Value, chat: &Value) -> Step<Value> {
    store.call::<Value>("_ensure_loaded", ()).await?;
    let read = async {
        let Some(entry) = store.make("_entries.get", [key]).await? else {
            return Ok(Value::Null);
        };
        if !is_of(&entry, chat).await? {
            return Ok(Value::Null);
        }
        let pin: Value = entry.field("prompt_pin").await?;
        let is_empty = pin.as_object().is_none_or(Map::is_empty);
        Ok(if is_empty { Value::Null } else { pin })
    };
    let pin: Result<Value, HermesError> = store.hold("_lock", read).await;
    pin
}
