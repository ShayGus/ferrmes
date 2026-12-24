//! What a client shows about a chat: the model, how much it thinks, the folder, the title and so on.

use serde_json::{Map, Value, json};

use super::super::{
    command::text,
    loose::{is_local, to_text},
    step::{Step, read},
};
use super::if_known;
use crate::{
    commands::step::storage,
    python::strip,
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Plain, Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!(INFO, |call| {
        let authority = Live::argument(&call, "authority");
        let info = Info::new(&authority, &Live::argument(&call, "ref")).await;
        match info {
            Ok(info) => info.all().await.map(Value::from),
            Err(error) => Err(error),
        }
    }),
    function!("gateway.session_local:_lazy_model", |call| {
        let authority = Live::argument(&call, "authority");
        let policy = Live::optional(&call, "policy");
        next_model(&authority, policy.as_ref()).await
    }),
    function!(
        "gateway.session_local:_resolved_provider_identity",
        |call| {
            let any = Live::argument(&call, "config");
            let route = Route {
                provider: call.get("provider")?,
                requested: call.get("requested_provider")?,
                address: call.get("base_url")?,
                model: call.get("model")?,
            };
            provider_name(&any, route, Live::optional(&call, "config").as_ref()).await
        }
    ),
    function!("gateway.session_local:_session_provider", |call| {
        let authority = Live::argument(&call, "authority");
        let (agent, policy) = (
            Live::optional(&call, "agent"),
            Live::optional(&call, "policy"),
        );
        provider(&authority, agent.as_ref(), policy.as_ref()).await
    }),
    function!("gateway.session_local:publish_local_session_info", |call| {
        let authority = Live::argument(&call, "authority");
        let (payload, live) = (
            Live::optional(&call, "payload"),
            Live::optional(&call, "live"),
        );
        show(&authority, payload, live).await
    }),
    function!(READ, |call| {
        let authority = Live::argument(&call, "authority");
        let payload = Live::optional(&call, "payload");
        let read = async {
            let frame = frame(&authority, payload).await?;
            let handle = authority.make("_handle", [authority.given("ref")]).await?;
            Ok(json!(Tuple {
                items: (frame, handle)
            }))
        };
        read.await
    }),
    function!(PUBLISH, |call| {
        let snapshot = Live::argument(&call, "snapshot");
        let publish = async {
            let frame = snapshot.part_of("__getitem__", [0]).await?;
            let handle = snapshot.part_of("__getitem__", [1]).await?;
            add_numbers(&frame, &handle).await?;
            send(&handle.given("stream"), &handle.given("ref"), frame).await
        };
        publish.await
    }),
    function!("gateway.session_local:effort_fields", |call| {
        let any = Live::argument(&call, "config");
        let of = Effort {
            config: call.get("config")?,
            tier: call.get("tier")?,
            model: call.get("model")?,
            provider: call.get("provider")?,
            address: call.get("base_url")?,
            protocol: call.get("api_mode")?,
        };
        effort(&any, of).await.map(Value::from)
    }),
    function!("gateway.session_local:service_tier_fast", |call| {
        let authority = Live::argument(&call, "authority");
        is_fast(&authority, call.get("tier")?).await
    }),
];

const INFO: &str = "gateway.session_local:local_session_info";
const READ: &str = "gateway.session_local:publish_local_session_info.<locals>.read_snapshot";
const PUBLISH: &str = "gateway.session_local:publish_local_session_info.<locals>.publish";
/// The free model.
const GUEST: &str = "hermes_cli.anon_auth:GUEST_MODEL";

type Fields = Map<String, Value>;

fn or(value: Value, other: &str) -> Value {
    if is_true(&value) { value } else { other.into() }
}

/// The settings of the next turn, and its model.
async fn effective<'a>(policy: &Live<'a>, authority: &Live<'a>) -> Step<(Live<'a>, Value)> {
    let named = json!({"secrets": false});
    let both = policy
        .part_of_named("effective", [authority], named)
        .await?;
    Ok((
        both.part_of("__getitem__", [0]).await?,
        both.value(1).await?,
    ))
}

