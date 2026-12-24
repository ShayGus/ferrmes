//! The connected apps of the account, such as Gmail. The page `/connectors` of a terminal shows and changes them. A
//! chat has its own cards for the same, and the owner of the chats answers those.

use serde_json::{Map, Value, json};

use super::{
    super::step::{Step, except, is_a, new, read},
    Request,
};
use crate::gateway::rules::{
    HermesError, Rule,
    live::Live,
    values::{Items, Plain, Tuple, is_true},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "tui_gateway.connector_payload:connector_ui_payload",
        |call| {
            let Plain(value) = call.get("value")?;
            let any = Live::name(&call, "agent.redact:redact_sensitive_text");
            hidden(&any, value).await
        }
    ),
    function!("tui_gateway.connector_refusals:auth_refusal", |call| {
        let error: HermesError = call.get("exc")?;
        let (code, reason, text) = no_access(&error);
        // Python compares the reason with the words of an enumeration, and a word of it is the same as its text.
        Ok(json!(Tuple {
            items: (code, reason, text)
        }))
    }),
    Rule::plain(
        "tui_gateway.methods_connectors:_connector_rpc_error",
        &[],
        |call| {
            let (id, code, reason): (Value, Value, Value) =
                (call.get("rid")?, call.get("code")?, call.get("reason")?);
            let text: Value = call.get("message")?;
            Some(refusal(&id, &code, &reason, &text).into())
        },
    ),
    Rule::plain(
        "tui_gateway.methods_connectors:_connector_auth_error",
        &[],
        |call| {
            let (code, reason, text) = no_access(&call.get("exc")?);
            Some(
                refusal(
                    &call.get("rid")?,
                    &code.into(),
                    &reason.into(),
                    &text.into(),
                )
                .into(),
            )
        },
    ),
    function!(
        "tui_gateway.methods_connectors:_account_gate_closed",
        |call| {
            let any = Live::name(&call, "tools.connectors:connectors_available");
            closed(&any, &call.get("rid")?).await
        }
    ),
    function!(
        "tui_gateway.methods_connectors:_account_identity_error",
        |call| {
            let any = Live::name(&call, "tools.connectors:ensure_guest_identity");
            guest(&any, &call.get("rid")?).await
        }
    ),
    function!(
        "tui_gateway.methods_connectors:_connection_update",
        |call| {
            let change: Option<Map<String, Value>> = call.get("change")?;
            let operation = Live::argument(&call, "operation");
            update(
                &operation,
                change.unwrap_or_default(),
                call.get("snapshot")?,
            )
            .await
        }
    ),
    function!("tui_gateway.methods_connectors:_session_owner", |call| {
        let owner = Live::argument(&call, "owner");
        owner_chat(&owner, &call.get("rid")?).await
    }),
    function!("tui_gateway.methods_connectors:_operation_params", |call| {
        let any = Live::argument(&call, "params");
        let model =
            any.other("tui_gateway.contracts.connectors_operation:ConnectionOperationParams");
        let ask = any.other("tui_gateway.server:_connector_params");
        ask.call::<Value>("", (call.get::<Value>("rid")?, &any, model))
            .await
    }),
    function!("tui_gateway.methods_connectors:_connector_params", |call| {
        let (any, model) = (
            Live::argument(&call, "params"),
            Live::argument(&call, "model"),
        );
        with_chat(&any, &model, &call.get("rid")?).await
    }),
    function!("tui_gateway.methods_connectors:_.connectors.list", |call| {
        let request = of_account(&call)?;
        list(&request).await
    }),
    function!(
        "tui_gateway.methods_connectors:_.connectors.connect",
        |call| {
            let request = of_account(&call)?;
            connect(&request).await
        }
    ),
    function!(
        "tui_gateway.methods_connectors:_.connectors.operation.status",
        |call| {
            let request = of_account(&call)?;
            with_operation(&request, Answer::View).await
        }
    ),
    function!(
        "tui_gateway.methods_connectors:_.connectors.operation.wake",
        |call| {
            let request = of_account(&call)?;
            with_operation(&request, Answer::Wake).await
        }
    ),
    function!(
        "tui_gateway.methods_connectors:_.connection.respond",
        |call| {
            let request = of_account(&call)?;
            respond(request).await
        }
    ),
    function!(
        "tui_gateway.methods_connectors_account:_.connectors.accounts",
        |call| {
            let any = Live::argument(&call, "request");
            accounts(&any, &call.get("rid")?).await
        }
    ),
    function!(
        "tui_gateway.methods_connectors_account:_.connectors.accounts.rename",
        |call| {
            let any = Live::argument(&call, "request");
            rename(&any, &call.get("rid")?).await
        }
    ),
    function!(
        "tui_gateway.methods_connectors_account:_.connectors.accounts.remove",
        |call| {
            let any = Live::argument(&call, "request");
            remove(&any, &call.get("rid")?).await
        }
    ),
];

