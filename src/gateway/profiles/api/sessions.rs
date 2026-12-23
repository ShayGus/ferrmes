//! The saved chats over HTTP: `/api/sessions`. A client can list, make, change, copy and delete them.

use serde::Deserialize;
use serde_json::{Map, Value, json};
use uuid::Uuid;

use super::{options::as_bool, reply::refused};
use crate::gateway::{
    profiles::http::{Halt, Made, Reply, ask, finish, is_a, or_python, tell, text_of},
    python::{NoValue, integer, is_exact, is_true, parse, str_of, strip},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Plain, Truth, Tuple, members},
    },
};

const PLACE: &str = ".request.match_info";
const QUERY: &str = ".request.query";
const NOW: &str = "time:time()";
const LONGEST: &str = "_MAX_SESSION_HEADER_LEN";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::plain("gateway.platforms.api_server:_session_row", &[], |call| {
        let entry: Option<Dataclass> = call.get("entry")?;
        Some(Plain(row(call.get("session")?, entry)?.into()).into())
    }),
    Rule::plain(
        "gateway.platforms.api_server:APIServerAdapter._parse_nonnegative_int",
        &[],
        |call| {
            let Plain(value) = call.get("value")?;
            Some(count(&value, call.get("default")?, call.get("maximum")?).into())
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server:APIServerAdapter._session_db_unavailable",
        &[],
        |_| Some(no_store().into()),
    ),
    Rule::plain(
        "gateway.platforms.api_server:APIServerAdapter._session_response",
        &[],
        |call| {
            let Plain(Value::Object(session)) = call.get("session")? else {
                return None;
            };
            Some(Plain(public(&session)?.into()).into())
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server:APIServerAdapter._session_headers",
        &[],
        |call| {
            let session: Value = call.get("session_id")?;
            Some(headers(&session, &call.get("gateway_session_key")?).into())
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._read_json_body",
        &[],
        |call| {
            Box::pin(async move {
                let items = match read_body(&call).await {
                    Ok(body) => (json!(body), Value::Null),
                    Err(refusal) => (json!({}), refusal),
                };
                Answer::of(&Tuple { items })
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._get_existing_session_or_404",
        &[],
        |call| {
            Box::pin(async move {
                let items = match find(&call).await {
                    Ok(Ok(session)) => (session, Value::Null),
                    Ok(Err(refusal)) => (Value::Null, refusal),
                    Err(error) => return Some(Answer::raises(error)),
                };
                Answer::of(&Tuple { items })
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._conversation_history_for_session",
        &[],
        |call| {
            Box::pin(async move {
                let id: String = call.get("session_id")?;
                Some(match history(&call, &id).await {
                    Ok(history) => history.into(),
                    Err(error) => {
                        let error = text_of(&call, &error).await;
                        tracing::warn!("Failed to load session history for {id}: {error}");
                        json!([]).into()
                    }
                })
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._normalize_session_source",
        &[],
        |call| Box::pin(async move { Some(source(&call.get::<Plain>("value")?.0).into()) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._handle_list_sessions",
        &[QUERY],
        |call| Box::pin(async move { finish(list(&call).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._handle_create_session",
        &[NOW, LONGEST],
        |call| Box::pin(async move { finish(create(&call).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._handle_get_session",
        &[PLACE],
        |call| {
            Box::pin(async move {
                let session = async {
                    let (_, session) = existing(&call).await?;
                    show(&call, &session, 200).await
                };
                finish(session.await)
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._handle_patch_session",
        &[PLACE],
        |call| Box::pin(async move { finish(change(&call).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._handle_delete_session",
        &[PLACE],
        |call| Box::pin(async move { finish(delete(&call).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._handle_fork_session",
        &[PLACE, NOW],
        |call| Box::pin(async move { finish(copy(&call).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._persist_session_runtime_lock",
        &[],
        |call| Box::pin(async move { finish(keep_choice(&call).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._handle_session_model_lock",
        &[PLACE],
        |call| Box::pin(async move { finish(lock_model(&call).await) }),
    ),
];

/// A record of the storage.
#[derive(Deserialize)]
struct Dataclass {
    #[serde(rename = "f")]
    fields: Map<String, Value>,
}

/// The fields of a saved chat that the listener needs. A row of a list has the last use and a preview too.
fn row(session: Dataclass, entry: Option<Dataclass>) -> Option<Map<String, Value>> {
    const FIELDS: [&str; 22] = [
        "source",
        "user_id",
        "model",
        "title",
        "started_at",
        "ended_at",
        "end_reason",
        "message_count",
        "tool_call_count",
        "input_tokens",
        "output_tokens",
        "cache_read_tokens",
        "cache_write_tokens",
        "reasoning_tokens",
        "estimated_cost_usd",
        "actual_cost_usd",
        "api_call_count",
        "parent_session_id",
        "pinned",
        "archived",
        "hidden",
        "system_prompt",
    ];
    let mut session = session.fields;
    let mut row = Map::new();
    for name in FIELDS {
        row.insert(name.to_owned(), session.remove(name)?);
    }
    row.insert("id".to_owned(), session.remove("session_id")?);
    let Plain(config) = serde_json::from_value(session.remove("model_config")?).ok()?;
    row.insert("model_config".to_owned(), config);
    if let Some(Dataclass { fields: mut entry }) = entry {
        row.insert("last_active".to_owned(), entry.remove("last_active")?);
        row.insert("preview".to_owned(), entry.remove("preview")?);
        let first = entry.remove("lineage_root_id")?;
        if !first.is_null() {
            row.insert("_lineage_root_id".to_owned(), first);
        }
    }
    Some(row)
}

/// The fields of a chat in a list of the storage.
fn listed(entry: &Value) -> Option<Map<String, Value>> {
    let entry = Dataclass::deserialize(entry).ok()?;
    let session = Dataclass::deserialize(entry.fields.get("session")?).ok()?;
    row(session, Some(entry))
}

/// A count in an address. A wrong one is the default.
fn count(value: &Value, default: i64, most: i64) -> i64 {
    let count = match value {
        Value::String(text) => integer(text),
        other => other.as_i64(),
    };
    count
        .filter(|count| *count >= 0)
        .map_or(default, |count| count.min(most))
}

fn no_store() -> Value {
    let code = json!({"code": "session_db_unavailable"});
    refused(503, "Session database unavailable", code)
}

/// A chat as a client sees it. The whole prompt and the settings stay here. `None` is a text that only Python can
/// read.
fn public(session: &Map<String, Value>) -> Option<Map<String, Value>> {
    const FIELDS: [&str; 25] = [
        "id",
        "source",
        "user_id",
        "model",
        "title",
        "started_at",
        "ended_at",
        "end_reason",
        "message_count",
        "tool_call_count",
        "input_tokens",
        "output_tokens",
        "cache_read_tokens",
        "cache_write_tokens",
        "reasoning_tokens",
        "estimated_cost_usd",
        "actual_cost_usd",
        "api_call_count",
        "parent_session_id",
        "last_active",
        "preview",
        "_lineage_root_id",
        "pinned",
        "archived",
        "hidden",
    ];
    let mut shown = Map::new();
    for name in FIELDS {
        if let Some(value) = session.get(name) {
            let is_flag = ["pinned", "archived", "hidden"].contains(&name);
            let value = if is_flag {
                is_true(value).into()
            } else {
                value.clone()
            };
            shown.insert(name.to_owned(), value);
        }
    }
    let has = |name| session.get(name).is_some_and(is_true);
    let config = session.get("model_config").unwrap_or_default();
    let helper = |config: &Value| {
        config
            .get("_delegate_from")
            .is_some_and(|from| !from.is_null())
    };
    let is_helper = match config {
        Value::String(text) => match parse(text) {
            Ok(config) => helper(&config),
            Err(NoValue::Broken) => false,
            Err(NoValue::OnlyPython) => return None,
        },
        config => helper(config),
    };
    let mut add = |name: &str, value: bool| shown.insert(name.to_owned(), value.into());
    add("has_system_prompt", has("system_prompt"));
    add("has_model_config", has("model_config"));
    add("is_internal_child", is_helper);
    Some(shown)
}

/// The names of a chat for the client: the id of its newest part, and the name that the client gave it.
pub(super) fn headers(session: &Value, key: &Value) -> Value {
    let mut headers = json!({"X-Hermes-Session-Id": session});
    if is_true(key) {
        headers["X-Hermes-Session-Key"] = key.clone();
    }
    headers
}

/// The program that made a chat, if it is a known one.
fn source(value: &Value) -> &'static str {
    let value = Some(value).filter(|value| is_true(value));
    let value = value.map_or_default(str_of).to_lowercase();
    match strip(&value) {
        "hermes_browser" | "browser" => "hermes_browser",
        "cli" => "cli",
        "telegram" => "telegram",
        "discord" => "discord",
        "slack" => "slack",
        "desktop" => "desktop",
        "dashboard" => "dashboard",
        _ => "api_server",
    }
}

/// The body of the request, which stays in Python. The error is a refusal.
async fn read_body(call: &Call) -> Result<Live<'_>, Value> {
    let body = Live::argument(call, "request");
    let wrong = |text| refused(400, text, json!({}));
    let Ok(body) = body.make("json", json!([]), json!({})).await else {
        return Err(wrong("Invalid JSON in request body"));
    };
    let is_object = json!([body, Object::name("builtins:dict")]);
    let is_object: Result<bool, _> = ask(call, "builtins:isinstance", is_object).await;
    match body.filter(|_| is_object.is_ok_and(|is_object| is_object)) {
        Some(body) => Ok(body),
        None => Err(wrong("Request body must be a JSON object")),
    }
}

/// The body of the request.
pub(super) async fn body(call: &Call) -> Result<Value, Halt> {
    let request = json!([Object::argument("request")]);
    let body = tell::<Tuple<(Value, Value)>>(call, "self", "_read_json_body", request).await;
    match body {
        Ok(Tuple {
            items: (body, Value::Null),
        }) => {
            let is_whole = is_exact(&body) && body.get("$map").is_none();
            or_python(is_whole.then_some(body))
        }
        Ok(Tuple {
            items: (_, refusal),
        }) => Err(Halt::Done(Box::new(refusal.into()))),
        // Rust cannot hold each text that Python can.
        Err(error) if error.is("builtins:RuntimeError") => Err(Halt::ForPython),
        Err(error) => Err(error.into()),
    }
}

/// The storage of the profile in the address.
pub(super) async fn store(call: &Call) -> Result<Option<Live<'_>>, HermesError> {
    let own = Live::argument(call, "self");
    let base = own
        .make("_ensure_store_async", json!([]), json!({}))
        .await?;
    own.make("_store_beside", json!([base]), json!({})).await
}

async fn store_or_refusal(call: &Call) -> Result<Live<'_>, Halt> {
    let refusal = || Halt::Done(Box::new(no_store().into()));
    store(call).await?.ok_or_else(refusal)
}

/// The row of a record that the storage gave.
async fn row_of(call: &Call, record: &Value) -> Result<Value, HermesError> {
    ask(
        call,
        "gateway.platforms.api_server:_session_row",
        json!([record]),
    )
    .await
}

/// The chat with an id, or the refusal.
async fn find(call: &Call) -> Result<Result<Value, Value>, HermesError> {
    let Some(store) = store(call).await? else {
        return Ok(Err(tell(
            call,
            "self",
            "_session_db_unavailable",
            json!([]),
        )
        .await?));
    };
    let id = Object::argument("session_id");
    let session: Value = store
        .call("aio.sessions.get", json!([id]), json!({}))
        .await?;
    if session.is_null() {
        let id: String = call.get("session_id").unwrap_or_default();
        let code = json!({"code": "session_not_found"});
        let text = format!("Session not found: {id}");
        return Ok(Err(refused(404, &text, code)));
    }
    Ok(Ok(row_of(call, &session).await?))
}

/// The id in the address, and its chat.
pub(super) async fn existing(call: &Call) -> Result<(String, Value), Halt> {
    let place: Map<String, Value> = or_python(call.need(PLACE))?;
    let id = or_python(place.get("session_id").and_then(Value::as_str))?;
    let Tuple {
        items: (session, refusal),
    } = tell::<Tuple<(Value, Value)>>(call, "self", "_get_existing_session_or_404", json!([id]))
        .await?;
    if refusal.is_null() {
        Ok((id.to_owned(), session))
    } else {
        Err(Halt::Done(Box::new(refusal.into())))
    }
}

/// The answer with one chat.
async fn show(call: &Call, session: &Value, status: u16) -> Result<Reply, Halt> {
    let shown: Value = tell(call, "self", "_session_response", json!([session])).await?;
    let body = json!({"object": "hermes.session", "session": shown});
    Ok(Reply::new(status, body))
}

/// A list where a method of each item gave the item.
pub(super) fn each(method: &str, items: &Value) -> Value {
    let read = Made::by("operator:methodcaller", [method], json!({}));
    json!(Made::by("builtins:map", json!([read, items]), json!({})))
}

/// The messages of a chat, in the form of `OpenAI`.
async fn history(call: &Call, id: &str) -> Result<Value, HermesError> {
    let Some(store) = store(call).await? else {
        return Ok(json!([]));
    };
    let messages = store
        .make("aio.messages.read_conversation", json!([id]), json!({}))
        .await?;
    let messages = each("as_openai_message", &json!(messages));
    Ok(json!(Made::by("builtins:list", [messages], json!({}))))
}

/// A refusal with a code.
fn refusal(status: u16, text: &str, code: &str) -> Halt {
    Halt::Done(Box::new(
        refused(status, text, json!({"code": code})).into(),
    ))
}

/// What the client wants to see.
struct Search {
    title: Option<String>,
    with_hidden: bool,
    source: Option<String>,
    with_children: bool,
    most: i64,
    start: i64,
}

impl Search {
    fn read(query: &Map<String, Value>) -> Self {
        let get = |name| query.get(name).unwrap_or_default();
        let text = |name| {
            let text = get(name).as_str().unwrap_or_default();
            (!text.is_empty()).then(|| text.to_owned())
        };
        let title = text("title").map(|title| strip(&title).to_owned());
        let title = title.filter(|title| !title.is_empty());
        Self {
            // A list with all hidden chats is not for a client, but it can ask for one by its title.
            with_hidden: title.is_some() && as_bool(get("include_hidden"), false),
            title,
            source: text("source"),
            with_children: as_bool(get("include_children"), false),
            most: count(get("limit"), 50, 200),
            start: count(get("offset"), 0, 1_000_000),
        }
    }

    async fn rows(&self, store: &Live<'_>) -> Result<Vec<Value>, HermesError> {
        let sources = self.source.as_ref().map(|source| Tuple { items: [source] });
        let query = Made::by(
            "gateway.platforms.api_server:SessionQuery",
            json!([]),
            json!({
                "sources": sources,
                "include_children": self.with_children,
                "order": Object::name("gateway.platforms.api_server:SessionOrder.LAST_ACTIVE"),
                "include_pinned": true,
                "search_text": self.title,
                "include_hidden": self.with_hidden,
            }),
        );
        let window = Made::by(
            "gateway.platforms.api_server:SessionWindow",
            json!([]),
            json!({"limit": self.most, "offset": self.start}),
        );
        let entries: Value = store
            .call(
                "aio.sessions.list_sessions",
                json!([query, window]),
                json!({}),
            )
            .await?;
        let mut rows = Vec::new();
        for entry in members(&entries).into_iter().flatten() {
            let Some(row) = listed(entry) else {
                let text = "the storage gave another kind of chat";
                return Err(HermesError::new("builtins:TypeError", text));
            };
            // The storage finds a part of a title too.
            let title = row.get("title").and_then(Value::as_str).unwrap_or_default();
            if self
                .title
                .as_deref()
                .is_none_or(|wish| strip(title) == wish)
            {
                rows.push(row.into());
            }
        }
        Ok(rows)
    }
}

/// A chat with a bot that a cleaner hid by mistake comes back. A chat that a person hid stays hidden.
async fn bring_back(call: &Call, store: &Live<'_>, title: &str) -> Result<bool, HermesError> {
    if title != "Bot Chat" {
        return Ok(false);
    }
    let gate = gate(call).await?;
    let find = store.child("sessions.get_by_title").await?;
    let old: Option<Dataclass> = gate
        .call("to_thread", json!([find, title]), json!({}))
        .await?;
    let Some(Dataclass { fields: old }) = old else {
        return Ok(false);
    };
    if !old.get("archived").is_some_and(is_true) {
        return Ok(false);
    }
    let undo = store.child("sessions.unarchive_recoverable").await?;
    let args = json!([undo, old.get("session_id")]);
    let Truth(is_back) = gate.call("to_thread", args, json!({})).await?;
    Ok(is_back)
}

/// What counts the work in other threads. The listener waits for it before it closes the storage.
pub(super) async fn gate(call: &Call) -> Result<Live<'_>, HermesError> {
    let gate = Live::name(call, "gateway.platforms.api_server_drain:drain_gate");
    let own = json!([Object::argument("self")]);
    let gate = gate.make("", own, json!({})).await?;
    gate.ok_or_else(|| HermesError::new("builtins:RuntimeError", "there is no gate"))
}

async fn list(call: &Call) -> Result<Reply, Halt> {
    let store = store_or_refusal(call).await?;
    let search = Search::read(&or_python(call.need(QUERY))?);
    let mut rows = search.rows(&store).await?;
    if rows.is_empty() {
        let find = "gateway.platforms.api_server:reset_local_title_owner";
        let args = json!([store, search.title, search.with_hidden, search.source]);
        rows = ask(call, find, args).await?;
    }
    if rows.is_empty()
        && let Some(title) = &search.title
        && let Ok(true) = bring_back(call, &store, title).await
        && let Ok(found) = search.rows(&store).await
    {
        rows = found;
    }
    let mut data = Vec::new();
    for row in &rows {
        let row = row.as_object().and_then(public);
        data.push(Value::from(or_python(row)?));
    }
    // A pinned chat is always in the list, so it says nothing about the next page.
    let is_pinned = |row: &&Value| row.get("pinned").is_some_and(is_true);
    let found = rows.len() - rows.iter().filter(is_pinned).count();
    let has_more = i64::try_from(found).unwrap_or(i64::MAX) >= search.most;
    let body = json!({
        "object": "list", "data": data, "limit": search.most, "offset": search.start, "has_more": has_more,
    });
    Ok(Reply::new(200, body))
}

/// The id that the client chose for a new chat, or a new one.
fn new_id(call: &Call, body: &Value) -> Result<String, Halt> {
    let get = |name| body.get(name).filter(|id| is_true(id));
    if let Some(id) = get("id").or_else(|| get("session_id")) {
        return Ok(strip(&str_of(id)).to_owned());
    }
    #[expect(clippy::cast_possible_truncation, reason = "the id has whole seconds")]
    let now = or_python(call.need::<f64>(NOW))? as i64;
    let random = Uuid::new_v4().simple().to_string();
    Ok(format!("api_{now}_{}", &random[..8]))
}

fn has_control(text: &str) -> bool {
    text.contains(['\r', '\n', '\0'])
}

async fn create(call: &Call) -> Result<Reply, Halt> {
    let body = body(call).await?;
    let make = "gateway.platforms.api_server_bot_chat:create_peer_bot_chat";
    let own = Object::argument("self");
    let chat: Value = ask(call, make, json!([own, body])).await?;
    if !chat.is_null() {
        return Err(Halt::Done(Box::new(chat.into())));
    }
    let store = store_or_refusal(call).await?;
    let id = new_id(call, &body)?;
    let is_unsafe = ask::<Truth>(call, "gateway.session:_is_path_unsafe", json!([id])).await?;
    if id.is_empty() || has_control(&id) || is_unsafe.0 {
        return Err(refusal(400, "Invalid session ID", "invalid_session_id"));
    }
    let longest: usize = or_python(call.need(LONGEST))?;
    if id.chars().count() > longest {
        return Err(refusal(400, "Session ID too long", "invalid_session_id"));
    }
    let get = |name| body.get(name).filter(|value| !value.is_null());
    let prompt = get("system_prompt");
    if prompt.is_some_and(|prompt| !prompt.is_string()) {
        let text = "system_prompt must be a string";
        return Err(refusal(400, text, "invalid_system_prompt"));
    }
    let request = chosen(call, &body).await?;
    refuse_lock(call, &request).await?;
    let wish = |name| request.get("requested").and_then(|wish| wish.get(name));
    let wish = |name| wish(name).filter(|wish| is_true(wish));
    let get_or = |name, default: Value| {
        request
            .get(name)
            .filter(|value| is_true(value))
            .cloned()
            .unwrap_or(default)
    };
    let config = (wish("model").is_some() || wish("provider").is_some()).then(|| {
        json!({"browser_model_lock": {
            "provider": wish("provider").cloned().unwrap_or_else(|| "".into()),
            "model": wish("model").cloned().unwrap_or_else(|| "".into()),
            "model_options": get_or("model_options", json!({})),
            "route_source": get_or("route_source", "".into()),
            "confirmed": request.get("require_model_lock").is_some_and(is_true),
            "updated_at": call.need::<f64>(NOW),
        }})
    });
    let named = json!({
        "source": source(body.get("source").unwrap_or_default()),
        "model": wish("model"),
        "model_config": config,
        "system_prompt": prompt,
        "title": get("title").map(str_of),
    });
    let session = store.call::<Value>("aio.sessions.create_exclusive", json!([id]), named);
    match session.await {
        Ok(session) => show(call, &row_of(call, &session).await?, 201).await,
        Err(error) if error.is("persistence.conversation.sessions:SessionExists") => {
            let text = format!("{}: {id}", error.text());
            Err(refusal(409, &text, "session_exists"))
        }
        Err(error) if error.is("persistence.core.errors:RetiredSessionError") => {
            let text = format!("Session was deleted; its id cannot be reused: {id}");
            Err(refusal(409, &text, "session_deleted"))
        }
        Err(error)
            if error.is("persistence.conversation.sessions:TitleConflict")
                || error.is("persistence.conversation.sessions:CanonicalTitleLocked") =>
        {
            Err(refusal(400, &error.text(), "invalid_title"))
        }
        Err(error) => Err(error.into()),
    }
}

/// The model that the client chose in the body.
async fn chosen(call: &Call, body: &Value) -> Result<Value, Halt> {
    let read = "_session_runtime_request_from_body";
    let Plain(request) = tell(call, "self", read, json!([body])).await?;
    Ok(request)
}

/// Ends the request if the client must have a model that it cannot get.
pub(super) async fn refuse_lock(call: &Call, request: &Value) -> Result<(), Halt> {
    let refusal: Value = tell(call, "self", "_runtime_lock_error", json!([request])).await?;
    if refusal.is_null() {
        Ok(())
    } else {
        Err(Halt::Done(Box::new(refusal.into())))
    }
}

async fn change(call: &Call) -> Result<Reply, Halt> {
    const FLAGS: [&str; 4] = ["pinned", "archived", "hidden", "unread"];
    let (id, session) = existing(call).await?;
    let body = body(call).await?;
    let fields = or_python(body.as_object())?;
    let is_known = |name: &str| FLAGS.contains(&name) || name == "title" || name == "end_reason";
    let mut unknown: Vec<_> = fields
        .keys()
        .filter(|name| !is_known(name))
        .cloned()
        .collect();
    unknown.sort();
    if !unknown.is_empty() {
        let text = format!("Unsupported session fields: {}", unknown.join(", "));
        return Err(refusal(400, &text, "unsupported_session_field"));
    }
    for flag in FLAGS {
        if fields.get(flag).is_some_and(|value| !value.is_boolean()) {
            let text = format!("'{flag}' must be a boolean");
            return Err(refusal(400, &text, "invalid_session_field"));
        }
    }
    let store = store_or_refusal(call).await?;
    let set = async |method: &str, args: Value, named: Value| {
        let method = format!("aio.sessions.{method}");
        store.call::<Value>(&method, args, named).await
    };
    if let Some(title) = fields.get("title") {
        let title = Some(title).filter(|title| !title.is_null());
        let title = title.map_or_default(str_of);
        if let Err(error) = set("set_title", json!([id, title]), json!({})).await {
            if is_a(call, &error, Object::name("builtins:ValueError")).await {
                return Err(refusal(400, &text_of(call, &error).await, "invalid_title"));
            }
            return Err(error.into());
        }
    }
    if let Some(flag) = fields.get("archived") {
        let done = store.make("aio.sessions.set_archived", json!([id, flag]), json!({}));
        let done = match done.await? {
            Some(done) => done.child("archived_ids").await?,
            None => None,
        };
        let folder = store.child("scope.profile_dir").await?;
        let tell = Object::name("session_retention:emit_session_deleted");
        let named = json!({"reason": "archive", "primary": id});
        gate(call)
            .await?
            .call::<Value>("to_thread", json!([tell, folder, done]), named)
            .await?;
    }
    // A pinned chat is never hidden, so the pin comes last.
    for (name, method) in [("hidden", "set_hidden"), ("pinned", "set_pinned")] {
        if let Some(flag) = fields.get(name) {
            set(method, json!([id, flag]), json!({})).await?;
        }
    }
    if let Some(Value::Bool(is_unread)) = fields.get("unread") {
        set("set_read", json!([id]), json!({"read": !is_unread})).await?;
    }
    if let Some(reason) = fields.get("end_reason").filter(|reason| is_true(reason)) {
        set("end", json!([id, str_of(reason)]), json!({})).await?;
    }
    let changed = set("get", json!([id]), json!({})).await?;
    let session = if changed.is_null() {
        session
    } else {
        row_of(call, &changed).await?
    };
    show(call, &session, 200).await
}

async fn delete(call: &Call) -> Result<Reply, Halt> {
    let (id, _) = existing(call).await?;
    let store = store_or_refusal(call).await?;
    let home = Live::name(call, "hermes_constants:get_hermes_home");
    let folder = match home.make("", json!([]), json!({})).await {
        Ok(home) => {
            let folder = json!([home, "sessions"]);
            json!(Made::by("pathlib:Path", folder, json!({})))
        }
        Err(error) => {
            let error = error.class_name();
            tracing::debug!("sessions dir unavailable for delete of {id}: {error}");
            Value::Null
        }
    };
    let gate = gate(call).await?;
    let delete = Object::name("gateway.platforms.api_server_store:delete_session");
    let args = json!([delete, store, id, folder]);
    let is_deleted = match gate.call::<Truth>("to_thread", args, json!({})).await {
        Ok(Truth(is_deleted)) => is_deleted,
        Err(error) if error.is("persistence.core.errors:SessionWriteGuarded") => {
            let text = text_of(call, &error).await;
            return Err(refusal(409, &text, "session_active_turn"));
        }
        Err(error) => return Err(error.into()),
    };
    if is_deleted {
        forget_routes(call, &id).await?;
        // Pictures that no other chat has go too.
        let clean = Object::name("gateway.session_ingress_media:collect_unheld_api_images");
        gate.call::<Value>("to_thread", json!([clean, store]), json!({}))
            .await?;
    }
    let body = json!({"object": "hermes.session.deleted", "id": id, "deleted": is_deleted});
    Ok(Reply::new(200, body))
}

/// A chat app must not continue a deleted chat with its next message.
async fn forget_routes(call: &Call, id: &str) -> Result<(), HermesError> {
    let mut gateway = Live::argument(call, "self").child("gateway_runner").await?;
    if gateway.is_none() {
        let app = Live::argument(call, "request.app");
        gateway = app
            .make("get", json!(["gateway_runner"]), json!({}))
            .await?;
    }
    let Some(gateway) = gateway else {
        return Ok(());
    };
    if gateway.child("session_store").await?.is_some() {
        let forget = gateway.child("session_store.remove_by_session_id").await?;
        ask::<Value>(call, "asyncio:to_thread", json!([forget, id])).await?;
    }
    Ok(())
}

/// Copies a chat. The old one ends only after the new one is there.
async fn copy(call: &Call) -> Result<Reply, Halt> {
    let (old, session) = existing(call).await?;
    let body = body(call).await?;
    let store = or_python(store(call).await?)?;
    let id = new_id(call, &body)?;
    if id.is_empty() || has_control(&id) {
        return Err(refusal(400, "Invalid session ID", "invalid_session_id"));
    }
    let sessions = async |method: &str, args: Value| {
        let method = format!("aio.sessions.{method}");
        store.call::<Value>(&method, args, json!({})).await
    };
    if !sessions("get", json!([id])).await?.is_null() {
        let text = format!("Session already exists: {id}");
        return Err(refusal(409, &text, "session_exists"));
    }
    // The mark keeps the copy in the list of chats.
    let kind = Object::name("gateway.platforms.api_server:SessionLineageKind.BRANCH");
    let new = Made::by(
        "gateway.platforms.api_server:NewSession",
        json!([]),
        json!({
            "session_id": id, "source": "api_server", "model": session.get("model"),
            "system_prompt": session.get("system_prompt"), "parent_session_id": old, "lineage_kind": kind,
        }),
    );
    sessions("create", json!([new])).await?;
    sessions("end", json!([old, "branched"])).await?;
    let messages = store
        .make("aio.messages.read_transcript", json!([old]), json!({}))
        .await?;
    let read = Object::name("gateway.platforms.api_server:NewMessage.from_live");
    let messages = json!([read, each("as_wire_row", &json!(messages))]);
    let messages = Made::by("builtins:map", messages, json!({}));
    let messages = Made::by("builtins:list", [messages], json!({}));
    let how = Object::name("gateway.platforms.api_server:ReplaceMode.DESTRUCTIVE");
    let save = "aio.messages.replace_transcript";
    store
        .call::<Value>(save, json!([id, messages, how]), json!({}))
        .await?;
    let title = if let Some(title) = body.get("title").filter(|title| !title.is_null()) {
        str_of(title)
    } else {
        let base = session.get("title").filter(|title| is_true(title));
        let base = base.map_or_else(|| "fork".to_owned(), str_of);
        let next = sessions("next_title_in_lineage", json!([base])).await;
        next.map_or_else(|_| format!("{base} fork"), |next| str_of(&next))
    };
    if let Err(error) = sessions("set_title", json!([id, title])).await {
        if is_a(call, &error, Object::name("builtins:ValueError")).await {
            return Err(refusal(400, &text_of(call, &error).await, "invalid_title"));
        }
        return Err(error.into());
    }
    let new = sessions("get", json!([id])).await?;
    let new = if new.is_null() {
        json!({"id": id, "parent_session_id": old})
    } else {
        row_of(call, &new).await?
    };
    show(call, &new, 201).await
}

/// Saves the model that a chat must keep. A choice that the chat has already is not saved again.
async fn keep_choice(call: &Call) -> Result<bool, Halt> {
    let id: String = or_python(call.get("session_id"))?;
    let Plain(request) = or_python(call.get("runtime_request"))?;
    let get = |name| request.get(name).filter(|value| is_true(value));
    if get("persisted_lock").is_some() || get("require_model_lock").is_none() {
        return Ok(true);
    }
    let ids = json!([get("requested")]);
    let Tuple {
        items: (model, provider),
    } = tell::<Tuple<(String, String)>>(call, "self", "_requested_ids", ids).await?;
    if model.is_empty() && provider.is_empty() {
        return Ok(false);
    }
    let own = Live::argument(call, "self");
    let base = own.make("_ensure_store", json!([]), json!({})).await?;
    let store = own.make("_store_beside", json!([base]), json!({})).await?;
    let Some(store) = store else {
        return Ok(false);
    };
    let filled = |text: &String| (!text.is_empty()).then(|| text.clone());
    let choice = Made::by(
        "gateway.platforms.api_server:RuntimeLock",
        json!([]),
        json!({
            "model": filled(&model), "provider": filled(&provider),
            "model_options": Plain(get("model_options").cloned().unwrap_or_else(|| json!({}))),
            "route_source": get("route_source").cloned().unwrap_or_else(|| "".into()),
            "confirmed": true,
        }),
    );
    let saved = store.call::<Value>("sessions.set_runtime_lock", json!([id, choice]), json!({}));
    if let Err(error) = saved.await {
        let error = error.class_name();
        tracing::warn!("[Api_Server] failed to persist session runtime lock for {id}: {error}");
        return Ok(false);
    }
    Ok(true)
}

/// Saves the choice in another thread, because the storage can be busy.
pub(super) async fn keep(call: &Call, id: &str, request: &Value) -> Result<(), Halt> {
    let save = Object::argument("self._persist_session_runtime_lock");
    let args = json!([save, id, Plain(request.clone())]);
    let is_saved = gate(call)
        .await?
        .call::<bool>("to_thread", args, json!({}))
        .await?;
    if is_saved {
        return Ok(());
    }
    let text = "Could not persist the requested session model lock";
    Err(refusal(500, text, "model_lock_persistence_failed"))
}

async fn lock_model(call: &Call) -> Result<Reply, Halt> {
    let (id, _) = existing(call).await?;
    let body = body(call).await?;
    let mut request = chosen(call, &body).await?;
    request["require_model_lock"] = true.into();
    refuse_lock(call, &request).await?;
    keep(call, &id, &request).await?;
    let find = |part: &str, name: &str| {
        let value = request.get(part).and_then(|part| part.get(name));
        value.filter(|value| is_true(value)).cloned()
    };
    let field = |name| {
        let value = find("route", name).or_else(|| find("requested", name));
        value.unwrap_or_else(|| "".into())
    };
    let source = request.get("route_source").filter(|source| is_true(source));
    let source = source.cloned().unwrap_or_else(|| "raw_request".into());
    let named = json!({
        "runtime": {"provider": field("provider"), "model": field("model"), "route_source": source},
        "requested_runtime": request.get("requested"),
        "route_source": source,
        "model_lock": "accepted",
    });
    let own = Object::argument("self");
    let runtime: Value = call
        .python(&own, "_sanitize_runtime_metadata", json!([]), named)
        .await?;
    let body = json!({"object": "hermes.session.model_lock", "session_id": id, "runtime": runtime});
    Ok(Reply::new(200, body))
}
