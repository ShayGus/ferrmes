//! A program that lived longer than its gateway, as the next gateway holds it: the socket to it in place of its pipes,
//! and the first words that prove that it is the program from the database.

use serde_json::{Value, json};

use super::value_at;
use crate::{
    access::ask::{Done, is_a},
    automation::tools::refusal,
    busy::made,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Bytes, Object, Tuple},
    },
    turn::tools::{error_of, given, inside, quiet, set_all, tell},
};

macro_rules! detached {
    ($name:literal) => {
        concat!("gateway.session_detached_workers:", $name)
    };
}

const CLOCK: &str = detached!("time.monotonic");
const PSUTIL: &str = "psutil:Error";
/// These arguments stay in Python.
const KEPT: &[&str] = &["self", "sock", "record", "buffer"];

pub(in crate::automation) const RULES: &[Rule] = &[
    flow!(detached!("AdoptedProcess.__init__"), |call| async {
        let this = Live::argument(call, "self");
        let row = |key: &str| made("operator:getitem", &(given("record"), key));
        let socket = this.given("sock");
        let file = |mode: &str| made("operator:call", &(inside(&socket, "makefile"), mode));
        let rows = [
            ("sock", json!(socket)),
            ("pid", row("pid")),
            ("birth", row("birth")),
            ("stdout", file("rb")),
            ("stdin", file("wb")),
            ("stderr", Value::Null),
            ("returncode", Value::Null),
        ];
        set_all(&this, &rows).await?;
        // The two files hold the connection until both close.
        tell(&socket, "close", ()).await
    })
    .keeps(KEPT),
    flow!(detached!("AdoptedProcess._proc"), |call| async {
        let this = Live::argument(call, "self");
        let find = async {
            let program = this.other("psutil:Process");
            let program = program.part_of("", [inside(&this, "pid")]).await?;
            let birth = "hermes_cli.process_identity:worker_birth";
            let birth: Value = this.function(birth, [&program]).await?;
            let is_same = birth == this.field::<Value>("birth").await?;
            Ok(is_same.then_some(program))
        };
        match find.await {
            Err(error) if is_a(&this, &error, &[PSUTIL]).await? => Ok(None),
            found => found,
        }
    }),
    flow!(detached!("AdoptedProcess.poll"), |call| async {
        let this = Live::argument(call, "self");
        if this.child("returncode").await?.is_none() && this.make("_proc", ()).await?.is_none() {
            this.set("returncode", -1).await?;
        }
        this.field::<Value>("returncode").await
    }),
    flow!(
        detached!("AdoptedProcess.wait"),
        |call, timeout: Option<f64>| async {
            let this = Live::argument(call, "self");
            if let Some(program) = this.make("_proc", ()).await? {
                match program.make("wait", [given("timeout")]).await {
                    Err(error) if is_a(&this, &error, &["psutil:TimeoutExpired"]).await? => {
                        let pid = made("builtins:str", &[inside(&this, "pid")]);
                        let args = (pid, timeout.unwrap_or(0.0));
                        let late = error_of(&this, "subprocess:TimeoutExpired", args).await?;
                        return Err(late.because(&error));
                    }
                    Err(error) if is_a(&this, &error, &[PSUTIL]).await? => {}
                    done => done.map(drop)?,
                }
            }
            if this.child("returncode").await?.is_none() {
                this.set("returncode", -1).await?;
            }
            this.field::<Value>("returncode").await
        }
    ),
    flow!(
        detached!("AdoptedProcess._signal"),
        |call, method: String| async {
            let this = Live::argument(call, "self");
            if let Some(program) = this.make("_proc", ()).await? {
                // It can end between the check and the signal.
                quiet(program.make(&method, ()).await)?;
            }
            Ok::<_, HermesError>(())
        }
    ),
    flow!(detached!("AdoptedProcess.terminate"), |call| async {
        tell(&Live::argument(call, "self"), "_signal", ["terminate"]).await
    }),
    flow!(detached!("AdoptedProcess.kill"), |call| async {
        tell(&Live::argument(call, "self"), "_signal", ["kill"]).await
    }),
    flow!(detached!("AdoptedProcess.hangup"), |call| async {
        // The program reads the end of the orders, and waits for the next gateway.
        let this = Live::argument(call, "self");
        or_closed(&this, tell(&this, "stdin.flush", ()).await).await?;
        let end = async {
            let file: i64 = this.call("stdin.fileno", ()).await?;
            let again = json!({"fileno": made("os:dup", &[file])});
            let socket = this
                .other("socket:socket")
                .part_of_named("", (), again)
                .await?;
            let done = tell(&socket, "shutdown", [Object::name("socket:SHUT_WR")]).await;
            tell(&socket, "close", ()).await?;
            done
        };
        or_closed(&this, end.await).await
    }),
    flow!(
        detached!("_wait_for_worker_retry"),
        |call, deadline: f64| async { waits(&Live::argument(call, "record"), deadline).await }
    )
    .keeps(KEPT),
    flow!(
        detached!("_connect_spared_worker"),
        |call, deadline: f64| async { connect(&Live::argument(call, "record"), deadline).await }
    )
    .keeps(KEPT),
    flow!(
        detached!("_set_handshake_timeout"),
        |call, deadline: f64| async {
            let socket = Live::argument(call, "sock");
            let left = time_left(&socket, deadline, "detached_worker_handshake_timeout").await?;
            tell(&socket, "settimeout", [left]).await
        }
    )
    .keeps(KEPT),
    flow!(detached!("_HandshakeReader.__init__"), |call| async {
        let rows = [("_socket", given("sock")), ("_deadline", given("deadline"))];
        set_all(&Live::argument(call, "self"), &rows).await
    })
    .keeps(KEPT),
    plain!(detached!("_HandshakeReader.readable"), &[], |_call| true),
    flow!(detached!("_HandshakeReader.readinto"), |call| async {
        let this = Live::argument(call, "self");
        let buffer = this.given("buffer");
        let limit = (inside(&this, "_socket"), inside(&this, "_deadline"));
        this.function::<()>(detached!("_set_handshake_timeout"), limit)
            .await?;
        let most: usize = buffer.call("__len__", ()).await?;
        let data = this.part_of("_socket.recv", [most]).await?;
        let count: usize = data.call("__len__", ()).await?;
        buffer
            .put("", made("builtins:slice", &[count]), data)
            .await?;
        Ok(count)
    })
    .keeps(KEPT),
    flow!(detached!("_handshake"), |call| async {
        let record = Live::argument(call, "record");
        let most: f64 = record
            .other(detached!("HANDSHAKE_SECONDS"))
            .field("")
            .await?;
        let deadline = record.function::<f64>(CLOCK, ()).await? + most;
        loop {
            let find = detached!("_connect_spared_worker");
            let socket = record.other(find).part_of("", (&record, deadline)).await?;
            match greet(&record, &socket, deadline).await {
                Ok(true) => {
                    return Ok(Tuple {
                        items: (socket, deadline),
                    });
                }
                Ok(false) => {}
                Err(error) => {
                    tell(&socket, "close", ()).await?;
                    return Err(error);
                }
            }
        }
    })
    .keeps(KEPT),
];

