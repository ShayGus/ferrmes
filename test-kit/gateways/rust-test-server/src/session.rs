//! The WebSocket `/api/ws`: JSON-RPC in the `hermes-gateway-v1` form. Four methods, enough for one plain answer.

use anyhow::{Context, Result};
use axum::{
    Router,
    extract::{
        State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    response::Response,
    routing::get,
};
use serde_json::{Value, json};

use crate::{Gateway, INSTANCE_ID, nanos};

pub fn routes(gateway: &'static Gateway) -> Router {
    Router::new().route("/api/ws", get(upgrade)).with_state(gateway)
}

async fn upgrade(State(gateway): State<&'static Gateway>, request: WebSocketUpgrade) -> Response {
    request
        .protocols(["hermes-gateway-v1"])
        .on_upgrade(async move |socket| {
            if let Err(error) = talk(socket, gateway).await {
                eprintln!("session connection: {error}");
            }
        })
}

async fn send(socket: &mut WebSocket, message: Value) -> Result<()> {
    Ok(socket.send(Message::text(message.to_string())).await?)
}

async fn talk(mut socket: WebSocket, gateway: &Gateway) -> Result<()> {
    let ready = json!({"jsonrpc": "2.0", "method": "event", "params": {"type": "gateway.ready", "payload": {}}});
    send(&mut socket, ready).await?;
    while let Some(message) = socket.recv().await {
        let Message::Text(text) = message? else {
            continue;
        };
        let request: Value = serde_json::from_str(&text)?;
        let (id, params) = (&request["id"], &request["params"]);
        let result = match request["method"].as_str().unwrap_or_default() {
            "runtime.describe" => describe(gateway),
            "session.create" => new_session(),
            "prompt.receipt" => receipt(gateway, params),
            "prompt.submit" => {
                run_turn(&mut socket, gateway, id, params).await?;
                continue;
            }
            method => {
                eprintln!("method not served: {method}");
                let error = json!({"code": -32601, "message": format!("Method not found: {method}")});
                send(&mut socket, json!({"jsonrpc": "2.0", "id": id, "error": error})).await?;
                continue;
            }
        };
        send(&mut socket, json!({"jsonrpc": "2.0", "id": id, "result": result})).await?;
    }
    Ok(())
}

fn describe(gateway: &Gateway) -> Value {
    json!({
        "instance_id": INSTANCE_ID,
        "profile_id": gateway.home,
        "authority_epoch": 1,
        "capabilities": ["durable-admission-v1", "event-replay-v1", "local-cli-create-v1"],
        "session_create": {
            "sources": ["cli", "oneshot", "tui"],
            "parameters": ["request_id", "source", "cwd", "client_env", "model", "provider", "title"],
        },
    })
}

fn new_session() -> Value {
    let session_id = format!("local-{:064x}", nanos());
    json!({
        "session_id": session_id,
        "stored_session_id": session_id,
        "messages": [],
        "message_count": 0,
        "todo_state": null,
        "running": false,
        "authority_epoch": 1,
        "replay_epoch": "e1",
        "last_sequence": 0,
        "subscription_id": "s1",
        "revision": 0,
        "execution_generation": 0,
        "pending": [],
        "queue_held": false,
        "prompts": [],
        "info": {},
    })
}

fn receipt(gateway: &Gateway, params: &Value) -> Value {
    let admission_id = params["admission_id"].as_str().unwrap_or_default();
    json!({
        "admission_id": admission_id,
        "ref": {"profile_id": gateway.home, "session_id": params["session_id"]},
        "sequence": 1,
        "status": "terminal",
        "outcome": "completed",
        "authority_epoch": 1,
        "execution_generation": 1,
        "result": {
            "final_response": gateway.answer(admission_id),
            "completed": true,
            "failed": false,
            "error": null,
            "interrupted": false,
            "partial": false,
            "messages": [],
        },
    })
}

/// Accept the prompt, ask the LLM one time, and send the answer as three events.
async fn run_turn(socket: &mut WebSocket, gateway: &Gateway, id: &Value, params: &Value) -> Result<()> {
    let session_id = &params["session_id"];
    let admission_id = format!("{:032x}", nanos());
    let accepted = json!({
        "admission_id": admission_id,
        "ref": {"profile_id": gateway.home, "session_id": session_id},
        "sequence": 1,
        "status": "queued",
        "outcome": null,
        "authority_epoch": 1,
        "execution_generation": null,
    });
    send(socket, json!({"jsonrpc": "2.0", "id": id, "result": accepted})).await?;

    let text = format!("[from Rust] {}", ask_llm(gateway, &params["text"]).await?);
    gateway.save_answer(&admission_id, &text);

    let events = [
        ("message.start", json!({"turn_id": "t1"})),
        (
            "message.delta",
            json!({"text": text, "turn_id": "t1", "segment": 0, "offset": 0}),
        ),
        (
            "message.complete",
            json!({
                "text": text,
                "content": text,
                "admission_id": admission_id,
                "outcome": "completed",
                "status": "complete",
                "usage": {},
            }),
        ),
    ];
    for (seq, (kind, payload)) in (1..).zip(events) {
        let event = json!({
            "authority_epoch": 1,
            "execution_generation": 1,
            "admission_id": admission_id,
            "type": kind,
            "session_id": session_id,
            "payload": payload,
            "replay_epoch": "e1",
            "seq": seq,
        });
        send(socket, json!({"jsonrpc": "2.0", "method": "event", "params": event})).await?;
    }
    Ok(())
}

async fn ask_llm(gateway: &Gateway, prompt: &Value) -> Result<String> {
    let body = json!({"model": "fake", "messages": [{"role": "user", "content": prompt}]});
    let url = format!("{}/chat/completions", gateway.llm);
    let reply: Value = gateway.http.post(url).json(&body).send().await?.json().await?;
    reply["choices"][0]["message"]["content"]
        .as_str()
        .map(str::to_owned)
        .context("the LLM sent no text")
}
