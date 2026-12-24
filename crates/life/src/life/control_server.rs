//! The control socket of a gateway, from the inside: it opens the socket and answers the requests of other programs. It
//! is a part of `gateway/control_socket.py` of Hermes, with `control_dispatch.py` and a part of `control_resolve.py`.
//!
//! Only this user can open the socket. The rights of the file are the lock on this door, so a folder that cannot keep
//! them does not get a socket.

use std::path::Path;

use rustix::{io::Errno, process::getuid};
use serde::de::IgnoredAny;
use serde_json::{Map, Value, json};

use super::{
    control::{LONGEST_ANSWER, PROTOCOL},
    records::Record,
};
use crate::{
    commands::step::{Step, except, is_a},
    files::resolve,
    python::{self, equal, is_true, json_dumps, repr},
    rules::{
        Answer, HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Bytes, HermesPath, Plain, Tuple},
    },
};

/// The seconds that a client has to send its request, and to take the answer.
const PATIENCE: f64 = 2.0;
/// The longest request.
const LONGEST_REQUEST: usize = 64 * 1024;
const WAIT: &str = "gateway.control_socket:asyncio.wait_for";
const TO_THREAD: &str = "gateway.control_socket:asyncio.to_thread";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.control_socket:GatewayControlServer.__init__",
        |call| async { set_up(&Live::argument(call, "self")).await }
    ),
    flow!(
        "gateway.control_socket:GatewayControlServer.start",
        |call| async {
            let server = Live::argument(call, "self");
            match except(start(&server).await)? {
                Ok(is_open) => Ok(is_open),
                Err(error) => {
                    server.call::<Value>("stop", ()).await?;
                    let text = text_of(&server, &error).await?;
                    tracing::warn!("Gateway control socket failed to start: {text}");
                    Ok::<_, HermesError>(false)
                }
            }
        }
    ),
    flow!(
        "gateway.control_socket:GatewayControlServer._start_posix",
        |call| async { start_here(&Live::argument(call, "self")).await }
    ),
    flow!(
        "gateway.control_socket:GatewayControlServer._bind_posix",
        |call, bind_path: HermesPath, pointer_file: Option<HermesPath>| async {
            let path = bind(
                &Live::argument(call, "self"),
                bind_path,
                pointer_file.is_some(),
            )
            .await?;
            Ok::<_, HermesError>(path)
        }
    ),
    flow!(
        "gateway.control_socket:GatewayControlServer.stop",
        |call| async { stop(&Live::argument(call, "self")).await }
    ),
    flow!(
        "gateway.control_socket:GatewayControlServer.cleanup_files",
        |call| async { clean(&Live::argument(call, "self")).await }
    ),
    flow!(
        "gateway.control_socket:GatewayControlServer.handle_request_line",
        |call, raw: Bytes, peer_subject: Option<String>| async {
            let server = Live::argument(call, "self");
            answer(&server, raw, peer_subject.as_deref())
                .await
                .map(Bytes)
        }
    ),
    flow!(
        "gateway.control_socket:GatewayControlServer._session_ticket",
        |call, request: Plain, peer_subject: Option<String>| async {
            let server = Live::argument(call, "self");
            ticket(
                &server,
                request.0.as_object().unwrap_or(&Map::new()),
                peer_subject.as_deref(),
            )
            .await
        }
    ),
    flow!(
        "gateway.control_socket:GatewayControlServer._posix_peer_subject",
        |call| async {
            let writer = Live::argument(call, "writer");
            match peer(&Live::argument(call, "self"), &writer).await {
                Err(error) if is_a(&writer, &error, &["builtins:OSError"]).await? => Ok(None),
                peer => peer,
            }
        }
    ),
    flow!(
        "gateway.control_socket:GatewayControlServer._handle_connection",
        |call| async {
            let writer = Live::argument(call, "writer");
            let done = connection(
                &Live::argument(call, "self"),
                &Live::argument(call, "reader"),
                &writer,
            )
            .await;
            let done = match done {
                Err(error) if !error.is_cancel() => {
                    if !is_a(&writer, &error, &["builtins:OSError"]).await? {
                        tracing::debug!("Control socket connection handler error: {error}");
                    }
                    Ok(())
                }
                done => done,
            };
            except(writer.call::<Value>("close", ()).await)?.ok();
            done
        }
    ),
    flow!(
        "gateway.control_dispatch:ControlRequestDispatcher.dispatch",
        |call, raw: Bytes| async {
            let own = Live::argument(call, "self");
            let request = String::from_utf8(raw.0.clone())
                .ok()
                .and_then(|raw| python::parse(&raw).ok());
            let verb = request
                .as_ref()
                .and_then(|request| request.get("verb")?.as_str());
            let special = match verb {
                Some(verb) => own.make("_by_verb.get", [verb]).await?,
                None => None,
            };
            let pool = match special {
                Some(pool) => pool,
                None => own.part("_controls").await?,
            };
            let turns = own
                .other("gateway.control_dispatch:asyncio.get_running_loop")
                .part_of("", ())
                .await?;
            turns
                .call::<Value>(
                    "run_in_executor",
                    (pool, own.given("handler"), raw, own.given("peer")),
                )
                .await
        }
    ),
    flow!(
        "gateway.control_dispatch:ControlRequestDispatcher.close",
        |call| async {
            let own = Live::argument(call, "self");
            // Work that did not start never starts. The gateway does not wait for the other work.
            let end = json!({"wait": false, "cancel_futures": true});
            for verb in ["hosted-producer", "cron-fire", "cron-run-now"] {
                if let Some(pool) = own.make("_by_verb.get", [verb]).await? {
                    pool.call_named::<Value>("shutdown", (), end.clone())
                        .await?;
                }
            }
            own.call_named::<Value>("_controls.shutdown", (), end).await
        }
    ),
    plain!(
        "gateway.control_resolve:_requested_home",
        &[],
        |call, request: Record| {
            match requested_home(&request) {
                Ok(home) => home.to_owned(),
                Err(wrong) => return Some(Answer::raises(denied(wrong))),
            }
        }
    ),
    plain!(
        "gateway.control_resolve:_plain_spelling",
        &[],
        |call, home: String| is_plain(&home)
    ),
    flow!(
        "gateway.control_resolve:_in_scope",
        |call, home: HermesPath, own: HermesPath| async {
            if home.path == own.path {
                return Ok(true);
            }
            let name = home.path.file_name().and_then(|name| name.to_str());
            if home.path.parent() != Some(&own.path.join("profiles"))
                || name.is_none_or(|name| name.starts_with('.'))
            {
                return Ok(false);
            }
            let near = Live::argument(call, "home");
            let root = "hermes_cli.gateway_runtime_multiplex:multiplexer_root_for";
            let root: Option<HermesPath> = near.function(root, [home]).await?;
            Ok::<_, HermesError>(root.is_some_and(|root| root.path == own.path))
        }
    ),
];

