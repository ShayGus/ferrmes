//! The web socket of one client. The tokens of an answer wait here for a few milliseconds and go out together. Each
//! other message goes out at once, behind the tokens that came before it.

use serde_json::{Value, json};

use super::{log, own, wire::line_for};
use crate::{
    busy::{NONE, made},
    commands::step::{Step, except, is_a},
    python::str_of,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, for_python, plain},
        values::{Set, dumped},
    },
    turn::tools::set_all,
};

const LINE: [&str; 2] = ["tui_gateway.ws:serialize_frame", "tui_gateway.ws:_log"];
const TIMEOUT: &[&str] = &["builtins:TimeoutError"];

pub(super) const RULES: &[Rule] = &[
    plain!(
        "tui_gateway.ws:_sanitize_ws_text",
        &[],
        // A text with half of a surrogate pair does not come to Rust, and all others are good.
        |call, text: Option<String>| text
    ),
    flow!("tui_gateway.ws:WSTransport.__init__", |call| async {
        let socket = Live::argument(call, "self");
        let none = Value::Null;
        let rows = [
            ("_ws", json!(socket.given("ws"))),
            ("_loop", json!(socket.given("loop"))),
            ("_peer", json!(socket.given("peer"))),
            ("auth_identity", json!(socket.given("auth_identity"))),
            ("desktop_local", false.into()),
            ("client_identity", none.clone()),
            (
                "client_presence",
                made("tui_gateway.ws:ClientPresence", &NONE),
            ),
            ("has_session_authority", false.into()),
            ("skin_etag", "".into()),
            ("host_scoped", false.into()),
            ("skin_home", none.clone()),
            ("_closed", false.into()),
            ("_token_lock", made("threading:Lock", &NONE)),
            ("_pending_tokens", json!([])),
            ("_token_flush_handle", none),
            ("_token_flush_armed", false.into()),
            ("_last_token_flush", made("builtins:float", &["-inf"])),
            ("_send_lock", made("asyncio:Lock", &NONE)),
            ("_abort_requested", false.into()),
            ("_close_scheduled", false.into()),
        ];
        set_all(&socket, &rows).await
    }),
    flow!("tui_gateway.ws:WSTransport._on_loop", |call| async {
        let socket = Live::argument(call, "self");
        let running = own(&socket, "asyncio.get_running_loop");
        match running.part_of("", NONE).await {
            Ok(running) => running.same(&socket.part("_loop").await?).await,
            Err(error) if is_a(&socket, &error, &["builtins:RuntimeError"]).await? => Ok(false),
            Err(error) => Err(error),
        }
    }),
    flow!("tui_gateway.ws:WSTransport.write", |call| async {
        write(&Live::argument(call, "self"), call.get("obj")).await
    }),
    flow!(
        "tui_gateway.ws:WSTransport._arm_token_flush",
        |call| async {
            let socket = Live::argument(call, "self");
            if socket.field("_closed").await? {
                return Ok(());
            }
            let send = socket.part("_flush_tokens").await?;
            let timer = socket
                .later("_loop.call_later", (socket.given("delay"), send))
                .await?;
            socket.set("_token_flush_handle", timer).await
        }
    ),
    flow!("tui_gateway.ws:WSTransport._flush_tokens", |call| async {
        let socket = Live::argument(call, "self");
        let work = async {
            let now: f64 = own(&socket, "time.monotonic").call("", NONE).await?;
            let rows = [
                ("_token_flush_handle", Value::Null),
                ("_token_flush_armed", false.into()),
                ("_last_token_flush", now.into()),
            ];
            set_all(&socket, &rows).await?;
            let batch = take_lines(&socket).await?;
            if batch.is_true().await? && !socket.field("_closed").await? {
                start(&socket, "_safe_send_many", [batch]).await?;
            }
            Ok(())
        };
        socket.hold("_token_lock", work).await
    }),
    flow!("tui_gateway.ws:WSTransport.closed", |call| async {
        let socket = Live::argument(call, "self");
        socket.field::<bool>("_closed").await
    }),
    flow!("tui_gateway.ws:WSTransport.ws", |call| async {
        Live::argument(call, "self").child("_ws").await
    }),
    flow!("tui_gateway.ws:WSTransport.write_async", |call| async {
        let socket = Live::argument(call, "self");
        if socket.field("_closed").await? {
            return Ok(false);
        }
        let work = async {
            let batch = take_lines(&socket).await?;
            let line = line_of(&socket, socket.given("obj")).await?;
            batch.call::<()>("append", [line]).await?;
            Ok(batch)
        };
        let batch = socket.hold("_token_lock", work).await?;
        socket.call::<()>("_safe_send_many", [batch]).await?;
        Ok(!socket.field("_closed").await?)
    })
    .keeps(&["obj"]),
    flow!(
        "tui_gateway.ws:WSTransport.write_many_async",
        |call| async {
            let socket = Live::argument(call, "self");
            let args = (socket.given("frames"), Value::Null);
            socket.make("write_many_if_current_async", args).await
        }
    )
    .keeps(&["frames"]),
    flow!(
        "tui_gateway.ws:WSTransport.write_many_if_current_async",
        |call| async {
            let socket = Live::argument(call, "self");
            if socket.field("_closed").await? {
                return Ok(false);
            }
            let frames = socket.given("frames");
            let work = async {
                let batch = take_lines(&socket).await?;
                let before = batch.length().await?;
                if frames.is_one_of(&["tui_gateway.ws:FanoutBatch"]).await? {
                    let lines = frames.part("lines").await?;
                    batch.call::<()>("extend", [lines]).await?;
                } else {
                    for frame in frames.items().await? {
                        let line = line_of(&socket, frame).await?;
                        batch.call::<()>("append", [line]).await?;
                    }
                }
                Ok((batch, before))
            };
            let (batch, before) = socket.hold("_token_lock", work).await?;
            let named =
                json!({"is_current": socket.given("is_current"), "unguarded_prefix": before});
            socket
                .call_named::<()>("_safe_send_many", [batch], named)
                .await?;
            Ok(!socket.field("_closed").await?)
        }
    )
    .keeps(&["frames"]),
    flow!(
        "tui_gateway.ws:WSTransport._safe_send_many",
        |call, lines: Vec<String>, unguarded_prefix: usize| async {
            let socket = Live::argument(call, "self");
            let work = send(&socket, lines, unguarded_prefix);
            socket.hold("_send_lock", work).await
        }
    ),
    flow!("tui_gateway.ws:WSTransport.close", |call| async {
        let socket = Live::argument(call, "self");
        socket.set("_closed", true).await?;
        if let Some(timer) = socket.child("_token_flush_handle").await? {
            timer.call::<Value>("cancel", NONE).await?;
            socket.set("_token_flush_handle", Value::Null).await?;
        }
        Ok(())
    }),
    flow!("tui_gateway.ws:WSTransport.abort", |call| async {
        let socket = Live::argument(call, "self");
        socket.set("_closed", true).await?;
        let first = async {
            if socket.field("_abort_requested").await? {
                return Ok(false);
            }
            socket.set("_abort_requested", true).await?;
            Ok(true)
        };
        if !socket.hold("_token_lock", first).await? {
            return Ok(());
        }
        if socket.call("_on_loop", NONE).await? {
            return socket.call("_finish_abort", NONE).await;
        }
        let end = socket.part("_finish_abort").await?;
        let result = socket.later("_loop.call_soon_threadsafe", [end]).await;
        match result {
            // The loop has ended, and nothing is open any more.
            Err(error) if !is_a(&socket, &error, &["builtins:RuntimeError"]).await? => Err(error),
            _ => Ok(()),
        }
    }),
    flow!("tui_gateway.ws:WSTransport._finish_abort", |call| async {
        let socket = Live::argument(call, "self");
        socket.call::<()>("close", NONE).await?;
        start(&socket, "_close_socket", (1011, "fanout overflow")).await
    }),
    flow!("tui_gateway.ws:WSTransport._close_socket", |call| async {
        let socket = Live::argument(call, "self");
        if socket.field("_close_scheduled").await? {
            return Ok(());
        }
        socket.set("_close_scheduled", true).await?;
        let code = json!({"code": socket.given("code")});
        let closed = socket.call_named::<Value>("_ws.close", NONE, code).await;
        if let Err(error) = except(closed)? {
            let why = (
                "ws close after %s failed peer=%s error=%s",
                socket.given("reason"),
                socket.part("_peer").await?,
                error,
            );
            log(&socket, "debug", why).await?;
        }
        Ok(())
    }),
];

