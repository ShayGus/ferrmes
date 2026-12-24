//! The control socket of a gateway, from the outside: other programs of Hermes ask it who runs and what it does. It is
//! a part of `gateway/control_socket.py` of Hermes.
//!
//! A request is one line of JSON, and so is the answer. Then the gateway closes the connection. A program must know if
//! the request arrived, because the gateway can do it only once.

use std::{
    env,
    fs::{self, DirBuilder},
    io::{self, Read, Write},
    os::unix::{
        fs::{DirBuilderExt, MetadataExt, PermissionsExt},
        net::UnixStream,
    },
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use rustix::{
    net::{AddressFamily, SocketAddrUnix, SocketFlags, SocketType, connect, socket_with},
    process::getuid,
};
use serde_json::{Map, Value, json};

use super::{
    homes::{AnyPath, HOMES, Homes, STATUS_FILE, USER, as_path, hash, own, real, user},
    records::{CODE, RECORD, Record, own_record, read},
};
use crate::{
    access::identity::login_of,
    commands::step::new,
    python::{self, OnlyPython, is_true, json_dumps},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Bytes, HermesPath, Plain, Tuple},
    },
};

const SOCKET_FILE: &str = "gateway.sock";
/// The file with the path of the socket, when the socket cannot be in the home.
const POINTER_FILE: &str = "gateway.sock.path";
pub(super) const PROTOCOL: i64 = 1;
/// The longest path of a socket that each system takes.
const LONGEST_PATH: usize = 100;
/// The longest answer. A larger one is an error.
pub(super) const LONGEST_ANSWER: usize = 512 * 1024;

const WINDOWS: &str = "gateway.control_socket:_IS_WINDOWS";
const RUNTIME: &str = "$env:XDG_RUNTIME_DIR";
const TEMPORARY: &str = "gateway.control_socket:tempfile.gettempdir()";
/// What [`place`] needs.
const PLACE: &[&str] = &[USER, WINDOWS, RUNTIME, TEMPORARY];
const SERVICE: &str = "$env:INVOCATION_ID";
const DESKTOP: &str = "$env:HERMES_DESKTOP_MANAGED";
const WORDS: &str = "sys:argv";
const SYSTEM: &str = "sys:platform";
/// What [`starter`] needs.
const STARTER: &[&str] = &[SERVICE, DESKTOP, WORDS, SYSTEM];
const ONLY_SESSIONS: &str = "gateway.run_sessions_only:_active";
const TIME: &str = "gateway.control_socket:time.time()";
const IDENTITY: &[&str] = &[
    RECORD[0],
    RECORD[1],
    RECORD[2],
    RECORD[3],
    HOMES[2],
    HOMES[3],
    CODE,
    SERVICE,
    DESKTOP,
    WORDS,
    SYSTEM,
    ONLY_SESSIONS,
];
const STATUS: &[&str] = &[
    RECORD[2],
    TIME,
    ONLY_SESSIONS,
    "gateway.control_socket:os.getpid()",
];
const CLIENT: &[&str] = &[USER, WINDOWS];

