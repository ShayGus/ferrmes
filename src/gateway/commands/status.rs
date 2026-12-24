//! `/status` and `/context`: which model a chat uses, and how full its memory is.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::{
    agents::is_starting,
    command::{Place, text},
    loose::{Items, clean, grouped, plain, whole},
    step::{Step, except, is_a},
};
use crate::gateway::rules::{
    Rule,
    live::Live,
    values::{Member, Tuple, is_true},
};

pub(super) const RULES: &[Rule] = &[
    command!(
        "gateway.slash_commands_status:GatewayStatusCommandsMixin._handle_status_command",
        status
    ),
    function!(
        "gateway.slash_commands_status:GatewayStatusCommandsMixin._status_session_db_facts",
        |call| {
            let gateway = Live::argument(&call, "self");
            saved_facts(&gateway, call.get("session_id")?).await
        }
    )
    .in_step(),
    function!(
        "gateway.slash_commands_status:GatewayStatusCommandsMixin._status_wait_lines",
        |call| {
            let gateway = Live::argument(&call, "self");
            wait_lines(&gateway, call.get("session_id")?).await
        }
    ),
    function!(
        "gateway.slash_commands_status:GatewayStatusCommandsMixin._status_account_usage_lines",
        |call| {
            let place = Place::of_source(&call).await?;
            let provider: Value = call.get("provider")?;
            account_lines(&place, provider).await
        }
    ),
    function!(
        "gateway.slash_commands_status:GatewayStatusCommandsMixin._status_egress_lines",
        |call| egress_lines(&Place::of_source(&call).await?).await
    ),
    function!(
        "gateway.slash_commands_status:GatewayStatusCommandsMixin._egress_status_text",
        |call| {
            let place = Place::of_source(&call).await?;
            let show = "hermes_cli.proxy_cli:format_status_text";
            let show = place.function::<Value>(show, ());
            place.in_profile(show).await
        }
    ),
    function!(
        "gateway.slash_commands_status:GatewayStatusCommandsMixin._status_next_turn_route",
        |call| {
            let place = Place::of_source(&call).await?;
            let key: Value = call.get("session_key")?;
            next_route(&place, key).await
        }
    ),
    command!(
        "gateway.slash_commands_status:GatewayStatusCommandsMixin._handle_context_command",
        context
    ),
    function!(
        "gateway.slash_commands_status:GatewayStatusCommandsMixin._resolve_route_context",
        |call| {
            let place = Place::of_source(&call).await?;
            let (model, route) = (call.get("model_name")?, call.get("route")?);
            route_window(&place, model, route).await
        }
    )
    .in_step(),
    function!(FIND_WINDOW, |call| {
        let place = Place::of_source(&call).await?;
        let (model, route) = (call.get("model")?, call.get("route")?);
        find_window(&place, model, route).await
    }),
    function!(
        "gateway.slash_commands_status:GatewayStatusCommandsMixin._context_breakdown_block",
        |call| {
            let place = Place::of_source(&call).await?;
            let agent = Live::argument(&call, "agent");
            let parts = parts_block(&place, &agent, call.get("expanded")?).await;
            except(parts).map(Result::unwrap_or_default)
        }
    ),
    function!("gateway.slash_commands_status:history_unreadable", |call| {
        let any = Live::name(&call, "agent.i18n:t");
        unreadable(&any).await
    }),
];

const FIND_WINDOW: &str = "gateway.slash_commands_status:GatewayStatusCommandsMixin._resolve_route_context.<locals>._resolve";

/// The answer when the messages of the chat cannot be read. They are still there.
pub(super) async fn unreadable(any: &Live<'_>) -> Step<String> {
    text(any, "gateway.shared.history_unreadable", json!({})).await
}

pub(super) const UNREADABLE: &str = "gateway.session_transcript:TranscriptReadError";

/// A number of an object of Hermes. It is 0 when the object does not have it.
pub(super) async fn number(object: Option<&Live<'_>>, name: &str) -> Step<i64> {
    let Some(object) = object else { return Ok(0) };
    let value: Option<Value> = object.known_field(name).await?;
    Ok(value.as_ref().map_or(0, whole))
}

/// The part of the agent that keeps the messages short enough for the model.
async fn compressor<'a>(agent: Option<&Live<'a>>) -> Step<Option<Live<'a>>> {
    match agent {
        Some(agent) => agent.child("context_compressor").await,
        None => Ok(None),
    }
}

/// `~` before a number that Hermes guesses. Without it, the number comes from the provider.
pub(super) async fn mark(any: &Live<'_>, compressor: Option<&Live<'_>>) -> Step<&'static str> {
    let source = "agent.context_breakdown:context_display_source";
    let source: String = any.function(source, [compressor]).await?;
    Ok(if source == "provider_usage" { "" } else { "~" })
}

/// Which model answers, and who runs it.
#[derive(Default)]
struct Route {
    model: String,
    provider: String,
    /// Where the size of the memory can be asked for. Only a source with an address has these.
    address: Map<String, Value>,
}

