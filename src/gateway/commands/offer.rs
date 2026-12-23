//! What a person can do when the plan has no more use: go on with another model. A tap on the button changes the model
//! of this chat and sends the message again. Hermes never changes the model by itself.

use serde_json::{Map, Value, json};

use super::{
    command::Place,
    loose::{dict, text as text_of},
    model::{has_method, in_home, settings_file},
    step::{Step, except, is_a},
    switch::{find_model, home_of},
};
use crate::gateway::rules::{Rule, live::Live, values::is_true};

pub(super) const RULES: &[Rule] = &[
    function!(
        "gateway.slash_commands_model:GatewayModelCommandsMixin._schedule_usage_limit_offer",
        |call| {
            let gateway = Live::argument(&call, "self");
            let args = [
                call.get("event")?,
                call.get("limit")?,
                call.get("generation")?,
            ];
            let planned = plan(&gateway, args, call.get("session_key")?).await;
            except(planned).map(|planned| {
                if planned.is_err() {
                    tracing::debug!("usage-limit offer scheduling failed");
                }
                Value::Null
            })
        }
    ),
    function!(
        "gateway.slash_commands_model:GatewayModelCommandsMixin._offer_usage_limit_switch",
        |call| {
            let refused: Value = call.get("limit")?;
            let run = call.get("generation")?;
            let source = Live::argument(&call, "event").child("source").await;
            if let Ok(None) = source {
                return Some(Value::Null.into());
            }
            let place = Place::of_event(&call).await?;
            except(offer(&place, refused, run).await).map(|offered| {
                if offered.is_err() {
                    tracing::debug!("usage-limit offer failed");
                }
                Value::Null
            })
        }
    )
    .in_step(),
    function!(ON_CHOICE, |call| {
        let (key, run) = (call.get("session_key")?, call.get("generation")?);
        let place = Place::of_event(&call).await?;
        chosen(&place, key, run, call.get("value")?).await
    })
    .in_step(),
    function!(
        "gateway.slash_commands_model:GatewayModelCommandsMixin._accept_usage_limit_switch",
        |call| {
            let place = Place::of_event(&call).await?;
            accept(&place, call.get("model_id")?, call.get("offer")?).await
        }
    )
    .in_step(),
    function!(
        "gateway.slash_commands_model:GatewayModelCommandsMixin._dispatch_usage_limit_retry",
        |call| {
            let place = Place::of_event(&call).await?;
            let again = again(&place, Live::optional(&call, "offer")).await;
            again.map(|()| Value::Null)
        }
    )
    .in_step(),
];

/// The function that an app calls when the person taps on the other model.
const ON_CHOICE: &str = "gateway.slash_commands_model:GatewayModelCommandsMixin._offer_usage_limit_switch.<locals>._on_choice";

/// Sends the offer after the answer with the refusal, when the app can say that it sent the answer.
async fn plan(gateway: &Live<'_>, args: [Value; 3], key: Value) -> Step<()> {
    const OFFER: &str = "_offer_usage_limit_switch";
    let source = gateway.given("event").child("source").await?;
    let app = match source {
        Some(source) => gateway.make("_delivery_adapter_for", [source]).await?,
        None => None,
    };
    let after = match &app {
        Some(app) if is_true(&key) => app.child("register_post_delivery_callback").await?,
        _ => None,
    };
    if let Some(after) = after
        && after.function("builtins:callable", [&after]).await?
    {
        let named = json!({"generation": args[2]});
        let [event, limit, run] = args;
        let send = (gateway.part(OFFER).await?, event, limit, run);
        let send = gateway.made_by("functools:partial", send).await?;
        after.call_named::<Value>("", (key, send), named).await?;
        return Ok(());
    }
    let send = gateway.later(OFFER, args).await?;
    gateway
        .call::<Value>("_track_background_task", [send])
        .await?;
    Ok(())
}

/// Shows the other models as buttons, or says in one line what the person can do.
async fn offer(place: &Place<'_>, limit: Value, run: Value) -> Step<()> {
    let (gateway, app) = (&place.gateway, place.app().await?);
    let prefix: Value = place
        .ask("_typed_command_prefix_for", [&place.from.platform])
        .await?;
    let key = place.chat_key().await?;
    let models = limit.get("suggestions").and_then(Value::as_array);
    let models = models.into_iter().flatten().filter_map(dict);
    let models: Vec<_> = models
        .filter(|model| model.get("model").is_some_and(is_true))
        .collect();
    let Some(app) = app else {
        return Ok(());
    };
    if !models.is_empty() && has_method(&app, "send_choice_picker").await? {
        let mut choices = Vec::new();
        for model in models {
            choices.push(choice(place, model).await?);
        }
        let known = json!({
            "self": gateway, "event": place.event(), "session_key": key, "generation": run,
        });
        let on_choice = gateway.callback(ON_CHOICE, known, &["_chat_id", "value"]);
        let named = json!({
            "title": place.text("gateway.usage_limit.picker_title", json!({})).await?,
            "choices": choices, "on_choice_selected": on_choice.await?,
        });
        let args = (place.event(), key);
        let shown: Value = gateway
            .call_named("_try_send_choice_picker", args, named)
            .await?;
        if is_true(&shown) {
            return Ok(());
        }
    }
    let named = json!({
        "model_command": format!("{}model", text_of(&prefix)), "topup_command": null, "portal": true,
    });
    let line: Value = gateway
        .other("agent.plan_limits:limit_next_steps_from_payload")
        .call_named("", [limit], named)
        .await?;
    if is_true(&line) {
        let chat: Value = place.source.field("chat_id").await?;
        let to: Value = place.ask("_reply_metadata", [place.event()]).await?;
        app.call_named::<Value>("send", (chat, line), json!({"metadata": to}))
            .await?;
    }
    Ok(())
}

