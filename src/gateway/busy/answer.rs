//! A message such as "yes" while the agent waits for a permission: it answers the question, and it does not wait for
//! the end of the turn.

use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::{Step, fifo::shown};
use crate::gateway::{
    delivery::caught,
    python::strip,
    rules::{
        Rule,
        live::Live,
        macros::flow,
        values::{Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._plaintext_approval_words",
        |call| async { words(&Live::argument(call, "self")).await }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._route_plaintext_approval_while_busy",
        |call, session_key: Value| async {
            let gateway = Live::argument(call, "self");
            let event = Live::argument(call, "event");
            let done = answer(&gateway, &event, &session_key).await;
            if let Ok(is_answer) = caught(done)? {
                return Ok(is_answer);
            }
            let key = shown(&session_key);
            tracing::warn!(
                "Plain-text approval routing failed for session {key}; falling through to busy handling"
            );
            Ok(false)
        }
    ),
];

/// A command and its argument.
type Command = Tuple<(String, String)>;

/// Each word that is an answer, with its command. `approval.inputs` has the words in the language of the person.
async fn words(gateway: &Live<'_>) -> Step<Map<String, Value>> {
    let mut words: Map<String, Value> = gateway.field("_PLAINTEXT_APPROVAL_EXTRA_WORDS").await?;
    let kinds: Tuple<Vec<Tuple<(String, Value)>>> =
        gateway.field("_PLAINTEXT_APPROVAL_INPUT_KEYS").await?;
    let words_of = gateway.other("gateway.run_busy:approval_input_words");
    for Tuple { items } in kinds.items {
        let (kind, command) = items;
        let more = words_of.made_by("builtins:list", [words_of.make("", [kind]).await?]);
        let Some(more) = more.await? else { continue };
        for word in more.field::<Vec<String>>("").await? {
            words.entry(word).or_insert_with(|| command.clone());
        }
    }
    Ok(words)
}

/// Answers the question of the agent. It is only an answer while the agent waits for one, so another "yes" in the chat
/// starts nothing.
async fn answer(gateway: &Live<'_>, event: &Live<'_>, key: &Value) -> Step<bool> {
    let may_control: Value = event.field("allow_gateway_control").await?;
    if !is_true(&may_control) {
        return Ok(false);
    }
    let waits: Value = gateway
        .function("approval.gate:has_blocking_approval", [key])
        .await?;
    if !is_true(&waits) {
        return Ok(false);
    }
    let text: Option<String> = event.field("text").await?;
    let text = strip(&text.unwrap_or_default()).to_lowercase();
    let words: Map<String, Value> = gateway.call("_plaintext_approval_words", ()).await?;
    let Some(command) = words.get(&text) else {
        return Ok(false);
    };
    let Ok(Tuple {
        items: (verb, args),
    }) = Command::deserialize(command)
    else {
        return Ok(false);
    };
    // The function of the command reads its argument from the text.
    let text = format!("/{verb} {args}");
    event.set("text", text.trim_end()).await?;
    let work = if verb == "approve" {
        "_handle_approve_command"
    } else {
        "_handle_deny_command"
    };
    let reply = gateway.make(work, [event]).await?;
    let (id, quoted) = (shown(key), crate::gateway::python::quoted(&args));
    tracing::info!("Approval response via plain text: session={id} verb={verb} args={quoted}");
    let source = event.part("source").await?;
    let adapter = gateway.make("_delivery_adapter_for", [source]).await?;
    let (Some(adapter), Some(reply)) = (adapter, reply) else {
        return Ok(true);
    };
    if reply.is_true().await? {
        let parts: Tuple<(Value, Value)> = adapter.call("_unwrap_ephemeral", [reply]).await?;
        let (text, _) = parts.items;
        if is_true(&text) {
            let named = json!({"plain_anchor": true});
            gateway
                .call_named::<Value>("_send_busy_reply", (event, adapter, text), named)
                .await?;
        }
    }
    Ok(true)
}
