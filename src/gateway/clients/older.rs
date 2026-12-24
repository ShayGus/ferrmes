//! The requests that the gateway does not have, such as the pet or the wake word. The older server still does them, but
//! only for a client that may use everything, and only in the profile of that client.

use std::path::Path;

use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::gateway::{
    busy::{NONE, made},
    commands::step::{Step, is_a},
    python::{is_true, str_of, strip},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        macros::{flow, for_python, plain},
        values::{Set, Tuple},
    },
};

const HOME: &str = "tui_gateway.ws_legacy_fallback:_connection_profile_home";
const ALLOWED: &str = "tui_gateway.ws_legacy_fallback:_SESSION_FALLBACK_ALLOWED";
/// The older server cannot use this profile.
const NOT_THERE: &[&str] = &["builtins:OSError", "builtins:ValueError"];

pub(super) const RULES: &[Rule] = &[
    flow!(
        "tui_gateway.ws_legacy_fallback:legacy_fallback_allowed",
        &[
            ":_PROCESS_GLOBAL",
            ":_SESSION_NAMESPACES",
            ":_SESSION_FALLBACK_ALLOWED"
        ],
        |call, method: String| async { may_use(call, &method).await }
    ),
    flow!(
        "tui_gateway.ws_legacy_fallback:connection_profile_home",
        |call| async { Live::name(call, HOME).make("get", NONE).await }
    ),
    flow!(
        "tui_gateway.ws_legacy_fallback:_foreign_profile_home",
        |call, profile_id: Value| async {
            let server = Live::argument(call, "server");
            foreign_home(&server, &profile_id).await
        }
    ),
    plain!(
        "tui_gateway.ws_legacy_fallback:_unavailable",
        &[],
        |call, req: Map<String, Value>| json!({
            "jsonrpc": "2.0", "id": req.get("id"),
            "error": {
                "code": 4064, "message": "profile unavailable", "data": {"reason": "profile_unavailable"},
            },
        })
    ),
    flow!(
        "tui_gateway.ws_legacy_fallback:_explicit_profile_request",
        |call, req: Map<String, Value>| async {
            let request = Live::argument(call, "req");
            named_profile(&request, &req).await
        }
    ),
    flow!(
        "tui_gateway.ws_legacy_fallback:_ticket_profile_request",
        |call, req: Map<String, Value>, home: String| async {
            let request = Live::argument(call, "req");
            in_its_profile(&request, &req, &home).await
        }
    ),
    flow!(
        "tui_gateway.ws_legacy_fallback:_own_profile_read",
        |call, req: Map<String, Value>, home: String| async {
            read_own(&Live::argument(call, "req"), &req, &home).await
        }
    ),
    Rule::flow(
        "tui_gateway.ws_legacy_fallback:dispatch_legacy",
        &[],
        |call| {
            Box::pin(async move {
                let method = call.get::<Map<String, Value>>("req")?.remove("method");
                let result = dispatch(&call, method.unwrap_or_default()).await;
                Some(match result {
                    Ok(answer) => Answer::from(json!(answer)),
                    Err(error) => Answer::raises(error),
                })
            })
        },
    )
    .in_step(),
];

/// A name of this module. A test of Hermes can replace it.
fn own<'a>(any: &Live<'a>, name: &str) -> Live<'a> {
    any.other(&format!("tui_gateway.ws_legacy_fallback:{name}"))
}

async fn may_use(call: &Call, method: &str) -> Step<bool> {
    let needs = (
        call.need::<Set<String>>(":_PROCESS_GLOBAL"),
        call.need::<Set<String>>(":_SESSION_FALLBACK_ALLOWED"),
        call.need::<Tuple<Vec<String>>>(":_SESSION_NAMESPACES"),
    );
    let (Some(globals), Some(kept), Some(starts)) = needs else {
        return Err(for_python());
    };
    let is_of_a_chat = starts.items.iter().any(|start| method.starts_with(start));
    let has = |all: &Set<String>| all.items.iter().any(|name| name == method);
    if has(&globals) || (is_of_a_chat && !has(&kept)) {
        return Ok(false);
    }
    let all = Live::name(call, "gateway.runtime_bootstrap:_PURPOSE_CAPABILITIES");
    let needed: Set<Value> = all.call("get", ["interactive"]).await?;
    let given = Live::argument(call, "actor");
    let given: Set<Value> = match given.child("capabilities").await? {
        Some(given) => {
            given
                .function("builtins:frozenset", [given.clone()])
                .await?
        }
        None => return Ok(needed.items.is_empty()),
    };
    Ok(needed.items.iter().all(|name| given.items.contains(name)))
}

