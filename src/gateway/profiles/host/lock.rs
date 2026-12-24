//! The lock of the gateway of this computer: who holds it, and what goes away when the gateway ends.
//!
//! Python has the open file of the lock, because Hermes looks for it there. `_handle_terminating_signal` and
//! `_cleanup_role` stay in Python: Python calls them when it ends, and it does not wait for Rust then.

use serde_json::{Value, json};

use super::meeting;
use crate::gateway::{
    access::ask::{Done, except, is_a},
    busy::{NONE, made},
    python::{equal, is_true, parse, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Bytes, NEW, Object, Tuple},
    },
    turn::tools::tell,
};

const ROLE: &str = meeting!("_validated_role");
const KEY: &str = meeting!("_lock_key");
const HANDLES: &str = meeting!("_lock_handles");
const FILE: &str = meeting!("lock_path");
const ROLES: &str = meeting!("_cleanup_roles");
const CLEAN: &str = meeting!("_cleanup_role");
const OLD_HANDLERS: &str = meeting!("_prev_signal_handlers");
const TAKE: &str = "gateway.status:_try_acquire_file_lock";
const FAILED: &str = "builtins:OSError";
/// The most bytes of an answer that the gateway of this computer can need to say who it is.
const LONGEST_ANSWER: usize = 65536;

const KEPT: &[&str] = &["record"];

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    flow!(meeting!("host_state_dir"), |call| async {
        let folder = Live::name(call, "gateway.status:_get_lock_dir");
        folder.call::<Value>("", ()).await
    }),
    flow!(meeting!("process_create_time"), |call, pid: Value| async {
        let time = Live::name(call, "hermes_cli.process_identity:_process_create_time");
        time.call::<Value>("", [pid]).await
    }),
    flow!(
        meeting!("_pid_incarnation_matches"),
        |call, pid: Value, create_time: Value| async {
            let is_same = Live::name(call, "hermes_cli.process_identity:_pid_alive_matches");
            is_same.call::<Value>("", (pid, create_time)).await
        }
    ),
    flow!(meeting!("_boot_time"), |call| async {
        let time = made("psutil:boot_time", &NONE);
        let time = Live::name(call, "builtins:float").call::<Value>("", [time]);
        match except(time.await)? {
            Ok(time) => Ok(Some(time)),
            Err(error) => {
                tracing::debug!("boot time unreadable; legacy record age check skipped: {error}");
                Ok(None)
            }
        }
    }),
    flow!(meeting!("_current_boot_epoch"), |call| async {
        let epoch = Live::name(call, "gateway.drain_control:current_instantiation_epoch");
        match except(epoch.call::<Value>("", ()).await)? {
            Ok(epoch) if is_true(&epoch) => Ok(epoch),
            Ok(_) => Ok("".into()),
            Err(error) => {
                tracing::debug!("boot epoch unreadable; host liveness will not use it: {error}");
                Ok("".into())
            }
        }
    }),
    flow!(KEY, |call, role: String| async {
        let near = Live::name(call, FILE);
        let path = made("builtins:str", &[made(FILE, &[&role])]);
        let full = near.function::<Value>("os.path:abspath", [&path]).await;
        let path: Value = match full {
            Err(error) if is_a(&near, &error, &[FAILED]).await? => {
                near.function("builtins:str", [path]).await?
            }
            full => full?,
        };
        Ok(Tuple {
            items: (role, path),
        })
    }),
    flow!(meeting!("claim_host_lock"), |call| async {
        claim(&Live::name(call, HANDLES)).await
    }),
    flow!(meeting!("release_host_lock"), |call| async {
        let handles = Live::name(call, HANDLES);
        let Some(handle) = handles.make("pop", (own_key(), Value::Null)).await? else {
            return Ok(());
        };
        let release = "gateway.status:_release_file_lock";
        handle.function::<Value>(release, [&handle]).await?;
        close(&handle).await
    }),
    flow!(meeting!("owns_host_lock"), |call| async {
        let handles = Live::name(call, HANDLES);
        Ok(handles.make("get", [own_key()]).await?.is_some())
    }),
    flow!(meeting!("_hold_lock_briefly"), |call| async {
        let near = Live::name(call, HANDLES);
        let handle = match open(&near, made(FILE, &[Object::argument("role")])).await {
            Err(error) if is_a(&near, &error, &[FAILED]).await? => return Ok(None),
            handle => handle?,
        };
        if is_true(&near.function(TAKE, [&handle]).await?) {
            return Ok(Some(handle));
        }
        close(&handle).await?;
        Ok(None)
    }),
    flow!(meeting!("cleanup_on_exit"), |call| async {
        clean_at_end(&Live::name(call, ROLES)).await
    }),
    // A setting that said no is not in use any more.
    plain!(meeting!("_multiplex_profiles_enabled"), &[], || true),
    flow!(meeting!("probe_owner"), |call, timeout: Value| async {
        Box::pin(probe(&Live::argument(call, "record"), timeout)).await
    })
    .keeps(KEPT),
];