/// The part `model` of the settings.
async fn model_part(config: &Live<'_>) -> Step<Value> {
    let part: Value = config.call("get", ["model"]).await?;
    Ok(if is_true(&part) { part } else { json!({}) })
}

/// A field of the agent, or `null` when this agent does not have it.
async fn known(agent: &Live<'_>, name: &str) -> Step<Value> {
    Ok(agent.known_field(name).await?.unwrap_or_default())
}

// ---- The model and its provider ----

/// The model of a chat without an agent. The free model takes the place of a model that nobody chose.
async fn next_model(authority: &Live<'_>, policy: Option<&Live<'_>>) -> Step<Value> {
    let Some(policy) = policy else {
        return Ok(Value::Null);
    };
    let (config, model) = effective(policy, authority).await?;
    let route = model_part(&config).await?;
    let provider = route.get("provider").cloned().unwrap_or_default();
    let provider = strip(&to_text(&or(provider, ""))).to_lowercase();
    let request: String = policy.field("request_json").await?;
    let request: Value = serde_json::from_str(&request).unwrap_or_default();
    let has_address = request.get("base_url").is_some_and(is_true);
    let of_provider = |name: &str| authority.other(&format!("hermes_cli.runtime_provider:{name}"));
    if has_address
        || is_true(&of_provider("uses_local_endpoint").call("", [route]).await?)
        || !["", "auto", "nous"].contains(&provider.as_str())
    {
        return Ok(model);
    }
    let scope = authority.other("gateway.session_authorities:owner_scope");
    let is_free = of_provider("nous_welcome_selected");
    let named = json!({"auto": provider != "nous"});
    let is_free = is_free.call_named::<Value>("", [&model], named);
    if is_true(&scope.within("", [authority], is_free).await?) {
        return authority.other(GUEST).field("").await;
    }
    Ok(model)
}

struct Route {
    provider: Value,
    requested: Value,
    address: Value,
    model: Value,
}

/// The name of the provider in the settings. Several of them have the kind `custom`.
async fn provider_name(any: &Live<'_>, route: Route, config: Option<&Live<'_>>) -> Step<Value> {
    let name = strip(&to_text(&or(route.provider, ""))).to_owned();
    match name.to_lowercase().as_str() {
        "" | "auto" => Ok("".into()),
        "custom" => {
            let find = "hermes_cli.runtime_provider_custom:session_provider_identity";
            let args = (name, route.requested, route.address, route.model);
            let find = any.other(find);
            find.call_named("", args, json!({"config": config})).await
        }
        _ => Ok(name.into()),
    }
}

/// How the agent runs now. A spoken turn can have another route.
async fn view<'a>(agent: &Live<'a>) -> Step<Live<'a>> {
    let view = agent.other("agent.voice_turn_route:session_runtime_view");
    view.part_of("", [agent]).await
}

async fn provider(
    authority: &Live<'_>,
    agent: Option<&Live<'_>>,
    policy: Option<&Live<'_>>,
) -> Step<Value> {
    // Some callers have no authority.
    let has_owner = authority.child("profile_id").await?.is_some();
    let in_scope = async |route: Route, config: Option<&Live<'_>>| {
        let name = provider_name(authority, route, config);
        if !has_owner {
            return name.await;
        }
        let scope = authority.other("gateway.session_authorities:owner_scope");
        scope.within("", [authority], name).await
    };
    if let Some(agent) = agent {
        let view = view(agent).await?;
        let config = match policy {
            Some(policy) if has_owner => {
                let named = json!({"secrets": false});
                policy.make_named("config", [authority], named).await?
            }
            _ => None,
        };
        let route = Route {
            provider: known(&view, "provider").await?,
            requested: known(&view, "requested_provider").await?,
            address: known(&view, "base_url").await?,
            model: known(&view, "model").await?,
        };
        return in_scope(route, config.as_ref()).await;
    }
    let Some(policy) = policy else {
        return Ok("".into());
    };
    let (config, model) = effective(policy, authority).await?;
    let part = model_part(&config).await?;
    let get = |name: &str| part.get(name).cloned().unwrap_or_default();
    let route = Route {
        provider: get("provider"),
        requested: Value::Null,
        address: get("base_url"),
        model,
    };
    in_scope(route, Some(&config)).await
}