/// Both paths are the same place.
async fn is_same(any: &Live<'_>, one: impl Serialize, other: impl Serialize) -> Step<bool> {
    let same = made("operator:eq", &(resolved(one), resolved(other)));
    any.function("builtins:bool", [same]).await
}

/// `Path(path).resolve()` as an argument.
fn resolved(path: impl Serialize) -> Value {
    made("pathlib:Path.resolve", &[made("pathlib:Path", &[path])])
}

/// The home of the profile of a client, if it is not the profile of this program.
async fn foreign_home(server: &Live<'_>, profile: &Value) -> Step<Option<String>> {
    let home = if is_true(profile) {
        str_of(profile)
    } else {
        String::new()
    };
    if !Path::new(&home).is_absolute() {
        return Ok(None);
    }
    let path = server.other("pathlib:Path").part_of("", [home]).await?;
    if !path.call("is_dir", NONE).await? {
        let error = path.call::<String>("__str__", NONE).await?;
        return Err(HermesError::new("builtins:FileNotFoundError", error));
    }
    let main: Value = server.call("_launch_home", NONE).await?;
    if is_same(server, &path, main).await? {
        return Ok(None);
    }
    path.call("__str__", NONE).await.map(Some)
}

/// A request with the home in which it runs, or an answer for the client and no home.
type Placed = Tuple<(Value, Option<String>)>;

fn placed(request: impl Serialize, home: Option<String>) -> Placed {
    let items = (json!(request), home);
    Tuple { items }
}

async fn unavailable(request: &Live<'_>) -> Step<Value> {
    own(request, "_unavailable").call("", [request]).await
}

/// The home of a profile of the older server. `None` is the profile of this program.
async fn home_of<'a>(request: &Live<'a>, name: impl Serialize) -> Step<Step<Option<Live<'a>>>> {
    let server = request.given("server");
    match server.make("_profile_home", [name]).await {
        Err(error) if is_a(request, &error, NOT_THERE).await? => Ok(Err(error)),
        Err(error) => Err(error),
        home => Ok(home),
    }
}

/// The parameters of a request.
fn params(request: &Map<String, Value>) -> Map<String, Value> {
    match request.get("params") {
        Some(Value::Object(params)) => params.clone(),
        _ => Map::new(),
    }
}

async fn named_profile(request: &Live<'_>, content: &Map<String, Value>) -> Step<Option<Placed>> {
    let name = params(content)
        .get("profile")
        .filter(|name| is_true(name))
        .map(str_of);
    let name = name.unwrap_or_default();
    let name = strip(&name);
    if name.is_empty() {
        return Ok(None);
    }
    let Ok(home) = home_of(request, name).await? else {
        return Ok(Some(placed(unavailable(request).await?, None)));
    };
    let home = match home {
        Some(home) if home.is_true().await? => home.call("__str__", NONE).await?,
        _ => String::new(),
    };
    Ok(Some(placed(request, Some(home))))
}

/// The name of the profile of this home, if that name leads to this home again.
async fn own_name(request: &Live<'_>, home: &str, named: Option<Value>) -> Step<Option<Value>> {
    let name = if let Some(name) = named {
        name
    } else {
        let name = request.other("hermes_constants:profile_name_for_home");
        name.call("", [home]).await?
    };
    if !is_true(&name) {
        return Ok(None);
    }
    let Ok(Some(found)) = home_of(request, &name).await? else {
        return Ok(None);
    };
    Ok(is_same(request, found, home).await?.then_some(name))
}

/// The request with this profile as a parameter.
fn with_profile(content: &Map<String, Value>, name: Value) -> Value {
    let mut params = params(content);
    params.insert("profile".to_owned(), name);
    let mut content = content.clone();
    content.insert("params".to_owned(), params.into());
    content.into()
}

/// Puts the profile of the client in a request. The request can name another one.
async fn in_its_profile(
    request: &Live<'_>,
    content: &Map<String, Value>,
    home: &str,
) -> Step<Placed> {
    let server = request.given("server");
    let refused = unavailable(request).await?;
    let explicit = own(request, "_explicit_profile_request");
    if let Some(explicit) = explicit.make("", (server, request)).await? {
        let home = explicit.value(1).await?;
        return Ok(placed(explicit.item(0).await?, home));
    }
    let contracts = request.other("tui_gateway.contracts.registry:METHODS");
    let method = content.get("method");
    let takes_profile = match contracts.make("get", [method]).await? {
        Some(contract) => {
            contract
                .call("params.model_fields.__contains__", ["profile"])
                .await?
        }
        None => false,
    };
    if !takes_profile {
        return Ok(placed(request, Some(home.to_owned())));
    }
    Ok(match own_name(request, home, None).await? {
        Some(name) => placed(with_profile(content, name), Some(home.to_owned())),
        None => placed(refused, None),
    })
}

