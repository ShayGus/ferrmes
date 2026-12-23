//! The engine of a plugin that writes the summary in the place of Hermes. A chat with an agent in memory has the engine
//! of this agent. A chat without one gets a new engine, which ends after the summary.

use serde_json::{Map, Value, json};

use super::{
    super::{
        super::{
            discard::storage,
            loose::to_text,
            step::{Step, except, is_a, new},
        },
        model::{or_empty, pairs},
    },
    COMPRESSOR,
};
use crate::gateway::rules::{Call, Rule, live::Live, values::is_true};

pub(super) const RULES: &[Rule] = &[
    function!(
        "gateway.session_mutation_compress:_adopt_resident_prepared_summary",
        |call| {
            let compressor = Live::argument(&call, "compressor");
            let agent = Live::optional(&call, "resident");
            take_ready(agent.as_ref(), &compressor, &call.get("session_id")?)
                .await
                .map(|()| Value::Null)
        }
    ),
    function!(
        "gateway.session_mutation_compress:_engine_compress",
        |call| {
            let engine = Live::argument(&call, "engine");
            let given = |name: &str| engine.given(name);
            let lines = [given("head"), given("tail"), given("messages")];
            let from_memory = call.get("memory_context")?;
            let short = compress(&engine, &lines, &given("request"), from_memory).await;
            short.map(|short| json!(short))
        }
    ),
    function!("gateway.session_mutation_compress:_end_engine", |call| {
        let owner = Live::argument(&call, "owner");
        let lines = Live::argument(&call, "messages");
        end_engine(&owner, &call.get("session_id")?, &lines)
            .await
            .map(|()| Value::Null)
    }),
    function!(
        "gateway.session_mutation_compress:_configured_context_length",
        |call| {
            let config = Live::argument(&call, "config");
            let route = Route {
                model: call.get("model")?,
                provider: call.get("provider")?,
                address: call.get("base_url")?,
            };
            let custom = Live::argument(&call, "custom_providers");
            window(&config, &route, &custom).await
        }
    ),
    function!("gateway.session_mutation_compress:_plugin_engine", |call| {
        let engine = Engine::given(&call)?;
        engine.of_plugin().await.map(|engine| json!(engine))
    }),
    function!("gateway.session_mutation_compress:_platform", |call| {
        platform(Live::optional(&call, "source").as_ref()).await
    }),
];

/// The chat app of the messages, or `cli`.
pub(super) async fn platform(source: Option<&Live<'_>>) -> Step<Value> {
    let app = match source {
        Some(source) => source.child("platform").await?,
        None => None,
    };
    let Some(app) = app else {
        return Ok("cli".into());
    };
    let name = match app.known_field("value").await? {
        Some(name) => name,
        None => app.field("").await?,
    };
    Ok(if is_true(&name) { name } else { "cli".into() })
}

/// Which model writes the summary, and where.
struct Route {
    model: Value,
    provider: Value,
    address: Value,
}

/// A chat, its settings and its model.
pub(super) struct Engine<'a> {
    pub(super) authority: Live<'a>,
    pub(super) policy: Live<'a>,
    pub(super) config: Live<'a>,
    pub(super) model: Value,
    runtime: Value,
    /// The agent of the chat in memory.
    pub(super) resident: Option<Live<'a>>,
    pub(super) target: Value,
    /// It looks like an agent, for a new engine.
    pub(super) owner: Live<'a>,
}

impl<'a> Engine<'a> {
    pub(super) fn given(call: &'a Call) -> Option<Self> {
        Some(Self {
            authority: Live::argument(call, "authority"),
            policy: Live::argument(call, "policy"),
            config: Live::argument(call, "config"),
            model: call.get("model")?,
            runtime: call.get("runtime")?,
            resident: Live::optional(call, "resident"),
            target: call.get("target")?,
            owner: Live::argument(call, "owner"),
        })
    }

    pub(super) fn of_route(&self, name: &str) -> Value {
        or_empty(&self.runtime[name])
    }