/// The connection can be closed already.
async fn or_closed(near: &Live<'_>, done: Done<()>) -> Done<()> {
    match done {
        Err(error) if is_a(near, &error, &["builtins:OSError"]).await? => Ok(()),
        done => done,
    }
}

async fn time_left(near: &Live<'_>, deadline: f64, late: &str) -> Done<f64> {
    let left = deadline - near.function::<f64>(CLOCK, ()).await?;
    let is_late = || HermesError::new("builtins:TimeoutError", late);
    if left > 0.0 { Ok(left) } else { Err(is_late()) }
}

/// Waits a moment for a program that runs, if there is time for it.
async fn waits(record: &Live<'_>, deadline: f64) -> Done<bool> {
    let now = async || record.function::<f64>(CLOCK, ()).await;
    let find = record.other(detached!("_worker_alive"));
    let named = json!({"numeric_uid": true});
    if now().await? >= deadline || !find.call_named::<bool>("", [record], named).await? {
        return Ok(false);
    }
    let left = deadline - now().await?;
    if left <= 0.0 {
        return Ok(false);
    }
    record
        .function::<()>(detached!("time.sleep"), [left.min(0.05)])
        .await?;
    Ok(now().await? < deadline)
}

/// Waits until the program listens. It says nothing to it yet.
async fn connect<'a>(record: &Live<'a>, deadline: f64) -> Done<Live<'a>> {
    loop {
        let kind = ["socket:AF_UNIX", "socket:SOCK_STREAM"].map(Object::name);
        let socket = record.other("socket:socket").part_of("", kind).await?;
        let dial = async {
            let left = time_left(record, deadline, "detached_worker_listener_timeout").await?;
            tell(&socket, "settimeout", [left]).await?;
            let path: Value = value_at(record, "socket").await?;
            tell(&socket, "connect", [path]).await
        };
        let Err(error) = dial.await else {
            return Ok(socket);
        };
        tell(&socket, "close", ()).await?;
        let is_early =
            ["FileNotFoundError", "ConnectionRefusedError"].contains(&error.class_name());
        let again = detached!("_wait_for_worker_retry");
        if !is_early || !record.function::<bool>(again, (record, deadline)).await? {
            return Err(error);
        }
    }
}