impl Route {
    fn of(model: Option<&Value>, provider: Option<&Value>) -> Self {
        let clean = |value: Option<&Value>| value.map_or_default(clean);
        Self {
            model: clean(model),
            provider: clean(provider),
            address: Map::new(),
        }
    }

    /// A route with the address that comes with it.
    fn with_address(fields: &Map<String, Value>) -> Self {
        let mut route = Self::of(fields.get("model"), fields.get("provider"));
        for name in ["base_url", "api_key"] {
            let value = fields.get(name).map_or_default(clean);
            route.address.insert(name.to_owned(), value.into());
        }
        route
    }

    /// A route from the database.
    fn saved(row: &Map<String, Value>) -> Self {
        Self::of(row.get("model"), row.get("billing_provider"))
    }

    fn is_whole(&self) -> bool {
        !self.model.is_empty() && !self.provider.is_empty()
    }

    /// Whether the database names the same model, and the same provider if there is one here.
    fn agrees_with(&self, row: &Map<String, Value>) -> bool {
        let row = Self::saved(row);
        row.model == self.model && (self.provider.is_empty() || row.provider == self.provider)
    }
}

/// What the database knows about a chat.
#[derive(Default, Deserialize, Serialize)]
struct Saved(Value, Map<String, Value>, i64, Map<String, Value>);

async fn status(place: &Place<'_>) -> Step<String> {
    let (gateway, source) = (&place.gateway, &place.source);
    let refused = async |right| {
        let refused: Value = place.ask("_check_slash_access", (source, right)).await?;
        Step::Ok(is_true(&refused))
    };
    if refused("status").await? && !refused("status-egress").await? {
        let show = gateway.child("_egress_status_text").await?;
        return place.off_loop((show, source)).await;
    }
    let chat = place.chat().await?;
    let key: Value = chat.entry.field("session_key").await?;
    let running = match gateway.make("_running_agents.get", [&key]).await? {
        Some(agent) if !is_starting(&agent).await? => Some(agent),
        _ => None,
    };
    let is_running = running.is_some();
    let app = gateway.make("adapters.get", [&place.from.platform]).await?;
    let waiting: i64 = gateway
        .call_named("_queue_depth", [&key], json!({"adapter": app}))
        .await?;
    let saved: Tuple<Saved> = place.ask("_status_session_db_facts", [&chat.id]).await?;
    let Saved(title, mut row, tokens, mut recent) = saved.items;
    let agent = match running {
        Some(agent) => Some(agent),
        None => gateway.make("_cached_agent_for", [&key]).await?,
    };
    // After a restart the choice of `/model` is only in the file, so it is read first.
    place
        .ask::<Value>("_rehydrate_session_model_override", [&key])
        .await?;
    let chosen: Option<Map<String, Value>> = place.ask("_session_model_override", [&key]).await?;
    let chosen = chosen.unwrap_or_default();
    if agent.is_none() && !chosen.get("model").is_some_and(is_true) {
        // The next message takes the model of the settings. The one in the database can be an older one.
        let find = gateway.child("_status_next_turn_route").await?;
        let next: Tuple<(String, String)> = place.off_loop((find, source, &key)).await?;
        let (model, provider) = next.items;
        let next = Route {
            model,
            provider,
            ..Route::default()
        };
        if !next.model.is_empty() {
            if !next.agrees_with(&recent) {
                recent = Map::new();
            }
            if !next.agrees_with(&row) {
                row.insert("model".to_owned(), next.model.into());
                row.insert("billing_provider".to_owned(), next.provider.into());
            }
        }
    }
    let route = find_route(place, agent.as_ref(), &chosen, [&recent, &row]).await?;
    let memory = compressor(agent.as_ref()).await?;
    let mut used = number(memory.as_ref(), "last_prompt_tokens").await?.max(0);
    let mut total = number(memory.as_ref(), "context_length").await?;
    let own_total = total;
    if used == 0 {
        used = number(Some(&chat.entry), "last_prompt_tokens").await?;
    }
    if total == 0 && !route.model.is_empty() {
        let mut address = json!({"provider": route.provider});
        for (name, value) in route.address {
            address[name] = value;
        }
        let args = (source, &route.model, address);
        // A size that is only a guess stays out.
        if let Some(window) = gateway.make("_resolve_route_context", args).await?
            && window.field::<Value>("context_source").await? != "default"
        {
            total = whole(&window.field("context_length").await?);
        }
    }
    let named = json!({
        "title": title, "model": route.model, "provider": route.provider,
        "created": chat.entry.child("created_at").await?,
        "last_activity": chat.entry.child("updated_at").await?,
        "tokens": tokens, "agent_running": is_running,
    });
    let fields: Fields = gateway
        .other("gateway.slash_commands_status:build_status_fields")
        .call_named("", (&chat.id, Value::Null, &row), named)
        .await?;
    let mut lines = fields.head(place, agent.as_ref()).await?;
    let window = Window {
        used,
        total,
        mark: mark(gateway, memory.as_ref()).await?,
    };
    // Only the agent knows if its own size was set by hand.
    let agent = agent.filter(|_| own_total != 0 && own_total == total);
    lines.extend(window.line(place, agent.as_ref()).await?);
    lines.extend(fields.tail(place, waiting).await?);
    lines.extend(app_lines(place, &chat.id, &key).await?);
    lines.extend(end_lines(place, &fields.provider).await?);
    Ok(lines.join("\n"))
}

