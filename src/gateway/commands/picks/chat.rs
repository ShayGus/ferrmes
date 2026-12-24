//! The terminal and the desktop app show a chat of a chat app too. A model or a level that a person picks there is the
//! same as `/model` and `/reasoning` in the chat itself, so the chat and all its viewers have one setting.

use serde_json::{Map, Value, json};

use super::{
    super::{
        discard::storage,
        step::{Explain, Step, new, read, refusal},
    },
    model::{GUARD, REFUSE_LEVEL},
};
use crate::gateway::rules::{
    Rule,
    live::Live,
    values::{Tuple, is_true},
};

pub(super) const RULES: &[Rule] = &[
    function!("gateway.session_messaging_picks:is_chat_pick", |call| {
        let live = Live::optional(&call, "live");
        let operation: Value = call.get("operation")?;
        let is_pick = operation == "model" || operation == "reasoning";
        is_of_app(live.filter(|_| is_pick).as_ref()).await
    }),
    function!("gateway.session_messaging_picks:_platform_key", |call| {
        app_key(&Live::argument(&call, "live")).await
    }),
    function!(LEVEL, |call| {
        let runner = Live::argument(&call, "runner");
        let live = Live::argument(&call, "live");
        set_level(&runner, &live, call.get("effort")?).await
    }),
    function!(PICK, |call| {
        let pick = Pick {
            authority: Live::argument(&call, "authority"),
            owner: Live::argument(&call, "owner"),
            live: Live::argument(&call, "live"),
        };
        let row = Live::argument(&call, "row");
        pick.model(call.get("payload")?, &row)
            .await
            .map(Value::from)
    })
    .in_step(),
    function!("gateway.session_messaging_picks:apply_chat_pick", |call| {
        let pick = Pick {
            authority: Live::argument(&call, "authority"),
            owner: Live::argument(&call, "owner"),
            live: Live::argument(&call, "live"),
        };
        let chat = Live::argument(&call, "ref");
        pick.apply(&chat, &call.get("params")?, call.get("principal_id")?)
            .await
    })
    .in_step(),
    function!(INFO, |call| {
        let runner = Live::argument(&call, "runner");
        info(&runner, &Live::argument(&call, "live")).await
    }),
    function!("gateway.session_messaging_picks:_messaging_route", |call| {
        let runner = Live::argument(&call, "runner");
        let route = route(&runner, &Live::argument(&call, "live")).await;
        route.map(|items| json!(Tuple { items }))
    }),
];

type Params = Map<String, Value>;

const LEVEL: &str = "gateway.session_messaging_picks:_apply_reasoning";
const PICK: &str = "gateway.session_messaging_picks:_pick_model";
const INFO: &str = "gateway.session_messaging_picks:messaging_route_info";

/// Whether the chat is one of a chat app, and not one of this computer.
pub(super) async fn is_of_app(live: Option<&Live<'_>>) -> Step<bool> {
    let Some(live) = live else {
        return Ok(false);
    };
    let app = live.part("source.platform").await?;
    let local = live.other("gateway.config:Platform.LOCAL");
    Ok(is_true(&live.function("operator:ne", (app, local)).await?))
}

async fn app_key(live: &Live<'_>) -> Step<Value> {
    let app = live.part("source.platform").await?;
    live.function("gateway.run:_platform_config_key", [app])
        .await
}

/// `/reasoning <level>` of the chat. `None` is `/reasoning reset`.
async fn set_level(runner: &Live<'_>, live: &Live<'_>, level: Value) -> Step<Value> {
    let key = app_key(live).await?;
    let place: Value = live.field("route").await?;
    let mut named = json!({});
    if level == "persistent" {
        let [provider, model, address, mode] = route(runner, live).await?;
        let args = (&level, &provider, &model, &address, &mode, "payload.effort");
        runner.function::<Value>(REFUSE_LEVEL, args).await?;
        let items = (provider, model, address, mode);
        named["resolved_route"] = json!(Tuple { items });
    }
    let level = if level.is_null() {
        "reset".into()
    } else {
        level
    };
    let set = "_apply_reasoning_selection";
    let set = runner.make_named(set, (place, key, level), named).await?;
    Ok(json!(set))
}

