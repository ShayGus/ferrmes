//! The questions of the gateway to a client, such as a choice for the person or a look at the page that the Desktop app
//! shows. The gateway sends a request with an id, and the answer of the client has the same id. A question ends with the
//! first answer, at its time limit, or when the turn ends. A client that connects again gets the questions that are
//! still open.

use serde_json::{Map, Value, json};

use crate::gateway::{
    busy::{NONE, fields, made},
    commands::step::Step,
    python::{is_true, repr, str_of},
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::{flow, inner, plain},
    },
    turn::tools::set_all,
};

const HOME: &str = "tui_gateway.server_requests";
const SETTLE: &str = "tui_gateway.server_requests:send_async.<locals>.settle";
const NOTHING: &str = "tui_gateway.server_requests:send_async.<locals>.nothing";
/// What a question needs for its message.
const PARTS: &[&str] = &["id", "method", "sid", "params"];

pub(super) const RULES: &[Rule] = &[
    flow!(
        "tui_gateway.server_requests:ServerRequest.__init__",
        |call, method: String, qids: Value| async {
            let ask = Live::argument(call, "self");
            let is_kept = own(&ask, "can_replay_request");
            let is_kept: Value = is_kept.call("", (&method, ask.given("params"))).await?;
            let new = made("uuid:uuid4", &NONE);
            let mut id: String = ask.function("builtins:getattr", (new, "hex")).await?;
            id.truncate(12);
            let parts = if is_true(&qids) {
                made("builtins:list", &[&qids])
            } else {
                Value::Null
            };
            let rows = [
                ("id", json!(format!("srq-{id}"))),
                ("sid", json!(ask.given("sid"))),
                ("method", json!(method)),
                ("params", made("builtins:dict", &[ask.given("params")])),
                ("replayable", is_kept),
                ("event", made("threading:Event", &NONE)),
                ("result", Value::Null),
                ("error", Value::Null),
                ("answered", json!(false)),
                ("created_at", made("time:time", &NONE)),
                // The parts of a question with more than one part, and the answers that are already final.
                ("qids", parts),
                ("locked", json!({})),
                ("on_result", json!(ask.given_or_none("on_result"))),
                // The clients that do not show this chat, so they cannot answer.
                ("declined", made("builtins:set", &NONE)),
                // The only client that can answer.
                ("transport", Value::Null),
                // The question has an id but is not sent yet. An end in this moment leaves its reason here.
                ("writing", json!(false)),
                ("withdrawn", Value::Null),
            ];
            set_all(&ask, &rows).await
        }
    ),
    plain!(
        "tui_gateway.server_requests:ServerRequest.frame",
        PARTS,
        |call| {
            let (id, method) = (call.need::<Value>("id")?, call.need::<Value>("method")?);
            json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params_of(call)?})
        }
    ),
    plain!(
        "tui_gateway.server_requests:ServerRequest.snapshot",
        &["id", "method", "sid", "params", "locked"],
        |call| {
            let mut params = params_of(call)?;
            let locked: Map<String, Value> = call.need("locked")?;
            if !locked.is_empty() {
                params.insert("answers".to_owned(), locked.into());
            }
            let (id, method) = (call.need::<Value>("id")?, call.need::<Value>("method")?);
            json!({"id": id, "method": method, "params": params})
        }
    ),
    plain!(
        "tui_gateway.server_requests:can_replay_request",
        &[],
        |call, method: String, params: Map<String, Value>| {
            // The script for a page with a password goes to one client, one time. The same is true for a request to the
            // computer of the person.
            let is_secret = method == "preview.act"
                && params.get("action").and_then(Value::as_str) == Some("vault");
            !is_secret && !method.starts_with("device.")
        }
    ),
    flow!("tui_gateway.server_requests:bind_sinks", |call| async {
        let write = Live::argument(call, "write_json");
        let home = super::module(&write, HOME).await?;
        let mut rows = vec![
            ("_write", json!(write)),
            ("_emit", json!(write.given("emit"))),
            ("_answerable", json!(write.given("answerable"))),
        ];
        if let Some(clients) = write.given_or_none("clients") {
            rows.push(("_clients", json!(clients)));
        }
        set_all(&home, &rows).await
    }),
    flow!(
        "tui_gateway.server_requests:advertise",
        |call, server_requests: Value| async {
            let client = Live::argument(call, "transport");
            note(&client, is_true(&server_requests)).await
        }
    ),
    flow!("tui_gateway.server_requests:forget", |call| async {
        note(&Live::argument(call, "transport"), false).await
    }),
    flow!(
        "tui_gateway.server_requests:answers_requests",
        |call| async {
            let client = Live::argument(call, "transport");
            let known = own(&client, "_answering_clients");
            let find = known.call::<bool>("__contains__", [&client]);
            own(&client, "_lock").hold("", find).await
        }
    ),
    flow!(
        "tui_gateway.server_requests:_unanswerable",
        |call, method: Value| async {
            let sid = Live::argument(call, "sid");
            if own(&sid, "_answerable")
                .call::<Value>("", [&sid])
                .await
                .map(|is| is_true(&is))?
            {
                return Ok(false);
            }
            let (method, sid) = (str_of(&method), str_of(&sid.field("").await?));
            tracing::info!(
                "server request {method} for {sid} not sent: the attached client predates server→client requests \
                 (update the Hermes app)"
            );
            Ok(true)
        }
    ),
    flow!(
        "tui_gateway.server_requests:_emit_cancel",
        |call, reason: Value| async {
            let ask = Live::argument(call, "req");
            let (sid, id, method): (Value, Value, Value) =
                fields(&ask, &["sid", "id", "method"]).await?;
            let why = json!({"id": id, "method": method, "reason": reason});
            let known = ("request.cancel", sid, why);
            own(&ask, "_emit").call::<Value>("", known).await.map(drop)
        }
    ),
    flow!("tui_gateway.server_requests:_register", |call| async {
        register(&Live::argument(call, "req")).await
    }),
    flow!(
        "tui_gateway.server_requests:send",
        |call, method: Value, qids: Value| async {
            let sid = Live::argument(call, "sid");
            let client = sid.given_or_none("transport");
            if client.is_none() {
                let is_silent = own(&sid, "_unanswerable");
                if is_true(&is_silent.call("", (&method, &sid)).await?) {
                    return Ok(None);
                }
            }
            let known = (&method, &sid);
            let ask = new(&sid, known, json!({"qids": qids})).await?;
            ask.set("transport", client).await?;
            own(&ask, "_register").call::<()>("", [&ask]).await?;
            wait(&ask).await
        }
    ),
    flow!(
        "tui_gateway.server_requests:send_async",
        |call, method: Value| async {
            let sid = Live::argument(call, "sid");
            let then = sid.given("on_result");
            let is_silent = own(&sid, "_unanswerable");
            if is_true(&is_silent.call("", (&method, &sid)).await?) {
                then.call::<Value>("", [Value::Null]).await?;
                return sid.callback(NOTHING, json!({}), &["reason"]).await;
            }
            let named = json!({"on_result": then});
            let ask = new(&sid, (&method, &sid), named).await?;
            own(&ask, "_register").call::<()>("", [&ask]).await?;
            ask.callback(SETTLE, json!({"ask": ask}), &["reason"]).await
        }
    ),
    inner!(NOTHING, |_call| async { Ok(()) }),
    inner!(SETTLE, |call, reason: Value| async {
        let ask = Live::argument(call, "ask");
        if take(&ask).await?.is_some() {
            end(&ask, reason).await?;
        }
        Ok(())
    }),
    plain!(
        "tui_gateway.server_requests:_is_not_shown",
        &[":NOT_SHOWN_CODE"],
        |call, frame: Map<String, Value>| {
            let error = frame.get("error").and_then(Value::as_object);
            let code: Value = call.need(":NOT_SHOWN_CODE")?;
            error.is_some_and(|error| error.get("code") == Some(&code))
        }
    ),
    flow!(
        "tui_gateway.server_requests:_decline",
        |call, rid: Value| async {
            let any = Live::name(call, "tui_gateway.server_requests:_open");
            decline(&any, &rid, any.given_or_none("transport")).await
        }
    ),
    flow!(
        "tui_gateway.server_requests:resolve_response",
        |call, frame: Map<String, Value>| async {
            let any = Live::name(call, "tui_gateway.server_requests:_open");
            answer(&any, &frame, any.given_or_none("transport")).await
        }
    ),
    flow!(
        "tui_gateway.server_requests:lock_answer",
        |call, request_id: Value, question_id: Value, answer: Value| async {
            let any = Live::name(call, "tui_gateway.server_requests:_open");
            lock_answer(&any, &request_id, &question_id, &answer).await
        }
    ),
    flow!(
        "tui_gateway.server_requests:cancel",
        |call, sid: Value, reason: Value, method: Value| async {
            let any = Live::name(call, "tui_gateway.server_requests:_open");
            withdraw(&any, &sid, &reason, &method).await
        }
    ),
    flow!(
        "tui_gateway.server_requests:open_requests",
        |call, sid: Value| async {
            let any = Live::name(call, "tui_gateway.server_requests:_open");
            let find = async {
                let mut found = Vec::new();
                for ask in open_ones(&any).await? {
                    let (of, is_kept, at): (Value, Value, f64) =
                        fields(&ask, &["sid", "replayable", "created_at"]).await?;
                    if of == sid && is_true(&is_kept) {
                        found.push((at, ask));
                    }
                }
                Ok(found)
            };
            let mut found = own(&any, "_lock").hold("", find).await?;
            found.sort_by(|(one, _), (other, _)| one.total_cmp(other));
            let mut all: Vec<Value> = Vec::new();
            for (_, ask) in found {
                all.push(ask.call("snapshot", NONE).await?);
            }
            Ok(all)
        }
    ),
    flow!(
        "tui_gateway.server_requests:open_request_count",
        |call| async {
            let any = Live::name(call, "tui_gateway.server_requests:_open");
            own(&any, "_lock").hold("", any.length()).await
        }
    ),
    flow!(
        "tui_gateway.server_requests:pending_kind",
        |call, sid: Value| async {
            let any = Live::name(call, "tui_gateway.server_requests:_open");
            let find = async {
                let mut first: Option<(f64, Value)> = None;
                for ask in open_ones(&any).await? {
                    let (of, method, at): (Value, Value, f64) =
                        fields(&ask, &["sid", "method", "created_at"]).await?;
                    if of == sid && first.as_ref().is_none_or(|(known, _)| at < *known) {
                        first = Some((at, method));
                    }
                }
                Ok(first)
            };
            let first = own(&any, "_lock").hold("", find).await?;
            Ok(first.map_or_else(|| json!(""), |(_, method)| method))
        }
    ),
    flow!(
        "tui_gateway.server_requests:resolve_pinned_response",
        |call, frame: Value| async {
            let any = Live::name(call, "tui_gateway.server_requests:_open");
            let Some(id) = Some(&frame)
                .filter(|frame| is_answer(frame))
                .and_then(|frame| frame.get("id"))
                .filter(|id| id.is_string())
            else {
                return Ok(false);
            };
            let Some(ask) = find(&any, id).await? else {
                return Ok(false);
            };
            let client = any.given_or_none("transport");
            if ask.child("transport").await?.is_none() || !is_from(&ask, client.as_ref()).await? {
                return Ok(false);
            }
            let known = (any.given("frame"), client);
            own(&any, "resolve_response").call("", known).await
        }
    ),
    plain!(
        "tui_gateway.server_requests:is_response_frame",
        &[],
        |call, obj: Value| is_answer(&obj)
    ),
];