/// The code, the reason and the text of an answer that says no.
type No = (i64, &'static str, &'static str);

const BAD_REQUEST: No = (4000, "INVALID_PARAMS", "Connector parameters are invalid.");
const BAD_ANSWER: No = (4002, "INVALID_ANSWER", "Connection answer is invalid.");
const FAILED: No = (
    5034,
    "CONNECTOR_REQUEST_FAILED",
    "Connector request failed. Try again explicitly.",
);
const NO_ACCOUNTS: No = (
    5034,
    "ACCOUNTS_UNAVAILABLE",
    "Connector accounts are unavailable.",
);
const NO_ACCOUNT: No = (4041, "CONNECTION_NOT_FOUND", "Connector account not found.");

/// The page of the apps, also in a terminal.
const PAGE: &str = "tools.connectors.managed:DESKTOP_PAGE";

fn refusal(id: &Value, code: &Value, reason: &Value, text: &Value) -> Value {
    json!({
        "jsonrpc": "2.0", "id": id, "error": {"code": code, "message": text, "data": {"reason": reason}},
    })
}

fn no(id: &Value, (code, reason, text): No) -> Value {
    refusal(id, &code.into(), &reason.into(), &text.into())
}

/// Why the website does not let this account manage the apps.
fn no_access(error: &HermesError) -> No {
    let code = error.field("code").as_str().unwrap_or_default();
    if matches!(code, "no_access" | "ORG_ACCESS_DENIED") {
        let text = "This account cannot manage connectors for this organization.";
        return (4030, "ORG_ACCESS_DENIED", text);
    }
    if *error.field("status") == 401
        || matches!(code, "invalid_token" | "INVALID_TOKEN" | "NO_TOKEN")
    {
        return (4032, "NEEDS_NOUS_AUTH", "Sign in to use connectors.");
    }
    (
        4030,
        "FORBIDDEN_SCOPE",
        "Connector access is not permitted for this account.",
    )
}

/// Whether the name of a field says that its value is secret.
struct Secrets(Map<String, Value>);

/// Hides keys and passwords in what a terminal shows, but not the link that the person must open.
async fn hidden(any: &Live<'_>, value: Value) -> Step<Value> {
    let (mut names, mut texts) = (Map::new(), Vec::new());
    collect(&value, &mut names, &mut texts);
    let find = any.other("agent.redact:_key_has_secret_keyword");
    let all: Vec<_> = names.keys().cloned().collect();
    let found = new("builtins:map", (find, &all), json!({}));
    let found: Vec<Value> = any.function("builtins:list", [found]).await?;
    let names = Secrets(all.into_iter().zip(found).collect());
    let hide = new(
        "functools:partial",
        [any],
        json!({"force": true, "redact_url_credentials": true}),
    );
    let clean = new("builtins:map", (hide, texts), json!({}));
    let mut clean: std::vec::IntoIter<Value> = any
        .function::<Vec<_>>("builtins:list", [clean])
        .await?
        .into_iter();
    Ok(json!(Plain(replaced(value, &names, &mut clean))))
}

