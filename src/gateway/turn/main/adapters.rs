//! The connections to the apps: how they start, how they end, and how long the gateway waits before it tries again.

use serde_json::{Value, json};

use crate::gateway::{
    access::{
        ask::{Done, except, must},
        dictionary::Dictionary,
    },
    busy::{made, values},
    python::{number, str_of},
    rules::{
        Rule,
        live::Live,
        macros::{flow, plain},
        values::{Tuple, is_word},
    },
};

const LIFE: &str = "gateway.run:GatewayAdapterLifecycleMixin";
const LIMIT: &str = "gateway.run:_reconnect_attention_after_secs";
const LONGEST_WAIT: i64 = 300;

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    flow!("gateway.run:_dispose_unused_adapter", |call| async {
        let Some(adapter) = Live::optional(call, "adapter") else {
            return Ok(());
        };
        let Err(error) = except(end(&adapter).await)? else {
            return Ok(());
        };
        let name = name_of(&adapter).await?;
        tracing::debug!(
            "Adapter dispose raised on unowned adapter {name}: {}",
            error.text()
        );
        Ok(())
    })
    .keeps(&["adapter"]),
    plain!(
        "gateway.run:_reconnect_backoff",
        &[],
        |_call, attempt: i64| {
            const FIRST: i64 = 30;
            match attempt {
                1..=4 => json!(FIRST << (attempt - 1)),
                5.. => json!(LONGEST_WAIT),
                _ => json!(30.0 * 0.5_f64.powi(i32::try_from(1 - attempt).ok()?)),
            }
        }
    ),
    flow!(LIMIT, |call| async {
        const NAME: &str = "reconnect_attention_after";
        let config = Live::name(call, "hermes_cli.config:load_config_readonly");
        // One program serves many profiles, and the settings can change while it works.
        let agent: Value = config.part_of("", ()).await?.call("get", ["agent"]).await?;
        let limit = Dictionary::or_empty(Some(&agent)).value(NAME);
        if let Some(limit) = number(&limit) {
            return Ok(json!(limit));
        }
        let normal: Value = config
            .other("gateway.run:_DEFAULT_CONFIG")
            .call("__getitem__", ["agent"])
            .await?;
        let normal = Dictionary::or_empty(Some(&normal)).value(NAME);
        Ok(made("builtins:float", &[normal]))
    }),
    flow!(
        "gateway.run:_reconnect_needs_attention",
        |call, now: Value| async {
            let place = Live::argument(call, "info");
            let limit: f64 = place.function(LIMIT, ()).await?;
            if limit <= 0.0 {
                return Ok(false);
            }
            let [start]: [Value; 1] = values(&place, &["queued_at"]).await?;
            if start.is_null() {
                place.put("", "queued_at", now).await?;
                return Ok(false);
            }
            let waited = number(&now)
                .zip(number(&start))
                .map(|(now, start)| now - start);
            Ok(waited.is_some_and(|waited| waited >= limit))
        }
    )
    .keeps(&["info"]),
    flow!(
        "gateway.run:_builtin_adapter_import",
        |call, module: String, adapter_name: String, requirement: String| async {
            let import = Live::name(call, "importlib:import_module");
            let module = format!("gateway.platforms.{module}");
            let module = import.part_of("", [module]).await?;
            let part = |name: &str| made("builtins:getattr", &(&module, name));
            Ok(json!(Tuple {
                items: [part(&adapter_name), part(&requirement)],
            }))
        }
    ),
    flow!(
        "gateway.run:_instantiate_builtin_adapter",
        |call, platform: Value| async {
            let parts = match &platform {
                app if is_word(app, "api_server") => [
                    "api_server",
                    "APIServerAdapter",
                    "check_api_server_requirements",
                    "API Server",
                ],
                app if is_word(app, "webhook") => [
                    "webhook",
                    "WebhookAdapter",
                    "check_webhook_requirements",
                    "Webhook",
                ],
                app if is_word(app, "msgraph_webhook") => [
                    "msgraph_webhook",
                    "MSGraphWebhookAdapter",
                    "check_msgraph_webhook_requirements",
                    "MSGraph webhook",
                ],
                _ => return Ok(None),
            };
            let [module, class, check, title] = parts;
            let import = Live::name(call, "gateway.run:_builtin_adapter_import");
            let found = import.part_of("", (module, class, check)).await?;
            let class = must(found.item(0).await?)?;
            let is_ready = match found.item(1).await? {
                Some(check) if check.function("builtins:callable", [&check]).await? => {
                    check.says("", ()).await?
                }
                Some(is_ready) => is_ready.is_true().await?,
                None => false,
            };
            if !is_ready {
                tracing::warn!("{title}: aiohttp not installed");
                return Ok(None);
            }
            class.make("", [class.given("config")]).await
        }
    )
    .keeps(&["config"]),
];

/// The name of a connection for the log.
async fn name_of(adapter: &Live<'_>) -> Done<String> {
    let name: Option<Value> = adapter.known_field("name").await?;
    if let Some(name) = name {
        return Ok(str_of(&name));
    }
    adapter.field("__class__.__name__").await
}

/// Ends a connection that the gateway never used. One that does not end in time goes on alone, because the others wait.
async fn end(adapter: &Live<'_>) -> Done<()> {
    let life = adapter.other(LIFE);
    let limit: f64 = life.call("_adapter_disconnect_timeout_secs", ()).await?;
    let work = adapter.later("disconnect", ()).await?;
    let task = adapter
        .other("asyncio:ensure_future")
        .later("", [work])
        .await?;
    let task = must(task)?;
    if limit > 0.0 && !life.says("_wait_or_detach", (&task, limit)).await? {
        let name = name_of(adapter).await?;
        tracing::warn!("Timed out after {limit:.1}s disposing unused {name} adapter; detached it");
        return Ok(());
    }
    super::super::tools::wait_for(&task).await
}
