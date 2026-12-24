//! The connection to one client, and the lines of JSON on it.

use serde::Serialize;
use serde_json::{Value, json};

use crate::{
    busy::{NONE, made},
    commands::step::{Step, except, is_a},
    python::write_json_line,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Set, dumped},
    },
    turn::tools::set_all,
};

/// The function that makes a line, and the log for its errors.
pub(super) const LINE: [&str; 2] = [
    "tui_gateway.transport:serialize_frame",
    "tui_gateway.transport:logger",
];
const CURRENT: &str = "tui_gateway.transport:_current_transport";

pub(super) const RULES: &[Rule] = &[
    flow!("tui_gateway.transport:current_transport", |call| async {
        Live::name(call, CURRENT).make("get", NONE).await
    }),
    flow!("tui_gateway.transport:bind_transport", |call| async {
        let client = Live::argument(call, "transport");
        client.other(CURRENT).make("set", [&client]).await
    }),
    flow!("tui_gateway.transport:reset_transport", |call| async {
        let current = Live::name(call, CURRENT);
        current
            .call::<()>("reset", [Live::argument(call, "token")])
            .await
    }),
    flow!(
        "tui_gateway.transport:_raise_unless_peer_gone",
        &[":_PEER_GONE_ERRNOS"],
        |call, exc: HermesError, what: String| async {
            let gone: Option<Set<i64>> = call.need(":_PEER_GONE_ERRNOS");
            let error = Live::argument(call, "exc");
            if !is_gone(&error, &exc, &gone.map_or_default(|gone| gone.items)).await? {
                return Err(exc);
            }
            tracing::debug!("StdioTransport {what} peer gone: {}", exc.text());
            Ok(())
        }
    ),
    flow!(
        "tui_gateway.transport:serialize_frame",
        |call, peer: Value| async {
            let frame = Live::argument(call, "obj");
            line_of(&frame, call.get("obj"), &peer).await
        }
    )
    .alone(),
    flow!("tui_gateway.transport:accepts_encoded", |call| async {
        let write = Live::argument(call, "write");
        write.set("accepts_encoded", true).await?;
        Ok(write)
    }),
    flow!("tui_gateway.transport:write_stamped", |call| async {
        let client = Live::argument(call, "transport");
        let (frame, line) = (client.given("obj"), client.given_or_none("line"));
        let write = client.part("write").await?;
        if let Some(line) = line
            && write.known_field::<Value>("accepts_encoded").await? == Some(true.into())
        {
            let named = json!({"encoded": line});
            return write.call_named::<Value>("", [&frame], named).await;
        }
        write.call("", [&frame]).await
    })
    .keeps(&["obj", "line"]),
    flow!(
        "tui_gateway.transport:StdioTransport.__init__",
        |call| async {
            let client = Live::argument(call, "self");
            let rows = [
                ("_stream_getter", json!(client.given("stream_getter"))),
                ("_lock", json!(client.given("lock"))),
            ];
            set_all(&client, &rows).await
        }
    ),
    flow!(
        "tui_gateway.transport:StdioTransport.write",
        &[":_DISABLE_FLUSH"],
        |call| async {
            let client = Live::argument(call, "self");
            let line = line_for(&client, "stdio", LINE).await?;
            let line = made("operator:add", &(line, "\n"));
            let write = write(&client, line, call.need(":_DISABLE_FLUSH") != Some(true));
            client.hold("_lock", write).await
        }
    )
    .keeps(&["obj", "encoded"]),
    plain!("tui_gateway.transport:StdioTransport.close", &[], || ()),
    flow!(
        "tui_gateway.transport:TeeTransport.__init__",
        |call| async {
            let client = Live::argument(call, "self");
            let rows = [
                ("_primary", json!(client.given("primary"))),
                ("_secondaries", json!(client.given("secondaries"))),
            ];
            set_all(&client, &rows).await
        }
    ),
    flow!("tui_gateway.transport:TeeTransport.write", |call| async {
        let client = Live::argument(call, "self");
        let frame = client.given("obj");
        // The first one is the person. A slow copy must not stop it.
        let is_sent: Value = client.call("_primary.write", [&frame]).await?;
        for copy in client.part("_secondaries").await?.items().await? {
            let _result = except(copy.call::<Value>("write", [&frame]).await)?;
        }
        Ok(is_sent)
    })
    .keeps(&["obj"]),
    flow!("tui_gateway.transport:TeeTransport.close", |call| async {
        let client = Live::argument(call, "self");
        let done = client.call::<Value>("_primary.close", NONE).await;
        for copy in client.part("_secondaries").await?.items().await? {
            let _result = except(copy.call::<Value>("close", NONE).await)?;
        }
        done.map(drop)
    }),
];

