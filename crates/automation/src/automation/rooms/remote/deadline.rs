//! A question to another gateway that has one time limit for all its parts: the search for the address, the
//! connection, and each piece of the answer. It never follows the answer to another address.

use serde_json::{Value, json};

use crate::{
    access::ask::{Done, except, is_a, must, things},
    busy::{NONE, made},
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{Bytes, Object, Tuple},
    },
    turn::tools::{
        all_of, each_of, error_of, given, inside, made_with, new, set_all, start_as, tell,
    },
};

macro_rules! here {
    ($name:literal) => {
        concat!("tui_gateway.hosted_room_peer_deadline:", $name)
    };
}

macro_rules! http {
    ($name:literal) => {
        concat!("tui_gateway.hosted_room_peer_http:", $name)
    };
}

const CLOCK: &str = here!("time.monotonic");
const PLAIN: &str = here!("_DeadlineHandler.http_open.<locals>.connection");
const FETCH: &str = here!("open_peer_url.<locals>.fetch");
const CALL: &str =
    "tui_gateway.hosted_room_peer_transport:FailoverHostedRoomPeerClient._delegate.<locals>.call";
const REFUSED: &str = "urllib.error:HTTPError";
/// These arguments stay in Python.
const KEPT: &[&str] = &[
    "args", "budget", "kwargs", "request", "response", "result", "sock", "target",
];