/// All names of fields, and all texts in the order in which [`replaced`] needs them.
fn collect(value: &Value, names: &mut Map<String, Value>, texts: &mut Vec<String>) {
    match value {
        Value::Object(fields) => {
            for (name, value) in fields {
                names.insert(name.clone(), Value::Null);
                collect(value, names, texts);
            }
        }
        Value::Array(items) => items.iter().for_each(|item| collect(item, names, texts)),
        Value::String(text) => texts.push(text.clone()),
        _ => {}
    }
}

fn replaced(value: Value, names: &Secrets, clean: &mut impl Iterator<Item = Value>) -> Value {
    const SECRET: [&str; 5] = [
        "authorization",
        "proxy-authorization",
        "cookie",
        "set-cookie",
        "credentials",
    ];
    match value {
        Value::Object(fields) => {
            let fields = fields.into_iter().map(|(name, value)| {
                let is_secret = names.0.get(&name).is_some_and(is_true)
                    || SECRET.contains(&name.to_lowercase().as_str());
                let keep = (name == "connect_url" && value.is_string()).then(|| value.clone());
                let is_yes_or_no = value.is_boolean();
                // This also takes the texts of the value from the list, when nothing shows them.
                let clean = replaced(value, names, clean);
                let value = match keep {
                    _ if is_secret && !is_yes_or_no => "[REDACTED]".into(),
                    Some(link) => link,
                    None => clean,
                };
                (name, value)
            });
            Value::Object(fields.collect())
        }
        Value::Array(items) => items
            .into_iter()
            .map(|item| replaced(item, names, clean))
            .collect(),
        Value::String(_) => clean.next().unwrap_or_default(),
        value => value,
    }
}

/// The request, if it is about the account. Only the older server of a terminal has requests about its own chats here.
fn of_account(call: &crate::gateway::rules::Call) -> Option<Request<'_>> {
    let request = Request::of(call)?;
    let is_chat = request.get("owner")["type"] == "session";
    (!is_chat).then_some(request)
}

/// The chat of a request, or the error if this client does not have it.
async fn owner_chat(owner: &Live<'_>, id: &Value) -> Step<Value> {
    let server = |name: &str| owner.other(&format!("tui_gateway.server:{name}"));
    let chat: Value = owner.field("session_id").await?;
    let found = server("_current_session_steer_authority")
        .part_of("", [chat])
        .await?;
    let found = found.item(1).await?;
    let first = server("_connector_rpc_origin").make("get", ()).await?;
    let session = match (found, first) {
        (Some(session), first) => {
            let ended: Value = session.call("get", ["_finalized"]).await?;
            let home: Value = session.call("get", ["profile_home"]).await?;
            let is_same = match first {
                Some(first) => {
                    let own = first.item(0).await?;
                    let is_own = match own {
                        Some(own) => own.same(&session).await?,
                        None => false,
                    };
                    is_own && first.value::<Value>(1).await? == home
                }
                None => true,
            };
            (!is_true(&ended) && is_same).then_some(session)
        }
        (None, _) => None,
    };
    let Some(session) = session else {
        let error = (
            4001,
            "NOT_OWNER",
            "session not found or not owned by this transport",
        );
        return Ok(json!(Tuple {
            items: (Value::Null, no(id, error))
        }));
    };
    let is_elsewhere: Value = server("_session_uses_compute_host")
        .call("", [&session])
        .await?;
    let error = is_true(&is_elsewhere).then(|| {
        let text = "Connectors must be managed on the session's compute host.";
        no(id, (5033, "UNSUPPORTED_RUNTIME", text))
    });
    let session = error.is_none().then_some(session);
    Ok(json!(Tuple {
        items: (session, error)
    }))
}