/// The provider, the model, the address and the mode that the next answer of the chat uses.
async fn route(runner: &Live<'_>, live: &Live<'_>) -> Step<[Value; 4]> {
    let config = runner.other("gateway.run:_load_gateway_config");
    let config = config.part_of("", ()).await?;
    let block: Value = config.call("get", ["model"]).await?;
    let model = "gateway.run:_resolve_gateway_model";
    let mut model: Value = runner.function(model, [&config]).await?;
    let own = block["provider"].clone();
    let mut provider = own.clone();
    let first = |one: Value, two: Value| if is_true(&one) { one } else { two };
    let source = live.child("source").await?;
    let of_channel = runner.make("_channel_override_for", [source]).await?;
    if let Some(of_channel) = of_channel {
        let set: Tuple<(Value, Value)> = read(&of_channel, &["model", "provider"]).await?;
        model = first(set.items.0, model);
        provider = first(set.items.1, provider);
    }
    let place: Value = live.field("route").await?;
    let mut set: Value = runner.call("_session_model_override", [&place]).await?;
    if !is_true(&set) {
        set = runner
            .call("session_store.get_model_override", [place])
            .await?;
    }
    model = first(set["model"].clone(), model);
    provider = first(set["provider"].clone(), provider);
    // The address in the settings belongs to the provider in the settings.
    let of_own = |name: &str| {
        if provider == own {
            block[name].clone()
        } else {
            Value::Null
        }
    };
    let address = first(set["base_url"].clone(), of_own("base_url"));
    let mode = first(set["api_mode"].clone(), of_own("api_mode"));
    let name = runner.other("gateway.session_local:_resolved_provider_identity");
    let args = (&provider, Value::Null, &address, &model);
    let named = json!({"config": config});
    let name: Value = name.call_named("", args, named).await?;
    Ok([name, model, address, mode])
}

/// What the viewers show about the model of the chat. It starts no agent and reads no key.
async fn info(runner: &Live<'_>, live: &Live<'_>) -> Step<Value> {
    let [provider, model, address, mode] = route(runner, live).await?;
    let mut named = json!({
        "source": live.child("source").await?, "session_key": live.field::<Value>("route").await?,
    });
    let tier = "_resolve_session_service_tier";
    let tier: Value = runner.call_named(tier, (), named.clone()).await?;
    named["model"] = model.clone();
    let level = "_resolve_session_reasoning_config";
    let level: Value = runner.call_named(level, (), named).await?;
    let of_level = "gateway.session_local:effort_fields";
    let args = (level, tier, &model, &provider, address, mode);
    let of_level: Params = runner.function(of_level, args).await?;
    let mut shown = Params::from_iter([
        ("model".to_owned(), model),
        ("provider".to_owned(), provider),
    ]);
    shown.extend(of_level);
    Ok(shown.into())
}

/// A pick for one chat of a chat app.
struct Pick<'a> {
    authority: Live<'a>,
    /// The first part of the chat, whose id the viewers have.
    owner: Live<'a>,
    live: Live<'a>,
}

