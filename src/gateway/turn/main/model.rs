//! The provider, the key and the size of the model for a chat.

use serde_json::{Value, json};

use super::super::tools::{quiet, some};
use crate::gateway::rules::values::NEW;
use crate::gateway::{
    access::{
        ask::{Done, except},
        dictionary::{Dictionary, field, is_dictionary, rows},
    },
    busy::{NONE, made},
    python::{str_of, strip, whole_number},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Tuple, is_true, members},
    },
};

const LOAD: &str = "gateway.run:_load_gateway_config";
const WITH_BACKUP: &str = "hermes_cli.runtime_provider:resolve_runtime_with_fallback";
const RESOLVE: &str = "hermes_cli.runtime_provider:resolve_runtime_provider";
const FAILED_LOGIN: &str = "agent.primary_auth_fallback:RUNTIME_KEY";

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    flow!(
        "gateway.run:_resolve_runtime_agent_kwargs",
        |call, target_model: Value| async {
            for_profile(&Live::name(call, WITH_BACKUP), &target_model).await
        }
    ),
    plain!(
        "gateway.run:_runtime_agent_kwargs",
        &[],
        |_call, runtime: Dictionary| for_agent(&runtime)
    ),
    flow!(
        "gateway.run:_resolve_gateway_model_context",
        |call, model: Value, route: Option<Dictionary>| async {
            let near = Live::name(call, LOAD);
            let model = match some(&model) {
                Some(model) => model.clone(),
                None => {
                    near.function("gateway.run:_resolve_gateway_model", ())
                        .await?
                }
            };
            size(&near, model, route.unwrap_or_default()).await
        }
    ),
    flow!(
        "gateway.run:_resolve_runtime_agent_kwargs_for_provider",
        |call, provider: Value, target_model: Value, base_url: Value| async {
            let near = Live::name(call, RESOLVE);
            let is_custom = strip(&str_of(&provider)).to_lowercase() == "custom";
            let named = json!({
                "requested": provider,
                "target_model": some(&target_model),
                "explicit_base_url": is_custom.then_some(base_url),
            });
            let runtime: Done<Dictionary> = near.call_named("", (), named).await;
            let runtime = match except(runtime)? {
                Ok(runtime) => runtime,
                Err(error) => return Err(for_person(&near, &error).await?),
            };
            let mut all = for_agent(&runtime);
            for name in ["request_overrides", "capabilities"] {
                let value = runtime.some(name).cloned();
                all.put(name, value.unwrap_or_else(|| json!({})));
            }
            Ok(all)
        }
    ),
    plain!(
        "gateway.run:_deep_merge_request_overrides",
        &[],
        |_call, base: Option<Dictionary>, r#override: Option<Dictionary>| {
            merged(base.unwrap_or_default(), r#override.unwrap_or_default())
        }
    ),
    flow!("gateway.run:_best_effort", |call, debug_msg: Value| async {
        let step = Live::argument(call, "fn");
        match except(step.later("", ()).await)? {
            Ok(value) => Ok(value),
            Err(error) => {
                if is_true(&debug_msg) {
                    // The line has one `%s` for the error.
                    let log = step.other("gateway.run:logger");
                    log.call::<Value>("debug", (debug_msg, error)).await?;
                }
                Ok(None)
            }
        }
    }),
    flow!(
        "gateway.run:_credential_pool_for_provider",
        |call, provider: Value, target_model: Value, base_url: Value| async {
            let name = some(&provider).map_or_default(str_of);
            let name = strip(&name);
            if name.is_empty() {
                return Ok(None);
            }
            let resolve = "gateway.run_turn_prepare:resolve_override_runtime_kwargs";
            let resolve = Live::name(call, resolve);
            let runtime = resolve.call("", (name, target_model, base_url)).await;
            let Ok(runtime): Done<Dictionary> = except(runtime)? else {
                tracing::debug!("Failed to resolve credential pool for provider={name}");
                return Ok(None);
            };
            Ok(Some(runtime.value("credential_pool")))
        }
    ),
];