/// A name of the module. A test of Hermes can replace it.
fn own<'a>(any: &Live<'a>, name: &str) -> Live<'a> {
    any.other(&format!("{HOME}:{name}"))
}

fn params_of(call: &Call) -> Option<Map<String, Value>> {
    let mut all = Map::new();
    all.insert("session_id".to_owned(), call.need("sid")?);
    all.extend(call.need::<Map<String, Value>>("params")?);
    Some(all)
}

/// Whether a message of a client is an answer.
fn is_answer(frame: &Value) -> bool {
    let has = |name| frame.get(name).is_some();
    frame.is_object() && !has("method") && has("id") && (has("result") || has("error"))
}

/// Keeps whether this client answers questions. An older one does not, and the agent must not wait for it.
async fn note(client: &Live<'_>, answers: bool) -> Step<()> {
    let known = own(client, "_answering_clients");
    let change = known.call::<()>(if answers { "add" } else { "discard" }, [client]);
    own(client, "_lock").hold("", change).await
}

/// `known` is the method and the chat.
async fn new<'a>(sid: &Live<'a>, known: (&Value, &Live<'a>), named: Value) -> Step<Live<'a>> {
    let (method, chat) = known;
    let known = (method, chat, sid.given("params"));
    own(sid, "ServerRequest")
        .part_of_named("", known, named)
        .await
}

/// All open questions, in the order in which they came.
async fn open_ones<'a>(any: &Live<'a>) -> Step<Vec<Live<'a>>> {
    let all = made("operator:methodcaller", &["values"]);
    let all = made("operator:call", &(all, own(any, "_open")));
    let all = any.other("builtins:list").part_of("", [all]).await?;
    let mut asks = Vec::new();
    for index in 0..all.length().await? {
        asks.extend(all.item(index).await?);
    }
    Ok(asks)
}