fn denied(why: &str) -> HermesError {
    HermesError::new("builtins:PermissionError", why)
}

/// `str(error)`. Only Python knows it for its own classes.
async fn text_of(near: &Live<'_>, error: &HermesError) -> Step<String> {
    near.function("builtins:str", [error]).await
}

/// Reads a line with a dictionary in JSON.
async fn request_of(server: &Live<'_>, line: Bytes) -> Step<Record> {
    let known = str::from_utf8(&line.0)
        .ok()
        .and_then(|line| python::parse(line).ok());
    let request = match known {
        Some(request) => request,
        // The errors of these two name the fault.
        None => {
            let line: Option<Live<'_>> = server
                .other("builtins:str")
                .make("", (line, "utf-8"))
                .await?;
            server
                .function("gateway.control_socket:json.loads", [line])
                .await?
        }
    };
    match request {
        Value::Object(request) => Ok(request),
        _ => Err(HermesError::new(
            "builtins:ValueError",
            "request must be a JSON object",
        )),
    }
}

/// Makes the first answer before the socket opens. It takes long in a new program, and a client does not wait so long.
/// It also names the code that this gateway started with, before an update can change the files.
async fn start(server: &Live<'_>) -> Step<bool> {
    let identity = server.other("gateway.control_socket:build_identify_payload");
    server.function::<Value>(TO_THREAD, [identity]).await?;
    let is_windows: Value = server
        .other("gateway.control_socket:_IS_WINDOWS")
        .field("")
        .await?;
    let start = if is_true(&is_windows) {
        "_start_windows"
    } else {
        "_start_posix"
    };
    server.call(start, ()).await
}

