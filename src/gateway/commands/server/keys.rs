//! The keys of the model makers that a person gives or takes away in the model list of a terminal. A key goes to Python,
//! which writes it to the `.env` file. No log and no answer has it.

use serde::Deserialize;
use serde_json::{Value, json};

use super::{super::step::Step, Request};
use crate::gateway::{
    python,
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Items, Plain, Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!("tui_gateway.methods_complete:_model_skew_err", |call| {
        let any = Live::name(&call, "gateway.code_skew:detect_code_skew");
        let id: Value = call.get("rid")?;
        old_code(&any).await.map(|error| {
            error.map_or(Value::Null, |error| {
                json!({"jsonrpc": "2.0", "id": id, "error": {"code": 5098, "message": error}})
            })
        })
    }),
    function!("tui_gateway.methods_complete:_.model.save_key", |call| {
        save(&Request::of(&call)?).await
    }),
    function!("tui_gateway.methods_complete:_.model.disconnect", |call| {
        forget(&Request::of(&call)?).await
    }),
];

/// The text for a program that runs older code than the one on the disk. Its list of models can be wrong.
async fn old_code(any: &Live<'_>) -> Step<Option<Value>> {
    let skew: Option<Tuple<(Value, Value)>> = any
        .function("gateway.code_skew:detect_code_skew", ())
        .await?;
    let Some(Tuple {
        items: (start, disk),
    }) = skew
    else {
        return Ok(None);
    };
    let text = any.other("agent.i18n:t");
    let named = json!({"boot_rev": start, "disk_rev": disk});
    let error: Value = text
        .call_named("", ["gateway.model.err_skew"], named)
        .await?;
    let named = json!({"error": error});
    text.call_named("", ["gateway.model.error_prefix"], named)
        .await
        .map(Some)
}

/// `(params.get(name) or "").strip()`.
fn word(request: &Request<'_>, name: &str) -> Step<String> {
    match request.get(name) {
        value if !is_true(value) => Ok(String::new()),
        Value::String(text) => Ok(python::strip(text).to_owned()),
        value => {
            let class = python::class_name(value);
            let error = format!("'{class}' object has no attribute 'strip'");
            Err(HermesError::new("builtins:AttributeError", error))
        }
    }
}

const MAKERS: &str = "hermes_cli.auth:PROVIDER_REGISTRY";
const KEYS: &str = "hermes_cli.config:load_env";