/// Checks the other side of the connection. It is `false` when the program closed the connection before its first
/// word: a program that ends can do so, and the next connection can work.
async fn greet(record: &Live<'_>, socket: &Live<'_>, deadline: f64) -> Done<bool> {
    let level = ["socket:SOL_SOCKET", "socket:SO_PEERCRED"].map(Object::name);
    let [level, name] = level;
    let Bytes(peer) = socket.call("getsockopt", (level, name, 12)).await?;
    let number = |place: usize| {
        let bytes = peer.get(place * 4..place * 4 + 4)?;
        bytes.try_into().ok().map(i32::from_ne_bytes)
    };
    let pid: Option<i32> = value_at(record, "pid").await?;
    let user: Option<i32> = record.function("os:getuid", ()).await?;
    if number(0) != pid || number(1) != user {
        return Err(refusal("permission_denied"));
    }
    let first = async {
        let limit = detached!("_set_handshake_timeout");
        record.function::<()>(limit, (socket, deadline)).await?;
        let look = Object::name("socket:MSG_PEEK");
        let Bytes(first) = socket.call("recv", (1, look)).await?;
        let closed = || HermesError::new("builtins:EOFError", "managed_worker_pipe_closed");
        if first.is_empty() {
            Err(closed())
        } else {
            Ok(())
        }
    };
    if let Err(error) = first.await {
        if !["EOFError", "ConnectionResetError"].contains(&error.class_name()) {
            return Err(error);
        }
        tell(socket, "close", ()).await?;
        let again = detached!("_wait_for_worker_retry");
        let is_there: bool = record.function(again, (record, deadline)).await?;
        return if is_there { Ok(false) } else { Err(error) };
    }
    let reader = record.other(detached!("_HandshakeReader"));
    let reader = reader.part_of("", (socket, deadline)).await?;
    let read = async {
        record
            .function::<Value>(detached!("read_frame"), [&reader])
            .await
    };
    let hello = reader.hold("", read).await?;
    let mut expected = json!({"type": "hello"});
    for key in ["pid", "birth", "execution_id", "generation"] {
        expected[key] = value_at(record, key).await?;
    }
    if hello == expected {
        Ok(true)
    } else {
        Err(refusal("permission_denied"))
    }
}