/// The connected apps, what the provider still allows, and the protection of the network.
async fn end_lines(place: &Place<'_>, provider: &str) -> Step<Vec<String>> {
    let gateway = &place.gateway;
    let apps: Items<Member<String>> = place
        .function("builtins:list", [gateway.child("adapters").await?])
        .await?;
    let apps: Vec<_> = apps.into_vec().into_iter().map(|app| app.value).collect();
    let values = json!({"platforms": apps.join(", ")});
    let mut lines = vec![
        String::new(),
        place.text("gateway.status.platforms", values).await?,
    ];
    let find = gateway.child("_status_account_usage_lines").await?;
    let more: Vec<String> = place.off_loop((find, &place.source, provider)).await?;
    lines.extend(more);
    let find = gateway.child("_status_egress_lines").await?;
    let more: Vec<String> = place.off_loop((find, &place.source)).await?;
    lines.extend(more);
    Ok(lines)
}

/// The first source that knows both the model and the provider: the agent, the choice of `/model`, the last model that
/// answered, and the row of the chat. Then the settings fill the gaps.
async fn find_route(
    place: &Place<'_>,
    agent: Option<&Live<'_>>,
    chosen: &Map<String, Value>,
    [recent, row]: [&Map<String, Value>; 2],
) -> Step<Route> {
    let mut routes = Vec::new();
    if let Some(agent) = agent {
        let mut fields = Map::new();
        for name in ["model", "provider", "base_url", "api_key"] {
            let value: Option<Value> = agent.known_field(name).await?;
            fields.insert(name.to_owned(), value.unwrap_or_default());
        }
        routes.push(Route::with_address(&fields));
    }
    routes.extend([Route::with_address(chosen), Route::saved(recent)]);
    let found = routes.into_iter().find(Route::is_whole);
    let mut route = found.unwrap_or_else(|| Route::saved(row));
    if route.is_whole() {
        return Ok(route);
    }
    let settings: Step<Value> = place.function("gateway.run:_load_gateway_config", ()).await;
    let settings = except(settings)?.unwrap_or_else(|_| json!({}));
    if route.provider.is_empty() {
        route.provider = clean(&settings["model"]["provider"]);
    }
    if route.model.is_empty() {
        let find = "gateway.run:_resolve_gateway_model";
        route.model = place.function(find, [settings]).await?;
    }
    Ok(route)
}

/// The facts of `/status`, as the text that Hermes shows also in the terminal.
#[derive(Deserialize)]
struct Fields {
    session_id: String,
    title: String,
    model: String,
    provider: String,
    created: String,
    last_activity: String,
    tokens: String,
    agent_running: bool,
}

impl Fields {
    async fn head(&self, place: &Place<'_>, agent: Option<&Live<'_>>) -> Step<Vec<String>> {
        let mut lines = vec![
            place.text("gateway.status.header", json!({})).await?,
            String::new(),
            place
                .text(
                    "gateway.status.session_id",
                    json!({"session_id": self.session_id}),
                )
                .await?,
        ];
        if !self.title.is_empty() {
            let values = json!({"title": self.title});
            lines.push(place.text("gateway.status.title", values).await?);
        }
        for (key, time) in [
            ("gateway.status.created", &self.created),
            ("gateway.status.last_activity", &self.last_activity),
        ] {
            lines.push(place.text(key, json!({"timestamp": time})).await?);
        }
        let spare = spare_model(&place.gateway, agent, &self.model).await?;
        if !self.model.is_empty() {
            let (key, values) = if self.provider.is_empty() {
                ("gateway.status.model", json!({"model": self.model}))
            } else {
                let values = json!({"model": self.model, "provider": self.provider});
                ("gateway.status.model_provider", values)
            };
            lines.push(place.text(key, values).await? + &spare);
        }
        Ok(lines)
    }

    async fn tail(&self, place: &Place<'_>, waiting: i64) -> Step<Vec<String>> {
        let state = if self.agent_running {
            "gateway.status.state_yes"
        } else {
            "gateway.status.state_no"
        };
        let state = place.text(state, json!({})).await?;
        let mut lines = vec![
            place
                .text("gateway.status.tokens", json!({"tokens": self.tokens}))
                .await?,
            place
                .text("gateway.status.agent_running", json!({"state": state}))
                .await?,
        ];
        if waiting != 0 {
            let values = json!({"count": waiting});
            lines.push(place.text("gateway.status.queued", values).await?);
        }
        Ok(lines)
    }
}