pub(super) const RULES: &[Rule] = &[
    // A handler can wait for a long time, so three kinds of requests have threads of their own.
    flow!(
        "gateway.control_dispatch:ControlRequestDispatcher.__init__",
        |call| async {
            let this = Live::argument(call, "self");
            let threads = |name: &str| {
                let about = json!({"thread_name_prefix": name});
                new("gateway.control_dispatch:ThreadPoolExecutor", (), about)
            };
            this.set("_controls", threads("gateway-control")).await?;
            let verbs = json!({
                "hosted-producer": threads("gateway-hosted-producer"),
                "cron-fire": threads("gateway-cron-fire"),
                "cron-run-now": threads("gateway-cron-run-now"),
            });
            this.set("_by_verb", verbs).await
        }
    ),
    plain!(
        "gateway.control_socket:_home_hash",
        &[USER],
        |call, home: AnyPath| key(call, &home.0)?
    ),
    plain!(
        "gateway.control_socket:_fits_sun_path",
        &[],
        |call, path: HermesPath| fits(&path.path)
    ),
    plain!(
        "gateway.control_socket:_private_directory",
        &[],
        |call, path: HermesPath| { is_private_folder(&path.path).ok()? }
    ),
    plain!(
        "gateway.control_socket:_private_runtime_dir",
        &[RUNTIME, WINDOWS],
        |call| { runtime_folder(call).map(as_path) }
    )
    .alone(),
    plain!(
        "gateway.control_socket:_fallback_socket_path",
        PLACE,
        |call, home: AnyPath| { as_path(place(call, &home.0)?) }
    )
    .alone(),
    plain!(
        "gateway.control_socket:_nothing_listens_at",
        &[],
        |call, path: HermesPath| {
            let answer = open(&path.path, Duration::from_secs(1));
            let kind = answer.err().map(|error| error.kind());
            matches!(
                kind,
                Some(io::ErrorKind::ConnectionRefused | io::ErrorKind::NotFound)
            )
        }
    )
    .alone(),
    Rule::plain(
        "gateway.control_socket:_squat_proof_fallback",
        &[],
        |call| {
            let HermesPath { path } = call.get("bind_path")?;
            Some(match own_place(&path).ok()? {
                Some(path) => Answer::of(&as_path(path))?,
                None => Answer::raises(HermesError::new(
                    "builtins:PermissionError",
                    "fallback control directory is squatted and no private path fits sun_path",
                )),
            })
        },
    )
    .alone(),
    plain!(
        "gateway.control_socket:_publish_pointer",
        &[],
        |call, pointer_file: HermesPath, bind_path: HermesPath| {
            publish(&pointer_file.path, &bind_path.path).ok()?;
        }
    )
    .alone(),
    plain!(
        "gateway.control_socket:resolve_server_socket_path",
        PLACE,
        |call, home: AnyPath| {
            let direct = home.0.join(SOCKET_FILE);
            let items = if fits(&direct) {
                (as_path(direct), None)
            } else {
                (
                    as_path(place(call, &home.0)?),
                    Some(as_path(home.0.join(POINTER_FILE))),
                )
            };
            Tuple { items }
        }
    )
    .alone(),
    plain!(
        "gateway.control_socket:resolve_client_socket_path",
        CLIENT,
        |call, home: AnyPath| { socket_of(call, &home.0).ok()?.map(as_path) }
    )
    .alone(),
    plain!(
        "gateway.control_socket:_detect_supervisor",
        STARTER,
        |call| starter(call)?
    )
    .alone(),
    plain!(
        "gateway.control_socket:_structured_login_subject",
        &[],
        |call, value: String| { login_of(&value).ok()?.is_some() }
    )
    .alone(),
    plain!(
        "gateway.control_socket:launch_supervisor",
        &[],
        |call, identity: Record| {
            // An older gateway writes `none` for two different ways to start it.
            let known = ["launch_supervisor", "supervisor"]
                .iter()
                .filter_map(|name| identity.get(*name)?.as_str());
            known
                .into_iter()
                .find(|name| !name.is_empty() && *name != "none")
                .map(str::to_owned)
        }
    ),
    plain!(
        "gateway.control_socket:build_identify_payload",
        IDENTITY,
        |call| Plain(identity(call)?.into())
    )
    .alone(),
    plain!(
        "gateway.control_socket:build_status_payload",
        STATUS,
        |call| {
            let mut status = read(&own(call)?.join(STATUS_FILE), false)
                .ok()?
                .unwrap_or_default();
            status.insert("protocol".to_owned(), PROTOCOL.into());
            status.insert("answered_at".to_owned(), call.need::<Value>(TIME)?);
            status.insert("answering_pid".to_owned(), call.need::<Value>(STATUS[3])?);
            add_only_sessions(call, &mut status)?;
            Plain(status.into())
        }
    )
    .alone(),
    Rule::plain(
        "gateway.control_socket:query_gateway_control_checked",
        CLIENT,
        |call| {
            let params: Option<Plain> = call.get("params")?;
            let params = params.map(|Plain(params)| params);
            let (answer, has_arrived) = ask(
                call,
                &call.get::<String>("verb")?,
                params,
                call.get("timeout")?,
            )?;
            Answer::of(&Tuple {
                items: (answer.map(|answer| Plain(answer.into())), has_arrived),
            })
        },
    )
    .alone(),
    Rule::plain(
        "gateway.control_socket:query_gateway_control",
        CLIENT,
        |call| {
            let params: Option<Plain> = call.get("params")?;
            request(
                call,
                &call.get::<String>("verb")?,
                params.map(|Plain(params)| params),
            )
        },
    )
    .alone(),
    Rule::plain(
        "gateway.control_socket:_query_unix_socket_with_status",
        CLIENT,
        |call| {
            Answer::of(&Tuple {
                items: line_of(call)?,
            })
        },
    )
    .alone(),
    Rule::plain(
        "gateway.control_socket:_query_unix_socket",
        CLIENT,
        |call| Answer::of(&line_of(call)?.0),
    )
    .alone(),
    Rule::plain("gateway.control_socket:identify_gateway", CLIENT, |call| {
        request(call, "identify", None)
    })
    .alone(),
    Rule::plain(
        "gateway.control_socket:pause_gateway_for_update",
        CLIENT,
        |call| {
            let mut params = Map::new();
            for name in ["force", "only_if_draining"] {
                if is_true(&call.get(name)?) {
                    params.insert(name.to_owned(), true.into());
                }
            }
            request(call, "pause-for-update", Some(params.into()))
        },
    )
    .alone(),
    Rule::plain(
        "gateway.control_socket:cancel_gateway_update_pause",
        CLIENT,
        |call| request(call, "cancel-update-pause", None),
    )
    .alone(),
    Rule::plain(
        "gateway.control_socket:rescan_gateway_profiles",
        CLIENT,
        |call| request(call, "rescan-profiles", None),
    )
    .alone(),
    Rule::plain(
        "gateway.control_socket:request_unserve_profile",
        CLIENT,
        |call| about_profile(call, "unserve-profile"),
    )
    .alone(),
    Rule::plain(
        "gateway.control_socket:request_serve_profile_hot",
        CLIENT,
        |call| about_profile(call, "serve-profile"),
    )
    .alone(),
    Rule::plain(
        "gateway.control_socket:migrate_gateway_profile_identity",
        CLIENT,
        |call| {
            let (old, new): (String, String) = (call.get("old_name")?, call.get("new_name")?);
            request(
                call,
                "migrate-profile-identity",
                Some(json!({"old": old, "new": new})),
            )
        },
    )
    .alone(),
    Rule::plain(
        "gateway.control_socket:purge_gateway_profile_identity",
        CLIENT,
        |call| {
            request(
                call,
                "purge-profile-identity",
                Some(json!({"name": call.get::<String>("name")?})),
            )
        },
    )
    .alone(),
    Rule::plain(
        "gateway.control_socket:reload_gateway_plugins",
        CLIENT,
        |call| {
            let profile: Option<AnyPath> = call.get("profile_home")?;
            let AnyPath(home) = profile.map_or_else(|| call.get("home"), Some)?;
            request(
                call,
                "reload-plugins",
                Some(json!({"home": home.to_str()?})),
            )
        },
    )
    .alone(),
];