    /// Takes over the summary that the agent of the chat has ready.
    pub(super) async fn take_ready(&self, compressor: &Live<'_>) -> Step<()> {
        take_ready(self.resident.as_ref(), compressor, &self.target).await
    }

    /// The engine of the plugin that the settings name. `None` is the summary writer of Hermes.
    pub(super) async fn of_plugin(&self) -> Step<Option<Live<'a>>> {
        let any = &self.authority;
        if let Some(agent) = &self.resident {
            let Some(engine) = agent.child("context_compressor").await? else {
                return Ok(None);
            };
            let is_own = any.function("builtins:isinstance", (&engine, any.other(COMPRESSOR)));
            return Ok(if is_true(&is_own.await?) {
                None
            } else {
                Some(engine)
            });
        }
        if is_true(&self.policy.field("safe_mode").await?) {
            return Ok(None);
        }
        let select = "agent.agent_init:_select_context_engine";
        let Some(engine) = any.made_by(select, [&self.config]).await? else {
            return Ok(None);
        };
        let options: Value = self.config.call("get", ["compression"]).await?;
        let limits = options.get("model_thresholds").and_then(pairs);
        if let Some(limits) = limits.filter(|limits| !limits.is_empty()) {
            // Before the engine gets its model, as at the start of an agent.
            let mut all = Map::new();
            for (name, limit) in limits {
                all.insert(
                    to_text(&name),
                    any.function("builtins:float", [limit]).await?,
                );
            }
            engine.set("model_thresholds", all).await?;
        }
        self.start(&engine).await?;
        Ok(Some(engine))
    }

    /// Gives a new engine its model and the database.
    async fn start(&self, engine: &Live<'a>) -> Step<()> {
        let any = &self.authority;
        let custom = any.other("hermes_cli.config:get_compatible_custom_providers");
        let custom = custom.part_of("", [&self.config]).await?;
        let (address, key) = (self.of_route("base_url"), self.of_route("api_key"));
        let provider = self.of_route("provider");
        let fixed = any.other("gateway.session_mutation_compress:_configured_context_length");
        let fixed: Value = fixed
            .call(
                "",
                (&self.config, &self.model, &provider, &address, &custom),
            )
            .await?;
        let named = json!({
            "base_url": address, "api_key": key, "provider": provider, "custom_providers": custom,
            "config_context_length": fixed,
        });
        let size = any.other("agent.model_metadata:get_model_context_length");
        let size: Value = size.call_named("", [&self.model], named).await?;
        let named = json!({
            "model": self.model, "context_length": size, "base_url": address, "api_key": key,
            "provider": provider, "api_mode": self.of_route("api_mode"),
        });
        engine.make_named("update_model", (), named).await?;
        self.owner.set("context_compressor", engine).await?;
        let Some(bind) = engine.child("bind_session_state").await? else {
            return Ok(());
        };
        if !is_true(&any.function("builtins:callable", [&bind]).await?) {
            return Ok(());
        }
        let store = storage(any).await?;
        let db = "agent.conversation_compression:context_engine_session_db";
        let db = any.made_by(db, (&self.owner, &store)).await?;
        let more = "agent.conversation_compression:context_engine_persistence";
        let mut named: Value = any.function(more, (&bind, &store)).await?;
        named["session_db"] = json!(db);
        named["session_id"] = self.target.clone();
        bind.make_named("", (), named).await?;
        Ok(())
    }
}

/// The agent can have a summary ready before anybody asks. Then nobody writes it a second time.
async fn take_ready(agent: Option<&Live<'_>>, compressor: &Live<'_>, id: &Value) -> Step<()> {
    let Some(agent) = agent else {
        return Ok(());
    };
    let of_agent: Option<Value> = agent.known_field("session_id").await?;
    let ready = agent
        .child("context_compressor.prepared_compaction")
        .await?;
    if of_agent.as_ref() != Some(id) || ready.is_none() {
        return Ok(());
    }
    compressor.set("_session_id", id).await?;
    let empty = new(
        "agent.prepared_compaction:PreparedCompaction",
        (),
        json!({}),
    );
    compressor.set("prepared_compaction", empty).await?;
    let to = new(
        "types:SimpleNamespace",
        (),
        json!({"context_compressor": compressor}),
    );
    let give = "gateway.session_mutation_compress:hand_over";
    agent.function::<Value>(give, (agent, to)).await?;
    Ok(())
}