async fn save(request: &Request<'_>) -> Step<Value> {
    let any = &request.any;
    if let Some(error) = old_code(any).await? {
        return Ok(request.no(5098, error));
    }
    let (id, key) = (word(request, "slug")?, word(request, "api_key")?);
    if id.is_empty() || key.is_empty() {
        return Ok(request.no(4001, "slug and api_key are required"));
    }
    let is_managed: Value = any.function("hermes_cli.config:is_managed", ()).await?;
    if is_true(&is_managed) {
        return Ok(request.no(4006, "managed install \u{2014} credentials are read-only"));
    }
    let Some(maker) = any.other(MAKERS).make("get", [&id]).await? else {
        return Ok(request.no(4002, format!("unknown provider: {id}")));
    };
    let name: String = maker.field("name").await?;
    let kind: String = maker.field("auth_type").await?;
    if kind != "api_key" {
        let error = format!("{name} uses {kind} auth \u{2014} run `hermes model` to configure");
        return Ok(request.no(4003, error));
    }
    let names: Option<Items<String>> = maker.field("api_key_env_vars").await?;
    let Some(place) = names.and_then(|Items(names)| names.into_iter().next()) else {
        return Ok(request.no(4004, format!("no env var defined for {name}")));
    };
    let keys = any.other(KEYS).part_of("", ()).await?;
    // Python compares the keys, so the old one stays there.
    let old = keys
        .part_of("__contains__", [&place])
        .await?
        .is_true()
        .await?;
    let is_same = old && {
        let old = keys.part_of("__getitem__", [&place]).await?;
        any.function("operator:eq", (old, &key)).await?
    };
    let save = "hermes_cli.credential_lifecycle:save_provider_env_credential";
    any.other(save).make("", (&place, &key)).await?;
    if !is_same {
        let terminal: Value = request
            .server("_resolve_session_platform")
            .call("", ())
            .await?;
        let done = "hermes_cli.observability.shared_metrics_setup:record_provider_setup_done";
        any.other(done)
            .make_named("", (terminal, &id), json!({"background": true}))
            .await?;
    }
    // The start of the gateway can have noted that no model has a key.
    any.other("hermes_cli.free_tier_bootstrap:reconcile_record")
        .make("", ())
        .await?;
    let agent = request
        .server("_session_agent")
        .make("", [Plain(json!(request.params))])
        .await?;
    let context = request
        .server("_model_picker_context")
        .part_of("", [agent])
        .await?;
    let models = any.other("hermes_cli.inventory:build_models_payload");
    let models = models
        .part_of_named("", [context], json!({"picker_hints": true}))
        .await?;
    let rows: Vec<Plain> = models.call("__getitem__", ["providers"]).await?;
    let row = rows
        .into_iter()
        .find_map(|Plain(row)| (row["slug"] == *id).then_some(row));
    let mut row = row.unwrap_or_else(
        || json!({"slug": id, "name": name, "is_current": false, "models": [], "total_models": 0}),
    );
    row["authenticated"] = true.into();
    Ok(request.ok(json!({"provider": Plain(row)})))
}

/// Removes the keys and the logins of a model maker. All of them, or it is back after the next start.
async fn forget(request: &Request<'_>) -> Step<Value> {
    #[derive(Default, Deserialize)]
    struct Removed {
        #[serde(default)]
        found: Value,
    }

    let any = &request.any;
    let id = word(request, "slug")?;
    if id.is_empty() {
        return Ok(request.no(4001, "slug is required"));
    }
    let maker = any.other(MAKERS).make("get", [&id]).await?;
    let mut name = id.clone();
    let mut places = Vec::new();
    if let Some(maker) = maker {
        name = maker.field("name").await?;
        let names: Option<Items<String>> = maker.field("api_key_env_vars").await?;
        places = names.map_or_default(|Items(names)| names);
    }
    // It asks for all of them first: with a refusal in the middle, the keys before it would be gone.
    let mut free = Vec::new();
    for place in places {
        let refusal: Value = any
            .function("hermes_cli.config:env_write_refusal", (&place, "remove"))
            .await?;
        if refusal.is_null() {
            free.push(place);
        } else if is_used(any, &place).await? {
            return Ok(request.no(5035, refusal));
        }
    }
    let mut is_gone = false;
    for place in free {
        let remove = "hermes_cli.credential_lifecycle:remove_provider_env_credential";
        let removed: Removed = any.function(remove, [place]).await?;
        is_gone |= is_true(&removed.found);
    }
    let login: Value = any
        .function("hermes_cli.auth:clear_provider_auth", [&id])
        .await?;
    if !is_gone && !is_true(&login) {
        return Ok(request.no(4005, format!("no credentials found for {id}")));
    }
    Ok(request.ok(json!({"slug": id, "name": name, "disconnected": true})))
}

/// Whether a key that this program must not change has a value.
async fn is_used(any: &Live<'_>, place: &str) -> Step<bool> {
    let is_managed: Value = any
        .function("hermes_cli.managed_scope:is_env_managed", [place])
        .await?;
    if is_true(&is_managed) {
        return Ok(true);
    }
    let keys = any.other(KEYS).part_of("", ()).await?;
    for keys in [any.other("os:environ"), keys] {
        if let Some(key) = keys.make("get", [place]).await?
            && key.is_true().await?
        {
            return Ok(true);
        }
    }
    Ok(false)
}
