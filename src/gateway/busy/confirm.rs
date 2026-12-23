//! The question before a command that deletes something, such as `/new`.

use serde_json::{Value, json};

use super::{Step, fifo::shown};
use crate::gateway::{
    delivery::{caught, objects::translated},
    rules::{Call, Rule, live::Live, macros::flow, values::is_true},
};

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._maybe_confirm_destructive_slash",
        |call, command: Value, title: Value, detail: Value| async {
            let gateway = Live::argument(call, "self");
            let config: Value = gateway.call("_read_user_config", ()).await?;
            let asks = gateway.other("approval.slash_confirm:gate_on");
            let execute = Live::argument(call, "execute");
            if !asks.says("", (config, SETTING)).await? {
                return execute.make("", ()).await;
            }
            let event = Live::argument(call, "event");
            let source = event.part("source").await?;
            let key: Value = gateway.call("_session_key_for_source", [&source]).await?;
            let known = json!({"command": command, "execute": execute, "session_key": key});
            let work = gateway.callback(ON_CONFIRM, known, &["choice"]).await?;
            let app = source.part("platform").await?;
            let prefix: Value = gateway.call("_typed_command_prefix_for", [app]).await?;
            let values = json!({"command": command, "detail": detail, "prefix": prefix});
            let text = translated(&gateway, "gateway.confirm.destructive_prompt", values).await?;
            let named = json!({
                "event": event, "command": command, "title": title, "message": text, "handler": work,
            });
            gateway
                .make_named("_request_slash_confirm", (), named)
                .await
        }
    ),
    flow!(ON_CONFIRM, |call,
                       choice: Value,
                       command: Value,
                       session_key: Value| async {
        let execute = Live::argument(call, "execute");
        execute
            .made_by(
                "gateway.run_busy:GatewayBusySessionMixin._run_confirmed_destructive_slash",
                (choice, command, &execute, session_key),
            )
            .await
    }),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._destructive_optout_note",
        |call, persisted: Value| async {
            note(&Live::name(call, "agent.i18n:t"), is_true(&persisted)).await
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._run_confirmed_destructive_slash",
        |call, choice: String, command: Value, session_key: Value| async {
            let execute = Live::argument(call, "execute");
            if choice == "cancel" {
                let command = json!({"command": command});
                let text = translated(&execute, "gateway.confirm.cancelled", command).await?;
                return Ok(json!(text));
            }
            let is_always = choice == "always";
            let is_saved = is_always
                && execute
                    .other("approval.slash_confirm:persist_opt_out")
                    .says("", [SETTING])
                    .await?;
            if is_saved {
                let key = shown(&session_key);
                tracing::info!("User opted out of destructive slash confirm (session={key})");
            }
            let answer = execute.make("", ()).await?;
            // Another kind of answer has no place for more text.
            if let Some(answer) = &answer
                && is_always
                && answer.is_one_of(&["builtins:str"]).await?
            {
                let text: String = answer.field("").await?;
                return Ok(json!(text + &note(&execute, is_saved).await?));
            }
            Ok(json!(answer))
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._request_slash_confirm",
        |call, command: String, title: Value, message: Value| async {
            ask(call, &command, &title, message).await
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._read_user_config",
        |call| async {
            let load = Live::name(call, "hermes_cli.config:load_config");
            let config = match caught(load.make("", ()).await)? {
                Ok(Some(config)) if config.is_one_of(&["builtins:dict"]).await? => json!(config),
                _ => json!({}),
            };
            Ok(config)
        }
    ),
];

/// The setting that turns these questions on.
const SETTING: &str = "destructive_slash_confirm";
const ON_CONFIRM: &str = "gateway.run_busy:GatewayBusySessionMixin._maybe_confirm_destructive_slash.<locals>._on_confirm";

/// Says after an "always" that no question comes any more, or that the setting could not be saved.
async fn note(any: &Live<'_>, is_saved: bool) -> Step<String> {
    let text = if is_saved {
        "gateway.confirm.destructive_optout"
    } else {
        "gateway.confirm.destructive_optout_save_failed"
    };
    translated(any, text, json!({})).await
}

/// Asks the person about a command. Returns `None` when the app shows buttons, and else the text of the question.
async fn ask(call: &Call, command: &str, title: &Value, text: Value) -> Step<Value> {
    let gateway = Live::argument(call, "self");
    let event = Live::argument(call, "event");
    let source = event.part("source").await?;
    let key: Value = gateway.call("_session_key_for_source", [&source]).await?;
    let known = gateway.child("_slash_confirm_counter").await?;
    let counter = if let Some(counter) = known {
        counter
    } else {
        let counter = gateway
            .other("gateway.platforms.helpers:prompt_id_counter")
            .part_of("", ())
            .await?;
        gateway.set("_slash_confirm_counter", &counter).await?;
        counter
    };
    let id: i64 = counter.call("__next__", ()).await?;
    let id = id.to_string();
    // Before the question goes out, because the person can press a button at once.
    let words = |value: Option<Value>| value.filter(is_true).map_or_default(|value| shown(&value));
    let sender: Option<Value> = event.call("sender_id", ()).await?;
    let has_a_sender = event.field::<Option<Value>>("user_id").await?.is_some();
    let actor = if has_a_sender { &event } else { &source };
    let name: Option<Value> = actor.field("user_name").await?;
    let kind: Option<Value> = source.known_field("chat_type").await?;
    let right = gateway
        .made_by(
            "approval.context:prompt_authority",
            (words(sender), words(name), words(kind)),
        )
        .await?;
    let work = Live::argument(call, "handler");
    gateway
        .other("approval.slash_confirm:register")
        .call_named::<Value>("", (&key, &id, command, work), json!({"authority": right}))
        .await?;
    let adapter = gateway.make("_delivery_adapter_for", [&source]).await?;
    let anchor: Value = gateway.call("_reply_anchor_for_event", [&event]).await?;
    let place: Value = gateway
        .call("_thread_metadata_for_source", (&source, anchor))
        .await?;
    let Some(adapter) = adapter else {
        return Ok(text);
    };
    let send = async {
        let chat: Value = source.field("chat_id").await?;
        let content = json!({
            "chat_id": chat, "title": title, "message": text, "session_key": key, "confirm_id": id,
            "metadata": place,
        });
        let sent = adapter
            .make_named("send_slash_confirm", (), content)
            .await?;
        if let Some(sent) = &sent
            && sent.is_on("success").await?
        {
            return Ok(true);
        }
        // The relay refused this chat. To send the question as a text would only go around that, and nobody sees it,
        // so a later message must not answer it.
        let is_refused = gateway.other("gateway.relay.egress:declined_send");
        if !is_refused.says("", [&sent]).await? {
            return Ok(false);
        }
        let error: Option<Value> = match &sent {
            Some(sent) => sent.known_field("error").await?,
            None => None,
        };
        let app: String = gateway
            .function("builtins:str", [source.part("platform").await?])
            .await?;
        let error = shown(&error.unwrap_or_default());
        tracing::warn!(
            "slash-confirm DECLINED by the connector's egress guard for {command} on {app} — suppressing the text \
             fallback: {error}"
        );
        gateway
            .function::<Value>("approval.slash_confirm:clear", [&key])
            .await?;
        Ok(true)
    };
    match caught(send.await)? {
        Ok(true) => Ok(Value::Null),
        Ok(false) => Ok(text),
        Err(error) => {
            let app = source.part("platform").await?;
            let app: String = gateway.function("builtins:str", [app]).await?;
            let error = error.text();
            tracing::debug!("send_slash_confirm failed for {command} on {app}: {error}");
            Ok(text)
        }
    }
}
