//! The requests that the older server answers: their form, the thread that does a slow one, and the profile of each.

use serde_json::{Map, Value, json};

use super::own;
use crate::gateway::{
    busy::{NONE, made},
    commands::step::{Step, except, is_a},
    python::{is_true, repr, str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner, plain},
        values::{Set, Tuple},
    },
};

const WRAPPER: &str = "tui_gateway.server:_profile_scoped.<locals>.wrapper";
const RUN: &str = "tui_gateway.rpc_dispatch:dispatch.<locals>.run";
const DONE: &str = "tui_gateway.rpc_dispatch:dispatch.<locals>.<lambda>";
const ENDS: &str = "backend is retiring; reconnect to continue";
const RETIREMENT: &str = "hermes_cli.backend_retirement:retirement";

pub(super) const RULES: &[Rule] = &[
    plain!(
        "tui_gateway.server:_normalize_request",
        &[],
        |call, req: Value| normal(&req)
    ),
    flow!(
        "tui_gateway.server:_current_session_steer_authority",
        |call, session_id: Value| async {
            let any = Live::argument(call, "session_id");
            let nobody = Tuple {
                items: (Value::Null, Value::Null),
            };
            let Some(client) = own(&any, "current_transport").make("", NONE).await? else {
                return Ok(nobody);
            };
            if !is_true(&session_id) {
                return Ok(nobody);
            }
            let expected = own(&any, "_current_runtime_session_record");
            let expected = expected.make("get", NONE).await?;
            let find = async {
                let Some(chat) = own(&any, "_sessions").make("get", [&any]).await? else {
                    return Ok(nobody);
                };
                if let Some(expected) = &expected
                    && !chat.same(expected).await?
                {
                    return Ok(nobody);
                }
                // A chat can have more than one client, and each of them may do it.
                let is_in = own(&any, "_session_transport_contains");
                if !is_in.part_of("", (&chat, &client)).await?.is_true().await? {
                    return Ok(nobody);
                }
                Ok(Tuple {
                    items: (json!(client), json!(chat)),
                })
            };
            own(&any, "_sessions_lock").hold("", find).await
        }
    ),
    flow!("tui_gateway.server:_profile_scoped", |call| async {
        let handler = Live::argument(call, "handler");
        handler
            .callback(WRAPPER, json!({"handler": handler}), &["rid", "params"])
            .await
    }),
    inner!(WRAPPER, |call, params: Value| async {
        let handler = Live::argument(call, "handler");
        let home = profile_of(&handler, &params).await?;
        let work = async {
            let args = (handler.given("rid"), handler.given("params"));
            handler.make("", args).await
        };
        own(&handler, "_session_profile_runtime_scope")
            .within("", [json!({"profile_home": home})], work)
            .await
    }),
    flow!(
        "tui_gateway.rpc_dispatch:_capture_undo_origin",
        |call| async {
            let params = Live::argument(call, "params");
            let id: Value = params.call("get", ["session_id"]).await?;
            let chat = if id.is_string() {
                own(&params, "_sessions").make("get", [id]).await?
            } else {
                None
            };
            let mut origin = (json!(chat), Value::Null, false);
            if let Some(chat) = &chat
                && chat.is_true().await?
            {
                origin.1 = chat.call("get", ("history_version", 0)).await?;
                origin.2 = is_true(&chat.call("get", ["running"]).await?);
            }
            own(&params, "_undo_origin")
                .call::<Value>("set", [Tuple { items: origin }])
                .await
                .map(drop)
        }
    ),
    flow!("tui_gateway.rpc_dispatch:handle_request", |call| async {
        let request = Live::argument(call, "req");
        let scope = request.other(RETIREMENT);
        let scope = scope.open("work", NONE, json!({})).await?;
        let work = async {
            if scope.object()?.is_true().await? {
                return own(&request, "_handle_admitted_request")
                    .make("", [&request])
                    .await;
            }
            retires(&request).await
        };
        let answer = work.await;
        scope.leave(answer).await
    }),
    flow!(
        "tui_gateway.rpc_dispatch:_handle_admitted_request",
        |call| async { handle(&Live::argument(call, "req")).await }
    ),
    flow!("tui_gateway.rpc_dispatch:dispatch", |call| async {
        let request = Live::argument(call, "req");
        let client = match request.given_or_none("transport") {
            Some(client) if client.is_true().await? => client,
            _ => own(&request, "_stdio_transport"),
        };
        let token = own(&request, "bind_transport").make("", [&client]).await?;
        let answer = dispatch(&request, &client).await;
        own(&request, "reset_transport")
            .call::<()>("", [token])
            .await?;
        answer
    }),
    inner!(RUN, |call| async {
        let request = Live::argument(call, "req");
        let work = own(&request, "_handle_admitted_request");
        let answer = match except(work.make("", [&request]).await)? {
            Ok(answer) => answer,
            Err(error) => {
                let id: Value = request.call("get", ["id"]).await?;
                let method = request.given("method");
                let form = "pool RPC handler failed for method=%r id=%r";
                let named = json!({"exc_info": error});
                own(&request, "logger")
                    .call_named::<()>("error", (form, method, &id), named)
                    .await?;
                let text = format!("handler error: {}", error.text());
                refuse(&request, id, -32000, text).await?
            }
        };
        if let Some(answer) = answer {
            request
                .given("client")
                .call::<Value>("write", [answer])
                .await?;
        }
        Ok(())
    }),
    inner!(DONE, |call| async {
        Live::name(call, RETIREMENT)
            .call::<Value>("release", NONE)
            .await
            .map(drop)
    }),
];