/// One summary by the engine of a plugin. `None` means that it changed nothing, or that the chat would become longer.
async fn compress<'a>(
    engine: &Live<'a>,
    [head, tail, lines]: &[Live<'a>; 3],
    request: &Live<'a>,
    from_memory: Value,
) -> Step<Option<Live<'a>>> {
    let too_long = "_last_compress_refused_would_grow";
    engine.set(too_long, false).await?;
    let compress = engine.part("compress").await?;
    let count = "agent.model_metadata:estimate_request_tokens_rough";
    let named = json!({
        "current_tokens": new(count, [head], json!({})), "focus_topic": request.field::<Value>("focus_topic").await?,
        "force": true, "memory_context": from_memory,
    });
    let known = engine.other("agent.conversation_compression:_supported_compression_kwargs");
    let named: Value = known.call_named("", [&compress], named).await?;
    let copy = new(
        "json:loads",
        [new("json:dumps", [head], json!({}))],
        json!({}),
    );
    let Some(short) = compress.make_named("", [copy], named).await? else {
        return Ok(None);
    };
    if is_true(&engine.function("operator:eq", (&short, head)).await?) {
        return Ok(None);
    }
    let join = "hermes_cli.partial_compress:rejoin_compressed_head_and_tail";
    let short = engine.other(join).part_of("", (short, tail)).await?;
    let size = "agent.model_metadata:estimate_messages_tokens_rough";
    let new_size: i64 = engine.function(size, [&short]).await?;
    if new_size > engine.function::<i64>(size, [lines]).await? {
        // The answer of `/compress` says it.
        engine.set(too_long, true).await?;
        return Ok(None);
    }
    Ok(Some(short))
}

/// Ends an engine that worked for only one summary, and closes its database.
pub(super) async fn end_engine(owner: &Live<'_>, id: &Value, lines: &Live<'_>) -> Step<()> {
    let end = owner.make("context_compressor.on_session_end", (id, lines));
    if let Err(error) = except(end.await)? {
        tracing::warn!("context engine on_session_end failed: {}", error.text());
    }
    let close = "agent.conversation_compression:close_context_engine_session_db";
    owner.function::<Value>(close, [owner]).await?;
    Ok(())
}

/// The size of the context in the settings, for this model only.
async fn window(config: &Live<'_>, route: &Route, custom: &Live<'_>) -> Step<Value> {
    let block: Value = config.call("get", ["model"]).await?;
    let block = if block.is_object() { block } else { json!({}) };
    let mut size = Value::Null;
    let given = &block["context_length"];
    if !given.is_null() {
        let number: Step<Value> = config.function("builtins:int", [given]).await;
        size = match number {
            Err(error)
                if is_a(
                    config,
                    &error,
                    &["builtins:TypeError", "builtins:ValueError"],
                )
                .await? =>
            {
                Value::Null
            }
            number => number?,
        };
    }
    let Route {
        model,
        provider,
        address,
    } = route;
    if !size.is_null() {
        let named = json!({"model": model, "provider": provider, "base_url": address});
        let of = new("types:SimpleNamespace", (), named);
        let check = "agent.agent_init:_scope_context_length_to_default_runtime";
        let args = (of, config, &block, custom, &size, address);
        size = config.function(check, args).await?;
    }
    if size.is_null() && custom.is_true().await? {
        let find = config.other("hermes_cli.config:get_custom_provider_context_length");
        let named = json!({"model": model, "base_url": address, "custom_providers": custom});
        size = find.call_named("", (), named).await?;
    }
    if !is_true(&size) {
        return Ok(Value::Null);
    }
    config.function("builtins:int", [size]).await
}
