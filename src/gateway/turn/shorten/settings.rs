//! The settings for the summary of a long chat.

use serde_json::{Value, json};

use super::{
    super::tools::{is_dict, quiet, set_all},
    main_file,
};
use crate::gateway::{
    access::{
        ask::{Done, must},
        dictionary::Dictionary,
    },
    busy::{NONE, fields},
    python::{number, str_of, whole_number},
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Object, is_true},
    },
};

const READ: &str = main_file!("_load_gateway_config");
const SIZE: &str = "config_context_length";

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    turn!(
        "gateway.run_turn_hygiene:GatewayTurnHygieneMixin._hmwa_hygiene_read_config",
        |call, data: Value| async {
            let settings = Live::argument(call, "hs");
            let Some(data) = Dictionary::of(&data) else {
                let error = "the settings have no method 'get'";
                return Err(HermesError::new("builtins:AttributeError", error));
            };
            let mut new = model_of(&data);
            let old = ["timeout_seconds", "total_ceiling_seconds"];
            new.extend(limits_of(&data, fields(&settings, &old).await?));
            set_all(&settings, &new).await
        }
    )
    .keeps(&["hs"]),
    turn!(
        "gateway.run_turn_hygiene:GatewayTurnHygieneMixin._hygiene_default_settings",
        |call| async {
            let usual = json!({
                "model": "anthropic/claude-sonnet-4.6",
                "threshold_pct": 0.85,
                "compression_enabled": true,
                "hard_msg_limit": 5000,
                "timeout_seconds": 30.0,
                "total_ceiling_seconds": 600.0,
                "max_turn_hold_seconds": 10.0,
                "failure_cooldown_seconds": 300.0,
                "config_context_length": null,
                "provider": null,
                "base_url": null,
                "api_key": null,
                "data": {},
            });
            let run = Live::argument(call, "self");
            run.make_named("_HygieneSettings", (), usual).await
        }
    ),
    turn!(
        "gateway.run_turn_hygiene:GatewayTurnHygieneMixin._hygiene_turn_hold_budget",
        |call| async {
            let run = Live::argument(call, "self");
            let settings = run.part_of("_hygiene_default_settings", ()).await?;
            if let Some(data) = run.made_by(READ, NONE).await?
                && is_dict(&data).await?
            {
                run.call::<()>("_hmwa_hygiene_read_config", (&settings, data))
                    .await?;
            }
            settings.field::<Value>("max_turn_hold_seconds").await
        }
    ),
    turn!(
        "gateway.run_turn_hygiene:GatewayTurnHygieneMixin._hmwa_hygiene_settings",
        |call| async {
            let run = Live::argument(call, "self");
            let settings = run.part_of("_hygiene_default_settings", ()).await?;
            // A step that fails leaves the values that are there.
            quiet(Box::pin(look_up(&run, &settings)).await)?;
            Ok(settings)
        }
    ),
];

type Row = (&'static str, Value);

/// The model from the file with the settings.
fn model_of(data: &Dictionary) -> Vec<Row> {
    let model = data.named("model").cloned();
    let model = model.unwrap_or_else(|| json!({}));
    if model.is_string() {
        return vec![("model", model)];
    }
    let Some(model) = Dictionary::of(&model) else {
        return Vec::new();
    };
    let mut new = Vec::new();
    if let Some(name) = model.some("default").or_else(|| model.some("model")) {
        new.push(("model", name.clone()));
    }
    if let Some(size) = model.named("context_length").and_then(whole_number) {
        new.push((SIZE, size.into()));
    }
    new.extend(
        ["provider", "base_url"].map(|name| (name, model.some(name).cloned().unwrap_or_default())),
    );
    new
}

/// The limits for the summary. A value that makes no sense changes nothing.
fn limits_of(data: &Dictionary, (idle, most): (f64, f64)) -> Vec<Row> {
    let limits = data.named("compression").cloned();
    let Some(limits) = Dictionary::of(&limits.unwrap_or_else(|| json!({}))) else {
        return Vec::new();
    };
    let is_on = limits
        .named("enabled")
        .map_or_else(|| "true".to_owned(), str_of);
    let is_on = ["true", "1", "yes"].contains(&is_on.to_lowercase().as_str());
    let above_zero = |name| {
        let limit = limits.named(name).and_then(number);
        limit.filter(|limit| *limit > 0.0)
    };
    let new_idle = above_zero("hygiene_timeout_seconds");
    let most = above_zero("hygiene_total_ceiling_seconds").unwrap_or(most);
    let mut new = vec![
        ("compression_enabled", is_on.into()),
        // The whole time cannot be less than one time without a word.
        (
            "total_ceiling_seconds",
            most.max(new_idle.unwrap_or(idle)).into(),
        ),
    ];
    let messages = limits.named("hygiene_hard_message_limit");
    let messages = messages.and_then(whole_number).filter(|limit| *limit > 0);
    new.extend(messages.map(|limit| ("hard_msg_limit", limit.into())));
    new.extend(new_idle.map(|limit| ("timeout_seconds", limit.into())));
    let hold = above_zero("hygiene_max_turn_hold_seconds");
    new.extend(hold.map(|limit| ("max_turn_hold_seconds", limit.into())));
    let pause = limits.named("hygiene_failure_cooldown_seconds");
    let pause = pause.and_then(number).filter(|pause| *pause >= 0.0);
    new.extend(pause.map(|pause| ("failure_cooldown_seconds", pause.into())));
    new
}

/// The settings as a dictionary, or `None`.
pub(super) async fn as_dict<'a>(settings: &Live<'a>) -> Done<Option<Live<'a>>> {
    let Some(data) = settings.child("data").await? else {
        return Ok(None);
    };
    Ok(is_dict(&data).await?.then_some(data))
}