// ---- How much the model thinks, and how fast it is ----

struct Effort {
    config: Value,
    tier: Value,
    model: Value,
    provider: Value,
    address: Value,
    protocol: Value,
}

async fn effort(any: &Live<'_>, of: Effort) -> Step<Fields> {
    let tier = or(of.tier, "");
    let level = match of.config.as_object() {
        Some(config) if config.get("enabled").is_some_and(|on| *on == false) => "none".to_owned(),
        Some(config) => {
            let level = config.get("effort").filter(|level| is_true(level));
            level.map_or_else(String::new, to_text)
        }
        None => String::new(),
    };
    let wire = "agent.reasoning_effort:session_effort_wire";
    let args = (&level, &of.provider, &of.model, of.protocol, &of.address);
    let wire: Value = any.function(wire, args).await?;
    // An error only means that nobody knows it.
    let is_fast = async {
        let fast = any.other("agent.fast_mode:STATIC_TIERS");
        if !fast.call("__contains__", [&tier]).await? {
            return Ok(false);
        }
        let some = |value: &Value| Some(value.clone()).filter(is_true);
        let named = json!({
            "provider": some(&of.provider), "base_url": some(&of.address), "tier": tier,
        });
        let find = any.other("hermes_cli.models:resolve_fast_mode_overrides");
        let changes: Value = find.call_named("", [&of.model], named).await?;
        Ok(!changes.is_null())
    };
    let is_fast = if_known(is_fast).await?;
    Ok(Map::from_iter([
        ("reasoning_effort".to_owned(), level.into()),
        ("reasoning_effort_wire".to_owned(), wire),
        ("service_tier".to_owned(), tier),
        ("fast".to_owned(), is_fast.into()),
    ]))
}

/// What a person chose for this chat, in place of the settings.
#[derive(Default)]
struct Choices {
    model: Value,
    reasoning: Value,
    tier: Value,
}

async fn chat_effort(
    authority: &Live<'_>,
    live: &Live<'_>,
    agent: Option<&Live<'_>>,
    policy: Option<&Live<'_>>,
    choices: Choices,
) -> Step<Fields> {
    let is_app = match live.child("source").await? {
        Some(source) => !is_local(&source.field("platform").await?),
        None => false,
    };
    if agent.is_none() && policy.is_none() && is_app {
        let runner = authority.part("runner").await?;
        if runner.child("_channel_override_for").await?.is_none() {
            return Ok(Fields::new());
        }
        let find = "gateway.session_messaging_picks:messaging_route_info";
        return authority.function(find, (runner, live)).await;
    }
    let has_tier = !choices.tier.is_null();
    let agent = match (agent, policy) {
        (Some(_), Some(policy)) if has_tier => {
            let follows: Value = policy.field("follows_profile").await?;
            agent.filter(|_| !is_true(&follows))
        }
        (agent, _) => agent,
    };
    let of = if let Some(agent) = agent {
        let view = view(agent).await?;
        let tier = if has_tier {
            choices.tier
        } else {
            known(&view, "service_tier").await?
        };
        let model = if is_true(&choices.model) {
            choices.model
        } else {
            known(agent, "model").await?
        };
        Effort {
            config: if has_tier {
                Value::Null
            } else {
                known(&view, "reasoning_config").await?
            },
            tier,
            model,
            provider: known(&view, "provider").await?,
            address: known(&view, "base_url").await?,
            protocol: known(&view, "api_mode").await?,
        }
    } else if let Some(policy) = policy {
        let (config, model) = effective(policy, authority).await?;
        let part = model_part(&config).await?;
        let get = |name: &str| part.get(name).cloned().unwrap_or_default();
        let thinks = if has_tier || !choices.reasoning.is_null() {
            choices.reasoning.clone()
        } else {
            let find = "hermes_constants:resolve_reasoning_config";
            authority
                .function(find, (&config, or(model.clone(), "")))
                .await?
        };
        let tier = if has_tier {
            choices.tier
        } else {
            let of_agent: Value = config.call("get", ["agent"]).await?;
            let tier = of_agent.get("service_tier").cloned().unwrap_or_default();
            let parse = "agent.fast_mode:parse_service_tier";
            authority.function(parse, [tier]).await?
        };
        Effort {
            config: if has_tier { Value::Null } else { thinks },
            tier,
            model: if is_true(&choices.model) {
                choices.model
            } else {
                model
            },
            provider: get("provider"),
            address: get("base_url"),
            protocol: get("api_mode"),
        }
    } else {
        return Ok(Fields::new());
    };
    if has_tier && !is_true(&of.model) {
        return Ok(Fields::new());
    }
    effort(authority, of).await
}