/// The checked request, its chat if it is about one, and the error.
async fn with_chat(params: &Live<'_>, model: &Live<'_>, id: &Value) -> Step<Value> {
    let server = |name: &str| params.other(&format!("tui_gateway.server:{name}"));
    let checked = server("_parse_params")
        .part_of("", (id, params, model))
        .await?;
    let error: Value = checked.value(1).await?;
    let request = checked.item(0).await?;
    let request = match request {
        Some(request) if !is_true(&error) => request,
        _ => {
            return Ok(json!(Tuple {
                items: (Value::Null, Value::Null, error)
            }));
        }
    };
    if request.field::<Value>("owner.type").await? == "account" {
        return Ok(json!(Tuple {
            items: (request, Value::Null, Value::Null)
        }));
    }
    let owner = request.part("owner").await?;
    let found = server("_session_owner").part_of("", (id, owner)).await?;
    let items = (
        request,
        found.item(0).await?,
        found.value::<Value>(1).await?,
    );
    Ok(json!(Tuple { items }))
}

/// It is `tui_gateway.methods_connectors:_parse_params` of Hermes: checks the request.
async fn checked<'a>(request: &Request<'a>, class: &str) -> Step<Option<Live<'a>>> {
    let model = request.any.other(&format!("tui_gateway.contracts.{class}"));
    let params = Plain(request.params.clone().into());
    match model.part_of("model_validate", [params]).await {
        Ok(request) => Ok(Some(request)),
        Err(error) if is_a(&request.any, &error, &["pydantic:ValidationError"]).await? => Ok(None),
        Err(error) => Err(error),
    }
}

/// Nothing, or the answer that there are no apps for this person.
async fn closed(any: &Live<'_>, id: &Value) -> Step<Value> {
    let is_open: Value = any
        .function("tools.connectors:connectors_available", ())
        .await?;
    if is_true(&is_open) {
        return Ok(Value::Null);
    }
    Ok(no(
        id,
        (
            4031,
            "CONNECTORS_UNAVAILABLE",
            "Connectors are not available.",
        ),
    ))
}

/// A person without an account gets one as a guest. Nothing, or why that fails.
async fn guest(any: &Live<'_>, id: &Value) -> Step<Value> {
    let error: Value = any
        .function("tools.connectors:ensure_guest_identity", ())
        .await?;
    if is_true(&error) {
        return Ok(refusal(id, &FAILED.0.into(), &FAILED.1.into(), &error));
    }
    Ok(Value::Null)
}

/// The scope of the profile that the page asks for.
fn within<'b>(
    request: &'b Live<'_>,
    scope: &'b Live<'_>,
    work: impl Future<Output = Step<Value>> + 'b,
) -> impl Future<Output = Step<Value>> + 'b {
    scope.within("", [request], work)
}

async fn gate(request: &Request<'_>, name: &str) -> Step<Option<Value>> {
    request.server(name).call("", [&request.id]).await
}

/// It is `tui_gateway.methods_connectors:_connector_rpc` of Hermes.
async fn list(request: &Request<'_>) -> Step<Value> {
    let Some(checked) = checked(request, "connectors:ConnectorsListParams").await? else {
        return Ok(no(&request.id, BAD_REQUEST));
    };
    let scope = request.server("_account_scope");
    let work = async {
        if gate(request, "_account_gate_closed").await?.is_some() {
            return Ok(request.ok(json!({"available": false, "connectors": []})));
        }
        all(request).await
    };
    within(&checked, &scope, work).await
}

/// Whether the person has a login. The login itself stays in Python.
async fn has_login(any: &Live<'_>) -> Step<bool> {
    let login = any
        .other("tools.managed_tool_gateway:read_nous_access_token")
        .make("", ())
        .await?;
    match login {
        Some(login) => login.is_true().await,
        None => Ok(false),
    }
}

/// It is `tui_gateway.methods_connectors:_account_connector_list` of Hermes.
async fn all(request: &Request<'_>) -> Step<Value> {
    let any = &request.any;
    let rows = if has_login(any).await? {
        let client = any.other("tools.connectors.managed:managed_client");
        let client = client
            .part_of_named("", (), json!({"creates_guest": false}))
            .await?;
        client.part_of("list_connectors", ()).await?
    } else {
        any.other("builtins:list").part_of("", ()).await?
    };
    let seen = "hermes_cli.free_tier_offer:note_connected_apps_seen";
    any.other(seen).make("", [&rows]).await?;
    Ok(request.ok(json!({"available": true, "connectors": shown_rows(any, &rows).await?})))
}