/// `_validated_role(role)`.
fn role() -> Value {
    made(ROLE, &[Object::argument("role")])
}

/// The key of the lock of this role in the list of the open files.
fn own_key() -> Value {
    made(KEY, &[role()])
}

/// Opens the file of a lock. Python keeps it open, and the lock goes away with it.
async fn open<'a>(near: &Live<'a>, path: Value) -> Done<Live<'a>> {
    let open = near.other("builtins:open");
    let named = json!({"encoding": "utf-8"});
    open.part_of_named("", (path, "a+"), named).await
}

/// `with suppress(OSError): handle.close()`.
async fn close(handle: &Live<'_>) -> Done<()> {
    match handle.call::<()>("close", ()).await {
        Err(error) if is_a(handle, &error, &[FAILED]).await? => Ok(()),
        closed => closed,
    }
}

/// Takes the lock. A folder that cannot be opened is another thing than another gateway that has the lock.
async fn claim(handles: &Live<'_>) -> Done<Value> {
    let answer = |outcome: &str, error: Option<&HermesError>| {
        let outcome = Object::name(match outcome {
            "acquired" => meeting!("HostLockOutcome.ACQUIRED"),
            "held" => meeting!("HostLockOutcome.HELD_BY_OTHER"),
            _ => meeting!("HostLockOutcome.COULD_NOT_OPEN"),
        });
        let items = (outcome, error);
        json!(Tuple { items })
    };
    let role: String = handles.function(ROLE, [Object::argument("role")]).await?;
    let key: Value = handles.function(KEY, [&role]).await?;
    if handles.make("get", [&key]).await?.is_some() {
        return Ok(answer("acquired", None));
    }
    let path = made("operator:getitem", &(&key, 1));
    let opened = async {
        let folder = meeting!("ensure_host_state_dir");
        handles.function::<Value>(folder, ()).await?;
        open(handles, made("pathlib:Path", &[&path])).await
    };
    let handle = match opened.await {
        Err(error) if is_a(handles, &error, &[FAILED]).await? => {
            let path: String = handles.function("builtins:str", [path]).await?;
            tracing::debug!("host {role} lock could not be opened at {path}: {error}");
            return Ok(answer("not opened", Some(&error)));
        }
        handle => handle?,
    };
    if !is_true(&handles.function(TAKE, [&handle]).await?) {
        close(&handle).await?;
        return Ok(answer("held", None));
    }
    handles.put("", &key, &handle).await?;
    Ok(answer("acquired", None))
}

