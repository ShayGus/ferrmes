//! Which programs look at a chat of the older server, and the chat of a request.

use serde_json::{Value, json};

use super::super::{
    loose::{dict, text},
    step::Step,
};
use crate::gateway::{
    python::repr,
    rules::{
        Rule,
        live::Live,
        values::{Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "tui_gateway.session_transports:_transport_is_live_peer",
        |call| {
            match Live::optional(&call, "transport") {
                Some(client) => is_there(&client).await,
                None => Ok(false),
            }
        }
    ),
    function!(
        "tui_gateway.session_transports:_session_live_transports",
        |call| {
            match Live::optional(&call, "session") {
                Some(session) => clients(&session).await.map(|clients| json!(clients)),
                None => Ok(json!([])),
            }
        }
    ),
    function!(
        "tui_gateway.session_transports:_session_has_live_transport",
        |call| {
            match Live::optional(&call, "session") {
                Some(session) => {
                    let other = Live::optional(&call, "excluding");
                    has_other(&session, other.as_ref()).await
                }
                None => Ok(false),
            }
        }
    ),
    function!(
        "tui_gateway.session_transports:_session_client_answers_requests",
        |call| {
            let any = Live::name(&call, "tui_gateway.server:_sessions");
            let id: Value = call.get("sid")?;
            answering(&any, &id)
                .await
                .map(|(count, answering)| count == 0 || !answering.is_empty())
        }
    ),
    function!(
        "tui_gateway.session_transports:_session_answering_clients",
        |call| {
            let any = Live::name(&call, "tui_gateway.server:_sessions");
            let id: Value = call.get("sid")?;
            let clients = answering(&any, &id).await;
            clients.map(|(_, answering)| json!(answering))
        }
    ),
    function!(
        "tui_gateway.session_transports:_detach_session_transport",
        |call| {
            let client = Live::optional(&call, "transport");
            match Live::optional(&call, "session") {
                Some(session) => leave(&session, client.as_ref()).await,
                None => Ok(false),
            }
        }
    ),
    function!("tui_gateway.session_registry:_sess", |call| {
        let any = Live::argument(&call, "params");
        let id: Value = call.get("rid")?;
        built(&any, &id, true).await
    }),
    function!("tui_gateway.session_registry:_sess_building", |call| {
        let any = Live::argument(&call, "params");
        let id: Value = call.get("rid")?;
        built(&any, &id, false).await
    }),
    function!("tui_gateway.session_registry:_sess_nowait", |call| {
        let request: Value = call.get("params")?;
        let any = Live::name(&call, "tui_gateway.server:_sessions");
        session(&any, &request, call.get("rid")?).await
    }),
    function!("tui_gateway.methods_complete:_session_agent", |call| {
        let request: Value = call.get("params")?;
        let any = Live::name(&call, "tui_gateway.server:_sessions");
        agent(&any, &request).await
    }),
];

fn server<'a>(any: &Live<'a>, name: &str) -> Live<'a> {
    any.other(&format!("tui_gateway.server:{name}"))
}

/// Whether somebody is at the other end. The placeholders of the server are nobody.
async fn is_there(client: &Live<'_>) -> Step<bool> {
    for name in ["_detached_ws_transport", "_stdio_transport"] {
        if client.same(&server(client, name)).await? {
            return Ok(false);
        }
    }
    let classes = [
        "tui_gateway.server:_DropTransport",
        "tui_gateway.server:StdioTransport",
    ];
    if client.is_one_of(&classes).await? {
        return Ok(false);
    }
    let is_gone = server(client, "_transport_is_dead");
    Ok(!is_true(&is_gone.call("", [client]).await?))
}

async fn is_group(client: &Live<'_>) -> Step<bool> {
    client
        .is_one_of(&["tui_gateway.server:FanoutTransport"])
        .await
}

/// The programs that look at the chat now.
async fn clients<'a>(session: &Live<'a>) -> Step<Vec<Live<'a>>> {
    let Some(client) = session.make("get", ["transport"]).await? else {
        return Ok(Vec::new());
    };
    let mut all = Vec::new();
    if is_group(&client).await? {
        let group = client.part_of("transports", ()).await?;
        let group = client.other("builtins:list").part_of("", [group]).await?;
        for index in 0..group.length().await? {
            all.extend(group.item(index).await?);
        }
    } else {
        all.push(client);
    }
    let mut there = Vec::new();
    for client in all {
        if is_there(&client).await? {
            there.push(client);
        }
    }
    Ok(there)
}

