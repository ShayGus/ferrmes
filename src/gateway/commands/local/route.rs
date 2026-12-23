//! The model and the provider of a new chat, from what a person wrote after `hermes -m`.

use serde_json::{Map, Value, json};

use super::super::{
    loose::{clean, text},
    step::{Step, except, read},
};
use crate::gateway::{
    python::strip,
    rules::{
        Rule,
        live::Live,
        values::{Set, Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!("gateway.session_local_route:trial_pick_provider", |call| {
        let config = Live::argument(&call, "config");
        only_provider(&config, &call.get("params")?).await
    }),
    function!("gateway.session_local_route:resolve_launch_route", |call| {
        let config = Live::argument(&call, "config");
        let given = Live::argument(&call, "params");
        let route = launch(&config, &call.get("params")?).await;
        route.map(|route| route.map_or_else(|| json!(given), Value::from))
    }),
    function!("gateway.session_local_route:entry_default_model", |call| {
        let config = Live::argument(&call, "config");
        own_model(&config, &call.get("params")?).await
    }),
];

type Params = Map<String, Value>;

const NOT_CHOSEN: &str = "gateway.session_policy:_without_auto_pick";

/// The model that the person wrote. A request with an address or a key has its whole route already.
fn typed_model(params: &Params) -> Option<&str> {
    let model = params.get("model")?.as_str()?;
    let has_route = params.contains_key("base_url") || params.contains_key("api_key");
    (!strip(model).is_empty() && !has_route).then_some(model)
}

/// The provider for a model without a provider in a profile that has only the free models of Hermes. It is one that
/// the person set up, and only when no other one has the same model.
async fn only_provider(config: &Live<'_>, params: &Params) -> Step<Option<Value>> {
    let Some(model) = typed_model(params) else {
        return Ok(None);
    };
    let chosen: Params = config.function(NOT_CHOSEN, [params]).await?;
    let target = "gateway.session_policy:profile_target";
    let target: Tuple<Vec<Value>> = config.function(target, [config]).await?;
    if chosen.contains_key("provider") || target.items.get(1).is_some_and(is_true) {
        return Ok(None);
    }
    let guest = config.other("hermes_cli.anon_auth:GUEST_MODEL");
    let route: Value = config.call("get", ["model"]).await?;
    let is_local = "hermes_cli.runtime_provider:uses_local_endpoint";
    if model == guest.field::<String>("").await?
        || route.is_object() && is_true(&config.function(is_local, [route]).await?)
    {
        return Ok(None);
    }
    let is_free = config.other("hermes_cli.runtime_provider:nous_welcome_selected");
    let named = json!({"auto": true});
    if !is_true(&is_free.call_named("", [model], named).await?) {
        return Ok(None);
    }
    let not_whole = config.other("builtins:set").part_of("", ()).await?;
    let read = async {
        let place = config.other("hermes_cli.inventory:load_picker_context");
        let place = place.part_of_named("", (), json!({"config": config}));
        let named = json!({
            "explicit_only": true, "probe_custom_providers": false, "non_blocking_catalogs": true,
            "strip_aggregator_overlaps": false, "incomplete_catalogs": not_whole,
        });
        let list = config.other("hermes_cli.inventory:build_models_payload");
        let list: Params = list.call_named("", [place.await?], named).await?;
        Ok(list.get("providers").cloned().unwrap_or_default())
    };
    let rows = match except(read.await)? {
        Ok(rows) => rows,
        Err(error) => {
            tracing::debug!("Launch model catalog unavailable: {}", error.text());
            return Ok(None);
        }
    };
    let rows = rows.as_array().into_iter().flatten();
    let rows = rows.filter(|row| row.get("authenticated").is_none_or(is_true));
    let rows: Vec<_> = rows.collect();
    let has_model = |row: &&&Value| {
        let models = row["models"].as_array();
        models.is_some_and(|models| models.iter().any(|own| own == model))
    };
    let mut matches = rows.iter().filter(has_model);
    let (Some(row), None) = (matches.next(), matches.next()) else {
        return Ok(None);
    };
    // The list of another provider is not whole, and it can have the same model.
    let slug = &row["slug"];
    let not_whole: Set<Value> = not_whole.field("").await?;
    let is_open = |peer: &&Value| peer["slug"] != *slug && not_whole.items.contains(&peer["slug"]);
    if rows.iter().any(is_open) {
        return Ok(None);
    }
    let is_good = if row.get("is_user_defined").is_some_and(is_true) {
        let is_only = "hermes_cli.runtime_provider_custom:unique_custom_pick";
        let args = (config, slug, row.get("api_url"), model);
        is_true(&config.function(is_only, args).await?)
    } else {
        // The person can use the name of a known provider for another server.
        let entry = "hermes_cli.runtime_provider_custom:named_custom_provider_config_path";
        let entry: Value = config.function(entry, (slug, config)).await?;
        entry.is_null()
    };
    Ok(is_good.then(|| slug.clone()))
}

/// The request with the model, the provider, the address and the key behind a short name. `None` leaves it as it is.
async fn launch(config: &Live<'_>, params: &Params) -> Step<Option<Params>> {
    let Some(model) = typed_model(params) else {
        return Ok(None);
    };
    let of_profile: Value = config.call("get", ["model"]).await?;
    let chosen: Params = config.function(NOT_CHOSEN, [params]).await?;
    let wanted = chosen.get("provider").map_or_else(String::new, text);
    let wanted = strip(&wanted);
    let own = of_profile.get("provider").map_or_else(String::new, text);
    let now = if wanted.is_empty() { &own } else { wanted };
    let named = json!({
        "explicit_provider": wanted, "current_provider": strip(now).to_lowercase(),
        "user_providers": config.make("get", ["providers"]).await?,
        "custom_providers": config.make("get", ["custom_providers"]).await?, "alias_config": config,
    });
    let find = config.other("hermes_cli.model_switch:resolve_startup_model_route");
    let Some(route) = find.make_named("", [model], named).await? else {
        return Ok(None);
    };
    let of_route = ["provider", "base_url", "api_key"];
    let fields: Tuple<[Value; 3]> = read(&route, &of_route).await?;
    let mut params = params.clone();
    params.insert("model".to_owned(), route.field("model").await?);
    for (name, value) in of_route.into_iter().zip(fields.items) {
        if is_true(&value) {
            params.insert(name.to_owned(), value);
        }
    }
    Ok(Some(params))
}

/// The model of a provider that the person set up, for a request with only this provider.
async fn own_model(config: &Live<'_>, params: &Params) -> Step<String> {
    let provider = params.get("provider").map_or_else(String::new, clean);
    if params.contains_key("model") || provider.is_empty() {
        return Ok(String::new());
    }
    let entry = config.other("hermes_cli.runtime_provider_custom:_get_named_custom_provider");
    let named = json!({"config": config, "resolve_credentials": false});
    let entry: Value = entry.call_named("", [provider], named).await?;
    let model = entry.get("model").map_or_else(String::new, text);
    Ok(strip(&model).to_owned())
}