/// The part of a name that is different for each home.
fn key(call: &Call, home: &Path) -> Option<String> {
    Some(hash(real(home, user(call).as_deref())?.to_str()?))
}

fn fits(path: &Path) -> bool {
    path.as_os_str().len() <= LONGEST_PATH
}

/// Whether the last six bits of the mode are zero, so that no other user has a right.
fn is_only_for_owner(file: &fs::Metadata) -> bool {
    file.mode().trailing_zeros() >= 6
}

fn is_private_folder(path: &Path) -> io::Result<bool> {
    let folder = fs::symlink_metadata(path)?;
    Ok(folder.is_dir() && folder.uid() == getuid().as_raw() && is_only_for_owner(&folder))
}

/// `$XDG_RUNTIME_DIR`, if it is only for this user. So nobody else can take a name in it before the gateway.
fn runtime_folder(call: &Call) -> Option<PathBuf> {
    let path = call
        .need::<PathBuf>(RUNTIME)
        .filter(|path| path.is_absolute())?;
    let is_windows: bool = call.need(WINDOWS)?;
    (!is_windows && is_private_folder(&path).unwrap_or(false)).then_some(path)
}

/// The place of the socket when the path in the home is too long.
fn place(call: &Call, home: &Path) -> Option<PathBuf> {
    let name = format!("hermes-gw-{}/control.sock", key(call, home)?);
    let is_windows: bool = call.need(WINDOWS)?;
    let folders = [
        runtime_folder(call),
        call.need(TEMPORARY),
        (!is_windows).then(|| PathBuf::from("/tmp")),
    ];
    let paths: Vec<PathBuf> = folders
        .into_iter()
        .flatten()
        .map(|folder| folder.join(&name))
        .collect();
    paths
        .iter()
        .find(|path| fits(path))
        .or(paths.first())
        .cloned()
}