pub(in crate::automation) const RULES: &[Rule] = &[
    flow!(here!("_Budget.__init__"), |call, timeout: f64| async {
        let this = Live::argument(call, "self");
        let end = this.function::<f64>(CLOCK, ()).await? + timeout;
        let rows = [
            ("deadline", end.into()),
            ("lock", made("threading:Lock", &NONE)),
            ("sockets", json!([])),
            ("closed", false.into()),
        ];
        set_all(&this, &rows).await
    }),
    flow!(here!("_Budget.remaining"), |call| async {
        let this = Live::argument(call, "self");
        let left = this.field::<f64>("deadline").await? - this.function::<f64>(CLOCK, ()).await?;
        if this.field("closed").await? || left <= 0.0 {
            return Err(late());
        }
        Ok(left)
    }),
    flow!(here!("_Budget.track"), |call| async {
        let this = Live::argument(call, "self");
        let socket = this.given("sock");
        let keep = async {
            if this.field("closed").await? {
                tell(&socket, "close", ()).await?;
                return Err(late());
            }
            tell(&this, "sockets.append", [&socket]).await
        };
        this.hold("lock", keep).await?;
        Ok(socket)
    })
    .keeps(KEPT),
    flow!(here!("_Budget.connect"), |call| async {
        // The search for the address can take longer than the limit. Then the connection closes before it carries a
        // secret.
        let this = Live::argument(call, "self");
        let left: f64 = this.call("remaining", ()).await?;
        let address = (given("address"), left, given("source_address"));
        let socket = this
            .other(here!("socket.create_connection"))
            .part_of("", address)
            .await?;
        this.part_of("track", [socket]).await
    }),
    flow!(here!("_Budget.close"), |call| async {
        let this = Live::argument(call, "self");
        let close = async {
            this.set("closed", true).await?;
            for socket in things(&this, inside(&this, "sockets")).await? {
                // This also ends a read that waits.
                let end = tell(&socket, "shutdown", [Object::name("socket:SHUT_RDWR")]).await;
                match end {
                    Err(error) if is_a(&this, &error, &["builtins:OSError"]).await? => {}
                    done => done?,
                }
                tell(&socket, "close", ()).await?;
            }
            tell(&this, "sockets.clear", ()).await
        };
        this.hold("lock", close).await
    }),
    flow!(here!("_HTTPSConnection.__init__"), |call| async {
        let this = Live::argument(call, "self");
        let budget = this.given("budget");
        let args = each_of(&this.given("args")).await?;
        let args: Vec<_> = [json!(this)].into_iter().chain(args).collect();
        let start = this.other("http.client:HTTPSConnection.__init__");
        start
            .call_named::<()>("", args, all_of(call, "kwargs").await?.into())
            .await?;
        let rows = [
            ("_budget", json!(budget)),
            ("_create_connection", inside(&budget, "connect")),
        ];
        set_all(&this, &rows).await
    })
    .keeps(KEPT),
    flow!(here!("_HTTPSConnection.connect"), |call| async {
        let this = Live::argument(call, "self");
        this.function::<()>("http.client:HTTPSConnection.connect", [&this])
            .await?;
        // The secure connection takes the place of the plain one.
        this.make("_budget.track", [inside(&this, "sock")])
            .await
            .map(drop)
    }),
    flow!(here!("_DeadlineHandler.__init__"), |call| async {
        let this = Live::argument(call, "self");
        start_as(&this, "urllib.request:HTTPSHandler", Vec::new()).await?;
        this.set("budget", given("budget")).await
    })
    .keeps(KEPT),
    flow!(here!("_DeadlineHandler.http_open"), |call| async {
        let this = Live::argument(call, "self");
        let known = json!({"budget": inside(&this, "budget")});
        let connect = this.callback(PLAIN, known, &["*args", "**kwargs"]).await?;
        this.part_of("do_open", (connect, given("request"))).await
    })
    .keeps(KEPT),
    inner!(PLAIN, |call| async {
        let budget = Live::argument(call, "budget");
        let args = each_of(&budget.given("args")).await?;
        let named = all_of(call, "kwargs").await?.into();
        let client = budget
            .other("http.client:HTTPConnection")
            .part_of_named("", args, named)
            .await?;
        client
            .set("_create_connection", inside(&budget, "connect"))
            .await?;
        Ok::<_, HermesError>(client)
    })
    .keeps(KEPT),
    flow!(here!("_DeadlineHandler.https_open"), |call| async {
        let this = Live::argument(call, "self");
        let budget = json!({"budget": inside(&this, "budget")});
        let connect = made_with(
            "functools:partial",
            &[Object::name(here!("_HTTPSConnection"))],
            budget,
        );
        this.part_of("do_open", (connect, given("request"))).await
    })
    .keeps(KEPT),
    Rule::plain(here!("_NoRedirect.redirect_request"), &[], |_| {
        Some(Value::Null.into())
    }),
    flow!(here!("_fetch"), |call| fetch(call)).keeps(KEPT),
    flow!(here!("open_peer_url"), |call, timeout: f64| open_url(
        call, timeout
    ))
    .keeps(KEPT),
    inner!(FETCH, |call| async {
        let result = Live::argument(call, "result");
        let answer = result.other(here!("_fetch"));
        let answer = answer
            .part_of("", (given("request"), given("budget")))
            .await;
        let done = match except(answer) {
            Ok(Ok(answer)) => tell(&result, "set_result", [answer]).await,
            Ok(Err(error)) => tell(&result, "set_exception", [error]).await,
            Err(end) => Err(end),
        };
        // A search for the address that is late keeps its place until it ends.
        let targets = result.other(here!("_attempt_targets"));
        let forget = async { tell(&targets, "remove", [given("target")]).await };
        result
            .other(here!("_attempt_lock"))
            .hold("", forget)
            .await?;
        done
    })
    .keeps(KEPT),
    flow!(
        http!("_set_response_socket_timeout"),
        |call, remaining: f64| async {
            limit_reads(&Live::argument(call, "response"), remaining).await
        }
    )
    .keeps(KEPT),
    flow!(
        http!("_read_bounded_response"),
        |call, max_bytes: usize, deadline: f64| async {
            read_all(&Live::argument(call, "response"), max_bytes, deadline)
                .await
                .map(Bytes)
        }
    )
    .keeps(KEPT),
    flow!(
        http!("PeerRunsHTTPError.__init__"),
        |call, status_code: Value, error_code: Value| async {
            let this = Live::argument(call, "self");
            start_as(&this, "builtins:RuntimeError", vec![given("message")]).await?;
            let codes = this.other(http!("_REAUTHORIZATION_CODES"));
            let needs = (status_code == 401 || status_code == 403)
                && codes.call("__contains__", [&error_code]).await?;
            let rows = [
                ("retryable", given("retryable")),
                ("ambiguous", given("ambiguous")),
                ("not_admitted", given("not_admitted")),
                ("status_code", status_code),
                ("error_code", error_code),
                ("needs_reauthorization", needs.into()),
            ];
            set_all(&this, &rows).await
        }
    ),
    flow!(
        "tui_gateway.hosted_room_peer_transport:FailoverHostedRoomPeerClient._delegate",
        |call, method: String| async {
            let near = Live::name(call, CALL);
            let known = json!({"method": method});
            let ask = near.callback(CALL, known, &["self", "**kwargs"]).await?;
            let ask = must(ask)?;
            ask.set("__name__", method).await?;
            Ok(ask)
        }
    ),
    inner!(CALL, |call, method: String| async {
        let named = all_of(call, "kwargs").await?.into();
        Live::argument(call, "self")
            .make_named("_call", [method], named)
            .await
    })
    .keeps(KEPT),
];

