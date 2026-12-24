//! The model that the person chose for this chat with `/model`.

use serde_json::{Value, json};

use super::super::tools::{attributes, inside, or_nothing, plain_name, quiet, set_in, some, tell};
use crate::gateway::{
    access::{
        ask::{Done, except},
        dictionary::Dictionary,
    },
    busy::{NONE, values},
    python::str_of,
    rules::{
        Rule,
        live::Live,
        values::{Tuple, is_true},
    },
};

const CHOSEN: &str = "conversation.model_override";
/// The parts of a choice that replace the parts of the usual login.
const PARTS: [&str; 8] = [
    "provider",
    "requested_provider",
    "api_key",
    "base_url",
    "api_mode",
    "credential_pool",
    "capabilities",
    "max_tokens",
];

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    turn!(
        "gateway.run_agent_cache:GatewayAgentCacheMixin._session_model_override",
        |call, session_key: Value| async {
            let run = Live::argument(call, "self");
            match run.make("_peek_session_state", [session_key]).await? {
                Some(state) => state.child(CHOSEN).await,
                None => Ok(None),
            }
        }
    ),
    turn!(
        "gateway.run_agent_cache:GatewayAgentCacheMixin._rehydrate_session_model_override",
        |call, session_key: Value| async {
            Box::pin(load(&Live::argument(call, "self"), &session_key)).await
        }
    ),
    turn!(
        "gateway.run_agent_cache:GatewayAgentCacheMixin._apply_session_model_override",
        |call, session_key: Value, model: Value| async {
            let run = Live::argument(call, "self");
            let login = Live::argument(call, "runtime_kwargs");
            let chosen = choice(&run, &session_key).await?;
            if chosen.0.is_empty() {
                return Ok(Tuple {
                    items: (model, login),
                });
            }
            let model = chosen.named("model").cloned().unwrap_or(model);
            let mut new = Dictionary::default();
            for part in PARTS {
                let value = chosen.value(part);
                if !value.is_null() {
                    new.put(part, value);
                }
            }
            if let Some(more) = chosen.named("request_overrides") {
                new.put("request_overrides", more.clone());
            }
            tell(&login, "update", [Value::from(new)]).await?;
            let keys = ["api_key", "credential_pool"];
            let [key, pool]: [Value; 2] = crate::gateway::busy::values(&login, &keys).await?;
            if let Some(provider) = chosen.some("provider")
                && is_true(&key)
                && pool.is_null()
            {
                let find = run.other("gateway.run:_credential_pool_for_provider");
                let named = json!({"base_url": chosen.value("base_url")});
                let pool = find.make_named("", (provider, &model), named).await?;
                login.put("", "credential_pool", pool).await?;
            }
            Ok(Tuple {
                items: (model, login),
            })
        }
    )
    .keeps(&["runtime_kwargs"]),
    turn!(
        "gateway.run_agent_cache:GatewayAgentCacheMixin._snapshot_session_model_override",
        |call, session_key: Value| async {
            let run = Live::argument(call, "self");
            let find = "_session_model_override";
            let chosen: Value = run.call(find, [session_key]).await?;
            Ok(json!({"had_override": !chosen.is_null(), "override": chosen}))
        }
    ),
    turn!(
        "gateway.run_agent_cache:GatewayAgentCacheMixin._claim_one_turn_restore",
        |call, session_key: Value, snapshot: Value| async {
            let run = Live::argument(call, "self");
            let state = run.part_of("_session_state", [&session_key]).await?;
            // The first command knows the model that the person really wants.
            if state.is_on("conversation.one_turn_restore").await? {
                return Ok(());
            }
            let old = if snapshot.is_null() {
                let look = "_snapshot_session_model_override";
                run.call(look, [&session_key]).await?
            } else {
                snapshot
            };
            set_in(&state, "conversation", &[("one_turn_restore", old)]).await
        }
    ),
    turn!(
        "gateway.run_agent_cache:GatewayAgentCacheMixin._restore_session_model_override",
        |call, session_key: Value, snapshot: Value| async {
            if !is_true(&session_key) {
                return Ok(());
            }
            let run = Live::argument(call, "self");
            let old = Dictionary::or_empty(Some(&snapshot));
            let state = if old.some("had_override").is_some() {
                Some(run.part_of("_session_state", [&session_key]).await?)
            } else {
                run.make("_peek_session_state", [&session_key]).await?
            };
            if let Some(state) = state {
                let had = old.some("had_override").is_some();
                let old = old.some("override").cloned();
                let old = old.unwrap_or_else(|| json!({}));
                let old = if had { old } else { Value::Null };
                set_in(&state, "conversation", &[("model_override", old)]).await?;
            }
            tell(&run, "_evict_cached_agent", [session_key]).await
        }
    ),
    turn!(
        "gateway.run_agent_cache:GatewayAgentCacheMixin._is_intentional_model_switch",
        |call, session_key: Value, config_model: Value| async {
            let run = Live::argument(call, "self");
            let agent = Live::argument(call, "agent");
            let find = "_session_model_override";
            let chosen: Value = run.call(find, [session_key]).await?;
            let model: Value = agent.field("model").await?;
            if let Some(chosen) = Dictionary::of(&chosen)
                && chosen.value("model") == model
            {
                return Ok(true);
            }
            let moved: Option<Value> = agent.known_field("_nous_model_switch").await?;
            let now = json!(Tuple {
                items: (config_model, model),
            });
            Ok(moved == Some(now))
        }
    ),
    turn!(
        "gateway.run_agent_cache:GatewayAgentCacheMixin._fallback_baseline_model",
        |call, session_key: Value, policy_model: Value| async {
            let run = Live::argument(call, "self");
            let usual = Usual {
                chosen: choice(&run, &session_key).await?,
                agent: Live::argument(call, "agent"),
                source: Live::optional(call, "source"),
                policy: policy_model,
                run,
            };
            Box::pin(usual.model()).await
        }
    ),
];

