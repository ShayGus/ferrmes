//! How a bot is made: its packages, its code and what happens when there is no bot.

use serde_json::{Value, json};

use super::{REGISTRY, app_of, healer, name_of, own, profile_of, recovery, status};
use crate::gateway::{
    profiles::http::{ask, later, part_of},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Truth, Tuple},
    },
};

const HAS_TOKEN: &str = "gateway.run:_platform_has_bot_credential";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(healer!("_adapter_may_heal"), &[], |call| {
        Box::pin(async move { Some(Answer::result(may_heal(&call).await)) })
    }),
    Rule::flow(healer!("_create_adapter_off_loop_deps"), &[], |call| {
        Box::pin(async move {
            let args = json!([Object::argument("platform"), Object::argument("config")]);
            let known = json!({"deps_verdicts": Object::argument("deps_verdicts")});
            let own = own(&call);
            let make = async {
                let done = own.part_of_named("_create_adapter_off_loop_probed", args, known);
                Ok(json!(done.await?.item(0).await?))
            };
            Some(Answer::result(make.await))
        })
    })
    .in_step(),
    Rule::flow(healer!("_create_adapter_off_loop_probed"), &[], |call| {
        Box::pin(async move { Some(Answer::result(create(&call).await)) })
    })
    .in_step(),
    Rule::flow(healer!("_rearm_failed_plugin_load"), &[], |call| {
        Box::pin(async move { Some(Answer::result(load_again(&call).await)) })
    })
    .in_step(),
    Rule::flow(healer!("_stand_down_unbuilt_secondary"), &[], |call| {
        Box::pin(async move {
            let key = format!("{}:{}", profile_of(&call), name_of(&app_of(&call)));
            let state = json!({
                "platform_state": "disabled",
                "error_code": null,
                "error_message": Object::argument("reason"),
                "needs_attention": false,
            });
            let done = status(&own(&call), key, state).await;
            Some(Answer::result(done.map(|()| Value::Null)))
        })
    }),
    Rule::flow(healer!("_note_unbuilt_secondary_platform"), &[], |call| {
        Box::pin(async move { Some(Answer::result(no_bot(&call).await)) })
    }),
];

/// Whether an app without a bot can get one without a change of the settings. A program that the bot needs can be too
/// slow once, and the code of a plugin can come later. An app without a token never gets a bot.
async fn may_heal(call: &Call) -> Result<bool, HermesError> {
    let app = app_of(call);
    let args = json!([app, Object::argument("platform_config")]);
    let Truth(has_token) = ask(call, HAS_TOKEN, args).await?;
    if !has_token {
        return Ok(false);
    }
    if call.get::<Value>("requirements_met") == Some(json!(false)) {
        return Ok(true);
    }
    let own_code = Live::name(call, "gateway.run:_BUILTIN_ADAPTERS");
    let Truth(is_builtin) = own_code.call("__contains__", [&app]).await?;
    if is_builtin {
        return Ok(false);
    }
    let registry = Live::name(call, REGISTRY);
    let Truth(is_known) = registry.call("is_registered", [name_of(&app)]).await?;
    Ok(!is_known)
}

/// Makes a bot. Its packages come first and outside the event loop, because an install can take long.
async fn create(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let app = app_of(call);
    let known: Option<Value> = match Live::optional(call, "deps_verdicts") {
        Some(known) if known.call::<Truth>("__contains__", [&app]).await?.0 => {
            Some(known.call("__getitem__", [&app]).await?)
        }
        _ => None,
    };
    let is_ready = if let Some(is_ready) = known {
        is_ready
    } else {
        let install = part_of(Object::name(REGISTRY), "ensure_deps");
        let install = json!([install, name_of(&app)]);
        own.call("_run_in_executor_with_context", install).await?
    };
    let registry = Live::name(call, REGISTRY);
    let args = json!([app, Object::argument("config")]);
    let bot = registry
        .within(
            "deps_resolved_off_loop",
            [&is_ready],
            own.make("_create_adapter", args),
        )
        .await?;
    Ok(json!(Tuple {
        items: (bot, is_ready),
    }))
}

/// Loads the code of a plugin again after an error. A broken plugin gets only a few tries.
async fn load_again(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let entry = Live::argument(call, "info");
    let count: u64 = entry.call("get", json!(["load_rearms", 0])).await?;
    let most: u64 = Live::name(call, recovery!("_MAX_PLUGIN_LOAD_REARMS"))
        .field("")
        .await?;
    if count >= most {
        return Ok(Value::Null);
    }
    let plugins = Live::name(call, "hermes_cli.plugins:get_plugin_manager");
    let plugins = plugins.part_of("", ()).await?;
    let load = json!([
        part_of(plugins, "rearm_failed_platform"),
        name_of(&app_of(call))
    ]);
    let Truth(may_load) = own.call("_run_in_executor_with_context", load).await?;
    if may_load {
        entry
            .call::<Value>("__setitem__", json!(["load_rearms", count + 1]))
            .await?;
    }
    Ok(Value::Null)
}

/// Says why an app of a profile has no bot at the start. Only one that can get well by itself gets more tries.
async fn no_bot(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let (profile, app) = (profile_of(call), app_of(call));
    let name = name_of(&app);
    let Truth(heals) = call.get("heals").unwrap_or_default();
    if heals {
        tracing::warn!(
            "[MULTIPLEX] Profile '{profile}': no plugin registered platform '{name}' - is the plugin installed? (a load \
             that failed or overran its deadline also leaves it unregistered); retrying in the background"
        );
    } else {
        tracing::warn!(
            "[MULTIPLEX] Profile '{profile}': skipping platform '{name}' - adapter creation returned None"
        );
    }
    let state = json!({"retrying": heals, "needs_attention": true});
    let args = json!([format!("{profile}:{name}"), app]);
    own.call_named::<Value>("_mark_adapter_unavailable", args, state)
        .await?;
    if heals {
        let args = json!([profile, app, null]);
        return Ok(later(
            own,
            "_schedule_secondary_profile_startup_reconnect",
            args,
            json!({}),
        ));
    }
    Ok(Value::Null)
}