/// How full the memory of the model is.
struct Window {
    used: i64,
    total: i64,
    mark: &'static str,
}

impl Window {
    /// `agent` is the one whose memory has this size.
    async fn line(&self, place: &Place<'_>, agent: Option<&Live<'_>>) -> Step<Option<String>> {
        let Self { used, total, mark } = *self;
        let shown = format!("{mark}{}", grouped(used));
        if total == 0 {
            if used == 0 {
                return Ok(None);
            }
            let values = json!({"used": shown});
            let line = place.text("gateway.status.context_used", values);
            return line.await.map(Some);
        }
        let percent = share(used, total).round_ties_even();
        let values = json!({
            "used": shown, "total": grouped(total), "pct": format!("{mark}{percent:.0}"),
        });
        let line = place.text("gateway.status.context", values).await?;
        Ok(Some(line + &size_note(agent).await?))
    }
}

/// How full it is, in percent.
#[expect(clippy::cast_precision_loss, reason = "a count of tokens is small")]
pub(super) fn share(used: i64, total: i64) -> f64 {
    if total == 0 {
        return 0.0;
    }
    (used as f64 / total as f64 * 100.0).min(100.0)
}

/// ` (pinned)` when the user set the size, and ` (fallback)` when Hermes guesses it.
pub(super) async fn size_note(agent: Option<&Live<'_>>) -> Step<String> {
    match agent {
        Some(agent) => {
            let find = "agent.context_pin:agent_context_suffix";
            agent.function(find, [agent]).await
        }
        None => Ok(String::new()),
    }
}

/// The note that another model answers now, because the chosen one does not work.
pub(super) async fn spare_model(
    any: &Live<'_>,
    agent: Option<&Live<'_>>,
    shown: &str,
) -> Step<String> {
    let Some(agent) = agent else {
        return Ok(String::new());
    };
    let is_spare: Option<Value> = agent.known_field("_provider_fallback_active").await?;
    if is_spare != Some(Value::Bool(true)) {
        return Ok(String::new());
    }
    let model: Option<Value> = agent.known_field("model").await?;
    if model.as_ref().map_or_default(clean) != shown {
        return Ok(String::new());
    }
    let chosen = agent.child("_primary_runtime").await?;
    let get = async |name| match &chosen {
        Some(chosen) => Ok(clean(&chosen.call::<Value>("get", [name]).await?)),
        None => Step::Ok(String::new()),
    };
    let (mut model, provider) = (get("model").await?, get("provider").await?);
    if model.is_empty() {
        return Ok(model);
    }
    if model == shown && !provider.is_empty() {
        model = format!("{model} ({provider})");
    }
    let key = "gateway.shared.fallback_model_suffix";
    text(any, key, json!({"primary": model})).await
}

/// The lines that only one chat app has.
async fn app_lines(place: &Place<'_>, chat: &Value, key: &Value) -> Step<Vec<String>> {
    let (gateway, source) = (&place.gateway, &place.from);
    if source.app() == "telegram" {
        let find = gateway.child("_status_wait_lines").await?;
        return place.off_loop((find, chat)).await;
    }
    if source.app() != "matrix" {
        return Ok(Vec::new());
    }
    let app = gateway.make("adapters.get", [&source.platform]).await?;
    let known: Option<Value> = match app {
        Some(app) => app.known_field("_matrix_session_scope").await?,
        None => None,
    };
    let scope = if let Some(scope) = known {
        scope
    } else {
        let args = ("MATRIX_SESSION_SCOPE", "auto");
        place.function("os:getenv", args).await?
    };
    let none = place.text("gateway.shared.none_value", json!({})).await?;
    let thread = source.thread_id.clone().filter(|id| !id.is_empty());
    let mut lines = vec![String::new()];
    for (key, values) in [
        ("gateway.status.matrix_scope_header", json!({})),
        (
            "gateway.status.matrix_scope_room",
            json!({"room": source.room()}),
        ),
        (
            "gateway.status.matrix_scope_room_id",
            json!({"room_id": source.chat_id}),
        ),
        (
            "gateway.status.matrix_scope_thread",
            json!({"thread_id": thread.unwrap_or(none)}),
        ),
        ("gateway.status.matrix_scope_mode", json!({"scope": scope})),
        (
            "gateway.status.matrix_scope_key",
            json!({"session_key": fingerprint(&super::loose::text(key))}),
        ),
    ] {
        lines.push(place.text(key, values).await?);
    }
    Ok(lines)
}

/// A name for the key of the chat that tells the other people of the room nothing.
fn fingerprint(key: &str) -> String {
    let sum = base16ct::lower::encode_string(&Sha256::digest(key));
    format!("sha256:{}", &sum[..12])
}

