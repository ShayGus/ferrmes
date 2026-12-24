//! Which company, address and key a chat with fixed settings uses.

use serde_json::{Value, json};

use super::KEPT;
use crate::gateway::{
    access::{ask::Done, dictionary::Dictionary},
    python::parse,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Object, Tuple, is_true},
    },
    turn::tools::some,
};

const ROUTE: &str = "gateway.session_worker_construct:route_runtime";
const SAME: &str = "hermes_cli.route_identity:normalize_route_base_url";

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        ROUTE,
        |call, model: Value, key: Value, fallback: Value| async {
            let policy = Live::argument(call, "policy");
            let frozen: Dictionary = policy.given("frozen").field("").await?;
            let own = Dictionary::or_empty(frozen.some("model"));
            let address = launch_address(&policy, &own).await?;
            let find = find(&policy, &own, model, key, address, is_true(&fallback));
            // Each step reads the fixed settings, and never the file of now. So the key never goes to a new address.
            let scope = policy.other("hermes_cli.runtime_provider:frozen_runtime_config");
            scope.within("", [Object::argument("frozen")], find).await
        }
    )
    .keeps(&["policy", "frozen"]),
    flow!(
        "gateway.session_worker_construct:worker_route",
        |call, construct: Dictionary| async {
            let policy = Live::argument(call, "policy");
            let now: Tuple<(Value, Value)> = policy.call("effective", ()).await?;
            let (frozen, model) = now.items;
            let mut frozen = Dictionary::or_empty(Some(&frozen));
            if construct.has("fallback_model") {
                let models = construct.some("fallback_model").cloned();
                frozen.put("fallback_providers", models.unwrap_or_else(|| json!([])));
                frozen.put("fallback_model", Value::Null);
            }
            // The key can be missing only when the gateway made a mistake.
            let Some(key) = construct.get(&"api_key".into()).cloned() else {
                return Err(HermesError::new("builtins:KeyError", "api_key"));
            };
            let args = (&policy, Value::from(frozen.clone()), model, &key);
            let found: Tuple<(Dictionary, Value)> = policy.function(ROUTE, args).await?;
            let (route, backup) = found.items;
            if !backup.is_null() {
                // This route belongs to another model, and the agent changes to it by itself.
                return Ok(json!({}));
            }
            let mut mode = route.value("api_mode");
            let own = Dictionary::or_empty(frozen.some("model"));
            if mode == "chat_completions"
                && route.value("provider") != "custom"
                && own.some("api_mode").is_none()
            {
                // It is only the usual value, and the agent knows a better one for some models.
                mode = Value::Null;
            }
            let key = some(&key).cloned();
            Ok(json!({
                "api_key": key.unwrap_or_else(|| route.value("api_key")),
                "base_url": route.value("base_url"),
                "api_mode": mode,
            }))
        }
    )
    .keeps(KEPT),
];

/// The address of the first request, if the chat did not change to another one.
async fn launch_address(policy: &Live<'_>, own: &Dictionary) -> Done<Value> {
    let request: String = policy.field("request_json").await?;
    let request = parse(&request).map_err(|_| {
        HermesError::new(
            "builtins:ValueError",
            "the request of the policy is not JSON",
        )
    })?;
    let address = request.get("base_url").cloned().unwrap_or_default();
    if is_true(&address) {
        let first: Value = policy.function(SAME, [&address]).await?;
        let now: Value = policy.function(SAME, [own.value("base_url")]).await?;
        if first != now {
            return Ok(Value::Null);
        }
    }
    Ok(address)
}

async fn find<'a>(
    policy: &Live<'a>,
    own: &Dictionary,
    model: Value,
    key: Value,
    address: Value,
    has_backup: bool,
) -> Done<Tuple<(Option<Live<'a>>, Value)>> {
    let provider = own.value("provider");
    let frozen = Object::argument("frozen");
    let mut named = json!({
        "requested_provider": provider,
        "explicit_api_key": key,
        "explicit_base_url": address,
        "target_model": model,
        "config": frozen,
    });
    let custom = "hermes_cli.runtime_provider_custom:_resolve_named_custom_runtime";
    let custom = policy.other(custom).make_named("", (), named).await?;
    if custom.is_some() {
        return Ok(Tuple {
            items: (custom, Value::Null),
        });
    }
    named = json!({
        "requested": provider,
        "target_model": model,
        "explicit_base_url": address,
        "explicit_api_key": key,
    });
    if !has_backup {
        let find = policy.other("hermes_cli.runtime_provider:resolve_runtime_provider");
        return Ok(Tuple {
            items: (find.make_named("", (), named).await?, Value::Null),
        });
    }
    // Without a login for the first model, the backup models of these settings come next.
    let find = policy.other("hermes_cli.runtime_provider:resolve_runtime_with_fallback");
    let found = find.part_of_named("", [frozen], named).await?;
    Ok(Tuple {
        items: (found.item(0).await?, found.value(1).await?),
    })
}