/// The model and the login of the chat. The search for a login can be slow, so another thread does it.
pub(super) async fn login<'a>(run: &Live<'a>, settings: &Live<'a>) -> Done<Live<'a>> {
    let named = json!({
        "source": Object::argument("source"),
        "session_key": Object::argument("session_key"),
        "user_config": as_dict(settings).await?,
    });
    let find = run.part("_resolve_session_agent_runtime").await?;
    let thread = run.other("asyncio:to_thread");
    thread.part_of_named("", [find], named).await
}

async fn look_up(run: &Live<'_>, settings: &Live<'_>) -> Done<()> {
    let data = run.made_by(READ, NONE).await?;
    settings.set("data", &data).await?;
    if let Some(data) = data
        && data.is_true().await?
    {
        run.call::<()>("_hmwa_hygiene_read_config", (settings, data))
            .await?;
    }
    let route = ["model", "provider", "base_url"];
    let old: [Value; 3] = fields::<Vec<Value>>(settings, &route)
        .await?
        .try_into()
        .unwrap_or_default();
    quiet(use_login(run, settings).await)?;
    let new: (Value, Value, Value, Value) =
        fields(settings, &["model", "provider", "base_url", SIZE]).await?;
    let (model, provider, address, mut size) = new;
    if !size.is_null() {
        // The size in the file belongs to the model in the file.
        let is_other = "hermes_cli.route_identity:should_clear_context_pin_async";
        let args = (&old[0], &model, &old[2], &address, &old[1], &provider);
        let is_other = quiet(run.function::<Value>(is_other, args).await)?;
        if is_other.is_none_or(|is_other| is_true(&is_other)) {
            settings.set(SIZE, Value::Null).await?;
            size = Value::Null;
        }
    }
    if size.is_null() && is_true(&address) {
        let own = own_size(run, settings, &model, &address).await?;
        if let Some(own) = whole_number(&own).filter(|own| *own != 0) {
            settings.set(SIZE, own).await?;
        }
    }
    Ok(())
}

async fn use_login(run: &Live<'_>, settings: &Live<'_>) -> Done<()> {
    let found = login(run, settings).await?;
    let model: Value = found.value(0).await?;
    settings.set("model", model).await?;
    let login = must(found.item(1).await?)?;
    let names = ["provider", "base_url", "api_key"];
    let values: Vec<Value> = crate::gateway::busy::values(&login, &names).await?;
    let new = names.into_iter().zip(values);
    let new: Vec<_> = new.filter(|(_, value)| is_true(value)).collect();
    set_all(settings, &new).await
}

/// The size of the model that a provider of the user has in the settings.
async fn own_size(
    run: &Live<'_>,
    settings: &Live<'_>,
    model: &Value,
    address: &Value,
) -> Done<Value> {
    let data = settings.child("data").await?;
    let all = "hermes_cli.config:get_compatible_custom_providers";
    let all = if let Some(all) = quiet(run.function::<Value>(all, [&data]).await)? {
        all
    } else {
        let all: Value = must(data)?.call("get", ["custom_providers"]).await?;
        if all.is_array() { all } else { json!([]) }
    };
    let size = run.other("hermes_cli.config:get_custom_provider_context_length");
    let named = json!({"model": model, "base_url": address, "custom_providers": all});
    size.call_named("", (), named).await
}