/// Another user made the usual folder first. So the socket gets a folder with a name that nobody can guess. `None`
/// means that its path is too long.
fn own_place(path: &Path) -> io::Result<Option<PathBuf>> {
    let name = path
        .strip_prefix(path.parent().and_then(Path::parent).unwrap_or(path))
        .unwrap_or(path);
    let folder = path
        .ancestors()
        .nth(2)
        .map_or_else(env::temp_dir, Path::to_owned);
    let folder = tempfile::Builder::new()
        .prefix("hgw-")
        .rand_bytes(8)
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir_in(folder)?;
    let path = folder.path().join(name);
    if !fits(&path) {
        return Ok(None);
    }
    if let Some(folder) = path.parent() {
        DirBuilder::new().mode(0o700).create(folder)?;
    }
    // The folder stays.
    let _path = folder.keep();
    Ok(Some(path))
}

/// Writes the path of the socket in one step, because clients already wait for the file. A link there goes away.
fn publish(pointer: &Path, socket: &Path) -> io::Result<()> {
    let folder = pointer.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let mut file = tempfile::Builder::new()
        .prefix(".gateway.sock.path.")
        .tempfile_in(folder)?;
    file.write_all(socket.as_os_str().as_encoded_bytes())?;
    file.persist(pointer)?;
    Ok(())
}

/// The socket of the gateway with this home. An error is a question that only Python can answer.
fn socket_of(call: &Call, home: &Path) -> Result<Option<PathBuf>, OnlyPython> {
    if call.need(WINDOWS) != Some(false) {
        return Err(OnlyPython);
    }
    let direct = home.join(SOCKET_FILE);
    if direct.exists() {
        // A shared folder can keep a socket that does not work any more. Then a private pointer goes before it.
        let is_private = direct
            .symlink_metadata()
            .is_ok_and(|node| is_only_for_owner(&node));
        return if is_private {
            Ok(Some(direct))
        } else {
            Err(OnlyPython)
        };
    }
    let pointer = home.join(POINTER_FILE);
    let target = fs::read_to_string(pointer).unwrap_or_default();
    let target = PathBuf::from(python::strip(target.trim_start_matches('\u{feff}')));
    Ok((!target.as_os_str().is_empty() && target.exists()).then_some(target))
}

/// What started this gateway, from what it got at its start.
fn starter(call: &Call) -> Option<&'static str> {
    if call.need::<String>(SYSTEM)? != "linux" {
        return None;
    }
    let is_set = |name| {
        call.need::<String>(name)
            .is_some_and(|value| !value.is_empty())
    };
    let words: Vec<Value> = call.need(WORDS)?;
    Some(if is_set(SERVICE) {
        "systemd"
    } else if is_set(DESKTOP) {
        "desktop"
    } else if words.iter().any(|word| word == "--external-supervisor") {
        "external"
    } else {
        "manual"
    })
}

/// A gateway that serves only the chats of this computer, and no chat app, says so.
fn add_only_sessions(call: &Call, about: &mut Record) -> Option<()> {
    if call.need(ONLY_SESSIONS)? {
        about.insert("sessions_only".to_owned(), true.into());
    }
    Some(())
}

/// Who this gateway is, for the request `identify`.
fn identity(call: &Call) -> Option<Record> {
    let mut own = own_record(call)?;
    let mut identity = Map::from_iter([("protocol".to_owned(), PROTOCOL.into())]);
    for name in ["kind", "pid", "start_time", "hermes_home"] {
        identity.insert(name.to_owned(), own.remove(name).unwrap_or_default());
    }
    let homes = Homes::of(call)?;
    let label = homes.label(
        identity["hermes_home"]
            .as_str()
            .unwrap_or_default()
            .as_ref(),
    );
    let starter = starter(call)?;
    identity.insert("profile".to_owned(), label.into());
    identity.insert("supervisor".to_owned(), starter.into());
    identity.insert("launch_supervisor".to_owned(), starter.into());
    identity.extend(call.need::<Record>(CODE)?);
    add_only_sessions(call, &mut identity)?;
    let status = read(&homes.own.join(STATUS_FILE), false).ok()?;
    let served = status.and_then(|mut status| status.remove("served_profiles"));
    if let Some(served) =
        served.filter(|served| served.as_array().is_some_and(|served| !served.is_empty()))
    {
        identity.insert("served_profiles".to_owned(), served);
    }
    Some(identity)
}