type Places = Tuple<(HermesPath, Option<HermesPath>)>;

async fn start_here(server: &Live<'_>) -> Step<bool> {
    if server.child("_request_dispatch").await?.is_none() {
        let pools = server
            .made_by("gateway.control_socket:ControlRequestDispatcher", ())
            .await?;
        server.set("_request_dispatch", pools).await?;
    }
    let home: HermesPath = server.field("_home").await?;
    let find = "gateway.control_socket:resolve_server_socket_path";
    let Places {
        items: (path, mut pointer),
        ..
    } = server.function(find, [&home]).await?;
    let pointer_of = |pointer: &Option<HermesPath>| pointer.clone();
    let path = match server
        .call("_bind_posix", (path, pointer_of(&pointer)))
        .await
    {
        Err(error) if pointer.is_none() && is_no_place(&error) => {
            // The folder of the home cannot have a socket, as with some shared folders of Docker. So the socket goes to
            // the place of a home with a long path.
            if let Some(listener) = server.child("_server").await? {
                listener.call::<Value>("close", ()).await?;
                listener.call::<Value>("wait_closed", ()).await?;
                server.set("_server", ()).await?;
                server.call::<Value>("cleanup_files", ()).await?;
            }
            let why = error
                .field("strerror")
                .as_str()
                .filter(|why| !why.is_empty());
            let why = why.map_or_else(|| error.text(), str::to_owned);
            tracing::warn!(
                "Control socket cannot be used in {} ({why}); listening in a private temp directory",
                home.path.display()
            );
            pointer = Some(HermesPath {
                path: home.path.join("gateway.sock.path"),
            });
            let place = "gateway.control_socket:_fallback_socket_path";
            let path: HermesPath = server.function(place, [&home]).await?;
            server
                .call("_bind_posix", (path, pointer_of(&pointer)))
                .await?
        }
        path => path?,
    };
    let path: HermesPath = path;
    if let Some(pointer) = &pointer {
        server
            .function::<Value>("gateway.control_socket:_publish_pointer", (pointer, &path))
            .await?;
        server.set("_pointer_file", pointer).await?;
        remember(server, pointer).await?;
    }
    tracing::info!(
        "Gateway control socket listening at {}",
        path.path.display()
    );
    Ok(true)
}

/// Whether the file system said that it cannot have a private socket.
fn is_no_place(error: &HermesError) -> bool {
    let number = error.field("errno").as_i64();
    number.is_some_and(|number| {
        [Errno::OPNOTSUPP, Errno::NOTSUP]
            .iter()
            .any(|kind| i64::from(kind.raw_os_error()) == number)
    })
}

fn no_place(why: &str, path: &Path) -> HermesError {
    let number = Errno::OPNOTSUPP.raw_os_error();
    let path = path.to_string_lossy();
    HermesError::new("builtins:OSError", number)
        .with("errno", number)
        .with("strerror", why)
        .with("filename", path.as_ref())
}

/// What `lstat` says: the mode, the number, the device, and the user.
struct Node {
    mode: i64,
    number: i64,
    device: i64,
    user: i64,
}

impl Node {
    async fn of(server: &Live<'_>, path: &HermesPath) -> Step<Self> {
        let status = server
            .other("pathlib:Path")
            .part_of("lstat", [path])
            .await?;
        let Tuple { items, .. }: Tuple<Vec<Value>> =
            server.function("builtins:tuple", [status]).await?;
        let field = |index: usize| items.get(index).and_then(Value::as_i64).unwrap_or(-1);
        Ok(Self {
            mode: field(0),
            number: field(1),
            device: field(2),
            user: field(4),
        })
    }