/// The title, the row and the numbers of a chat. A part that cannot be read stays empty.
async fn saved_facts(gateway: &Live<'_>, id: Value) -> Step<Value> {
    const COUNTS: [&str; 5] = [
        "input_tokens",
        "output_tokens",
        "cache_read_tokens",
        "cache_write_tokens",
        "reasoning_tokens",
    ];
    let mut saved = Saved::default();
    let Some(store) = gateway.child("persistence").await? else {
        return Ok(json!(Tuple { items: saved }));
    };
    let title = store.call("aio.sessions.get_title", [&id]).await;
    saved.0 = except(title)?.unwrap_or_default();
    let row = store.make("aio.sessions.get", [&id]).await;
    if let Some(row) = except(row)?.unwrap_or_default() {
        for name in ["model", "billing_provider", "title"]
            .into_iter()
            .chain(COUNTS)
        {
            saved.1.insert(name.to_owned(), row.field(name).await?);
        }
    }
    saved.2 = COUNTS
        .iter()
        .filter_map(|name| saved.1.get(*name))
        .map(whole)
        .sum();
    let recent = store.make("aio.usage.recent_route", [&id]).await;
    if let Some(recent) = except(recent)?.unwrap_or_default() {
        for (name, path) in [
            ("model", "route.model"),
            ("billing_provider", "route.billing_provider"),
            ("billing_base_url", "route.billing_base_url"),
            ("billing_mode", "route.billing_mode"),
            ("api_call_count", "api_call_count"),
        ] {
            saved.3.insert(name.to_owned(), recent.field(path).await?);
        }
    }
    Ok(json!(Tuple { items: saved }))
}

/// A turn that waits for the network, as the database has it. It does not say if the network works now.
async fn wait_lines(gateway: &Live<'_>, chat: Value) -> Step<Vec<String>> {
    let active = "gateway.session_authorities:active_authority";
    let Some(authority) = gateway.made_by(active, [gateway]).await? else {
        return Ok(Vec::new());
    };
    if !is_true(&chat) {
        return Ok(Vec::new());
    }
    let wait = match except(recorded_wait(&authority, chat).await)? {
        Ok(wait) => wait,
        Err(error) => {
            const TEXT: &str = "status: network wait evidence unreadable";
            // Another gateway took over. That is no problem.
            if is_a(gateway, &error, &["persistence.core.errors:FenceStale"]).await? {
                tracing::debug!("{TEXT}");
            } else {
                tracing::warn!("{TEXT}");
            }
            None
        }
    };
    let Some(wait) = wait else {
        return Ok(Vec::new());
    };
    let stamp = async |field| {
        let time: Value = wait.field(field).await?;
        let show = async {
            let time = gateway.made_by("time:localtime", [time]).await?;
            let form = gateway.other("hermes_cli.status_report:STATUS_STAMP");
            gateway
                .function::<String>("time:strftime", (form, time))
                .await
        };
        match show.await {
            Ok(time) => Ok(time),
            // A time can be too far away for the clock.
            Err(error) => {
                let classes = [
                    "builtins:OSError",
                    "builtins:OverflowError",
                    "builtins:ValueError",
                ];
                if is_a(gateway, &error, &classes).await? {
                    Ok("?".to_owned())
                } else {
                    Err(error)
                }
            }
        }
    };
    let since = stamp("first_observed_at").await?;
    let line = if plain(&wait.field("claim_status").await?) == "started" {
        let values = json!({"since": since, "deadline": stamp("deadline_at").await?});
        text(gateway, "gateway.status.network_wait", values).await?
    } else {
        let key = "gateway.status.network_wait_interrupted";
        text(gateway, key, json!({"since": since})).await?
    };
    Ok(vec![line])
}

async fn recorded_wait<'a>(authority: &Live<'a>, chat: Value) -> Step<Option<Live<'a>>> {
    #[derive(Deserialize)]
    struct Admission {
        status: Value,
        admission_id: Value,
    }
    let store = "gateway.session_persistence:authority_persistence";
    let store = authority.other(store).part_of("", [authority]).await?;
    let admissions = store.part("admissions").await?;
    let owner: Value = authority.call("logical_owner", [chat]).await?;
    let list = admissions
        .part_of_named("list", (), json!({"session_id": owner}))
        .await?;
    let list = list.other("builtins:list").part_of("", [list]).await?;
    for index in 0..list.length().await? {
        let Some(record) = list.item(index).await? else {
            continue;
        };
        let record = Admission {
            status: record.field("status").await?,
            admission_id: record.field("admission_id").await?,
        };
        let status = plain(&record.status);
        if status != "started" && status != "unknown" {
            continue;
        }
        let named = json!({"admission_id": record.admission_id});
        let wait = admissions.make_named("wait", (), named).await?;
        if wait.is_some() {
            return Ok(wait);
        }
    }
    Ok(None)
}

async fn account_lines(place: &Place<'_>, provider: Value) -> Step<Vec<String>> {
    if !is_true(&provider) {
        return Ok(Vec::new());
    }
    let find = "hermes_cli.status_report:account_usage_status_lines";
    let lines = place.function::<Vec<String>>(find, [provider]);
    Ok(except(place.in_profile(lines).await)?.unwrap_or_else(|_| {
        tracing::debug!("status account usage section failed");
        Vec::new()
    }))
}

