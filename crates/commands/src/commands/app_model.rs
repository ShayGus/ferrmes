//! The model of a chat, for the settings page of a chat app. It has no keys and no secret part of an address.

use serde::de::IgnoredAny;
use serde_json::{Map, Value, json};

use super::{
    loose::{plain, text},
    step::{Step, is_a, new, read},
};
use crate::rules::{
    Call, Rule,
    live::Live,
    macros::inner,
    values::{Tuple, is_true},
};

pub(super) const RULES: &[Rule] = &[
    inner!(
        "gateway.platforms.session_model:_SessionModelSettingsMixin._session_model_settings_context",
        |call| async {
            let app = Live::argument(call, "self");
            give_settings(call, &app, &Live::argument(call, "source")).await
        }
    ),
    function!(
        "gateway.platforms.session_model:_display_base_url",
        |call| {
            let any = Live::name(&call, "urllib.parse:urlsplit");
            shown(&any, &call.get("value")?).await
        }
    ),
    function!(
        "gateway.platforms.session_model:_resolve_session_model_settings",
        |call| {
            let gateway = Live::argument(&call, "runner");
            let source = Live::argument(&call, "source");
            settings(&gateway, &source, &Live::argument(&call, "cfg")).await
        }
    ),
    function!(
        "gateway.platforms.session_model:_SessionModelSettingsMixin.get_session_model_settings",
        |call| {
            let app = Live::argument(&call, "self");
            let work = async |found: &Live<'_>| {
                let mut known: Map<String, Value> = found.value(0).await?;
                let address = known.remove("base_url").unwrap_or_default();
                known.insert("base_url".to_owned(), shown(&app, &address).await?);
                Ok(Value::from(known))
            };
            with_settings(&app, &Live::argument(&call, "source"), work).await
        }
    ),
    function!(
        "gateway.platforms.session_model:_SessionModelSettingsMixin.list_session_model_picker_providers",
        |call| {
            let app = Live::argument(&call, "self");
            let (most, has_moa) = (call.get("max_models")?, call.get("include_moa")?);
            let work = async |found: &Live<'_>| providers(found, most, has_moa).await;
            with_settings(&app, &Live::argument(&call, "source"), work).await
        }
    ),
];

/// The settings of the chat and the configuration of its profile, or `None` when there is no gateway or no such profile.
async fn give_settings(call: &Call, app: &Live<'_>, source: &Live<'_>) -> Step<()> {
    let nothing = async || call.give::<IgnoredAny>(Value::Null).await.map(drop);
    let Some(gateway) = app.child("gateway_runner").await? else {
        return nothing().await;
    };
    let of_gateway = |name| app.other(&format!("gateway.run:{name}"));
    let source = app.other("copy:copy").part_of("", [source]).await?;
    app.call::<IgnoredAny>("_canonicalize", [&source]).await?;
    if known(&source, "profile_route_rejected").await? {
        return nothing().await;
    }
    let person = app
        .made_by("gateway.session_identity:identity_of", [&source])
        .await?;
    let is_other = person.is_some() || known(&gateway, "config.multiplex_profiles").await?;
    let home = if is_other {
        gateway
            .part_of("_resolve_profile_home_for_source", [&source])
            .await?
    } else {
        of_gateway("_hermes_home")
    };
    let give = async {
        let file = home.part_of("joinpath", ["config.yaml"]).await?;
        let read = of_gateway("_load_gateway_config");
        let config = read
            .make_named("", (), json!({"config_path": file}))
            .await?;
        let config = match config {
            Some(config) => config,
            None => app.other("builtins:dict").part_of("", ()).await?,
        };
        let find = "gateway.platforms.session_model:_resolve_session_model_settings";
        let settings = app
            .other(find)
            .part_of("", (&gateway, &source, &config))
            .await?;
        let items = (settings, config);
        call.give::<IgnoredAny>(Tuple { items }).await.map(drop)
    };
    if is_other {
        of_gateway("_profile_runtime_scope")
            .within("", [&home], give)
            .await
    } else {
        give.await
    }
}

async fn known(thing: &Live<'_>, field: &str) -> Step<bool> {
    let value: Option<Value> = thing.known_field(field).await?;
    Ok(value.is_some_and(|value| is_true(&value)))
}