async fn has_other(session: &Live<'_>, other: Option<&Live<'_>>) -> Step<bool> {
    for client in clients(session).await? {
        let is_other = match other {
            Some(other) => client.same(other).await?,
            None => false,
        };
        if !is_other {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The number of the programs with a network connection, and those of them that can answer a question.
async fn answering<'a>(any: &Live<'a>, id: &Value) -> Step<(usize, Vec<Live<'a>>)> {
    let Some(session) = any.make("get", [id]).await? else {
        return Ok((0, Vec::new()));
    };
    let (mut count, mut answering) = (0, Vec::new());
    for client in clients(&session).await? {
        if !client.is_one_of(&["tui_gateway.ws:WSTransport"]).await? {
            continue;
        }
        count += 1;
        let ask = "tui_gateway.server_requests:answers_requests";
        if is_true(&any.function(ask, [&client]).await?) {
            answering.push(client);
        }
    }
    Ok((count, answering))
}

/// One program does not look at the chat any more. The result says whether another one still does.
async fn leave(session: &Live<'_>, client: Option<&Live<'_>>) -> Step<bool> {
    if !session.is_true().await? {
        return Ok(false);
    }
    let lock = server(session, "_session_transport_lock");
    lock.hold("", async {
        let viewers = session.make("get", ["viewers"]).await?;
        if let Some(viewers) = &viewers {
            viewers.call::<Value>("pop", (client, Value::Null)).await?;
        }
        if let Some(all) = session.make("get", ["transport"]).await?
            && is_group(&all).await?
        {
            all.call::<Value>("detach", [client]).await?;
            if let Some(viewers) = &viewers {
                let now = viewers.other("builtins:list");
                let now = now.part_of("", [viewers]).await?;
                for index in 0..now.length().await? {
                    let Some(viewer) = now.item(index).await? else {
                        continue;
                    };
                    let is_gone = server(session, "_transport_is_dead");
                    if !is_true(&all.call("contains", [&viewer]).await?)
                        || is_true(&is_gone.call("", [&viewer]).await?)
                    {
                        viewers.call::<Value>("pop", (viewer, Value::Null)).await?;
                    }
                }
            }
        }
        has_other(session, client).await
    })
    .await
}

/// The chat of a request, and its agent starts if it did not yet. `waits` is for a request that needs the agent.
async fn built(request: &Live<'_>, id: &Value, waits: bool) -> Step<Value> {
    let name = if waits {
        "_sess_building"
    } else {
        "_sess_nowait"
    };
    let found = server(request, name).part_of("", (request, id)).await?;
    let error: Value = found.value(1).await?;
    if is_true(&error) {
        let items = (Value::Null, error);
        return Ok(json!(Tuple { items }));
    }
    let session = found.item(0).await?;
    let error: Value = if waits {
        let wait = server(request, "_wait_agent");
        wait.call("", (&session, id)).await?
    } else {
        let named: Value = request.call("get", ["session_id"]).await?;
        let start = server(request, "_start_agent_build");
        start.call::<Value>("", (text(&named), &session)).await?;
        Value::Null
    };
    let items = (session, error);
    Ok(json!(Tuple { items }))
}

/// The open chat of a request. A client that gets no chat opens the stored one again.
async fn session(any: &Live<'_>, request: &Value, rid: Value) -> Step<Value> {
    let id = dict(request).and_then(|request| request.get("session_id"));
    let id = id.map_or_default(text);
    let session = any.make("get", [&id]).await?;
    if let Some(session) = session
        && session.is_true().await?
    {
        let items = (session, Value::Null);
        return Ok(json!(Tuple { items }));
    }
    let method: Value = server(any, "_current_rpc_method").call("get", ()).await?;
    let method = Some(text(&method)).filter(|method| !method.is_empty());
    tracing::warn!(
        "session-scoped RPC rejected: method={} session_id={} not in memory (detached/reaped runtime; client \
         should resume the stored session), rid={}",
        method.as_deref().unwrap_or("?"),
        repr(&id.into()),
        repr(&rid),
    );
    let error = server(any, "_err");
    let error: Value = error.call("", (rid, 4001, "session not found")).await?;
    let items = (Value::Null, error);
    Ok(json!(Tuple { items }))
}

async fn agent(any: &Live<'_>, request: &Value) -> Step<Value> {
    let id = dict(request).and_then(|request| request.get("session_id"));
    let Some(session) = any.make("get", [id.unwrap_or(&"".into())]).await? else {
        return Ok(Value::Null);
    };
    if !session.is_true().await? {
        return Ok(Value::Null);
    }
    Ok(json!(session.make("get", ["agent"]).await?))
}