/// How the programs of the agent reach the internet. Not everybody can see it.
async fn egress_lines(place: &Place<'_>) -> Step<Vec<String>> {
    let args = (&place.source, "status-egress");
    let refused: Value = place.ask("_check_slash_access", args).await?;
    if is_true(&refused) {
        return Ok(Vec::new());
    }
    let find = "hermes_cli.status_report:egress_status_lines";
    let lines = place.function::<Vec<String>>(find, ());
    Ok(except(place.in_profile(lines).await)?.unwrap_or_else(|_| {
        tracing::debug!("/status egress section failed");
        Vec::new()
    }))
}

/// The model and the provider of the next message. They are empty when they cannot be found: a guess would hide what
/// the database knows.
async fn next_route(place: &Place<'_>, key: Value) -> Step<Value> {
    let named = json!({
        // The note about a spare model belongs to the next message, so it stays.
        "source": place.source, "session_key": key, "fallback": false, "record_notice": false,
    });
    let find = async {
        let route = place
            .gateway
            .part_of_named("_resolve_session_agent_runtime", (), named)
            .await?;
        Ok((route.value::<Value>(0).await?, route.item(1).await?))
    };
    let Ok((model, runtime)) = except(place.in_profile(find).await)? else {
        tracing::debug!("/status could not resolve the next turn's route");
        return Ok(json!({"$tuple": ["", ""]}));
    };
    let provider = match runtime {
        Some(runtime) => runtime.call("get", ["provider"]).await?,
        None => Value::Null,
    };
    Ok(json!({"$tuple": [clean(&model), clean(&provider)]}))
}

/// Shows how full the memory of the model is, and with `all` also with what.
async fn context(place: &Place<'_>) -> Step<String> {
    const BAR: usize = 24;
    let gateway = &place.gateway;
    let chat = place.chat().await?;
    let is_long = ["all", "full", "details"].contains(&place.args().await?.to_lowercase().as_str());
    let key = place.chat_key().await?;
    let agent = gateway.make("_resident_agent_for", [key]).await?;
    let memory = compressor(agent.as_ref()).await?;
    let figures = Figures::find(place, agent.as_ref(), memory.as_ref(), &chat.entry).await?;
    let Figures {
        used,
        total,
        model,
        note,
    } = figures;
    if used <= 0 || total <= 0 {
        return estimate(place, &chat.id).await;
    }
    let mark = mark(gateway, memory.as_ref()).await?;
    let percent = share(used, total);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "it is between 0 and 24"
    )]
    let filled = (percent / 100.0 * 24.0).round_ties_even() as usize;
    let bar = "█".repeat(filled) + &"░".repeat(BAR - filled);
    let model = if model.is_empty() { "?" } else { &model };
    let left = format!("{mark}{}", grouped((total - used).max(0)));
    let window = json!({
        "used": format!("{mark}{}", grouped(used)), "total": grouped(total),
        "pct": format!("{mark}{percent:.0}"),
    });
    let mut lines = Vec::new();
    for (key, values, end) in [
        ("gateway.context.header", json!({}), "\n"),
        ("gateway.context.model", json!({"model": model}), ""),
        (
            "gateway.context.window",
            json!({"total": grouped(total)}),
            note.as_str(),
        ),
        ("gateway.context.in_use", window, ""),
        ("gateway.context.bar", json!({"bar": bar}), ""),
        ("gateway.context.headroom", json!({"headroom": left}), "\n"),
    ] {
        lines.push(place.text(key, values).await? + end);
    }
    if let (Some(agent), Some(memory)) = (&agent, &memory) {
        lines.extend(memory_lines(agent, memory, used).await?);
    } else {
        let key = "gateway.context.detail_after_first";
        lines.push(place.text(key, json!({})).await?);
    }
    if let Some(agent) = &agent {
        let find = gateway.child("_context_breakdown_block").await?;
        let args = (find, agent, &place.source, is_long);
        let parts: Vec<String> = place.off_loop(args).await?;
        if !parts.is_empty() {
            lines.push(String::new());
            lines.extend(parts);
        }
    }
    Ok(lines.join("\n"))
}

/// A guess from the length of the messages, before the first answer of the agent.
async fn estimate(place: &Place<'_>, chat: &Value) -> Step<String> {
    let messages = match messages(place, chat).await? {
        Ok(messages) => messages,
        Err(answer) => return Ok(answer),
    };
    let Some(messages) = messages else {
        return place.text("gateway.context.no_data", json!({})).await;
    };
    let (tokens, count) = rough_size(&messages).await?;
    let values = json!({"count": grouped(tokens), "messages": count});
    let lines = [
        place.text("gateway.context.header", json!({})).await?,
        String::new(),
        place.text("gateway.context.estimated", values).await?,
        place
            .text("gateway.context.detail_after_first", json!({}))
            .await?,
    ];
    Ok(lines.join("\n"))
}