/// `serialize_frame(frame, self._peer, _log)`.
async fn line_of(socket: &Live<'_>, frame: Live<'_>) -> Step<Value> {
    let known = (frame, socket.part("_peer").await?, own(socket, "_log"));
    socket.function(LINE[0], known).await
}

/// Takes all lines that wait, as a list of Python. The caller has the lock.
async fn take_lines<'a>(socket: &Live<'a>) -> Step<Live<'a>> {
    let lines = socket.part("_pending_tokens").await?;
    socket.set("_pending_tokens", json!([])).await?;
    Ok(lines)
}

/// Starts a method as a task of the loop of this socket.
async fn start(socket: &Live<'_>, method: &str, args: impl serde::Serialize) -> Step<()> {
    let work = socket.later(method, args).await?;
    socket.later("_loop.create_task", [work]).await.map(drop)
}

/// Sends a message from any thread. A thread that is not the one of the loop waits until the message is out.
async fn write(socket: &Live<'_>, frame: Option<Value>) -> Step<bool> {
    if socket.field("_closed").await? {
        return Ok(false);
    }
    let Some(frame) = frame else {
        return Err(for_python());
    };
    let frame = dumped(frame)?;
    let peer: Value = socket.field("_peer").await?;
    let line = line_for(socket, &peer, LINE).await?;
    let on_loop: bool = socket.call("_on_loop", NONE).await?;
    if let Some(kind) = frame["params"]["type"].as_str() {
        let tokens: Set<String> = own(socket, "STREAMING_EVENT_TYPES").field("").await?;
        if tokens.items.iter().any(|token| token == kind) {
            socket.hold("_token_lock", keep(socket, line)).await?;
            return Ok(!socket.field("_closed").await?);
        }
    }
    let work = async {
        socket.call::<()>("_pending_tokens.append", [line]).await?;
        let batch = take_lines(socket).await?;
        if on_loop {
            start(socket, "_safe_send_many", [batch]).await?;
            return Ok(None);
        }
        let work = socket.later("_safe_send_many", [batch]).await?;
        let start = socket.other("agent.async_utils:safe_schedule_threadsafe");
        let sent = start.make("", (work, socket.part("_loop").await?)).await?;
        if sent.is_none() {
            socket.set("_closed", true).await?;
        }
        Ok(Some(sent))
    };
    match socket.hold("_token_lock", work).await? {
        None => Ok(true),
        Some(None) => Ok(false),
        Some(Some(sent)) => wait_for(socket, &sent, &peer).await,
    }
}