async fn find<'a>(any: &Live<'a>, id: &Value) -> Step<Option<Live<'a>>> {
    let open = own(any, "_open");
    own(any, "_lock").hold("", open.make("get", [id])).await
}

async fn pop(any: &Live<'_>, id: &Value) -> Step<()> {
    let open = own(any, "_open");
    open.call::<Value>("pop", (id, Value::Null)).await.map(drop)
}

/// Takes a question out of the open ones. `None` says that another end came first.
async fn take<'a>(ask: &Live<'a>) -> Step<Option<Live<'a>>> {
    let id: Value = ask.field("id").await?;
    let open = own(ask, "_open");
    let take = open.make("pop", (id, Value::Null));
    own(ask, "_lock").hold("", take).await
}

/// Tells the clients that the question ended without an answer.
async fn end(ask: &Live<'_>, reason: impl serde::Serialize) -> Step<()> {
    own(ask, "_emit_cancel").call("", (ask, reason)).await
}

/// Sends a question. From then on an answer can come.
async fn register(ask: &Live<'_>) -> Step<()> {
    let (method, sid, is_kept): (Value, Value, Value) =
        fields(ask, &["method", "sid", "replayable"]).await?;
    let contracts = ask.other("tui_gateway.contracts.registry:SERVER_REQUESTS");
    let Some(contract) = contracts.make("get", [&method]).await? else {
        let method = repr(&method);
        let text = format!("server request {method} has no contract in tui_gateway/contracts");
        return Err(HermesError::new("builtins:RuntimeError", text));
    };
    let frame = ask.part_of("frame", NONE).await?;
    let mut params: Map<String, Value> = Map::new();
    params.insert("session_id".to_owned(), sid);
    params.extend(ask.field::<Map<String, Value>>("params").await?);
    let check = "tui_gateway.contracts.registry:validate_params";
    let checked = ask.other(check).part_of("", (contract, params)).await?;
    let problem: Value = checked.value(1).await?;
    if !problem.is_null() {
        // The gateway made this question, so it is a fault of the gateway.
        return Err(HermesError::new("builtins:ValueError", problem));
    }
    if !is_true(&is_kept) {
        // Only the message has the secret from now on.
        ask.set("params", json!({})).await?;
    }
    let lock = own(ask, "_lock");
    let id: Value = ask.field("id").await?;
    let begin = async {
        ask.set("writing", true).await?;
        own(ask, "_open").put("", id, ask).await
    };
    lock.hold("", begin).await?;
    let sent = match ask.child("transport").await? {
        Some(client) => client.call::<Value>("write", [&frame]).await,
        None => own(ask, "_write").call::<Value>("", [&frame]).await,
    };
    let done = async {
        ask.set("writing", false).await?;
        ask.field::<Value>("withdrawn").await
    };
    let withdrawn = lock.hold("", done).await?;
    sent?;
    if withdrawn.is_null() {
        return Ok(());
    }
    // The question ended before it was sent. The client gets the question first and then its end.
    end(ask, withdrawn).await
}