/// It is `tui_gateway.methods_connectors:_connector_rows` of Hermes.
async fn shown_rows(any: &Live<'_>, rows: &Live<'_>) -> Step<Value> {
    let check = any.other("tools.connectors.gateway.wire:ConnectorListItem.model_validate");
    let rows = new("builtins:map", (check, rows), json!({}));
    let named = json!({"mode": "json", "by_alias": false});
    let show = new("operator:methodcaller", ["model_dump"], named);
    let rows = new("builtins:map", (show, rows), json!({}));
    let rows = new("builtins:list", [rows], json!({}));
    show_clean(any, rows).await
}

async fn show_clean(any: &Live<'_>, value: impl serde::Serialize) -> Step<Value> {
    let Plain(shown) = any
        .function(
            "tui_gateway.connector_payload:connector_ui_payload",
            [value],
        )
        .await?;
    Ok(json!(Plain(shown)))
}

/// It is `tui_gateway.methods_connectors:_operation_view` of Hermes: how far the login at an app is.
async fn view(operation: &Live<'_>) -> Step<Value> {
    let Plain(state) = operation.call("snapshot", ()).await?;
    show_clean(operation, Plain(with_end(state))).await
}

/// It is `tui_gateway.methods_connectors:_snapshot_view` of Hermes.
fn with_end(mut state: Value) -> Value {
    state["settled"] = (!state["settled_at"].is_null()).into();
    state
}

/// Connects an app, or connects it again.
async fn connect(request: &Request<'_>) -> Step<Value> {
    let Some(checked) = checked(request, "connectors:ConnectorsConnectParams").await? else {
        return Ok(no(&request.id, BAD_REQUEST));
    };
    let scope = request.server("_account_scope");
    let work = async {
        for name in ["_account_gate_closed", "_account_identity_error"] {
            if let Some(error) = gate(request, name).await? {
                return Ok(error);
            }
        }
        match open(request, &checked).await {
            Err(error) if is_a(&checked, &error, &["builtins:ValueError"]).await? => {
                Ok(no(&request.id, BAD_REQUEST))
            }
            result => result,
        }
    };
    within(&checked, &scope, work).await
}

/// It is `tui_gateway.methods_connectors:_account_connector_connect` of Hermes.
async fn open(request: &Request<'_>, checked: &Live<'_>) -> Step<Value> {
    type Fields = Tuple<(Vec<String>, Value, Value, Value)>;
    let fields = ["connectors", "reconnect", "alias", "connection_id"];
    let Tuple {
        items: (apps, again, alias, account),
    }: Fields = read(checked, &fields).await?;
    let page = checked.other(PAGE);
    let named = json!({
        "action": if is_true(&again) { "reconnect" } else { "connect" }, "profile_home": home(checked).await?,
        "alias": alias, "repair_id": account, "initiator": page,
    });
    let start = checked.other("tools.connectors.account:find_or_start_operation");
    let start = start.part_of_named("", [&apps], named).await?;
    let operation = start.part("operation").await?;
    if !start.field::<bool>("started").await? {
        for app in &apps {
            let state = operation
                .part_of("target", [app])
                .await?
                .part("state")
                .await?;
            let state: String = state.field("value").await?;
            if matches!(state.as_str(), "failed" | "expired") {
                return try_again(request, &operation, &apps).await;
            }
        }
        return Ok(request.ok(view(&operation).await?));
    }
    let wait = checked.other("tools.connectors.account:wait_for_prepare");
    let is_ready: Value = wait.call("", [&start]).await?;
    if is_true(&is_ready)
        && start
            .field::<Option<Value>>("failed")
            .await?
            .is_some_and(|error| is_true(&error))
    {
        return Ok(no(&request.id, FAILED));
    }
    Ok(request.ok(view(&operation).await?))
}