async fn policy_of<'a>(authority: &Live<'a>, live: &Live<'a>) -> Step<Option<Live<'a>>> {
    let find = "gateway.session_policy:policy_for_source";
    let runner = authority.child("runner").await?;
    let source = live.child("source").await?;
    authority.made_by(find, (runner, source)).await
}

async fn live_of<'a>(authority: &Live<'a>, chat: &Live<'a>) -> Step<Live<'a>> {
    let id: Value = chat.field("session_id").await?;
    authority.part_of("sessions.__getitem__", [id]).await
}

/// Whether this speed makes the model of the chat faster.
async fn is_fast(authority: &Live<'_>, tier: Value) -> Step<bool> {
    let fast = authority.other("agent.fast_mode:STATIC_TIERS");
    if !fast.call("__contains__", [&tier]).await? {
        return Ok(false);
    }
    let chat = authority.given("ref");
    let live = live_of(authority, &chat).await?;
    let runner = authority.part("runner").await?;
    let agent = if runner.child("_resident_agent_for").await?.is_some()
        || runner.child("_cached_agent_for").await?.is_some()
    {
        authority.make("agent", [chat]).await?
    } else {
        None
    };
    let policy = policy_of(authority, &live).await?;
    let choices = Choices {
        tier,
        ..Choices::default()
    };
    let fields = chat_effort(authority, &live, agent.as_ref(), policy.as_ref(), choices);
    Ok(fields.await?.get("fast").is_some_and(is_true))
}

// ---- All that a client shows ----

struct Info<'a> {
    authority: Live<'a>,
    chat: Live<'a>,
    id: Value,
    live: Live<'a>,
    source: Option<Live<'a>>,
    agent: Option<Live<'a>>,
    policy: Option<Live<'a>>,
}

impl<'a> Info<'a> {
    async fn new(authority: &Live<'a>, chat: &Live<'a>) -> Step<Self> {
        let live = live_of(authority, chat).await?;
        Ok(Self {
            authority: authority.clone(),
            chat: chat.clone(),
            id: chat.field("session_id").await?,
            source: live.child("source").await?,
            agent: authority.make("agent", [chat]).await?,
            policy: policy_of(authority, &live).await?,
            live,
        })
    }