/// The error of a provider in words for a person.
async fn for_person(near: &Live<'_>, error: &HermesError) -> Done<HermesError> {
    let say = "hermes_cli.runtime_provider:format_runtime_provider_error";
    let text: String = near.function(say, [error]).await?;
    Ok(HermesError::new("builtins:RuntimeError", text).because(error))
}

/// The provider and the key of the profile, or the ones of the next model in its list when the login fails.
async fn for_profile(near: &Live<'_>, chosen: &Value) -> Done<Dictionary> {
    let read = "hermes_cli.runtime_provider:_get_model_config";
    let own: Dictionary = near.function(read, ()).await?;
    let text = |value: Option<&Value>| strip(&value.map_or_default(str_of)).to_owned();
    // The notice names them when another model must do the work.
    let model = text(some(chosen).or_else(|| own.some("default")));
    let provider = text(own.some("provider"));
    let target = json!({"target_model": (!model.is_empty()).then_some(&model)});
    let found = near.call_named("", [made(LOAD, &NONE)], target).await;
    let found: Done<Tuple<(Dictionary, Option<Dictionary>)>> = except(found)?;
    let (runtime, backup) = match found {
        Ok(found) => found.items,
        Err(error) => return Err(for_person(near, &error).await?),
    };
    let mut all = for_agent(&runtime);
    let Some(backup) = backup else {
        let known = runtime.value("capabilities");
        let known = Some(&known).filter(|known| is_dictionary(known));
        let known = known.map_or_default(rows).into_iter();
        let known = known
            .filter(|(_, is_able)| is_able.is_boolean())
            .map(|(name, is_able)| (name.into(), is_able.clone()));
        all.put("capabilities", json!(Dictionary(known.collect())));
        return Ok(all);
    };
    let word = |value: Option<&Value>, other: &str| value.cloned().unwrap_or_else(|| other.into());
    let next = runtime.some("provider").or_else(|| backup.some("provider"));
    let notice = (
        provider,
        model,
        word(next, "unknown"),
        word(backup.some("model"), "default"),
    );
    let failed: String = near.other(FAILED_LOGIN).field("").await?;
    all.put("model", backup.value("model"));
    all.put(&failed, runtime.value(&failed));
    let say = "gateway.run:pre_agent_fallback_notice";
    all.put(
        "_fallback_notice",
        near.function::<Value>(say, notice).await?,
    );
    Ok(all)
}

/// The values that each agent gets from its provider.
fn for_agent(runtime: &Dictionary) -> Dictionary {
    let mut all = Dictionary::default();
    for name in [
        "api_key",
        "base_url",
        "provider",
        "requested_provider",
        "api_mode",
        "command",
        "args",
        "credential_pool",
        "request_overrides",
    ] {
        let value = runtime.value(name);
        let value = if name == "args" {
            json!(some(&value).and_then(members).cloned().unwrap_or_default())
        } else {
            value
        };
        all.put(name, value);
    }
    all
}

/// Puts the new settings over the old ones. A dictionary goes into a dictionary, and nothing never replaces one.
fn merged(mut base: Dictionary, more: Dictionary) -> Dictionary {
    let inner = |value: Value| Dictionary::or_empty(Some(&value));
    for (key, value) in more.0 {
        let known = base.get(&key).filter(|known| is_dictionary(known)).cloned();
        let value = match known {
            Some(_) if value.is_null() => continue,
            Some(known) if is_dictionary(&value) => json!(merged(inner(known), inner(value))),
            _ => value,
        };
        base.set(key, value);
    }
    base
}

/// What the settings say about the model, and where the model really runs.
#[derive(Default)]
struct Place {
    model: Value,
    provider: Value,
    host: Value,
    key: Value,
    /// The size of the memory of the model, if the person wrote one down.
    size: Option<i64>,
    own_providers: Value,
}