/// Waits for the answer.
async fn wait(ask: &Live<'_>) -> Step<Option<Value>> {
    let limit = ask.given("timeout");
    if let Err(error) = ask.call::<Value>("event.wait", [limit]).await {
        // The program ends here, for example. Without this the question would stay open for all clients.
        if is_mine(ask).await? {
            end(ask, "interrupted").await?;
        }
        return Err(error);
    }
    // An answer can come between the end of the time and this line. So the state counts, and not why the wait ended.
    let id: Value = ask.field("id").await?;
    let read = async {
        let taken = own(ask, "_open").make("pop", (id, Value::Null)).await?;
        let is_late = match taken {
            Some(taken) => taken.same(ask).await?,
            None => false,
        };
        let known = ["answered", "result", "locked", "error", "qids"];
        let known: (bool, Value, Value, Value, Value) = fields(ask, &known).await?;
        Ok((is_late, known))
    };
    let (is_late, (is_answered, result, locked, error, qids)) =
        own(ask, "_lock").hold("", read).await?;
    if is_answered {
        return Ok(Some(result));
    }
    if let Some(refuse) = ask.given_or_none("error_type")
        && !error.is_null()
    {
        let code = error
            .get("code")
            .filter(|code| code.is_i64() || code.is_boolean());
        let code = code.cloned().unwrap_or_else(|| json!(0));
        let why = error.get("message").filter(|why| is_true(why));
        let why = why.map_or_else(|| "refused".to_owned(), str_of);
        let error = refuse.part_of("", (code, why)).await?;
        let kind = made("builtins:type", &[&error]);
        let named =
            ["__module__", "__qualname__"].map(|name| made("builtins:getattr", &(&kind, name)));
        let named: Vec<String> = ask.function("builtins:list", [named]).await?;
        return Err(HermesError::made(&named.join(":"), &error));
    }
    if is_late {
        end(ask, "timeout").await?;
        if !qids.is_null() {
            let named = json!({"ended": "timed_out"});
            let settled = own(ask, "settle_batch");
            return settled.call_named("", [locked], named).await.map(Some);
        }
    }
    Ok(None)
}

