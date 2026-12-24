//! An agent that looks back at a chat that is not open any more.

use serde_json::{Value, json};

use crate::{
    access::{ask::Done, dictionary::Dictionary},
    busy::made,
    rules::{Call, Rule, live::Live, macros::flow, values::Truth},
};

use super::tools::{give_this, given, inside, named_of, quiet, with_all};

pub(super) const RULES: &[Rule] = &[flow!(
    "gateway.session_cold_review:cold_review_parent",
    |call| parent(call)
)];

/// The agent that the next turn of the chat would have. At the end only its own connections to the model close. The
/// terminal and the browser belong to the chat.
async fn parent(call: &Call) -> Done<()> {
    let runner = Live::argument(call, "runner");
    let source = runner.given("source");
    let key = given("session_key");
    let own = runner
        .made_by(
            "gateway.session_policy:policy_for_source",
            (&runner, &source),
        )
        .await?;
    let (owner, config, platform) = settings(&runner, own.as_ref()).await?;
    let tools = runner
        .part_of("_resolve_turn_toolsets", (&config, &source, &platform))
        .await?;
    let mut on = made("operator:getitem", &(&tools, 0));
    let chat = inside(&source, "chat_id");
    let (routing, first, tier): (Dictionary, _, Value) = if let Some(own) = &own {
        on = made(
            "gateway.session_policy:policy_turn_toolsets",
            &(&owner, own, &config, &chat),
        );
        let routing = "gateway.session_worker_construct:session_routing";
        let first = "gateway.session_worker_construct:session_prefill";
        (
            runner.function(routing, (&owner, own)).await?,
            runner.made_by(first, (&owner, own, chat)).await?,
            own.call("current_service_tier", (&runner, &key)).await?,
        )
    } else {
        let named = json!({"source": &source, "session_key": &key});
        (
            runner.field("_provider_routing").await?,
            runner.child("_prefill_messages").await?,
            runner
                .call_named("_resolve_session_service_tier", (), named)
                .await?,
        )
    };
    let first = match first {
        Some(first) if first.is_true().await? => Some(first),
        _ => None,
    };
    let skills = match &own {
        Some(own) => own.field::<Value>("skills_prompt").await?,
        None => Value::Null,
    };
    let skills = Some(skills).filter(crate::python::is_true);
    let work = async {
        let (model, route) = model(&runner, &source, &key, &config, &tier).await?;
        // The login of the model is in here, so it stays an object of Python.
        let login = named_of(&route.part_of("__getitem__", ["runtime"]).await?).await?;
        let thinking = json!({"source": &source, "session_key": &key, "model": model});
        let thinking = runner
            .make_named("_resolve_session_reasoning_config", (), thinking)
            .await?;
        let locked = "gateway.session_api_turn:api_runtime_locked";
        let backup = if runner.function::<Truth>(locked, ()).await?.0 {
            None
        } else {
            runner.make("_refresh_fallback_model", ()).await?
        };
        let new = json!({
            "model": made("operator:getitem", &(&route, "model")),
            "quiet_mode": true,
            "verbose_logging": false,
            "enabled_toolsets": on,
            "disabled_toolsets": made("operator:getitem", &(&tools, 1)),
            "ephemeral_system_prompt": skills,
            "prefill_messages": first,
            "reasoning_config": thinking,
            "service_tier": &tier,
            "request_overrides": route.make("get", ["request_overrides"]).await?,
            "providers_allowed": routing.value("only"),
            "providers_ignored": routing.value("ignore"),
            "providers_order": routing.value("order"),
            "provider_sort": routing.value("sort"),
            "provider_require_parameters":
                routing.named("require_parameters").cloned().unwrap_or_else(|| false.into()),
            "provider_data_collection": routing.value("data_collection"),
            "session_id": given("session_id"),
            "platform": &platform,
            "gateway_session_key": &key,
            "persistence": runner.child("persistence").await?,
            "fallback_model": backup,
            // It reads a part of the chat, and has no turn of its own.
            "skip_memory": true,
        });
        let agent = runner.other("run_agent:AIAgent");
        let agent = agent
            .part_of_named("", (), with_all(login.into(), new))
            .await?;
        agent.set("_end_session_on_close", false).await?;
        let done = give_this(call, &agent).await;
        quiet(agent.call::<Value>("release_clients", ()).await)?;
        done
    };
    let scope = runner.other("gateway.session_policy:policy_scope");
    Box::pin(scope.within_named("", [&own], json!({"authority": &owner}), work)).await
}

/// The authority that has the profile, the settings of the turn, and the name of the chat app in them.
async fn settings<'a>(
    runner: &Live<'a>,
    own: Option<&Live<'a>>,
) -> Done<(Option<Live<'a>>, Live<'a>, Value)> {
    let Some(own) = own else {
        let load = runner.other("gateway.run:_load_gateway_config");
        let platform = [given("source.platform")];
        let platform = runner.function("gateway.run:_platform_config_key", platform);
        return Ok((None, load.part_of("", ()).await?, platform.await?));
    };
    let owner = runner
        .made_by("gateway.session_authorities:active_authority", [runner])
        .await?;
    let config = own
        .part_of_named("config", [&owner], json!({"secrets": false}))
        .await?;
    Ok((owner, config, own.field("platform").await?))
}

/// The model of the chat, and the way to it.
async fn model<'a>(
    runner: &Live<'a>,
    source: &Live<'_>,
    key: &Value,
    config: &Live<'_>,
    tier: &Value,
) -> Done<(Value, Live<'a>)> {
    let named = json!({"source": source, "session_key": key, "user_config": config});
    let chosen = runner
        .part_of_named("_resolve_session_agent_runtime", (), named)
        .await?;
    let part = |place| made("operator:getitem", &(&chosen, place));
    let args = ("", part(0), part(1));
    let route = runner.part_of_named("_resolve_turn_agent_config", args, json!({"tier": tier}));
    Ok((part(0), route.await?))
}