fn not_available(content: &Map<String, Value>) -> Value {
    json!({
        "jsonrpc": "2.0", "id": content.get("id"),
        "error": {"code": 4064, "message": "profile unavailable"},
    })
}

/// A request that reads the list of the chats, for a client of another profile. It must never get the chats of the
/// profile of this program.
async fn read_own(request: &Live<'_>, content: &Map<String, Value>, home: &str) -> Step<Value> {
    let params = params(content);
    let named = params.get("profile").filter(|name| is_true(name)).cloned();
    let Some(name) = own_name(request, home, named).await? else {
        return Ok(not_available(content));
    };
    if content
        .get("method")
        .is_none_or(|method| method != "session.active_list")
    {
        return Ok(with_profile(content, name));
    }
    let server = request.given("server");
    let read = async {
        let chats = server.part_of("_sessions.items", NONE).await?;
        let chats = server.other("builtins:list").part_of("", [chats]).await?;
        chats.items().await
    };
    let chats = server.hold("_sessions_lock", read).await?;
    let current = params
        .get("current_session_id")
        .filter(|id| is_true(id))
        .map(str_of);
    let current = current.unwrap_or_default();
    let mut rows = Vec::new();
    for row in chats {
        let id: Value = row.value(0).await?;
        let chat = row.part_of("__getitem__", [1]).await?;
        let is_over: Value = chat.call("get", ["_finalized"]).await?;
        if is_true(&is_over) {
            continue;
        }
        let place: Value = chat.call("get", ["profile_home"]).await?;
        let place = if is_true(&place) {
            place
        } else {
            server.call("_launch_home", NONE).await?
        };
        if is_same(&server, place, home).await? {
            rows.push(
                server
                    .call::<Value>("_session_live_item", (id, chat, &current))
                    .await?,
            );
        }
    }
    Ok(json!({"jsonrpc": "2.0", "id": content.get("id"), "result": {"sessions": rows}}))
}

async fn dispatch(call: &Call, method: Value) -> Step<Option<Live<'_>>> {
    let server = Live::argument(call, "server");
    let mut request = Live::argument(call, "req");
    let profile = server
        .given("actor")
        .known_field::<Value>("profile_id")
        .await?;
    let find = own(&server, "_foreign_profile_home");
    let home: Option<String> = match find.call("", (&server, profile)).await {
        Err(error) if is_a(&server, &error, &["builtins:OSError"]).await? => {
            let content = call.get("req").unwrap_or_default();
            let keep = server.other("builtins:dict");
            return keep.make("", [not_available(&content)]).await;
        }
        home => home?,
    };
    let kept: Set<Value> = server.other(ALLOWED).field("").await?;
    let is_kept = kept.items.contains(&method);
    let mut place = None;
    match &home {
        Some(home) if is_kept => {
            let read = own(&server, "_own_profile_read");
            request = read.part_of("", (&server, &request, home)).await?;
            for end in ["result", "error"] {
                if request.call("__contains__", [end]).await? {
                    return Ok(Some(request));
                }
            }
        }
        Some(home) => {
            let read = own(&server, "_ticket_profile_request");
            let found = read.part_of("", (&server, &request, home)).await?;
            request = found.part_of("__getitem__", [0]).await?;
            let Some(home) = found.value::<Option<String>>(1).await? else {
                return Ok(Some(request));
            };
            // An empty home is the one of this program. The older server must use it then, and not the one of the
            // client.
            place = Some(Some(home).filter(|home| !home.is_empty()));
        }
        None if !is_kept => {
            let read = own(&server, "_explicit_profile_request");
            if let Some(found) = read.make("", (&server, &request)).await? {
                request = found.part_of("__getitem__", [0]).await?;
                let Some(home) = found.value::<Option<String>>(1).await? else {
                    return Ok(Some(request));
                };
                place = Some(home).filter(|home| !home.is_empty()).map(Some);
            }
        }
        None => {}
    }
    let current = server.other(HOME);
    let token = current.part_of("set", [&home]).await?;
    let work = async {
        server
            .make("dispatch", (&request, server.given("transport")))
            .await
    };
    let result = match place {
        Some(place) => {
            let chat = json!({"profile_home": place});
            server
                .within("_session_profile_runtime_scope", [chat], work)
                .await
        }
        None => work.await,
    };
    current.call::<()>("reset", [token]).await?;
    result
}