fn late() -> HermesError {
    HermesError::new("builtins:TimeoutError", "peer request deadline exceeded")
}

/// The object of a value.
async fn itself<'a>(near: &Live<'a>, value: Value) -> Done<Live<'a>> {
    near.other("operator:getitem")
        .part_of("", (json!([value]), 0))
        .await
}

/// Asks the other gateway, and reads its answer to the end. A refusal is an error with the answer in it.
async fn fetch<'a>(call: &'a Call) -> Done<Live<'a>> {
    let request = Live::argument(call, "request");
    let budget = Live::argument(call, "budget");
    request
        .function::<()>("agent.ssl_verify:install_truststore", ())
        .await?;
    let handlers = (
        made(here!("_DeadlineHandler"), &[&budget]),
        made(here!("_NoRedirect"), &NONE),
    );
    let opener = request
        .other("urllib.request:build_opener")
        .part_of("", handlers)
        .await?;
    let left: f64 = budget.call("remaining", ()).await?;
    let limit = json!({"timeout": left});
    let response = match opener.part_of_named("open", [&request], limit).await {
        Err(error) if error.is(REFUSED) => itself(&request, json!(error)).await?,
        response => response?,
    };
    let read = async {
        let code: i64 = response.field("code").await?;
        let most = if code >= 300 {
            http!("MAX_PEER_ERROR_RESPONSE_BYTES")
        } else {
            http!("MAX_PEER_RESPONSE_BYTES")
        };
        let named =
            json!({"max_bytes": Object::name(most), "deadline": inside(&budget, "deadline")});
        let body = request.other(http!("_read_bounded_response"));
        let body = body.part_of_named("", [&response], named).await?;
        let body = made("io:BytesIO", &[body]);
        let (address, headers) = (inside(&request, "full_url"), inside(&response, "headers"));
        if code >= 300 {
            let refusal = (address, code, "peer request refused", headers, body);
            return Err(error_of(&request, REFUSED, refusal).await?);
        }
        let answer = request.other("urllib.response:addinfourl");
        answer.part_of("", (body, headers, address, code)).await
    };
    response.hold("", read).await
}