    async fn all(&self) -> Step<Fields> {
        let authority = &self.authority;
        let mut info = self.first().await?;
        let state = match authority.child("runner._peek_session_state").await? {
            Some(peek) => {
                let route: Value = self.live.field("route").await?;
                peek.make("", [route]).await?
            }
            None => None,
        };
        // What the person wrote after `/reasoning`.
        let reasoning = match &state {
            Some(state) => state.field("conversation.reasoning_override").await?,
            None => Value::Null,
        };
        let choices = Choices {
            model: info.get("model").cloned().unwrap_or_default(),
            reasoning,
            tier: Value::Null,
        };
        let (agent, policy) = (self.agent.as_ref(), self.policy.as_ref());
        let fields = chat_effort(authority, &self.live, agent, policy, choices);
        info.extend(fields.await?);
        if let Some(state) = &state {
            // What the person wrote after `/fast`. An empty one switches it off.
            let given = state.part("conversation").await?;
            let unset = authority.other("gateway.session_state:SERVICE_TIER_UNSET");
            let get = authority.other("builtins:getattr");
            let tier = get.make("", (given, "service_tier_override")).await?;
            let is_set = match &tier {
                Some(tier) => !tier.same(&unset).await?,
                None => true,
            };
            if is_set {
                let tier = match tier {
                    Some(tier) => or(tier.field("").await?, ""),
                    None => "".into(),
                };
                let check = "gateway.session_local:service_tier_fast";
                let args = (authority, &self.chat, &tier);
                let is_fast: Value = authority.function(check, args).await?;
                info.insert("service_tier".to_owned(), tier);
                info.insert("fast".to_owned(), is_fast);
            }
        }
        if let Some(policy) = &self.policy {
            self.add_notes(policy, &mut info).await?;
        }
        info.extend(self.of_terminal().await?);
        let mode = "gateway.session_approval_mode:profile_approval_mode";
        let mode: Value = authority.function(mode, [authority]).await?;
        info.insert("approval_mode".to_owned(), mode);
        if !info.get("provider").is_some_and(is_true) {
            // Nobody knows it yet. An empty one would clear the name that the client shows.
            info.shift_remove("provider");
        }
        Ok(info)
    }

    async fn first(&self) -> Step<Fields> {
        type Policy = Tuple<(Value, Value, String)>;
        let authority = &self.authority;
        let (agent, policy) = (self.agent.as_ref(), self.policy.as_ref());
        let of_policy: Option<Policy> = match policy {
            Some(policy) => Some(read(policy, &["source", "cwd", "terminal_json"]).await?),
            None => None,
        };
        let source = match (&self.source, &of_policy) {
            (None, _) => {
                let store = storage(authority).await?;
                let row = store.part_of("sessions.get", [&self.id]).await?;
                row.field("source").await?
            }
            (Some(_), Some(policy)) => policy.items.0.clone(),
            (Some(source), None) => source.field("platform.value").await?,
        };
        let model = match (agent, policy) {
            (Some(agent), policy) => {
                let usual: Value = match policy {
                    Some(policy) => policy.call("current_model", [authority]).await?,
                    None => Value::Null,
                };
                agent.known_field("model").await?.unwrap_or(usual)
            }
            (None, policy) => next_model(authority, policy).await?,
        };
        let profile: Value = authority.field("profile_id").await?;
        let name = "gateway.session_authorities:served_profile_name";
        let name: Value = authority.function(name, [&profile]).await?;
        let protocol = authority.other("gateway.session_contract:CANONICAL_GATEWAY_PROTOCOL");
        let mut info = json!({
            "source": source, "model": model, "provider": provider(authority, agent, policy).await?,
            "lazy": agent.is_none(), "profile_id": profile,
            "desktop_protocol": protocol.field::<Value>("").await?, "profile_name": name,
        });
        if let (Some(policy), Some(Tuple { items })) = (policy, of_policy) {
            let (source, folder, terminal) = items;
            info["cwd"] = folder;
            // A client shows the files of the folder only when the agent works on this computer.
            let terminal: Value = serde_json::from_str(&terminal).unwrap_or_default();
            let place = terminal.get("TERMINAL_ENV").cloned().unwrap_or_default();
            let place = strip(&to_text(&or(place, ""))).to_lowercase();
            info["terminal_backend"] = or(place.into(), "local");
            if source == "acp" {
                info["edit_approval_policy"] = policy.field("edit_approval_policy").await?;
            }
        }
        match info {
            Value::Object(info) => Ok(info),
            _ => Ok(Fields::new()),
        }
    }