    const fn is_socket(&self) -> bool {
        self.mode & 0o170_000 == 0o140_000
    }

    fn is_own(&self) -> bool {
        self.user == i64::from(getuid().as_raw())
    }
}

/// Keeps which file this gateway made. At its end it removes no other one.
async fn remember(server: &Live<'_>, path: &HermesPath) -> Step<()> {
    let node = Node::of(server, path).await?;
    let items = (node.device, node.number);
    server.put("_file_identities", path, Tuple { items }).await
}

/// Opens the socket at this path, or in a folder with a secret name when another user has the usual one. Returns the
/// path. The caller has the lock of the gateway, so a file at the path is an old one.
async fn bind(server: &Live<'_>, path: HermesPath, is_outside: bool) -> Step<HermesPath> {
    let mut path = path;
    let near = |path: &HermesPath| path.clone();
    let paths = server.other("pathlib:Path");
    if is_outside && let Some(folder) = path.path.parent().map(Path::to_owned) {
        let folder = HermesPath { path: folder };
        match paths
            .call_named::<Value>("mkdir", [&folder], json!({"mode": 0o700}))
            .await
        {
            Err(error) if is_a(server, &error, &["builtins:FileExistsError"]).await? => {}
            made => drop(made?),
        }
        let is_private: bool = server
            .function("gateway.control_socket:_private_directory", [&folder])
            .await?;
        if !is_private {
            tracing::warn!(
                "Fallback control directory {} is not private; using a fresh one",
                folder.path.display()
            );
            path = server
                .function(
                    "gateway.control_socket:_squat_proof_fallback",
                    [near(&path)],
                )
                .await?;
            let root = path
                .path
                .ancestors()
                .nth(2)
                .unwrap_or(&path.path)
                .to_owned();
            server
                .set("_fallback_root", HermesPath { path: root })
                .await?;
        }
    }
    if paths.call("is_symlink", [&path]).await? {
        return Err(denied("control socket cannot be a symlink"));
    }
    if paths.call("exists", [&path]).await? {
        let node = Node::of(server, &path).await?;
        if !node.is_own() {
            return Err(denied("control socket belongs to another user"));
        }
        if let Err(error) = paths.call::<Value>("unlink", [&path]).await {
            let is_refused =
                error.field("errno").as_i64() == Some(Errno::INVAL.raw_os_error().into());
            if !is_refused || !node.is_socket() {
                return Err(error);
            }
            return Err(
                no_place("filesystem cannot remove stale control socket", &path.path)
                    .because(&error),
            );
        }
    }
    // Nobody else can open the socket, also not in the moment before it gets its rights.
    let mask: i64 = server
        .function("gateway.control_socket:os.umask", [0o177])
        .await?;
    let open = listen(server, &path).await;
    server
        .function::<Value>("gateway.control_socket:os.umask", [mask])
        .await?;
    open?;
    let change: Step<Value> = server
        .function("gateway.control_socket:os.chmod", (&path, 0o600))
        .await;
    if let Err(error) = change
        && !is_a(server, &error, &["builtins:OSError"]).await?
    {
        return Err(error);
    }
    let node = Node::of(server, &path).await?;
    if !node.is_socket() || !node.is_own() {
        return Err(denied(
            "control socket must be a socket owned by the gateway user",
        ));
    }
    server.set("_bind_path", &path).await?;
    let items = (node.device, node.number);
    server
        .put("_file_identities", &path, Tuple { items })
        .await?;
    if node.mode & 0o077 != 0 {
        return Err(no_place(
            "filesystem cannot keep control socket private",
            &path.path,
        ));
    }
    Ok(path)
}