/// Keeps a token until the timer sends all of them. The first one after a quiet time goes out at once.
async fn keep(socket: &Live<'_>, line: Value) -> Step<()> {
    socket.call::<()>("_pending_tokens.append", [line]).await?;
    if socket.field("_token_flush_armed").await? {
        return Ok(());
    }
    socket.set("_token_flush_armed", true).await?;
    let now: f64 = own(socket, "time.monotonic").call("", NONE).await?;
    // It has no number before the first token.
    let last: Value = socket.field("_last_token_flush").await?;
    let most: f64 = own(socket, "_TOKEN_COALESCE_S").field("").await?;
    let is_quiet = last.as_f64().is_none_or(|last| now - last >= most);
    let delay = if is_quiet { 0.0 } else { most };
    let start = socket.part("_arm_token_flush").await?;
    socket
        .later("_loop.call_soon_threadsafe", (start, delay))
        .await
        .map(drop)
}

/// Waits in another thread until the loop has sent the lines.
async fn wait_for(socket: &Live<'_>, sent: &Live<'_>, peer: &Value) -> Step<bool> {
    let most: Value = own(socket, "_WS_WRITE_TIMEOUT_S").field("").await?;
    let named = json!({"timeout": most});
    let result = sent.call_named::<Value>("result", NONE, named).await;
    let Err(error) = except(result)? else {
        return Ok(!socket.field("_closed").await?);
    };
    if is_a(socket, &error, TIMEOUT).await? {
        // The loop is busy. The socket still works, and the lines go out later.
        let form = "ws write slow (loop stalled >%ss) peer=%s — frame left in flight";
        log(socket, "warning", (form, most, peer)).await?;
        return Ok(!socket.field("_closed").await?);
    }
    socket.set("_closed", true).await?;
    let form = "ws write failed peer=%s error_type=%s error=%s";
    let known = (form, peer, error.class_name(), error.text());
    log(socket, "warning", known).await?;
    Ok(false)
}

/// Sends the lines one after the other. The caller has the lock of the socket.
async fn send(socket: &Live<'_>, lines: Vec<String>, unguarded: usize) -> Step<()> {
    let is_current = socket.given_or_none("is_current");
    let peer: Value = socket.field("_peer").await?;
    let wait = own(socket, "asyncio.wait_for");
    for (index, line) in lines.into_iter().enumerate() {
        if socket.field("_closed").await? {
            return Ok(());
        }
        if let Some(is_current) = is_current.as_ref().filter(|_| index >= unguarded)
            && !is_current.part_of("", NONE).await?.is_true().await?
        {
            return Ok(());
        }
        let most: Value = own(socket, "_WS_SEND_DEADLINE_S").field("").await?;
        let sending = match except(socket.later("_ws.send_text", [line]).await)? {
            Ok(sending) => {
                let named = json!({"timeout": most});
                except(wait.call_named::<Value>("", [sending], named).await)?
            }
            Err(error) => Err(error),
        };
        let Err(error) = sending else { continue };
        if is_a(socket, &error, &["builtins:UnicodeEncodeError"]).await? {
            let form = "ws send skipped invalid utf-8 frame peer=%s error=%s";
            log(socket, "warning", (form, &peer, error.text())).await?;
            continue;
        }
        // The lines that wait for the lock must see this first.
        socket.set("_closed", true).await?;
        return broken(socket, &peer, &error, &most).await;
    }
    Ok(())
}

async fn broken(socket: &Live<'_>, peer: &Value, error: &HermesError, most: &Value) -> Step<()> {
    if is_a(socket, error, TIMEOUT).await? {
        // The loop works, so the timer ended the wait. The client does not read any more.
        let line = format!(
            "ws send deadline exceeded (socket stalled, loop responsive) peer={} deadline={}s — closing",
            str_of(peer),
            str_of(most)
        );
        log(socket, "warning", [line]).await?;
        return start(socket, "_close_socket", (1011, "send deadline")).await;
    }
    let form = "ws send failed peer=%s error_type=%s error=%s";
    let known = (form, peer, error.class_name(), error.text());
    log(socket, "warning", known).await
}