impl<'a> Pick<'a> {
    /// `/model` of the chat. The result has the new model, or a question for the person before an expensive change.
    async fn model(&self, payload: Params, row: &Live<'a>) -> Step<Params> {
        let Self {
            authority, live, ..
        } = self;
        let runner = authority.part("runner").await?;
        let thread = authority.other("asyncio:to_thread");
        let place: Value = live.field("route").await?;
        let source = live.child("source").await?;
        let home = authority.other("hermes_constants:get_hermes_home");
        let home = home.part_of("", ()).await?;
        let file = home.part_of("joinpath", ["config.yaml"]).await?;
        let named = json!({
            "session_key": place, "source": source, "config_path": file, "persist_global": false,
        });
        let class = authority.other("gateway.slash_commands_model:_ModelSwitchContext");
        let now = class.part_of_named("", (), named).await?;
        now.make("read_config", ()).await?;
        let is_reset = "gateway.session_mutation_model:is_model_reset";
        if is_true(&authority.function(is_reset, [&payload]).await?) {
            let note: Value = runner
                .call("_handle_model_reset", (Value::Null, &now))
                .await?;
            let info = (authority.other(INFO), &runner, live);
            let info: Value = thread.call("", info).await?;
            let shown = [
                ("model".to_owned(), info["model"].clone()),
                ("note".to_owned(), note),
            ];
            return Ok(shown.into_iter().collect());
        }
        // After a restart, the model of the chat is only on the disk.
        let load = "_rehydrate_session_model_override";
        runner.make(load, [&place]).await?;
        let set: Value = runner.call("_session_model_override", [&place]).await?;
        let set = if is_true(&set) { set } else { json!({}) };
        now.make("apply_override", [set]).await?;
        let old = "gateway.slash_commands_model:_model_switch_skew_guard";
        let old: Value = authority.function(old, ()).await?;
        if is_true(&old) {
            return Err(refusal("model_resolution_failed").explain(old));
        }
        let found = self.find(&payload, &now).await?;
        let level = payload.get("reasoning");
        if level.is_some_and(|level| level == "persistent") {
            let wanted = ["target_provider", "new_model", "base_url", "api_mode"];
            let route: Tuple<Vec<Value>> = read(&found, &wanted).await?;
            let mut args = vec![json!("persistent")];
            args.extend(route.items);
            args.push("payload.reasoning".into());
            authority.function::<Value>(REFUSE_LEVEL, args).await?;
        }
        let id: Value = self.owner.field("session_id").await?;
        let revision: Value = row.field("revision").await?;
        let snapshot = json!({"target": id, "target_revision": revision});
        let wanted = [
            "current_provider",
            "current_model",
            "current_base_url",
            "current_api_key",
        ];
        let route: Tuple<Vec<Value>> = read(&now, &wanted).await?;
        let route = new(
            "gateway.session_mutation_model:_Route",
            route.items,
            json!({}),
        );
        let args = (authority, live, &payload, snapshot, route, &found);
        let refused: Option<Params> = authority.function(GUARD, args).await?;
        if let Some(refused) = refused {
            return Ok(refused);
        }
        // An answer can still run with the old model. The next one starts with a new agent.
        let named = json!({"source": source, "one_turn": false, "picker": true});
        let record = "_record_model_switch";
        runner.make_named(record, (&found, &now), named).await?;
        let known: Tuple<(Value, Value)> = read(&found, &["new_model", "target_provider"]).await?;
        let (model, provider) = known.items;
        let mut shown = Params::from_iter([
            ("model".to_owned(), model),
            ("provider".to_owned(), provider),
        ]);
        if let Some(level) = level {
            set_level(&runner, live, level.clone()).await?;
            shown.insert("effort".to_owned(), level.clone());
        }
        Ok(shown)
    }