async fn listen(server: &Live<'_>, path: &HermesPath) -> Step<()> {
    let text = path.path.to_string_lossy();
    // Hermes removes the file, because a shared folder can refuse that.
    let how = json!({"path": text, "cleanup_socket": false});
    let open = async || {
        let listener = server.other("gateway.control_socket:asyncio.start_unix_server");
        let listener = listener
            .part_of_named("", [server.part("_handle_connection").await?], how.clone())
            .await?;
        server.set("_server", listener).await
    };
    match open().await {
        Err(error)
            if error.field("errno").as_i64() == Some(Errno::ADDRINUSE.raw_os_error().into()) =>
        {
            // Such a folder can also hide an old socket. If nobody answers there, a new one takes its place.
            let is_free: bool = server
                .function("gateway.control_socket:_nothing_listens_at", [path])
                .await?;
            if !is_free {
                return Err(error);
            }
            match server
                .function::<Value>("gateway.control_socket:os.unlink", [path])
                .await
            {
                Err(error) if is_a(server, &error, &["builtins:FileNotFoundError"]).await? => {}
                removed => drop(removed?),
            }
            open().await
        }
        done => done,
    }
}

async fn stop(server: &Live<'_>) -> Step<()> {
    if let Some(tickets) = server.child("ticket_store").await? {
        tickets.call::<Value>("revoke", ()).await?;
    }
    if let Some(listener) = server.child("_server").await? {
        listener.call::<Value>("close", ()).await?;
        except(listener.call::<Value>("wait_closed", ()).await)?.ok();
    }
    if let Some(pipe) = server.child("_pipe_server").await? {
        except(
            server
                .function::<Value>(TO_THREAD, [pipe.part("close").await?])
                .await,
        )?
        .ok();
    }
    server.set("_server", ()).await?;
    server.set("_pipe_server", ()).await?;
    if let Some(pools) = server.child("_request_dispatch").await? {
        pools.call::<Value>("close", ()).await?;
        server.set("_request_dispatch", ()).await?;
    }
    server.call("cleanup_files", ()).await
}

/// Removes the files of the socket, but only the ones that this gateway made.
async fn clean(server: &Live<'_>) -> Step<()> {
    let known = async |work: Step<()>| match work {
        Err(error) if is_a(server, &error, &["builtins:OSError"]).await? => Ok(()),
        done => done,
    };
    for name in ["_bind_path", "_pointer_file"] {
        let Some(path): Option<HermesPath> = server.field(name).await? else {
            continue;
        };
        let work = async {
            let node = Node::of(server, &path).await?;
            let made: Option<Tuple<(i64, i64)>> =
                server.call("_file_identities.get", [&path]).await?;
            if made.is_some_and(|made| made.items == (node.device, node.number)) {
                server
                    .other("pathlib:Path")
                    .call::<Value>("unlink", [&path])
                    .await?;
            }
            Ok(())
        };
        known(work.await).await?;
    }
    server.call::<Value>("_file_identities.clear", ()).await?;
    let root: Option<HermesPath> = server.field("_fallback_root").await?;
    if let Some(root) = root {
        let home: HermesPath = server.field("_home").await?;
        let key: String = server
            .function("gateway.control_socket:_home_hash", [home])
            .await?;
        // A folder with other files stays.
        let folder = root.path.join(format!("hermes-gw-{key}"));
        if std::fs::remove_dir(folder).is_ok() {
            std::fs::remove_dir(&root.path).ok();
        }
        server.set("_fallback_root", ()).await?;
    }
    Ok(())
}

