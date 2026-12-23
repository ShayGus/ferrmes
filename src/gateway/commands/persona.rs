//! `/personality` and `/codex-runtime`: how the agent talks, and which program runs the models of Codex.

use serde_json::{Value, json};

use super::{
    agents::settings,
    command::Place,
    loose::{Items, dict, text as text_of},
    step::{Step, except, is_a},
};
use crate::gateway::{
    python::strip,
    rules::{
        Rule,
        live::Live,
        values::{Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    command!(
        "gateway.slash_commands_model:GatewayModelCommandsMixin._handle_personality_command",
        personality
    ),
    function!(
        "gateway.slash_commands_model:GatewayModelCommandsMixin._handle_codex_runtime_command",
        |call| {
            let gateway = Live::argument(&call, "self");
            codex_runtime(&gateway, call.get("args")?).await
        }
    )
    .in_step(),
];

/// Shows the personalities, or chooses one. The next message uses it.
async fn personality(place: &Place<'_>) -> Step<String> {
    let gateway = &place.gateway;
    let wanted = place.args().await?;
    let settings = match except(settings(place).await)? {
        Ok(settings) => settings,
        Err(_) => gateway.other("builtins:dict").part_of("", ()).await?,
    };
    let all = "hermes_cli.personality:available_personalities";
    let all: Value = place.function(all, [&settings]).await?;
    let all: Vec<_> = dict(&all).into_iter().flatten().collect();
    if wanted.is_empty() {
        let now = "hermes_cli.personality:active_personality_name";
        let now: Value = place.function(now, [&settings]).await?;
        let mut lines = Vec::new();
        for key in ["header", "none_option"] {
            let key = format!("gateway.personality.{key}");
            lines.push(place.text(&key, json!({})).await?);
        }
        for (name, about) in all {
            let preview = "hermes_cli.personality:describe_personality";
            let preview: Value = place.function(preview, [about]).await?;
            let mark = if now == *name { " ✓" } else { "" };
            let values = json!({"name": format!("{name}{mark}"), "preview": preview});
            lines.push(place.text("gateway.personality.item", values).await?);
        }
        lines.push(place.text("gateway.personality.usage", json!({})).await?);
        return Ok(lines.join("\n"));
    }
    let find = "hermes_cli.personality:resolve_personality";
    let found = place.function::<Tuple<(String, Value)>>(find, (&wanted, &settings));
    let name = match found.await {
        Ok(found) => found.items.0,
        Err(error) if is_a(gateway, &error, &["builtins:ValueError"]).await? => {
            let names = all.iter().map(|(name, _)| format!("`{name}`"));
            let names: Vec<_> = names.collect();
            let names = format!("`none`, {}", names.join(", "));
            let values = json!({"name": wanted.to_lowercase(), "available": names});
            return place.text("gateway.personality.unknown", values).await;
        }
        Err(error) => return Err(error),
    };
    let save = "hermes_cli.personality:persist_personality";
    let is_saved: Value = place.function(save, [&name]).await?;
    if !is_true(&is_saved) {
        let error = place.text("gateway.personality.err_config_write", json!({}));
        let values = json!({"error": error.await?});
        return place.text("gateway.personality.save_failed", values).await;
    }
    if name.is_empty() {
        return place.text("gateway.personality.cleared", json!({})).await;
    }
    let values = json!({"name": name});
    place.text("gateway.personality.set_to", values).await
}

/// Shows or changes the program for the models of Codex. A change drops the agent, so that the next message uses it.
async fn codex_runtime(gateway: &Live<'_>, args: Option<String>) -> Step<String> {
    let event = gateway.given("event");
    let args = match args {
        Some(args) => args,
        None if event.is_true().await? => event.call("get_command_args", ()).await?,
        None => String::new(),
    };
    let read = "hermes_cli.codex_runtime_switch:parse_args";
    let found: Tuple<(Value, Items<Value>)> = gateway.function(read, [strip(&args)]).await?;
    let (wanted, errors) = found.items;
    let errors: Vec<_> = errors.into_vec().iter().map(text_of).collect();
    if !errors.is_empty() {
        return Ok(format!("❌ {}", errors.join("\n❌ ")));
    }
    let settings = gateway.made_by("hermes_cli.config:load_config", ()).await?;
    let is_change = !wanted.is_null();
    let save = is_change.then(|| gateway.other("hermes_cli.config:save_config"));
    let done = gateway
        .other("hermes_cli.codex_runtime_switch:apply")
        .part_of_named("", (settings, wanted), json!({"persist_callback": save}))
        .await?;
    let is_done = is_true(&done.field("success").await?);
    if is_done && is_change && is_true(&done.field("requires_new_session").await?) {
        let drop = async {
            let source = event.child("source").await?;
            let key: Value = gateway.call("_session_key_for_source", [source]).await?;
            gateway.call::<Value>("_evict_cached_agent", [key]).await
        };
        if except(drop.await)?.is_err() {
            tracing::debug!("could not evict cached agent after codex-runtime change");
        }
    }
    let mark = if is_done { "✓" } else { "✗" };
    let message = text_of(&done.field("message").await?);
    Ok(format!("{mark} {message}"))
}