/// Opens a connection to a socket, or fails at once. The connection waits this long for each part.
fn open(path: &Path, patience: Duration) -> io::Result<UnixStream> {
    // A socket that waits would wait without an end for a gateway that takes no more connections.
    let flags = SocketFlags::CLOEXEC | SocketFlags::NONBLOCK;
    let socket = socket_with(AddressFamily::UNIX, SocketType::STREAM, flags, None)?;
    connect(&socket, &SocketAddrUnix::new(path)?)?;
    let socket = UnixStream::from(socket);
    socket.set_nonblocking(false)?;
    socket.set_read_timeout(Some(patience))?;
    socket.set_write_timeout(Some(patience))?;
    Ok(socket)
}

/// Sends a line and reads the answer: `gateway.control_socket:_read_response_line` of Hermes. The second value is
/// whether the gateway can have the request. After that, nobody may send it again.
fn exchange(path: Option<&Path>, request: &[u8], patience: Duration) -> (Option<Vec<u8>>, bool) {
    let Some(mut socket) = path.and_then(|path| open(path, patience).ok()) else {
        return (None, false);
    };
    let mut read = move || {
        socket.write_all(request)?;
        let end = Instant::now() + patience;
        let (mut answer, mut part) = (Vec::new(), vec![0; 65536]);
        while Instant::now() < end {
            let length = socket.read(&mut part)?;
            answer.extend_from_slice(&part[..length]);
            if length == 0 || part[..length].contains(&b'\n') {
                break;
            }
            if answer.len() > LONGEST_ANSWER {
                return Ok(None);
            }
        }
        let line = answer
            .split(|byte| *byte == b'\n')
            .next()
            .unwrap_or_default();
        Ok::<_, io::Error>((!line.is_empty()).then(|| line.to_vec()))
    };
    (read().ok().flatten(), true)
}

fn line_of(call: &Call) -> Option<(Option<Bytes>, bool)> {
    let (AnyPath(home), Bytes(request)) = (call.get("home")?, call.get("request")?);
    let patience = Duration::try_from_secs_f64(call.get("timeout")?).ok()?;
    let (line, has_arrived) = exchange(socket_of(call, &home).ok()?.as_deref(), &request, patience);
    Some((line.map(Bytes), has_arrived))
}

/// Asks the gateway of the parameter `home`. Without an answer, the caller looks at the files. The second value is
/// whether the request can have arrived.
fn ask(
    call: &Call,
    verb: &str,
    params: Option<Value>,
    patience: f64,
) -> Option<(Option<Record>, bool)> {
    let AnyPath(home) = call.get("home")?;
    let patience = Duration::try_from_secs_f64(patience)
        .ok()
        .filter(|patience| !patience.is_zero())?;
    let mut request = json!({"verb": verb, "id": 1, "protocol": PROTOCOL});
    if let Some(params) = params.filter(is_true) {
        request["params"] = params;
    }
    let request = json_dumps(&request).ok()? + "\n";
    let (line, has_arrived) = exchange(
        socket_of(call, &home).ok()?.as_deref(),
        request.as_bytes(),
        patience,
    );
    let Some(line) = line else {
        return Some((None, has_arrived));
    };
    let answer = String::from_utf8(line)
        .ok()
        .and_then(|line| python::parse(&line).ok());
    let result = answer.filter(|answer| answer.get("ok") == Some(&Value::Bool(true)));
    let result = result.and_then(|mut answer| match answer.get_mut("result")?.take() {
        Value::Object(result) => Some(result),
        _ => None,
    });
    Some((result, true))
}

fn request(call: &Call, verb: &str, params: Option<Value>) -> Option<Answer> {
    let (answer, _) = ask(call, verb, params, call.get("timeout")?)?;
    Answer::of(&answer.map(|answer| Plain(answer.into())))
}

/// A request to serve a profile, or to stop that. `follow` asks for the end of one that is not finished.
fn about_profile(call: &Call, verb: &str) -> Option<Answer> {
    let mut params = json!({"name": call.get::<String>("name")?});
    if is_true(&call.get("follow")?) {
        params["follow"] = true.into();
    }
    let (answer, _) = ask(call, verb, Some(params), 8.0)?;
    Answer::of(&answer.map(|answer| Plain(answer.into())))
}