/// It is `tui_gateway.methods_connectors:_reissue` of Hermes: makes a new link for an app.
async fn try_again(request: &Request<'_>, operation: &Live<'_>, apps: &[String]) -> Step<Value> {
    let again = operation.other("tools.connectors.run:reissue");
    let named = json!({"initiator": operation.other(PAGE)});
    let reason: Value = again.call_named("", (operation, apps), named).await?;
    let texts = operation.other("tui_gateway.connector_refusals:REISSUE_REFUSALS");
    let refused: Option<Tuple<(Value, Value, Value)>> = texts.call("get", [reason]).await?;
    match refused {
        Some(Tuple {
            items: (code, reason, text),
        }) => Ok(refusal(&request.id, &code, &reason, &text)),
        None => Ok(request.ok(view(operation).await?)),
    }
}

/// It is `tui_gateway.methods_connectors:_account_home` of Hermes: the folder of another profile.
async fn home(checked: &Live<'_>) -> Step<Value> {
    let profile: Value = checked.field("profile").await?;
    let home = checked
        .other("tui_gateway.server:_profile_home")
        .make("", [profile])
        .await?;
    match home {
        Some(home) => home.function("builtins:str", [&home]).await,
        None => Ok(Value::Null),
    }
}

/// What to do with a login at an app that is not finished.
enum Answer<'a> {
    View,
    Wake,
    /// The person answered a question of the card.
    Give(Live<'a>),
}

async fn with_operation(request: &Request<'_>, answer: Answer<'_>) -> Step<Value> {
    let class = "connectors_operation:ConnectionOperationParams";
    let Some(checked) = checked(request, class).await? else {
        return Ok(no(&request.id, BAD_REQUEST));
    };
    operate(request, &checked, answer).await
}

async fn operate(request: &Request<'_>, checked: &Live<'_>, answer: Answer<'_>) -> Step<Value> {
    let scope = request.server("_account_scope");
    let work = async {
        // It is `tui_gateway.methods_connectors:_operation_for_request` of Hermes.
        if let Some(closed) = gate(request, "_account_gate_closed").await? {
            return Ok(closed);
        }
        let id: Value = checked.field("op_id").await?;
        let find = checked.other("tools.connectors.live:get_by_op_id");
        let named = json!({"profile_home": home(checked).await?});
        let Some(operation) = find.make_named("", [id], named).await? else {
            let none = (
                4004,
                "UNKNOWN_OPERATION",
                "No open operation with that op_id.",
            );
            return Ok(no(&request.id, none));
        };
        match answer {
            Answer::View => Ok(request.ok(view(&operation).await?)),
            Answer::Wake => {
                operation.call::<Value>("wake.set", ()).await?;
                Ok(request.ok(json!({"status": "ok"})))
            }
            Answer::Give(answer) => give(request, &operation, &answer).await,
        }
    };
    within(checked, &scope, work).await
}

/// It is `tui_gateway.methods_connectors:_apply_connection_answer` of Hermes.
async fn give(request: &Request<'_>, operation: &Live<'_>, answer: &Live<'_>) -> Step<Value> {
    // The answer can hold a key of the person, so its text stays in Python.
    let text = answer
        .part_of_named("model_dump_json", (), json!({"exclude_none": true}))
        .await?;
    let give = operation.other("tools.connectors.run:respond");
    match give.call::<Value>("", (operation, text)).await {
        Ok(is_done) => Ok(request.ok(json!({"status": "ok", "settled": is_done}))),
        Err(error)
            if is_a(
                operation,
                &error,
                &["tools.connectors.operation:IllegalTransition"],
            )
            .await? =>
        {
            Ok(no(&request.id, BAD_ANSWER))
        }
        Err(error) => Err(error),
    }
}