/// The record and the lock go away when the program ends, also when the system stops it with a signal.
async fn clean_at_end(roles: &Live<'_>) -> Done<()> {
    let role: String = roles.function(ROLE, [Object::argument("role")]).await?;
    if !roles.call::<bool>("__contains__", [&role]).await? {
        tell(roles, "append", [&role]).await?;
        let clean = Object::name(CLEAN);
        roles
            .function::<Value>("atexit:register", (clean, role))
            .await?;
    }
    let own = made("threading:current_thread", &NONE);
    let main = made("threading:main_thread", &NONE);
    if !roles.function::<bool>("operator:is_", (own, main)).await? {
        return Ok(());
    }
    let (signals, old) = (roles.other("signal:__dict__"), roles.other(OLD_HANDLERS));
    for name in ["SIGTERM", "SIGBREAK"] {
        let Some(signal) = signals.make("get", [name]).await? else {
            continue;
        };
        if old.call("__contains__", [&signal]).await? {
            continue;
        }
        let set = async {
            let before = roles.made_by("signal:getsignal", [&signal]).await?;
            let new = Object::name(meeting!("_handle_terminating_signal"));
            roles
                .function::<Value>("signal:signal", (&signal, new))
                .await?;
            old.put("", &signal, before).await
        };
        if let Err(error) = set.await
            && !is_a(
                roles,
                &error,
                &["builtins:ValueError", FAILED, "builtins:RuntimeError"],
            )
            .await?
        {
            return Err(error);
        }
    }
    Ok(())
}

/// Asks the program at the address of the record who it is. A record alone does not say who has the port now.
async fn probe(record: &Live<'_>, timeout: Value) -> Done<Option<Value>> {
    let port: Value = record.field("port").await?;
    if !is_true(&port) {
        return Ok(None);
    }
    let role: Value = record.field("role").await?;
    let host: String = record.function(meeting!("dial_host"), [record]).await?;
    let place = format!("{host}:{}", str_of(&port));
    let connect = record.other("socket:create_connection");
    let address = Tuple {
        items: (&host, &port),
    };
    let limit = json!({"timeout": timeout});
    let connected = connect.within_named("", [address], limit.clone(), async { Ok(()) });
    match connected.await {
        Err(error) if is_a(record, &error, &[FAILED]).await? => {
            let role = str_of(&role);
            tracing::debug!("host {role} owner does not answer at {place}");
            return Ok(None);
        }
        connected => connected?,
    }
    let token: String = record.function(meeting!("read_token"), [&role]).await?;
    let headers = if token.is_empty() {
        json!({})
    } else {
        json!({"X-Hermes-Token": token, "Authorization": format!("Bearer {token}")})
    };
    let path: String = record
        .other(meeting!("HOST_IDENTITY_PATH"))
        .field("")
        .await?;
    let request = made_named(&format!("http://{place}{path}"), &headers);
    let open = record.other("urllib.request:urlopen");
    let asked = async {
        let response = open.open("", [request], limit).await?;
        let answer = response.object()?;
        let work = async {
            if answer.field::<Value>("status").await? != 200 {
                return Ok(None);
            }
            let Bytes(bytes) = answer.call("read", [LONGEST_ANSWER]).await?;
            let text = String::from_utf8_lossy(&bytes).into_owned();
            let no_json = |_| HermesError::new("builtins:ValueError", "the answer is no JSON");
            parse(&text).map(Some).map_err(no_json)
        };
        response.leave(work.await).await
    };
    let answer = match except(asked.await)? {
        Ok(answer) => answer,
        Err(error) => {
            let role = str_of(&role);
            tracing::debug!("host {role} identity probe failed at {place}: {error}");
            return Ok(None);
        }
    };
    let pid: Value = record.field("pid").await?;
    Ok(answer.filter(|answer| {
        let is = |name: &str, known: &Value| equal(answer.get(name).unwrap_or(&Value::Null), known);
        answer.is_object() && is("role", &role) && is("pid", &pid)
    }))
}

/// The request with the secret of the web app of this user.
fn made_named(address: &str, headers: &Value) -> Value {
    json!({
        (NEW.as_str()): "urllib.request:Request", "args": [address], "named": {"headers": headers},
    })
}