/// The messages of the chat, or the answer when they cannot be read. `None` is a chat without messages.
pub(super) async fn messages<'a>(
    place: &Place<'a>,
    chat: &Value,
) -> Step<Result<Option<Live<'a>>, String>> {
    let messages = place
        .gateway
        .make("async_session_store.load_transcript", [chat])
        .await;
    match except(messages)? {
        Ok(Some(messages)) if messages.is_true().await? => Ok(Ok(Some(messages))),
        Ok(_) => Ok(Ok(None)),
        Err(error) if is_a(&place.gateway, &error, &[UNREADABLE]).await? => {
            Ok(Err(unreadable(&place.gateway).await?))
        }
        Err(error) => Err(error),
    }
}

/// About how many tokens the messages of the person and of the agent have, and how many messages these are.
pub(super) async fn rough_size(messages: &Live<'_>) -> Step<(i64, usize)> {
    let all: Vec<Map<String, Value>> = messages.function("builtins:list", [messages]).await?;
    let is_said = |message: &Map<String, Value>| {
        message
            .get("role")
            .is_some_and(|role| role == "user" || role == "assistant")
            && message.get("content").is_some_and(is_true)
    };
    let said: Vec<_> = all.into_iter().filter(is_said).collect();
    let count = said.len();
    let size = "agent.model_metadata:estimate_messages_tokens_rough";
    Ok((messages.function(size, [said]).await?, count))
}

/// The numbers of `/context`, from the first source that has them.
struct Figures {
    used: i64,
    total: i64,
    model: String,
    note: String,
}

impl Figures {
    async fn find(
        place: &Place<'_>,
        agent: Option<&Live<'_>>,
        memory: Option<&Live<'_>>,
        entry: &Live<'_>,
    ) -> Step<Self> {
        let gateway = &place.gateway;
        let mut used = number(memory, "last_prompt_tokens").await?.max(0);
        if used == 0 {
            used = number(Some(entry), "last_prompt_tokens").await?.max(0);
        }
        let mut total = number(memory, "context_length").await?;
        let mut note = size_note(agent.filter(|_| total != 0)).await?;
        let model: Option<Value> = match agent {
            Some(agent) => agent.known_field("model").await?,
            None => None,
        };
        let mut model = model.as_ref().map_or_default(clean);
        if model.is_empty()
            && let Some(store) = gateway.child("persistence").await?
        {
            let row = async {
                let id: Value = entry.field("session_id").await?;
                store.make("aio.sessions.get", [id]).await
            };
            if let Some(row) = except(row.await)?.unwrap_or_default() {
                model = clean(&row.field("model").await?);
            }
        }
        if total == 0 {
            let args = (&place.source, &model);
            if let Some(window) = gateway.make("_resolve_route_context", args).await? {
                if model.is_empty() {
                    model = window.field("model").await?;
                }
                total = whole(&window.field("context_length").await?);
                note = match window.field::<Value>("context_source").await?.as_str() {
                    Some("config") => " (pinned)".to_owned(),
                    Some("default") => " (fallback)".to_owned(),
                    _ => String::new(),
                };
            }
        }
        if total == 0 && !model.is_empty() {
            let find = gateway.other("agent.model_metadata:get_model_context_length");
            let found: Step<Value> = place.off_loop((find, &model)).await;
            total = whole(&except(found)?.unwrap_or_default());
            note = gateway
                .other("agent.context_pin:context_window_suffix")
                .call_named("", (total, Value::Null), json!({"model": model}))
                .await?;
        }
        Ok(Self {
            used,
            total,
            model,
            note,
        })
    }
}

/// When the agent makes the messages shorter, how often it did so, and how much went to the model until now.
async fn memory_lines(agent: &Live<'_>, memory: &Live<'_>, used: i64) -> Step<Vec<String>> {
    let mark = mark(agent, Some(memory)).await?;
    let say = async |key, values| text(agent, key, values).await;
    let count = async |name| number(Some(agent), name).await;
    let mut lines = Vec::new();
    let limit = number(Some(memory), "threshold_tokens").await?;
    let share: Option<Value> = memory.known_field("threshold_percent").await?;
    let share = share.and_then(|share| share.as_f64()).unwrap_or_default();
    let share = format!("{:.0}", share * 100.0);
    if limit > 0 {
        let mut values = json!({"threshold": grouped(limit), "threshold_pct": share});
        let key = if used >= limit {
            "gateway.context.over_threshold"
        } else {
            values["to_go"] = format!("{mark}{}", grouped(limit - used)).into();
            "gateway.context.threshold"
        };
        lines.push(say(key, values).await?);
    }
    let times = number(Some(memory), "compression_count").await?;
    lines.push(say("gateway.context.compressions", json!({"count": times})).await?);
    let saved: Option<f64> = match times {
        0 => None,
        _ => memory.known_field("_last_compression_savings_pct").await?,
    };
    if let Some(saved) = saved {
        let values = json!({"savings": format!("{saved:.0}")});
        lines.push(say("gateway.context.last_savings", values).await?);
    }
    lines.push(String::new());
    let calls = json!({"calls": count("session_api_calls").await?});
    lines.push(say("gateway.context.totals_header", calls).await?);
    let values = json!({
        "input": grouped(count("session_input_tokens").await?),
        "output": grouped(count("session_output_tokens").await?),
        "reasoning": grouped(count("session_reasoning_tokens").await?),
    });
    lines.push(say("gateway.context.totals_line", values).await?);
    let values = json!({"total": grouped(count("session_total_tokens").await?)});
    lines.push(say("gateway.context.total_billed", values).await?);
    lines.push(say("gateway.context.throughput_note", json!({})).await?);
    Ok(lines)
}