/// The address without a name, a password and a query. A wrong address is empty, because it can have a key in it.
async fn shown(any: &Live<'_>, address: &Value) -> Step<Value> {
    let none = json!("");
    if !is_true(address) {
        return Ok(none);
    }
    let parts = async {
        let parts = any.other("urllib.parse:urlsplit");
        let parts = parts.part_of("", [address]).await?;
        // The port is only here to find a wrong one.
        let names = ["scheme", "hostname", "netloc", "path", "port"];
        read::<Tuple<[Value; 5]>>(&parts, &names).await
    };
    let parts = match parts.await {
        Err(error) if is_a(any, &error, &["builtins:ValueError"]).await? => return Ok(none),
        parts => parts?,
    };
    let [scheme, host, place, path, _] = parts.items;
    if !is_true(&scheme) || !is_true(&host) {
        return Ok(none);
    }
    let place = text(&place);
    let place = place.rsplit('@').next().unwrap_or_default();
    let items = (scheme, place, path, "", "");
    any.function("urllib.parse:urlunsplit", [Tuple { items }])
        .await
}

/// Does the work with the settings of this chat and the configuration, if the app and the profile have any.
async fn with_settings(
    app: &Live<'_>,
    source: &Live<'_>,
    work: impl AsyncFnOnce(&Live<'_>) -> Step<Value>,
) -> Step<Value> {
    let open = "_session_model_settings_context";
    let open = app.open(open, [source], json!({})).await?;
    let done = match open.object() {
        Ok(found) => work(&found).await,
        Err(_) => Ok(Value::Null),
    };
    open.leave(done).await
}

/// The choice of the person, then the one of the channel, then the one of the configuration. This only reads.
async fn settings(gateway: &Live<'_>, source: &Live<'_>, config: &Live<'_>) -> Step<Value> {
    let of_model: Value = config.call("get", ["model"]).await?;
    let of_model = if !is_true(&of_model) || of_model.is_object() {
        of_model
    } else {
        json!({"default": of_model})
    };
    let or = |values: &[&Value], usual: &str| {
        let value = values.iter().find(|value| is_true(value));
        value.map_or_else(|| usual.into(), |value| (*value).clone())
    };
    let key: Value = gateway.call("_session_key_for_source", [source]).await?;
    let mut own: Value = gateway.call("_session_model_override", [&key]).await?;
    // After a restart, the choice is only in the file until the next question.
    if !is_true(&own)
        && let Some(store) = gateway.child("session_store").await?
        && store.is_true().await?
    {
        own = store.call("get_model_override", [&key]).await?;
    }
    let mut model = or(&[&of_model["default"], &of_model["model"]], "");
    let mut provider = or(&[&of_model["provider"]], "openrouter");
    let channel = gateway.make("_channel_override_for", [source]).await?;
    if let Some(channel) = channel {
        let of_channel: Tuple<(Value, Value)> = read(&channel, &["model", "provider"]).await?;
        let (first, second) = of_channel.items;
        model = or(&[&first, &model], "");
        provider = or(&[&second, &provider], "");
    }
    let address = or(&[&of_model["base_url"]], "");
    let mut found = json!({"session_key": key});
    for (name, usual) in [
        ("model", model),
        ("provider", provider),
        ("base_url", address),
    ] {
        let value = text(plain(&or(&[&own[name], &usual], "")));
        found[name] = crate::python::strip(&value).into();
    }
    Ok(found)
}

/// The providers that a person can pick. It asks no server of the person, because that could change the configuration.
async fn providers(found: &Live<'_>, most: Value, has_moa: Value) -> Step<Value> {
    let now: Value = found.value(0).await?;
    let Some(config) = found.item(1).await? else {
        return Ok(Value::Null);
    };
    let catalog: Value = config.call("get", ["model_catalog"]).await?;
    let of_user = config.make("get", ["providers"]).await?;
    let of_user = of_user.map(|of_user| new("copy:deepcopy", [of_user], json!({})));
    let custom = "hermes_cli.config:get_compatible_custom_providers";
    let named = json!({
        "current_provider": now["provider"], "current_base_url": now["base_url"], "current_model": now["model"],
        "user_providers": of_user, "custom_providers": new(custom, [&config], json!({})),
        "max_models": most, "include_moa": has_moa, "excluded_providers": catalog["excluded_providers"],
        "probe_custom_providers": false, "probe_current_custom_provider": false,
        "non_blocking_catalogs": true,
    });
    let find = config.other("hermes_cli.model_switch_providers:list_picker_providers");
    let rows: Vec<Value> = find.call_named("", (), named).await?;
    let shown = ["slug", "name", "models", "total_models", "is_current"];
    let rows = rows.into_iter().map(|mut row| {
        let known = shown.map(|name| (name.to_owned(), row[name].take()));
        Value::from(Map::from_iter(known))
    });
    Ok(rows.collect())
}