/// Answers a request with one line. It never fails.
async fn answer(server: &Live<'_>, line: Bytes, peer: Option<&str>) -> Step<Vec<u8>> {
    let request = except(request_of(server, line).await)?;
    let id = request.as_ref().ok().and_then(|request| request.get("id"));
    let id = id.filter(|id| !id.is_null());
    let json = server.other("gateway.control_socket:json.dumps");
    let done = match &request {
        Ok(request) => except(result(server, request, peer).await)?,
        Err(error) => Err(error.clone()),
    };
    let mut response = match done {
        Ok(Reply::Unknown { verb, known }) => json!({
            "ok": false, "error": format!("unknown verb: {}", repr(&verb)), "protocol": PROTOCOL,
            "supported_verbs": known,
        }),
        Ok(Reply::Known(result)) => json!({"ok": true, "protocol": PROTOCOL, "result": result}),
        Err(error) => {
            let name: String = server
                .function("storage_user_copy:error_type_name", [&error])
                .await?;
            let text = text_of(server, &error).await?;
            json!({"ok": false, "error": format!("{name}: {text}"), "protocol": PROTOCOL})
        }
    };
    if let Some(id) = id {
        response["id"] = json!(Plain(id.clone()));
    }
    let as_text = json!({"default": server.other("builtins:str")});
    let mut line = match except(json.call_named::<String>("", [response], as_text).await)? {
        Ok(line) => line,
        Err(_) => r#"{"ok": false, "error": "response serialization failed"}"#.to_owned(),
    };
    if line.len() > LONGEST_ANSWER {
        // The client must not take a long answer for the end of the gateway.
        let mut long = json!({
            "ok": false, "error": "response_too_large", "code": "response_too_large", "limit": LONGEST_ANSWER,
            "protocol": PROTOCOL,
        });
        let is_short = |id: &&Value| match id {
            Value::String(id) => id.chars().count() <= 128,
            Value::Number(id) => !id.is_f64(),
            Value::Bool(_) => true,
            _ => false,
        };
        if let Some(id) = id.filter(is_short) {
            long["id"] = id.clone();
        }
        line = json_dumps(&long).unwrap_or_default();
    }
    Ok((line + "\n").into_bytes())
}

enum Reply<'a> {
    /// What the handler gives. It stays in Python, because it can have any object.
    Known(Option<Live<'a>>),
    Unknown {
        verb: Value,
        known: Vec<String>,
    },
}

/// The names that a request can have.
const ENVELOPE: [&str; 4] = ["protocol", "verb", "id", "params"];

fn has_only(what: &Record, names: &[&str]) -> bool {
    what.keys().all(|name| names.contains(&name.as_str()))
}

fn is_protocol(request: &Record) -> bool {
    request
        .get("protocol")
        .is_some_and(|protocol| equal(protocol, &PROTOCOL.into()))
}

async fn result<'a>(server: &Live<'a>, request: &Record, peer: Option<&str>) -> Step<Reply<'a>> {
    let verb = request.get("verb").cloned().unwrap_or_default();
    let handler = match verb.as_str() {
        Some(verb) => {
            if let Some(private) = server.make("private_handlers.get", [verb]).await? {
                let params = request.get("params").filter(|params| params.is_object());
                let peer = peer.filter(|peer| !peer.is_empty() && is_protocol(request));
                let (Some(params), Some(peer), true) = (params, peer, has_only(request, &ENVELOPE))
                else {
                    return Err(denied("authenticated private request required"));
                };
                return private
                    .make("", (Plain(params.clone()), peer))
                    .await
                    .map(Reply::Known);
            }
            if verb == "resolve-profile"
                && let Some(resolve) = server.child("resolve_handler").await?
            {
                let home: HermesPath = server.field("_home").await?;
                return resolve
                    .make("", (Plain(request.clone().into()), home))
                    .await
                    .map(Reply::Known);
            }
            if verb == "session-ticket" {
                let ticket = ticket(server, request, peer).await?;
                return server
                    .other("builtins:dict")
                    .make("", [ticket])
                    .await
                    .map(Reply::Known);
            }
            server.make("_handlers.get", [verb]).await?
        }
        None => None,
    };
    let Some(handler) = handler else {
        let known = server
            .function("builtins:sorted", [server.part("_handlers").await?])
            .await?;
        return Ok(Reply::Unknown { verb, known });
    };
    let about = server
        .other("gateway.control_socket:inspect.signature")
        .part_of("", [&handler])
        .await?;
    let answer = if about.call("parameters.__contains__", ["params"]).await? {
        let params = request.get("params").filter(|params| params.is_object());
        handler
            .make("", [Plain(params.cloned().unwrap_or_else(|| json!({})))])
            .await
    } else {
        handler.make("", ()).await
    };
    answer.map(Reply::Known)
}