/// The size of the memory of a model without an agent. `None` means that it is not known.
async fn route_window(place: &Place<'_>, model: Value, route: Value) -> Step<Value> {
    let known = json!({
        "self": place.gateway, "source": place.source, "model": Some(model).filter(is_true),
        "route": route,
    });
    let find = async {
        let find = place.gateway.callback(FIND_WINDOW, known, &[]).await?;
        place
            .gateway
            .other("asyncio:to_thread")
            .make("", [find])
            .await
    };
    Ok(json!(except(find.await)?.unwrap_or_default()))
}

/// The same, in a thread of its own because it can ask the provider.
async fn find_window(place: &Place<'_>, model: Value, route: Value) -> Step<Value> {
    let gateway = &place.gateway;
    let find = gateway.other("gateway.run:_resolve_gateway_model_context");
    let find = find.make("", (model, route));
    let has_many = match gateway.child("config").await? {
        Some(settings) => settings.known_field("multiplex_profiles").await?,
        None => None,
    };
    let window = if has_many.as_ref().is_some_and(is_true) {
        let home: Value = place
            .ask("_resolve_profile_home_for_source", [&place.source])
            .await?;
        gateway
            .other("gateway.run:_profile_runtime_scope")
            .within("", [home], find)
            .await?
    } else {
        find.await?
    };
    Ok(json!(window))
}

/// What fills the memory: the rules, the tools, the skills and the messages. It is a guess.
async fn parts_block(place: &Place<'_>, agent: &Live<'_>, is_long: bool) -> Step<Vec<String>> {
    let parts = match parts(place, agent).await? {
        Ok(parts) => parts,
        Err(answer) => return Ok(vec![answer]),
    };
    let list: Value = parts.call("get", ["categories"]).await?;
    if !is_true(&list) {
        return Ok(Vec::new());
    }
    let details = if is_long {
        let find = "agent.context_breakdown:compute_context_details";
        let details = agent.function::<Value>(find, [agent]).await;
        except(details)?.unwrap_or_else(|_| json!({"skills": [], "toolsets": []}))
    } else {
        Value::Null
    };
    let files = async {
        let find = "agent.context_file_sources:context_file_sources_for_agent";
        let files = agent.made_by(find, [agent]).await?;
        let show = "agent.context_file_sources:render_context_file_lines";
        agent.function::<Vec<String>>(show, [files]).await
    };
    let files = except(files.await)?.unwrap_or_default();
    let mut lines: Vec<String> = agent
        .other("agent.context_breakdown:render_context_breakdown_lines")
        .call_named("", [parts], json!({"details": details, "grid": false}))
        .await?;
    if !files.is_empty() {
        lines.push(String::new());
        lines.extend(files);
    }
    Ok(lines)
}

/// The same as an object of Python, or the answer when the messages cannot be read.
pub(super) async fn parts<'a>(
    place: &Place<'a>,
    agent: &Live<'a>,
) -> Step<Result<Live<'a>, String>> {
    let messages = async {
        let store = place.gateway.part("session_store").await?;
        let chat = store
            .part_of("get_or_create_session", [&place.source])
            .await?;
        let id: Value = chat.field("session_id").await?;
        store.make("load_transcript", [id]).await
    };
    let messages = match except(messages.await)? {
        Ok(Some(messages)) => json!(messages),
        // A chat that cannot be read is not an empty chat.
        Err(error) if is_a(agent, &error, &[UNREADABLE]).await? => {
            return Ok(Err(unreadable(agent).await?));
        }
        Ok(None) | Err(_) => json!([]),
    };
    let find = "agent.context_breakdown:compute_session_context_breakdown";
    let parts = agent.other(find).part_of("", (agent, messages)).await?;
    Ok(Ok(parts))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_becomes_a_fingerprint() {
        assert_eq!(fingerprint(""), "sha256:e3b0c44298fc");
    }

    #[test]
    fn a_memory_is_never_more_than_full() {
        assert_eq!(share(3, 2).to_bits(), 100_f64.to_bits());
        assert_eq!(share(1, 0).to_bits(), 0_f64.to_bits());
    }
}