async fn is_mine(ask: &Live<'_>) -> Step<bool> {
    match take(ask).await? {
        Some(taken) => taken.same(ask).await,
        None => Ok(false),
    }
}

/// Whether the answer came from the only client that got the question.
async fn is_from(ask: &Live<'_>, client: Option<&Live<'_>>) -> Step<bool> {
    let (Some(only), Some(client)) = (ask.child("transport").await?, client) else {
        return Ok(false);
    };
    only.same(client).await
}

/// Tells the one who waits for this answer.
async fn tell(ask: &Live<'_>, result: &Value) -> Step<()> {
    if let Some(then) = ask.child("on_result").await? {
        then.call::<Value>("", [result]).await?;
    }
    ask.call::<()>("event.set", NONE).await
}

/// A client says that none of its windows shows the chat. The question ends when all clients of the chat said so.
async fn decline(any: &Live<'_>, id: &Value, client: Option<Live<'_>>) -> Step<bool> {
    let Some(ask) = find(any, id).await? else {
        let id = str_of(id);
        tracing::debug!("server request {id}: decline dropped, request no longer open");
        return Ok(false);
    };
    let clients = match client {
        Some(_) => {
            let sid: Value = ask.field("sid").await?;
            let clients = own(any, "_clients").part_of("", [sid]).await?;
            Some(any.other("builtins:set").part_of("", [clients]).await?)
        }
        None => None,
    };
    let text: String = own(any, "NOT_SHOWN_MESSAGE").field("").await?;
    let settle = async {
        let known = own(any, "_open").make("get", [id]).await?;
        let is_open = match known {
            Some(known) => known.same(&ask).await?,
            None => false,
        };
        if !is_open {
            return Ok(None);
        }
        if let Some(client) = &client {
            ask.call::<()>("declined.add", [client]).await?;
        }
        let Some(clients) = &clients else {
            return Ok(None);
        };
        let declined = ask.part("declined").await?;
        if !clients.is_true().await? || !clients.call::<bool>("issubset", [declined]).await? {
            return Ok(None);
        }
        pop(any, id).await?;
        let why = crate::gateway::python::json_dumps(&json!({"success": false, "error": text}));
        let result = json!({"value": why.unwrap_or_default()});
        let rows = [("result", result.clone()), ("answered", json!(true))];
        set_all(&ask, &rows).await?;
        Ok(Some(result))
    };
    if let Some(result) = own(any, "_lock").hold("", settle).await? {
        tell(&ask, &result).await?;
    }
    Ok(true)
}