/// Asks in another thread. The caller waits no longer than its limit, and a gateway has only a few such threads.
async fn open_url<'a>(call: &'a Call, timeout: f64) -> Done<Live<'a>> {
    let request = Live::argument(call, "request");
    let address = request.other("urllib.parse:urlsplit");
    let address = address.part_of("", [inside(&request, "full_url")]).await?;
    let port = match address.field::<Option<u16>>("port").await? {
        Some(port) if port > 0 => port,
        _ if address.field::<String>("scheme").await? == "https" => 443,
        _ => 80,
    };
    let host: Value = address.field("hostname").await?;
    let target = json!(Tuple {
        items: (host, port)
    });
    let budget = request
        .other(here!("_Budget"))
        .part_of("", [timeout])
        .await?;
    let result = new(&request, "concurrent.futures:Future").await?;
    let known = json!({"request": request, "budget": budget, "result": result, "target": target});
    let work = request.callback(FETCH, known, &[]).await?;
    let thread = request.other("agent.memory_provider:spawn_context_thread");
    let name = json!({"name": "room-revoke-http"});
    let thread = thread.part_of_named("", [work], name).await?;
    let targets = request.other(here!("_attempt_targets"));
    let start = async {
        let most: usize = request
            .other(here!("_MAX_OUTSTANDING_ATTEMPTS"))
            .field("")
            .await?;
        let is_open: bool = targets.call("__contains__", [&target]).await?;
        if is_open || targets.call::<usize>("__len__", ()).await? >= most {
            let text = "peer request capacity reached; retry later";
            return Err(HermesError::new("builtins:TimeoutError", text));
        }
        tell(&targets, "add", [&target]).await?;
        let start = tell(&thread, "start", ()).await;
        if let Err(error) = &start
            && error.is("builtins:RuntimeError")
        {
            tell(&targets, "remove", [&target]).await?;
        }
        start
    };
    request
        .other(here!("_attempt_lock"))
        .hold("", start)
        .await?;
    let wait = async {
        let left: f64 = budget.call("remaining", ()).await?;
        result
            .part_of_named("result", (), json!({"timeout": left}))
            .await
    };
    let done = wait.await;
    tell(&budget, "close", ()).await?;
    done
}

/// Gives the connection behind an answer the rest of the time.
async fn limit_reads(response: &Live<'_>, left: f64) -> Done<()> {
    let mut row = vec![itself(response, json!(response)).await?];
    let mut seen = Vec::<Value>::new();
    for _ in 0..5 {
        let mut next = Vec::new();
        for value in row {
            let id: Value = response.function("builtins:id", [&value]).await?;
            if seen.contains(&id) {
                continue;
            }
            seen.push(id);
            if let Some(limit) = value.child("settimeout").await? {
                let set = limit.make("", [left.max(0.001)]).await;
                return match set {
                    Err(error)
                        if is_a(
                            response,
                            &error,
                            &["builtins:OSError", "builtins:ValueError"],
                        )
                        .await? =>
                    {
                        Ok(())
                    }
                    set => set.map(drop),
                };
            }
            for name in ["fp", "raw", "_sock"] {
                next.extend(value.child(name).await?);
            }
        }
        row = next;
    }
    Ok(())
}

/// Reads an answer that has a largest size and a time limit.
async fn read_all(response: &Live<'_>, most: usize, deadline: f64) -> Done<Vec<u8>> {
    const PIECE: usize = 64 * 1024;
    let too_large = async || error_of(response, http!("_PeerResponseTooLarge"), ()).await;
    let too_late = async || error_of(response, http!("_PeerResponseDeadlineExceeded"), ()).await;
    let size = async {
        let size: Value = response.call("headers.get", ["Content-Length"]).await?;
        response.function::<i64>("builtins:int", [size]).await
    };
    // An answer without its size is right.
    let size = except(size.await)?.unwrap_or(-1);
    if usize::try_from(size).is_ok_and(|size| size > most) {
        return Err(too_large().await?);
    }
    let read = match response.child("read1").await? {
        Some(read) => read,
        None => response.part("read").await?,
    };
    let clock = async || response.function::<f64>(http!("time.monotonic"), ()).await;
    let mut body = Vec::new();
    while body.len() <= most {
        let left = deadline - clock().await?;
        if left <= 0.0 {
            return Err(too_late().await?);
        }
        let limit = http!("_set_response_socket_timeout");
        response.function::<()>(limit, (response, left)).await?;
        let piece = match except(read.part_of("", [PIECE.min(most + 1 - body.len())]).await)? {
            Err(error) if clock().await? >= deadline => {
                return Err(too_late().await?.because(&error));
            }
            piece => piece?,
        };
        if !piece.is_true().await? {
            return Ok(body);
        }
        if !piece
            .is_one_of(&["builtins:bytes", "builtins:bytearray"])
            .await?
        {
            let text = "peer returned a non-byte response";
            return Err(HermesError::new("builtins:ValueError", text));
        }
        let Bytes(piece) = response.function("builtins:bytes", [&piece]).await?;
        body.extend(piece);
    }
    Err(too_large().await?)
}