async fn respond(mut request: Request<'_>) -> Step<Value> {
    let answer = Plain(request.params.shift_remove("result").unwrap_or_default());
    let class = "connectors_operation:ConnectionOperationParams";
    let Some(checked) = checked(&request, class).await? else {
        return Ok(no(&request.id, BAD_REQUEST));
    };
    let model = "tui_gateway.contracts.connectors_operation:ConnectionAnswer";
    let answer = match checked
        .other(model)
        .part_of("model_validate", [answer])
        .await
    {
        Ok(answer) => answer,
        Err(error) if is_a(&checked, &error, &["pydantic:ValidationError"]).await? => {
            return Ok(no(&request.id, BAD_ANSWER));
        }
        Err(error) => return Err(error),
    };
    operate(&request, &checked, Answer::Give(answer)).await
}

/// Tells the terminals that a login at an app went on.
async fn update(operation: &Live<'_>, change: Map<String, Value>, state: Plain) -> Step<Value> {
    let Plain(state) = state;
    let mut state = with_end(state);
    if let Value::Object(state) = &mut state {
        state.extend(change);
    }
    let key: String = operation.field("session_key").await?;
    if key.starts_with("account:") {
        for app in state["targets"]
            .as_array_mut()
            .into_iter()
            .flatten()
            .filter_map(Value::as_object_mut)
        {
            // All terminals get this, and the link is only for the one that asked.
            app.retain(|name, _| name != "connect_url" && name != "connection_id");
        }
        state["owner"] = json!({"type": "account"});
        let shown = show_clean(operation, Plain(state)).await?;
        let tell = operation.other("tui_gateway.server:_broadcast_global_event");
        return tell.call("", ("connection.update", shown)).await;
    }
    let server = operation.other("tui_gateway.server:_sessions");
    let lock = operation.other("tui_gateway.server:_sessions_lock");
    let chat = lock.hold("", async {
        // A gateway keeps its chats in another place, so this list is most often empty.
        let count = server.length().await?;
        if count == 0 {
            return Ok(None);
        }
        let ids: Vec<String> = operation.function("builtins:list", [&server]).await?;
        let mine: Value = operation.field("profile_key").await?;
        let normal = operation.other("hermes_constants:get_process_hermes_home");
        for id in ids {
            let chat = server.part_of("get", [&id]).await?;
            if chat.call::<Value>("get", ["session_key"]).await? != *key {
                continue;
            }
            let home: Value = chat.call("get", ["profile_home"]).await?;
            let home = if is_true(&home) {
                home
            } else {
                json!(normal.part_of("", ()).await?)
            };
            let home: Value = operation
                .function("hermes_constants:hermes_home_key", [home])
                .await?;
            if home == mine {
                return Ok(Some(id));
            }
        }
        Ok(None)
    });
    let Some(chat) = chat.await? else {
        return Ok(Value::Null);
    };
    state["owner"] = json!({"type": "session", "session_id": chat});
    let shown = show_clean(operation, Plain(state)).await?;
    let tell = operation.other("tui_gateway.server:_emit");
    tell.call("", ("connection.update", chat, shown)).await
}

/// It is `tui_gateway.methods_connectors_account:_account_row` of Hermes.
fn account(account: &Value) -> Step<Value> {
    let get = |name: &str| {
        account
            .get(name)
            .cloned()
            .ok_or_else(|| HermesError::new("builtins:KeyError", name))
    };
    Ok(json!({
        "connection_id": get("connectionId")?, "connector": get("connector")?, "status": get("status")?,
        "status_reason": account["statusReason"], "label": get("label")?, "alias": account["alias"],
        "active": get("active")?, "disabled": is_true(&account["disabled"]), "created_at": get("createdAt")?,
        "updated_at": get("updatedAt")?,
    }))
}

fn client<'a>(any: &Live<'a>) -> Live<'a> {
    any.other("tools.connectors.portal.client:PortalConnectorClient")
}

/// The answer with this model. Python checks its fields.
async fn answer(any: &Live<'_>, id: &Value, model: &str, fields: Value) -> Step<Value> {
    let model = any.other(&format!("tui_gateway.contracts.connectors:{model}"));
    let answer = model.part_of_named("", (), fields).await?;
    let answer: Value = answer
        .call_named("model_dump", (), json!({"mode": "json"}))
        .await?;
    Ok(json!({"jsonrpc": "2.0", "id": id, "result": answer}))
}