async fn choice(place: &Place<'_>, model: &Map<String, Value>) -> Step<Value> {
    let part = |name: &str| model.get(name).map_or_default(text_of);
    let (name, mut label) = (part("model"), part("label"));
    if label.is_empty() {
        label.clone_from(&name);
    }
    let values = json!({"model": label, "note": part("note")});
    let label = place.text("gateway.usage_limit.switch_choice", values);
    Ok(json!({"value": name, "label": label.await?, "is_current": false}))
}

/// The tap on a button. An old button does nothing, because `/retry` would then repeat a newer message.
async fn chosen(place: &Place<'_>, key: Value, run: Value, model: Value) -> Step<Value> {
    let refused = if run.is_null() {
        Value::Null
    } else {
        if is_old(&place.gateway, &key, &run).await? {
            let expired = "platform.discord.picker.choice_expired";
            return Ok(place.text(expired, json!({})).await?.into());
        }
        json!({"$tuple": [key, run]})
    };
    let args = (place.event(), model);
    place
        .gateway
        .call_named(
            "_accept_usage_limit_switch",
            args,
            json!({"offer": refused}),
        )
        .await
}

/// Whether the chat already worked on a newer message than the refused one.
async fn is_old(gateway: &Live<'_>, key: &Value, run: &Value) -> Step<bool> {
    let compare = async {
        let state = gateway.part_of("_session_state", [key]).await?;
        let now: Value = state.field("persistent.run_generation").await?;
        let now: Value = gateway.function("builtins:int", [now]).await?;
        let then: Value = gateway.function("builtins:int", [run]).await?;
        Ok(now != then)
    };
    match compare.await {
        Err(error) => {
            let unknown = [
                "builtins:AttributeError",
                "builtins:KeyError",
                "builtins:TypeError",
                "builtins:ValueError",
            ];
            if is_a(gateway, &error, &unknown).await? {
                Ok(false)
            } else {
                Err(error)
            }
        }
        is_old => is_old,
    }
}

/// Changes the model of this chat, and then sends the refused message again. `refused` has the key of the chat and
/// the number of the message.
async fn accept(place: &Place<'_>, model: Value, refused: Value) -> Step<Value> {
    let gateway = &place.gateway;
    let normal = place.clone().normal().await?;
    let key = normal.chat_key().await?;
    let home = home_of(gateway, Some(&place.source)).await?;
    let named = json!({
        "session_key": key, "source": normal.source, "persist_global": false,
        "config_path": settings_file(gateway, home.as_ref()).await?,
    });
    let ctx = gateway
        .other("gateway.slash_commands_model:_ModelSwitchContext")
        .part_of_named("", (), named)
        .await?;
    let choice = "_session_model_overrides.get";
    let change = async {
        ctx.call::<Value>("read_config", ()).await?;
        let own: Value = gateway.call(choice, (&key, json!({}))).await?;
        ctx.call::<Value>("apply_override", [own]).await?;
        let wanted = (model, "nous".into());
        let result = match find_model(gateway, &ctx, wanted, Some(&place.source)).await? {
            Ok(result) => result,
            Err(answer) => return Ok(answer.into()),
        };
        let named = json!({"source": place.source, "picker": true});
        gateway
            .call_named("_commit_model_switch", (result, &ctx), named)
            .await
    };
    let before = gateway.make(choice, [&key]).await?;
    let answer: Value = in_home(gateway, home.as_ref(), change).await?;
    let Some(after) = gateway.make(choice, [&key]).await? else {
        return Ok(answer);
    };
    // An answer with an error leaves the choice as it was. Then the message must not go out again.
    let is_same = match &before {
        Some(before) => after.same(before).await?,
        None => false,
    };
    let provider: Value = after.call("get", ["provider"]).await?;
    if !is_same && provider == "nous" {
        let args = (place.event(), refused);
        let again = gateway.later("_dispatch_usage_limit_retry", args).await?;
        gateway
            .call::<Value>("_track_background_task", [again])
            .await?;
    }
    Ok(answer)
}

/// Sends `/retry` as the person, so that the app gets the answer as for a typed command.
async fn again(place: &Place<'_>, refused: Option<Live<'_>>) -> Step<()> {
    let Some(app) = place.app().await? else {
        return Ok(());
    };
    // The change of the model took a while, and the person can have written in the meantime.
    if let Some(refused) = refused {
        let (key, run) = (refused.value(0).await?, refused.value(1).await?);
        if is_old(&place.gateway, &key, &run).await? {
            return Ok(());
        }
    }
    let send = async {
        let kind = place
            .gateway
            .other("gateway.platforms.event:MessageType.TEXT");
        let named = json!({
            "text": "/retry", "message_type": kind, "source": place.source,
            "raw_message": place.event().child("raw_message").await?,
            "channel_prompt": place.event().field::<Value>("channel_prompt").await?,
        });
        let event = "gateway.platforms.event:MessageEvent";
        let event = place.gateway.other(event).make_named("", (), named).await?;
        app.call::<Value>("handle_message", [event]).await
    };
    if except(send.await)?.is_err() {
        tracing::debug!("usage-limit retry dispatch failed");
    }
    Ok(())
}