/// The choice of the person, or an empty dictionary.
async fn choice(run: &Live<'_>, key: &Value) -> Done<Dictionary> {
    let chosen: Value = run.call("_session_model_override", [key]).await?;
    Ok(Dictionary::or_empty(Some(&chosen)))
}

/// After a restart, the choice comes from the disk. The disk has no key, so Hermes looks for the login again.
async fn load(run: &Live<'_>, key: &Value) -> Done<()> {
    let store = run.child("session_store").await?;
    let known: Value = run.call("_session_model_override", [key]).await?;
    let (Some(store), Value::Null) = (store, known) else {
        return Ok(());
    };
    let Ok(saved) = except(store.make("get_model_override", [key]).await)? else {
        tracing::debug!("Failed to read persisted session model override");
        return Ok(());
    };
    let Some(saved) = saved else {
        return Ok(());
    };
    let parts = ["model", "provider", "base_url"];
    let saved: Vec<Value> = values(&saved, &parts).await?;
    if saved.iter().all(Value::is_null) {
        return Ok(());
    }
    let mut chosen = Dictionary::default();
    for (part, value) in parts.into_iter().zip(saved) {
        chosen.put(part, value);
    }
    let provider = chosen.value("provider");
    let is_other = run.other("hermes_cli.runtime_provider:is_foreign_provider_endpoint");
    if is_other
        .says("", (&provider, chosen.value("base_url")))
        .await?
    {
        chosen.put("base_url", Value::Null);
    }
    if is_true(&provider) {
        let login = find_login(run, &provider, &mut chosen).await;
        if except(login)?.is_err() {
            tracing::debug!(
                "Credential re-resolution failed for persisted override (provider={}); using credential-less override",
                str_of(&provider)
            );
        }
    }
    let model = str_of(&chosen.value("model"));
    let state = run.part_of("_session_state", [key]).await?;
    let chosen = [("model_override", chosen.into())];
    set_in(&state, "conversation", &chosen).await?;
    tracing::info!(
        "Rehydrated persisted /model override for session={}: model={model} provider={}",
        str_of(key),
        or_nothing(&provider)
    );
    Ok(())
}