/// The accounts of the person at the apps.
async fn accounts(request: &Live<'_>, id: &Value) -> Step<Value> {
    let Items(all): Items<Plain> = if has_login(request).await? {
        client(request)
            .part_of("", ())
            .await?
            .call("list_accounts", ())
            .await?
    } else {
        Items(Vec::new())
    };
    let app: Value = request.field("connector").await?;
    let mut rows = Vec::new();
    for Plain(row) in &all {
        if app.is_null() || row["connector"] == app {
            rows.push(account(row)?);
        }
    }
    answer(
        request,
        id,
        "ConnectorAccountsResult",
        json!({"accounts": Plain(rows.into())}),
    )
    .await
}

const OTHER_ERROR: &str = "tools.connectors.gateway.errors:ToolGatewayError";
const NOT_THERE: &str = "tools.connectors.gateway.errors:GatewayUnavailable";
const NO_LOGIN: &str = "tools.connectors.gateway.errors:GatewayAuthError";

/// The answer for an error that both changes of an account can have. Python answers the other errors.
async fn refused(
    any: &Live<'_>,
    error: HermesError,
    bad: impl Fn(&HermesError) -> Option<No>,
) -> Step<No> {
    if is_a(any, &error, &[NOT_THERE]).await? {
        let is_unknown = *error.field("code") == "connection_not_found";
        return Ok(if is_unknown { NO_ACCOUNT } else { NO_ACCOUNTS });
    }
    let is_known =
        is_a(any, &error, &[OTHER_ERROR]).await? && !is_a(any, &error, &[NO_LOGIN]).await?;
    if !is_known || *error.field("code") == "org_required" {
        return Err(error);
    }
    Ok(bad(&error).unwrap_or(NO_ACCOUNTS))
}

async fn rename(request: &Live<'_>, id: &Value) -> Step<Value> {
    const SAME_NAME: &str = "tools.connectors.gateway.errors:IdempotencyConflict";

    let work = async {
        let names: Tuple<(Value, Value)> = read(request, &["connection_id", "alias"]).await?;
        client(request)
            .part_of("", ())
            .await?
            .call("rename_account", names)
            .await
    };
    let row = match except(work.await)? {
        Ok(Plain(row)) => account(&row)?,
        Err(error) if is_a(request, &error, &[SAME_NAME]).await? => {
            return Ok(no(id, (4090, "ALIAS_TAKEN", "That name is already used.")));
        }
        Err(error) => {
            let bad = |error: &HermesError| {
                let is_bad = *error.field("status") == 400;
                is_bad.then_some((4000, "INVALID_PARAMS", "That name is invalid."))
            };
            return Ok(no(id, refused(request, error, bad).await?));
        }
    };
    answer(request, id, "ConnectorAccountRow", row).await
}

async fn remove(request: &Live<'_>, id: &Value) -> Step<Value> {
    let work = async {
        let account: Value = request.field("connection_id").await?;
        client(request)
            .part_of("", ())
            .await?
            .call("delete_account", [account])
            .await
    };
    let gone = match except(work.await)? {
        Ok(Plain(gone)) => gone,
        Err(error) => {
            let bad = |error: &HermesError| {
                let is_bad = *error.field("code") == "invalid_connection_id";
                is_bad.then_some((4000, "INVALID_PARAMS", "Connection id is invalid."))
            };
            return Ok(no(id, refused(request, error, bad).await?));
        }
    };
    let get = |name: &str| {
        gone.get(name)
            .cloned()
            .ok_or_else(|| HermesError::new("builtins:KeyError", name))
    };
    let fields = json!({
        "connection_id": get("connectionId")?, "connector": get("connector")?, "status": get("status")?,
    });
    answer(request, id, "ConnectorAccountsRemoveResult", fields).await
}