/// The id, the method and the parameters of a request, or the error for the client.
fn normal(request: &Value) -> Value {
    let refuse = |id: &Value, code: i64, text: &str| json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": text}});
    let Value::Object(request) = request else {
        return refuse(&Value::Null, -32600, "invalid request: expected an object");
    };
    let id = request.get("id").unwrap_or(&Value::Null);
    let method = request
        .get("method")
        .filter(|name| name.is_string() && is_true(name));
    let Some(method) = method else {
        return refuse(
            id,
            -32600,
            "invalid request: method must be a non-empty string",
        );
    };
    let params = match request.get("params") {
        None | Some(Value::Null) => json!({}),
        Some(params) if params.is_object() => params.clone(),
        Some(_) => return refuse(id, -32602, "invalid params: expected an object"),
    };
    json!(Tuple {
        items: (id, method, params)
    })
}

async fn refuse<'a>(
    any: &Live<'a>,
    id: Value,
    code: impl serde::Serialize,
    text: impl serde::Serialize,
) -> Step<Option<Live<'a>>> {
    own(any, "_err").make("", (id, code, text)).await
}

/// The gateway ends soon and takes no new work.
async fn retires<'a>(request: &Live<'a>) -> Step<Option<Live<'a>>> {
    let id = request.call("get", ["id"]).await?;
    refuse(request, id, 5035, ENDS).await
}

/// The folder of the profile that a request names, else the one of its chat, else the one of its client.
async fn profile_of(any: &Live<'_>, params: &Value) -> Step<Option<Value>> {
    let named = &params["profile"];
    if is_true(named) && !strip(&str_of(named)).is_empty() {
        let home = own(any, "_profile_home").make("", [named]).await?;
        return match home {
            Some(home) if home.is_true().await? => {
                any.function("builtins:str", [home]).await.map(Some)
            }
            _ => Ok(None),
        };
    }
    let id = &params["session_id"];
    let id = if is_true(id) {
        str_of(id)
    } else {
        String::new()
    };
    let home: Value = match own(any, "_sessions").make("get", [id]).await? {
        Some(chat) if chat.is_one_of(&["builtins:dict"]).await? => {
            chat.call("get", ["profile_home"]).await?
        }
        _ => {
            any.other("tui_gateway.ws_legacy_fallback:connection_profile_home")
                .call("", NONE)
                .await?
        }
    };
    Ok(Some(home).filter(is_true))
}

/// The parts of a request, or the answer for a wrong one.
enum Request<'a> {
    Good {
        id: Value,
        method: String,
        params: Live<'a>,
    },
    Refused(Live<'a>),
}

async fn read<'a>(request: &Live<'a>) -> Step<Request<'a>> {
    let parts = own(request, "_normalize_request")
        .part_of("", [request])
        .await?;
    if parts.is_one_of(&["builtins:dict"]).await? {
        return Ok(Request::Refused(parts));
    }
    let params = parts.part_of("__getitem__", [2]).await?;
    Ok(Request::Good {
        id: parts.value(0).await?,
        method: parts.value(1).await?,
        params,
    })
}

/// Checks a request, gives it to the function for its method, and checks the answer.
async fn handle<'a>(request: &Live<'a>) -> Step<Option<Live<'a>>> {
    let (id, method, mut params) = match read(request).await? {
        Request::Good { id, method, params } => (id, method, params),
        Request::Refused(answer) => return Ok(Some(answer)),
    };
    let contracts = own(request, "_contracts");
    let work = match own(request, "_methods").make("get", [&method]).await? {
        Some(work) if work.is_true().await? => work,
        _ => {
            let text: Value = contracts.call("unknown_method_message", [&method]).await?;
            return refuse(request, id, -32601, text).await;
        }
    };
    let contract = contracts.make("METHODS.get", [&method]).await?;
    if let Some(contract) = &contract {
        let checked = contracts
            .part_of("validate_params", (contract, &params))
            .await?;
        let problem: Value = checked.value(1).await?;
        if !problem.is_null() {
            return refuse(request, id, 4000, problem).await;
        }
        params = checked.part_of("__getitem__", [0]).await?;
    }
    let current = own(request, "_current_rpc_method");
    let token = current.make("set", [&method]).await?;
    let answer = match work.make("", (&id, &params)).await {
        Ok(answer) => Ok(answer),
        Err(error) => explain(request, id, error).await,
    };
    current.call::<()>("reset", [token]).await?;
    let answer = answer?;
    if let (Some(contract), Some(answer)) = (contract, &answer)
        && answer.is_one_of(&["builtins:dict"]).await?
        && let Some(result) = answer.make("get", ["result"]).await?
        && result.is_one_of(&["builtins:dict"]).await?
    {
        contracts
            .call::<Value>("check_params_accepted", (&contract, params))
            .await?;
        contracts
            .call::<Value>("check_result", (contract, result))
            .await?;
    }
    Ok(answer)
}