/// Whether the error says that the program at the other end is gone. All other errors are faults of this program or of
/// the computer, and somebody must see them.
async fn is_gone(any: &Live<'_>, error: &HermesError, gone: &[i64]) -> Step<bool> {
    if is_a(any, error, &["builtins:BrokenPipeError"]).await? {
        return Ok(true);
    }
    if is_a(any, error, &["builtins:ValueError"]).await? {
        let is_text = is_a(any, error, &["builtins:UnicodeEncodeError"]).await?;
        return Ok(!is_text && error.text().contains("closed file"));
    }
    let number = error.field("errno").as_i64();
    Ok(is_a(any, error, &["builtins:OSError"]).await?
        && number.is_some_and(|number| gone.contains(&number)))
}

/// The line for a message. A message that JSON cannot hold becomes an error with the same id. Without it, the client
/// would wait for the answer forever.
async fn line_of(frame: &Live<'_>, content: Option<Value>, peer: &Value) -> Step<Value> {
    if let Some(Ok(content)) = content.map(dumped) {
        let mut line = Vec::new();
        if write_json_line(&mut line, &content).is_ok()
            && let Ok(line) = String::from_utf8(line)
        {
            return Ok(line.into());
        }
    }
    let write = frame.other("json:dumps");
    let named = json!({"ensure_ascii": false});
    let error = match write.call_named::<Value>("", [frame], named.clone()).await {
        Err(error) => error,
        line => return line,
    };
    if !is_a(
        frame,
        &error,
        &["builtins:TypeError", "builtins:ValueError"],
    )
    .await?
    {
        return Err(error);
    }
    let id: Value = if frame.is_one_of(&["builtins:dict"]).await? {
        frame.call("get", ["id"]).await?
    } else {
        Value::Null
    };
    let (kind, why) = (error.class_name().to_owned(), error.text());
    let log = frame.given("log");
    let form = "frame serialization failed peer=%s id=%s error_type=%s error=%s";
    log.call::<()>("error", (form, peer, &id, kind, &why))
        .await?;
    let answer = json!({
        "jsonrpc": "2.0", "id": id,
        "error": {"code": -32603, "message": format!("response serialization error: {why}")},
    });
    write.call_named("", [answer], named).await
}

/// `encoded or serialize_frame(obj, peer, logger)`. `names` has the function and the logger, because a test can replace
/// them in the module of the caller.
pub(super) async fn line_for(
    client: &Live<'_>,
    peer: impl Serialize,
    [serialize, log]: [&str; 2],
) -> Step<Value> {
    if let Some(line) = client.given_or_none("encoded")
        && line.is_true().await?
    {
        return Ok(json!(line));
    }
    let known = (client.given("obj"), peer, client.other(log));
    client.function(serialize, known).await
}

/// Writes a line to the other program. The result is `false` only if that program is gone.
async fn write(client: &Live<'_>, line: Value, with_flush: bool) -> Step<bool> {
    let stream = client.part_of("_stream_getter", NONE).await?;
    let steps = [("write", vec![line]), ("flush", Vec::new())];
    for (step, args) in steps.into_iter().take(if with_flush { 2 } else { 1 }) {
        if let Err(error) = except(stream.call::<Value>(step, args).await)? {
            let check = "tui_gateway.transport:_raise_unless_peer_gone";
            client.function::<()>(check, (&error, step)).await?;
            return Ok(false);
        }
    }
    Ok(true)
}