    /// The request that started the chat, and notes for the person.
    async fn add_notes(&self, policy: &Live<'a>, info: &mut Fields) -> Step<()> {
        let request: String = policy.field("request_json").await?;
        let request: Value = serde_json::from_str(&request)
            .map_err(|error| HermesError::new("builtins:ValueError", error.to_string()))?;
        let wanted = request.get("model").cloned().unwrap_or_default();
        info.insert("launch_request".to_owned(), Plain(request).into());
        let client = "gateway.session_client:policy_client";
        let client: Value = policy.function(client, [policy]).await?;
        if !client.is_null() {
            info.insert("client".to_owned(), client);
        }
        let plugins = "gateway.session_local:project_plugins_warning";
        let mut notes: Vec<Value> = vec![policy.function(plugins, [policy]).await?];
        if is_true(&policy.field("client_env_remote").await?) {
            let far = policy.other("agent.session_client_env:NOT_LOCAL_WARNING");
            notes.push(far.field("").await?);
        }
        let guest: Value = policy.other(GUEST).field("").await?;
        if self.agent.is_none()
            && info.get("model") == Some(&guest)
            && is_true(&wanted)
            && wanted != guest
        {
            info.insert("provider".to_owned(), "nous".into());
            let values = json!({"reason": wanted, "provider": "nous", "model": guest});
            let note = text(policy, "cli.startup.switching_to_fallback", values);
            notes.push(note.await?.into());
        }
        let notes: Vec<_> = notes
            .iter()
            .filter(|note| is_true(note))
            .map(to_text)
            .collect();
        if !notes.is_empty() {
            info.insert("config_warning".to_owned(), notes.join(" ").into());
        }
        Ok(())
    }

    /// What the terminal shows in its lowest line and at its end. A part that nobody can read stays empty.
    async fn of_terminal(&self) -> Step<Fields> {
        let (authority, policy) = (&self.authority, self.policy.as_ref());
        let store = storage(authority).await?;
        let id = async {
            let receipt = store.part_of("bindings.receipt", [&self.id]).await?;
            let id: Value = receipt.call("entry.__getitem__", ["session_id"]).await?;
            Ok(Some(id).filter(is_true))
        };
        let id = if_known(id).await?.unwrap_or_else(|| self.id.clone());
        let row = if_known(store.make("sessions.get", [&id])).await?;
        let of_policy = match policy {
            Some(policy) => policy.known_field::<Value>("yolo").await?,
            None => None,
        };
        let mut asks_nothing = of_policy.is_some_and(|yolo| is_true(&yolo));
        if !asks_nothing {
            let check = async {
                let route: Value = self.live.field("route").await?;
                let check = "approval.gate:is_session_yolo_enabled";
                authority.function::<Value>(check, [route]).await
            };
            asks_nothing = is_true(&if_known(check).await?);
        }
        let mut protocol = Value::Null;
        let (mut hint, mut tools) = (Value::Null, Value::Null);
        if let Some(agent) = &self.agent {
            protocol = known(agent, "api_mode").await?;
            let key = known(agent, "api_key").await?;
            if is_true(&key) {
                let hide = "agent.redact:mask_secret";
                hint = authority.function(hide, [to_text(&key)]).await?;
            }
            if let Some(all) = agent.child("tools").await?
                && all.is_one_of(&["builtins:list"]).await?
            {
                tools = all.length().await?.into();
            }
        }
        if let Some(policy) = policy.filter(|_| protocol.is_null()) {
            let find = async {
                let (config, _) = effective(policy, authority).await?;
                let part = model_part(&config).await?;
                Ok(part.get("api_mode").cloned().unwrap_or_default())
            };
            protocol = if_known(find).await?;
        }
        let (title, started, last, archived) = if let Some(row) = &row {
            let names = ["title", "started_at", "last_activity_at", "archived"];
            let Tuple { items } = read(row, &names).await?;
            items
        } else {
            <(Value, Value, Value, Value)>::default()
        };
        let last = if is_true(&last) {
            last
        } else {
            started.clone()
        };
        let fields = json!({
            "title": title, "started_at": started, "last_active_at": last, "yolo": asks_nothing,
            "archived": is_true(&archived), "api_mode": Some(protocol).filter(is_true),
            "tool_count": tools, "credential_hint": hint,
        });
        match fields {
            Value::Object(fields) => Ok(fields),
            _ => Ok(Fields::new()),
        }
    }
}