/// Gives the answer of a client to its question. `false` says that nothing waits for it.
async fn answer(
    any: &Live<'_>,
    frame: &Map<String, Value>,
    client: Option<Live<'_>>,
) -> Step<bool> {
    let Some(id) = frame.get("id").filter(|id| id.is_string()) else {
        return Ok(false);
    };
    let shown = str_of(id);
    let known = find(any, id).await?;
    let has_only_one = match &known {
        Some(ask) => ask.child("transport").await?.is_some(),
        None => false,
    };
    if let Some(ask) = known.filter(|_| has_only_one)
        && !is_from(&ask, client.as_ref()).await?
    {
        tracing::debug!(
            "server request {shown}: response from a client it was not sent to dropped"
        );
        return Ok(false);
    }
    let is_not_shown = own(any, "_is_not_shown");
    if !has_only_one && is_not_shown.call("", [any.given("frame")]).await? {
        return own(any, "_decline").call("", (id, client)).await;
    }
    let settle = async {
        let Some(ask) = own(any, "_open").make("get", [id]).await? else {
            return Ok(None);
        };
        // The first end counts, so all of this is one step.
        pop(any, id).await?;
        let (mut result, mut error) = (Value::Null, Value::Null);
        if let Some(why) = frame.get("error") {
            error = if why.is_object() {
                why.clone()
            } else {
                json!({})
            };
            let rows = [
                ("result", Value::Null),
                ("answered", json!(false)),
                ("error", error.clone()),
            ];
            set_all(&ask, &rows).await?;
        } else {
            let given = frame.get("result").filter(|result| result.is_object());
            result = given.cloned().unwrap_or_else(|| json!({}));
            let (parts, locked): (Value, Value) = fields(&ask, &["qids", "locked"]).await?;
            if is_true(&parts) {
                // The last answer can have only the part that the person did at the end.
                result = own(any, "settle_batch").call("", (locked, &result)).await?;
            }
            let rows = [("result", result.clone()), ("answered", json!(true))];
            set_all(&ask, &rows).await?;
        }
        Ok(Some((ask, result, error)))
    };
    let Some((ask, result, error)) = own(any, "_lock").hold("", settle).await? else {
        tracing::debug!("server request {shown}: response dropped, request no longer open");
        return Ok(false);
    };
    if !error.is_null() {
        let method = str_of(&ask.field("method").await?);
        let part = |name| str_of(error.get(name).unwrap_or(&Value::Null));
        let (code, why) = (part("code"), part("message"));
        tracing::warn!("server request {shown} ({method}) answered with error {code}: {why}");
    }
    tell(&ask, &result).await?;
    Ok(true)
}

/// Makes the answer to one part of a question final. The result has the parts that are still open.
async fn lock_answer(
    any: &Live<'_>,
    id: &Value,
    part: &Value,
    answer: &Value,
) -> Step<Option<Vec<Value>>> {
    let work = async {
        let Some(ask) = own(any, "_open").make("get", [id]).await? else {
            return Ok(None);
        };
        let parts: Option<Vec<Value>> = ask.field("qids").await?;
        let Some(parts) = parts else {
            return Ok(None);
        };
        if !parts.contains(part) {
            let text = format!("unknown question_id {}", repr(part));
            return Err(HermesError::new("builtins:ValueError", text));
        }
        ask.put("locked", part, answer).await?;
        let locked: Map<String, Value> = ask.field("locked").await?;
        let is_open = |part: &Value| part.as_str().is_none_or(|part| !locked.contains_key(part));
        let left: Vec<Value> = parts.into_iter().filter(is_open).collect();
        if left.is_empty() {
            let named = json!({"ended": "submitted"});
            let settled = own(any, "settle_batch");
            let result: Value = settled.call_named("", [&locked], named).await?;
            set_all(&ask, &[("result", result), ("answered", json!(true))]).await?;
            pop(any, id).await?;
        }
        Ok(Some((ask, left)))
    };
    let Some((ask, left)) = own(any, "_lock").hold("", work).await? else {
        return Ok(None);
    };
    if left.is_empty() {
        ask.call::<()>("event.set", NONE).await?;
    }
    Ok(Some(left))
}

/// Ends the open questions of a chat, or of all chats. The result is their number.
async fn withdraw(any: &Live<'_>, sid: &Value, reason: &Value, method: &Value) -> Step<usize> {
    let work = async {
        let mut ended = Vec::new();
        for ask in open_ones(any).await? {
            let known = ["sid", "method", "id", "qids", "locked", "writing"];
            let known: (Value, Value, Value, Value, Value, bool) = fields(&ask, &known).await?;
            let (of, kind, id, parts, locked, is_writing) = known;
            if !sid.is_null() && of != *sid || !method.is_null() && kind != *method {
                continue;
            }
            pop(any, &id).await?;
            let mut rows = if parts.is_null() {
                vec![("result", Value::Null), ("answered", json!(false))]
            } else {
                let named = json!({"ended": "cancelled"});
                let settled = own(any, "settle_batch");
                let result: Value = settled.call_named("", [locked], named).await?;
                vec![("result", result), ("answered", json!(true))]
            };
            if is_writing {
                rows.push(("withdrawn", reason.clone()));
            }
            set_all(&ask, &rows).await?;
            ended.push((ask, is_writing));
        }
        Ok(ended)
    };
    let ended = own(any, "_lock").hold("", work).await?;
    for (ask, is_writing) in &ended {
        tell(ask, &Value::Null).await?;
        if !is_writing {
            end(ask, reason).await?;
        }
    }
    Ok(ended.len())
}