const NEEDED: [&str; 3] = ["profile_id", "instance_id", "purpose"];
const TICKET: [&str; 7] = [
    "profile_id",
    "instance_id",
    "purpose",
    "scope",
    "subject",
    "restart_wait",
    "via",
];

/// A ticket opens one connection to the chats of this gateway.
async fn ticket(server: &Live<'_>, request: &Record, peer: Option<&str>) -> Step<Value> {
    let store = server.child("ticket_store").await?;
    let (Some(peer), Some(store)) = (peer.filter(|peer| !peer.is_empty()), store) else {
        return Err(denied("authenticated runtime bootstrap unavailable"));
    };
    if !has_only(request, &ENVELOPE) || !is_protocol(request) {
        return Err(denied("invalid bootstrap envelope"));
    }
    let login: Value = server
        .other("gateway.runtime_bootstrap:DASHBOARD_LOGIN")
        .field("")
        .await?;
    let params = request
        .get("params")
        .and_then(Value::as_object)
        .filter(|params| {
            has_only(params, &TICKET)
                && NEEDED.iter().all(|name| params.contains_key(*name))
                && params
                    .get("restart_wait")
                    .is_none_or(|wait| wait == "refuse")
                && params.get("via").is_none_or(|via| *via == login)
        });
    let Some(params) = params else {
        return Err(denied("invalid bootstrap parameters"));
    };
    let instance: Value = store.field("instance_id").await?;
    if !equal(&params["instance_id"], &instance) {
        return Err(denied("stale runtime instance"));
    }
    // The dashboard can ask for one of its users. Only the long form of a login is such a name, because a short one
    // such as `admin` can also be the name of another person in the store.
    let subject = match params.get("subject") {
        None => peer,
        Some(subject) => {
            let subject = subject
                .as_str()
                .filter(|subject| !subject.is_empty() && subject.chars().count() <= 256);
            let is_login = "gateway.control_socket:_structured_login_subject";
            match subject {
                Some(subject) if server.function(is_login, [subject]).await? => subject,
                _ => return Err(denied("invalid bootstrap subject")),
            }
        }
    };
    if subject.chars().count() > 256 {
        return Err(denied("invalid bootstrap subject"));
    }
    let given = |name: &str| Plain(params.get(name).cloned().unwrap_or_default());
    let scope = if params.contains_key("scope") {
        given("scope")
    } else {
        Plain("profile".into())
    };
    let ticket = json!({
        "profile_id": given("profile_id"), "subject": subject, "purpose": given("purpose"), "scope": scope,
        "refuse_restart_wait": params.contains_key("restart_wait"), "via": given("via"),
    });
    let ticket: Value = store.call_named("mint", (), ticket).await?;
    Ok(json!({
        "ticket": ticket,
        "expires_in_seconds": 30,
        "instance_id": instance,
        "profile_id": given("profile_id"),
        "runtime_protocol": 1,
    }))
}

/// The user at the other end of the connection, if it is this user and the home is safe. Without that, the client can
/// ask only the simple things.
async fn peer(server: &Live<'_>, writer: &Live<'_>) -> Step<Option<String>> {
    let home: HermesPath = server.field("_home").await?;
    let node = Node::of(server, &home).await?;
    let is_folder = node.mode & 0o170_000 == 0o040_000;
    if resolve(&home.path) != home.path || !is_folder || !node.is_own() {
        return Ok(None);
    }
    if node.mode & 0o022 != 0 {
        // Others can write there. It can still be a group with only this user.
        let status = server
            .other("pathlib:Path")
            .part_of("lstat", [&home])
            .await?;
        let is_unsafe = "hermes_cli.gateway_runtime_discovery:home_mode_unsafe";
        if server.function(is_unsafe, (status, &home)).await? {
            return Ok(None);
        }
    }
    let socket = writer.make("get_extra_info", ["socket"]).await?;
    let user = "hermes_cli.gateway_runtime_discovery:socket_peer_uid";
    let user: Option<u32> = server.function(user, [socket]).await?;
    Ok(user
        .filter(|user| *user == getuid().as_raw())
        .map(|user| format!("uid:{user}")))
}