// ---- Sending it to the clients ----

/// The given fields, or all fields of the chat, in a new dictionary.
async fn frame<'a>(authority: &Live<'a>, payload: Option<Live<'a>>) -> Step<Live<'a>> {
    let fields = if let Some(payload) = payload {
        payload
    } else {
        let args = (authority, authority.given("ref"));
        authority.other(INFO).part_of("", args).await?
    };
    authority.other("builtins:dict").part_of("", [fields]).await
}

/// The numbers of the turn and of the chat, if the fields do not have them.
async fn add_numbers(frame: &Live<'_>, handle: &Live<'_>) -> Step<()> {
    let names = ["execution_generation", "revision"];
    let Tuple { items }: Tuple<Vec<Value>> = read(handle, &names).await?;
    for (name, number) in names.into_iter().zip(items) {
        let add = frame.call::<Value>("setdefault", (name, number));
        add.await?;
    }
    Ok(())
}

async fn send(stream: &Live<'_>, chat: &Live<'_>, frame: Live<'_>) -> Step<Value> {
    let id: Value = chat.field("session_id").await?;
    let kind = json!({"event_type": "session.info"});
    let sent = stream.make_named("publish", (id, frame), kind).await;
    sent.map(|sent| json!(sent))
}

async fn show(
    authority: &Live<'_>,
    payload: Option<Live<'_>>,
    live: Option<Live<'_>>,
) -> Step<Value> {
    let chat = authority.given("ref");
    let live = match live {
        Some(live) => live,
        None => live_of(authority, &chat).await?,
    };
    let stream = live.part("event_stream").await?;
    let has_handle = authority.child("_handle").await?.is_some();
    if has_handle && stream.child("read_then_lock").await?.is_some() {
        let known = json!({"authority": authority, "ref": chat, "payload": payload});
        let read = authority.callback(READ, known, &[]).await?;
        let known = json!({"stream": stream, "ref": chat});
        let publish = authority.callback(PUBLISH, known, &["snapshot"]).await?;
        return match stream.make("read_then_lock", (read, publish)).await {
            Err(error) if error.is("gateway.session_events:Overtaken") => {
                // Newer events came all the time. The caller changed something already, so this is no error. The
                // fields go out later.
                let id = to_text(&chat.field("session_id").await?);
                tracing::warn!(
                    "publish_local_session_info overtaken by durable frames for {id}; scheduling fresh publish"
                );
                let later = "_schedule_pending_retry";
                if let Some(later) = authority.child(later).await? {
                    let named = json!({"include_local_info": true});
                    later.call_named::<Value>("", (live, chat), named).await?;
                }
                Ok(Value::Null)
            }
            sent => sent.map(|sent| json!(sent)),
        };
    }
    let frame = frame(authority, payload).await?;
    if has_handle {
        // This reads the database, so it comes before the lock.
        let handle = authority.part_of("_handle", [&chat]).await?;
        add_numbers(&frame, &handle).await?;
    }
    let send = send(&stream, &chat, frame);
    if stream.child("lock").await?.is_some() {
        stream.hold("lock", send).await
    } else {
        send.await
    }
}