impl Place {
    /// The settings of the profile. An error keeps the values that are known until then.
    async fn read(&mut self, near: &Live<'_>) -> Done<()> {
        let config: Dictionary = near.call("", ()).await?;
        if config.0.is_empty() {
            return Ok(());
        }
        let model = config.named("model").cloned().unwrap_or_else(|| json!({}));
        if is_dictionary(&model) {
            let value = |name| field(&model, name).and_then(some).cloned();
            self.model = value("default")
                .or_else(|| field(&model, "model").cloned())
                .unwrap_or_default();
            self.size = field(&model, "context_length").and_then(whole_number);
            self.provider = value("provider").unwrap_or_default();
            self.host = value("base_url").unwrap_or_default();
        }
        let find = "hermes_cli.config:get_compatible_custom_providers";
        let own = quiet(near.function(find, [&config]).await)?;
        self.own_providers = own.unwrap_or_else(|| config.value("custom_providers"));
        Ok(())
    }

    /// The place where the model of the chat runs. A choice of the person for this chat has its own place.
    async fn find(&mut self, near: &Live<'_>, route: &Dictionary) -> Done<()> {
        let has_place = ["base_url", "_runtime_resolved"]
            .into_iter()
            .any(|name| route.some(name).is_some());
        let keep = |new: Option<&Value>, old: &Value| new.unwrap_or(old).clone();
        if has_place {
            self.provider = keep(route.some("provider"), &self.provider);
            self.host = keep(route.some("base_url"), &"".into());
            self.key = route.value("api_key");
            return Ok(());
        }
        let resolve = "gateway.run:_resolve_runtime_agent_kwargs";
        let runtime: Dictionary = near.function(resolve, ()).await?;
        self.provider = keep(runtime.some("provider"), &self.provider);
        self.host = keep(runtime.some("base_url"), &self.host);
        self.key = runtime.value("api_key");
        Ok(())
    }
}

/// The size of the memory of a model at the place where it runs, and who says so.
async fn size(near: &Live<'_>, model: Value, route: Dictionary) -> Done<Value> {
    let mut place = Place::default();
    quiet(place.read(near).await)?;
    let written = (
        place.model.clone(),
        place.host.clone(),
        place.provider.clone(),
    );
    quiet(place.find(near, &route).await)?;
    let (known_model, known_host, known_provider) = written;
    if place.size.is_some() {
        // The size that a person wrote down is only for the model and the place of the settings.
        let is_other = "hermes_cli.route_identity:should_clear_context_pin";
        let rows = (
            known_model,
            &model,
            known_host,
            &place.host,
            known_provider,
            &place.provider,
        );
        if quiet(near.function::<bool>(is_other, rows).await)?.unwrap_or(true) {
            place.size = None;
        }
    }
    if place.size.is_none() && is_true(&place.own_providers) && is_true(&place.host) {
        let find = near.other("hermes_cli.config:get_custom_provider_context_length");
        let named = json!({
            "model": model, "base_url": place.host, "custom_providers": place.own_providers,
        });
        let own: Option<Option<i64>> = quiet(find.call_named("", (), named).await)?;
        place.size = own.flatten().filter(|size| *size != 0);
    }
    let or_empty = |value: &Value| some(value).cloned().unwrap_or_else(|| "".into());
    let (host, provider) = (or_empty(&place.host), or_empty(&place.provider));
    let named = json!({
        "base_url": host,
        "api_key": or_empty(&place.key),
        "config_context_length": place.size,
        "provider": provider,
        "custom_providers": place.own_providers,
    });
    let find = near.other("agent.model_metadata:get_model_context_length");
    let length: Value = find.call_named("", [&model], named).await?;
    let is_guess = near.other("agent.context_pin:is_fallback_context_length");
    let named = json!({"model": str_of(&model), "provider": provider, "base_url": host});
    let is_guess: bool = is_guess.call_named("", [&length], named).await?;
    let source = if place.size.is_some() {
        "config"
    } else if is_guess {
        "default"
    } else {
        "detected"
    };
    Ok(json!({
        (NEW.as_str()): "gateway.run:_GatewayModelContext",
        "args": [],
        "named": {
            "model": model,
            "provider": provider,
            "base_url": host,
            "context_length": length,
            "context_source": source,
        },
    }))
}