/// The answer for an error that has words for the client. All others go on.
async fn explain<'a>(any: &Live<'a>, id: Value, error: HermesError) -> Step<Option<Live<'a>>> {
    let no_settings = "hermes_cli.config_backend:ConfigBackendUnavailable";
    if is_a(any, &error, &["tui_gateway.server:ProfileUnavailableError"]).await? {
        return refuse(any, id, 4064, error.text()).await;
    }
    if is_a(any, &error, &["tui_gateway.server:SessionNotOwned"]).await? {
        // Another program has the chat now, and nothing was written.
        return own(any, "_session_not_owned_err")
            .make("", (id, error))
            .await;
    }
    if is_a(any, &error, &[no_settings]).await? {
        return refuse(any, id, 4064, str_of(error.field("code"))).await;
    }
    if is_a(
        any,
        &error,
        &["hermes_cli.config_backend:ConfigIgnoredError"],
    )
    .await?
    {
        return refuse(any, id, 4001, error.text()).await;
    }
    Err(error)
}

/// Does a request here, or gives a slow one to another thread, which writes the answer itself.
async fn dispatch<'a>(request: &Live<'a>, client: &Live<'a>) -> Step<Option<Live<'a>>> {
    let asks = "tui_gateway.server_requests";
    let is_answer = request.other(&format!("{asks}:is_response_frame"));
    if is_answer.part_of("", [request]).await?.is_true().await? {
        let take = request.other(&format!("{asks}:resolve_response"));
        let is_known = take.part_of("", (request, client)).await?.is_true().await?;
        let relay = own(request, "_relay_compute_host_response");
        if !is_known && !relay.part_of("", [request]).await?.is_true().await? {
            let id: Value = request.call("get", ["id"]).await?;
            tracing::debug!(
                "dropping response for unknown server request id={}",
                repr(&id)
            );
        }
        return Ok(None);
    }
    let (method, params) = match read(request).await? {
        Request::Good { method, params, .. } => (method, params),
        Request::Refused(answer) => return Ok(Some(answer)),
    };
    let slow: Set<Value> = own(request, "_LONG_HANDLERS").field("").await?;
    if !slow.items.iter().any(|name| name == method.as_str()) {
        return own(request, "handle_request").make("", [request]).await;
    }
    let retirement = request.other(RETIREMENT);
    // The request counts as work from now on, although no thread has it yet.
    if !retirement.part_of("acquire", NONE).await?.is_true().await? {
        return retires(request).await;
    }
    let work = match start(request, client, &method, &params).await {
        Ok(work) => work,
        Err(error) => {
            retirement.call::<Value>("release", NONE).await?;
            return Err(error);
        }
    };
    // This runs also when the request is taken back before a thread had it.
    let done = request.callback(DONE, json!({}), &["_"]).await?;
    work.call::<Value>("add_done_callback", [done]).await?;
    Ok(None)
}

async fn start<'a>(
    request: &Live<'a>,
    client: &Live<'a>,
    method: &str,
    params: &Live<'a>,
) -> Step<Live<'a>> {
    // The thread must see the client of this request.
    let context = own(request, "contextvars.copy_context");
    let context = context.part_of("", NONE).await?;
    if method == "session.undo" {
        let keep = own(request, "_capture_undo_origin");
        context.call::<Value>("run", (keep, params)).await?;
    }
    let known: Map<String, Value> = params.field("").await?;
    let owner = known.get("owner").and_then(|owner| owner.get("type"));
    if has(request, "_CONNECTOR_RPC_METHODS", method).await?
        && owner.is_some_and(|kind| kind == "session")
    {
        let keep = own(request, "_capture_connector_rpc_owner");
        context.call::<Value>("run", (keep, params)).await?;
    }
    let known = json!({"req": request, "client": client, "method": method});
    let run = request.callback(RUN, known, &[]).await?;
    let pool = if has(request, "_TREE_RPC_METHODS", method).await? {
        "_tree_pool"
    } else {
        "_pool"
    };
    let run = made("functools:partial", &(context.part("run").await?, run));
    own(request, pool).part_of("submit", [run]).await
}

async fn has(any: &Live<'_>, methods: &str, method: &str) -> Step<bool> {
    let methods = own(any, methods);
    methods.call("__contains__", [method]).await
}