async fn find_login(run: &Live<'_>, provider: &Value, chosen: &mut Dictionary) -> Done<()> {
    let find = "gateway.run_turn_prepare:resolve_override_runtime_kwargs";
    let args = (provider, chosen.value("model"), chosen.value("base_url"));
    let login: Value = run.function(find, args).await?;
    let login = Dictionary::or_empty(Some(&login));
    for part in [
        "api_key",
        "api_mode",
        "credential_pool",
        "requested_provider",
        "max_tokens",
    ] {
        chosen.put(part, login.value(part));
    }
    for part in ["request_overrides", "capabilities"] {
        let value = login.some(part).cloned();
        chosen.put(part, value.unwrap_or_else(|| json!({})));
    }
    let names = "gateway.run_agent_cache:LLAMACPP_ALIASES";
    // The model server on this computer can have a new port after each start.
    if chosen.some("base_url").is_none()
        || run
            .other(names)
            .says("__contains__", [plain_name(provider)])
            .await?
    {
        chosen.put("base_url", login.value("base_url"));
    }
    let family = "hermes_cli.models:opencode_provider_family";
    let family: Value = run.function(family, [provider]).await?;
    if let Some(address) = chosen.some("base_url").filter(|_| !family.is_null()) {
        let repair = "hermes_cli.models:normalize_opencode_base_url";
        let args = (provider, chosen.value("api_mode"), address);
        let address: Value = run.function(repair, args).await?;
        chosen.put("base_url", address);
    }
    Ok(())
}

/// The model that an agent was built for. A backup model can run now.
struct Usual<'a> {
    run: Live<'a>,
    agent: Live<'a>,
    source: Option<Live<'a>>,
    chosen: Dictionary,
    policy: Value,
}

impl Usual<'_> {
    async fn model(&self) -> Done<Value> {
        let (run, agent) = (&self.run, &self.agent);
        let first: Option<Value> = agent.known_field("_primary_runtime").await?;
        let first = Dictionary::or_empty(first.as_ref());
        let provider = match first.named("provider") {
            Some(provider) => provider.clone(),
            None => agent.known_field("provider").await?.unwrap_or_default(),
        };
        let provider = some(&provider).cloned().unwrap_or_else(|| "".into());
        let own = self.chosen.value("provider");
        let is_used = own.is_null() || own == "" || own == provider;
        let mut model = match self.chosen.some("model").filter(|_| is_used) {
            Some(model) => model.clone(),
            None if is_true(&self.policy) => self.policy.clone(),
            None => self.model_of_place().await?,
        };
        let new = self.without_vendor(&provider, &model).await;
        model = quiet(new)?.unwrap_or(model);
        let address = match first.named("base_url") {
            Some(address) => address.clone(),
            None => agent.known_field("base_url").await?.unwrap_or_default(),
        };
        let pin = "hermes_cli.anon_auth:pin_model_for_route";
        let pinned = run.function(pin, (provider, address, &model)).await;
        Ok(quiet(pinned)?.unwrap_or(model))
    }

    /// The model of the chat, of its thread or of the settings.
    async fn model_of_place(&self) -> Done<Value> {
        let Some(source) = &self.source else {
            let usual = "gateway.run:_resolve_gateway_model";
            return self.run.function(usual, NONE).await;
        };
        let ids = ["chat_id", "thread_id", "parent_chat_id"];
        let [chat, thread, parent] = attributes(source, ids).await?;
        let text = |id: &Value| some(id).map(str_of);
        let args = (inside(source, "platform"), or_nothing(&chat));
        let named = json!({
            "thread_id": text(&thread),
            "parent_id": text(&parent),
            "source": source,
        });
        self.run
            .call_named("_resolve_model_for_channel", args, named)
            .await
    }

    /// A native provider does not know the vendor in front of the name.
    async fn without_vendor(&self, provider: &Value, model: &Value) -> Done<Value> {
        let has_vendors = self
            .run
            .other("hermes_cli.model_normalize:_AGGREGATOR_PROVIDERS");
        if !is_true(provider) || has_vendors.says("__contains__", [provider]).await? {
            return Ok(model.clone());
        }
        let short = "hermes_cli.model_normalize:normalize_model_for_provider";
        self.run.function(short, (model, provider)).await
    }
}