    async fn find(&self, payload: &Params, now: &Live<'a>) -> Step<Live<'a>> {
        let wanted = [
            "current_provider",
            "current_model",
            "current_base_url",
            "current_api_key",
            "user_provs",
            "custom_provs",
        ];
        let known: Tuple<[Value; 6]> = read(now, &wanted).await?;
        let [provider, model, address, key, of_user, custom] = known.items;
        let own = payload.get("provider").cloned();
        let named = json!({
            "raw_input": payload.get("model"), "current_provider": provider, "current_model": model,
            "current_base_url": address, "current_api_key": key,
            "explicit_provider": own.unwrap_or_else(|| "".into()), "is_global": false,
            "user_providers": of_user, "custom_providers": custom,
        });
        let find = now.other("gateway.session_mutation_model:resolve_model_pick");
        let thread = now.other("asyncio:to_thread");
        thread.part_of_named("", [find], named).await
    }

    /// Makes the change of a viewer. A second request with the same id gets the saved answer.
    async fn apply(&self, chat: &Live<'a>, params: &Params, person: Value) -> Step<Value> {
        let Self {
            authority, live, ..
        } = self;
        let thread = authority.other("asyncio:to_thread");
        let runner = authority.part("runner").await?;
        let request = Request::of(authority, &self.owner, params, person).await?;
        let row = match request.row().await? {
            Ok(row) => row,
            Err(saved) => return Ok(saved),
        };
        let payload = &request.payload;
        let shown: Params = if request.operation == "reasoning" {
            let level = &payload["effort"];
            let args = (authority.other(LEVEL), &runner, live, level);
            thread.make("", args).await?;
            Params::from_iter([("effort".to_owned(), level.clone())])
        } else {
            let pick = authority.other(PICK);
            let pick = pick.call("", (authority, &self.owner, live, payload, &row));
            let lock = runner.part_of("_model_switch_lock", ()).await?;
            lock.hold("", pick).await?
        };
        let id: Value = chat.field("session_id").await?;
        let mut result = json!({"session_id": id, "operation": request.operation});
        let is_question = shown
            .get("status")
            .is_some_and(|status| status == "confirmation_required");
        if !is_question {
            let now: Tuple<(Value, Value)> = read(&row, &["revision", "generation"]).await?;
            result["revision"] = now.items.0;
            result["execution_generation"] = now.items.1;
        }
        for (name, value) in shown {
            result[name] = value;
        }
        if is_question {
            return Ok(result);
        }
        let result = request.commit(result).await?;
        // All viewers show the new model.
        let show = authority.other("gateway.session_local:publish_local_session_info");
        let named = json!({"live": live});
        show.make_named("", (authority, &self.owner), named).await?;
        Ok(result)
    }
}

/// A change that a viewer asks for, with its number in the database.
pub(super) struct Request<'a> {
    epoch: Value,
    runtime: Live<'a>,
    /// The arguments of both steps in the database.
    named: Value,
    pub(super) operation: Value,
    pub(super) payload: Value,
}

impl<'a> Request<'a> {
    pub(super) async fn of(
        authority: &Live<'a>,
        owner: &Live<'a>,
        params: &Params,
        person: Value,
    ) -> Step<Self> {
        let given = |name: &str| params.get(name).cloned().unwrap_or_default();
        let (operation, payload) = (given("operation"), given("payload"));
        let of_runtime =
            |name: &str| authority.other(&format!("persistence.authority.runtime:{name}"));
        let check = of_runtime("parse_mutation");
        check.make("", (&operation, &payload)).await?;
        let named = json!({
            "request_id": given("request_id"), "operation": operation, "payload": payload,
            "expected_revision": given("expected_revision"), "expected_generation": given("expected_generation"),
        });
        let pick = of_runtime("ChatPickParams")
            .part_of_named("", (), named)
            .await?;
        let id: Value = owner.field("session_id").await?;
        let key = of_runtime("chat_pick_key")
            .call("", (person, &id, &pick))
            .await?;
        let key: Tuple<(Value, Value)> = key;
        let (key, digest) = key.items;
        let store = storage(authority).await?;
        Ok(Self {
            epoch: authority.field("epoch").await?,
            runtime: store.part("runtime").await?,
            named: json!({"key": key, "digest": digest, "session_id": id, "params": pick}),
            operation,
            payload,
        })
    }

    /// The row of the chat, when the change can start. `Err` has the saved answer of the same request.
    pub(super) async fn row(&self) -> Step<Result<Live<'a>, Value>> {
        let runtime = &self.runtime;
        let prepare = (runtime.part("prepare_chat_pick").await?, &self.epoch);
        let thread = runtime.other("asyncio:to_thread");
        let row = thread
            .part_of_named("", prepare, self.named.clone())
            .await?;
        let class = runtime.other("persistence.authority.runtime:SessionRuntimeState");
        let is_row = runtime
            .function("builtins:isinstance", (&row, class))
            .await?;
        Ok(if is_true(&is_row) {
            Ok(row)
        } else {
            Err(json!(row))
        })
    }

    /// Writes the answer, so that a second request gets it.
    pub(super) async fn commit(&self, result: Value) -> Step<Value> {
        let runtime = &self.runtime;
        let mut named = self.named.clone();
        named["result"] = result;
        let commit = (runtime.part("commit_chat_pick").await?, &self.epoch);
        let thread = runtime.other("asyncio:to_thread");
        thread.call_named("", commit, named).await
    }

    pub(super) fn runtime(&self) -> &Live<'a> {
        &self.runtime
    }
}