async fn connection(server: &Live<'_>, reader: &Live<'_>, writer: &Live<'_>) -> Step<()> {
    let patience = || json!({"timeout": PATIENCE});
    let wait = server.other(WAIT);
    let Bytes(mut line) = wait
        .call_named("", [reader.later("readline", ()).await?], patience())
        .await?;
    if line.is_empty() || line.len() > LONGEST_REQUEST {
        return Ok(());
    }
    let Some(pools) = server.child("_request_dispatch").await? else {
        return Ok(());
    };
    while line.last() == Some(&b'\n') {
        line.pop();
    }
    let handler = server.part("handle_request_line").await?;
    let peer: Value = server.call("_posix_peer_subject", [writer]).await?;
    let answer: Value = pools.call("dispatch", (handler, Bytes(line), peer)).await?;
    writer.call::<Value>("write", [answer]).await?;
    wait.call_named::<Value>("", [writer.later("drain", ()).await?], patience())
        .await?;
    Ok(())
}

/// The home in a request `resolve-profile`. The error says what is wrong.
fn requested_home(request: &Record) -> Result<&str, &'static str> {
    let is_number = |value: &Value| value.is_i64() || value.is_u64();
    let is_id =
        |id: &Value| is_number(id) || id.as_str().is_some_and(|id| id.chars().count() <= 128);
    let is_right = has_only(request, &ENVELOPE)
        && request
            .get("protocol")
            .is_some_and(|protocol| is_number(protocol) && *protocol == PROTOCOL)
        && request.get("id").is_none_or(is_id);
    let params = request
        .get("params")
        .and_then(Value::as_object)
        .filter(|_| is_right);
    let params = params.ok_or("invalid resolve envelope")?;
    let home = params.get("home").and_then(Value::as_str).filter(|home| {
        let length = home.chars().count();
        params.len() == 1 && (1..=4096).contains(&length) && !home.contains('\0') && is_plain(home)
    });
    home.ok_or("invalid resolve parameters")
}

/// Whether a path has no `.`, no `..` and no empty part. So it names only one place.
fn is_plain(home: &str) -> bool {
    home.strip_prefix('/')
        .is_some_and(|rest| rest.split('/').all(|part| !matches!(part, "" | "." | "..")))
}

/// Sets the fields of a new server.
async fn set_up(server: &Live<'_>) -> Step<()> {
    let home = if let Some(home) = server.given("home").child("").await? {
        home
    } else {
        let home = server.other("gateway.status:_get_process_hermes_home");
        home.part_of("", ()).await?
    };
    // A client refuses a path with a link in it.
    let path = server.other("gateway.control_socket:Path");
    let home = path
        .part_of("", [home])
        .await?
        .part_of("resolve", ())
        .await?;
    server.set("_home", home).await?;
    for name in [
        "ticket_store",
        "resolve_handler",
        "_server",
        "_pipe_server",
        "_request_dispatch",
        "_bind_path",
        "_pointer_file",
        "_fallback_root",
    ] {
        server.set(name, ()).await?;
    }
    for name in ["private_handlers", "_file_identities"] {
        server.set(name, json!({})).await?;
    }
    let handlers = json!({
        "identify": server.other("gateway.control_socket:build_identify_payload"),
        "status": server.other("gateway.control_socket:build_status_payload"),
    });
    server.set("_handlers", handlers).await?;
    if let Some(more) = server.given("verb_handlers").child("").await? {
        server
            .call::<IgnoredAny>("_handlers.update", [more])
            .await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_home_has_one_name() {
        assert!(is_plain("/home/user/.hermes"));
        for home in [
            "",
            "/",
            "home",
            "/home//user",
            "/home/",
            "/home/../x",
            "/./home",
        ] {
            assert!(!is_plain(home), "{home}");
        }
    }
}
