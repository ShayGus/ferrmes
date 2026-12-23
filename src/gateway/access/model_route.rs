//! Whether two settings lead to the same model service. It is `gateway/session_route_identity.py` of Hermes.
//!
//! A service can have several names in the settings. So this file compares what Hermes makes of the names: the provider
//! and the address.

use serde_json::{Value, json};

use super::{
    adapters::text,
    dictionary::{field, is_dictionary},
};
use crate::gateway::{
    python::strip,
    rules::{
        Answer, HermesError, Rule,
        live::Live,
        values::{Object, Tuple, is_true},
    },
};

const NAMED: &str = "gateway.session_route_identity:_named_entry";
const ROUTE: &str = "gateway.session_route_identity:resolved_route";

type Route = (String, String);

pub(super) const RULES: &[Rule] = &[
    Rule::flow(NAMED, &[], |call| {
        Box::pin(async move {
            let find = "hermes_cli.runtime_provider_custom:_get_named_custom_provider";
            let find = Live::name(&call, find);
            let named = json!({"config": Object::argument("config"), "resolve_credentials": false});
            let entry = find
                .make("", json!([Object::argument("name")]), named)
                .await;
            Some(Answer::result(entry.map(|entry| json!(entry))))
        })
    }),
    Rule::flow("gateway.session_route_identity:_canonical", &[], |call| {
        Box::pin(async move {
            let name: String = call.get("name")?;
            Some(Answer::result(
                main_name(&Live::argument(&call, "name"), &name).await,
            ))
        })
    }),
    Rule::flow(
        "gateway.session_route_identity:configured_entry_key",
        &[],
        |call| {
            Box::pin(async move {
                let name: Value = call.get("identity")?;
                let config = json!(Object::argument("config"));
                let near = Live::argument(&call, "identity");
                Some(Answer::result(key_of_entry(&near, &name, &config).await))
            })
        },
    ),
    Rule::flow(
        "gateway.session_route_identity:profile_route_identity",
        &[],
        |call| {
            Box::pin(async move {
                let config: Value = call.get("config")?;
                let mut model = field(&config, "model")
                    .filter(|model| is_dictionary(model))
                    .cloned();
                let model = model.get_or_insert_with(|| json!({}));
                let near = Live::argument(&call, "config");
                Some(Answer::result(own_provider(&near, model).await))
            })
        },
    ),
    Rule::flow(ROUTE, &[], |call| {
        Box::pin(async move {
            let model: Value = call.get("model_cfg")?;
            let config: Value = call.get("config")?;
            let config = if is_dictionary(&config) {
                json!(Object::argument("config"))
            } else {
                json!({})
            };
            let near = Live::argument(&call, "config");
            let route = route(&near, &model, &config).await;
            Some(Answer::result(route.map(|items| json!(Tuple { items }))))
        })
    }),
    Rule::flow("gateway.session_route_identity:same_route", &[], |call| {
        Box::pin(async move {
            Some(Answer::result(
                are_same(&Live::argument(&call, "config")).await,
            ))
        })
    }),
];

/// `str(value or "").strip()`.
async fn clean(near: &Live<'_>, value: Option<&Value>) -> Result<String, HermesError> {
    match value.filter(|value| is_true(value)) {
        Some(value) => Ok(strip(&text(near, value).await?).to_owned()),
        None => Ok(String::new()),
    }
}

/// The one name of a provider that has several names.
async fn main_name(near: &Live<'_>, name: &str) -> Result<String, HermesError> {
    let main = near.other("hermes_cli.models:normalize_provider");
    let main: String = main.call("", json!([name]), json!({})).await?;
    let find = near.other("hermes_cli.auth:resolve_provider");
    match find.call("", json!([main]), json!({})).await {
        Err(error) if error.is("hermes_cli.auth:AuthError") => Ok(main),
        answer => answer,
    }
}

/// The entry of the settings behind `custom:name`.
async fn entry<'a>(
    near: &Live<'a>,
    name: &str,
    config: &Value,
) -> Result<Option<Live<'a>>, HermesError> {
    let find = near.other(NAMED);
    let entry = find.make("", json!([name, config]), json!({})).await?;
    let is_empty = match &entry {
        Some(entry) => entry
            .field::<Value>("")
            .await
            .is_ok_and(|entry| !is_true(&entry)),
        None => true,
    };
    Ok(entry.filter(|_| !is_empty))
}

async fn key_of_entry(
    near: &Live<'_>,
    name: &Value,
    config: &Value,
) -> Result<String, HermesError> {
    let name = clean(near, Some(name)).await?.to_lowercase();
    let Some(key) = name.strip_prefix("custom:") else {
        return Ok(String::new());
    };
    let entry = entry(near, &name, config).await?;
    Ok(entry.map_or_else(String::new, |_| strip(key).to_owned()))
}

/// The provider of the profile. An address without a name is a provider too, and its name is `custom`.
async fn own_provider(near: &Live<'_>, model: &mut Value) -> Result<String, HermesError> {
    let provider = clean(near, field(model, "provider")).await?.to_lowercase();
    let address = clean(near, field(model, "base_url")).await?;
    if ["", "auto"].contains(&provider.as_str()) && !address.is_empty() {
        let config = near.other("builtins:dict");
        let named = json!({"provider": "custom"});
        *model = json!(config.make("", json!([model]), named).await?);
    }
    let route = near.other(ROUTE);
    let args = json!([model, Object::argument("config")]);
    let Tuple {
        items: (provider, _),
    }: Tuple<Route> = route.call("", args, json!({})).await?;
    Ok(provider)
}

/// The provider and the address.
async fn route(near: &Live<'_>, model: &Value, config: &Value) -> Result<Route, HermesError> {
    let name = clean(near, field(model, "provider")).await?.to_lowercase();
    if ["", "auto"].contains(&name.as_str()) {
        return Ok(("auto".to_owned(), String::new()));
    }
    let mut address = clean(near, field(model, "base_url")).await?;
    let provider = match entry(near, &name, config).await? {
        Some(entry) => {
            let entry: Value = entry.field("").await?;
            let short = near.other("hermes_cli.providers:custom_provider_slug");
            let part = async |key: &str| match field(&entry, key).filter(|part| is_true(part)) {
                Some(part) => text(near, part).await,
                None => Ok(String::new()),
            };
            let args = json!([part("name").await?, part("provider_key").await?]);
            if address.is_empty() {
                address = clean(near, field(&entry, "base_url")).await?;
            }
            short.call("", args, json!({})).await?
        }
        None => main_name(near, &name).await?,
    };
    Ok((provider, address.trim_end_matches('/').to_owned()))
}

async fn are_same(near: &Live<'_>) -> Result<bool, HermesError> {
    let route = near.other(ROUTE);
    let route = async |settings: &str| {
        let args = json!([settings, "config"].map(Object::argument));
        let Tuple { items }: Tuple<Route> = route.call("", args, json!({})).await?;
        Ok::<_, HermesError>(items)
    };
    let (one, address) = route("a_cfg").await?;
    let (other, other_address) = route("b_cfg").await?;
    // `auto` keeps the service that is there.
    if one == "auto" || other == "auto" {
        return Ok(true);
    }
    if address.is_empty() && other_address.is_empty() {
        return Ok(one == other);
    }
    let clean = near.other("hermes_cli.route_identity:normalize_route_base_url");
    let clean = async |address: String| clean.call::<Value>("", json!([address]), json!({})).await;
    Ok(clean(address).await? == clean(other_address).await?)
}
