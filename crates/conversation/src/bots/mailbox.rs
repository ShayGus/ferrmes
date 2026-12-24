//! Messages from a bot to the chat of another bot: `bots.live_delivery`.
//!
//! Only the gateway of a profile can let a message in. What became of the message is in a file of that profile, so
//! that each program can read it.

use std::{
    fs::{self, OpenOptions},
    os::unix::fs::OpenOptionsExt as _,
    path::{Path, PathBuf},
};

use ferrmes_commands::function;
use rustix::fs::stat;
use serde_json::{Map, Value, json};

use crate::{
    files::resolve,
    python::{class_name, equal, is_true, repr},
    rules::{
        Call, HermesError, Rule,
        live::{Live, Scope},
        macros::{inner, plain},
        values::{AnyPath, HermesPath, Object, Plain},
    },
    skins::texts,
    step::{Step, is_a},
};

macro_rules! mail {
    ($name:literal) => {
        concat!("bots.live_delivery:", $name)
    };
}

const REQUEST: &str = mail!("_authority_rpc.<locals>.request");
const OWNER: [&str; 4] = ["profile_home", "session_id", "lease_id", "live_session_id"];
const ENDED: [&str; 4] = ["settled", "failed", "cancelled", "ambiguous"];

type Receipt = Map<String, Value>;

pub const RULES: &[Rule] = &[
    inner!(mail!("_bot_chat_tip"), |call, home: AnyPath| async {
        tip(&near(call), &home.0).await
    }),
    inner!(mail!("bot_chat_target"), |call| async {
        let member = Live::optional(call, "member");
        let near = near(call);
        target(&near.given("store"), &near.given("session_id"), member).await
    }),
    inner!(
        mail!("find_canonical_live_owner"),
        |call, profile_home: AnyPath| async { owner(&near(call), &resolve(&profile_home.0)).await }
    ),
    inner!(mail!("authority_delivery"), |call| async {
        ask(&near(call), "bot_relay.deliver").await
    }),
    inner!(mail!("authority_settle"), |call| async {
        ask(&near(call), "bot_relay.settle").await
    }),
    inner!(mail!("_authority_rpc"), |call, home: AnyPath| async {
        let near = near(call);
        let started = near.other("builtins:list").part_of("", ()).await?;
        let known = json!({
            "home": path(resolve(&home.0)), "method": near.given("method"),
            "params": near.given("params"), "started": started,
        });
        match rpc(&near, known).await {
            Err(error) if !error.is_cancel() && started.length().await? == 0 => {
                Err(HermesError::new(mail!("PreDialError"), error.text()).because(&error))
            }
            done => done,
        }
    }),
    function!(REQUEST, |call| request(&near(&call)).await),
    inner!(
        mail!("_owner"),
        |_call, home: AnyPath, owner: Value| async { pinned(&home.0, &owner) }
    ),
    inner!(mail!("_delivery_id"), |_call, value: Value| async {
        key(&value).map(str::to_owned)
    }),
    plain!(mail!("_root"), &[], |call, home: AnyPath| path(root(
        &home.0
    ))),
    plain!(mail!("_dir_owner"), &[], |call, path: AnyPath| {
        folder_owner(&path.0)
    }),
    inner!(mail!("_unusable"), |call, root: AnyPath| async {
        unusable(&near(call), &root.0).await
    }),
    inner!(mail!("_prepare"), |call, root: AnyPath| async {
        prepare(&near(call), &root.0).await.map(path)
    }),
    inner!(mail!("_locked"), |call, home: AnyPath| async {
        let root = root(&home.0);
        let lock = lock(&near(call), &root).await?;
        let done = call.give::<Value>(path(root)).await;
        lock.leave(done.map(drop)).await
    }),
    inner!(mail!("_read"), |call, path: AnyPath| async {
        receipt(&near(call), &path.0)
            .await
            .map(|record| record.map(from_file))
    }),
    plain!(
        mail!("_ticket_shape_error"),
        &[],
        |call, path: AnyPath, record: Receipt| { shape_error(&path.0, &record) }
    ),
    inner!(mail!("_write"), |call| async {
        let near = near(call);
        let named = json!({"indent": null, "sort_keys": true, "fsync_dir": true, "mode": 0o600});
        near.other(mail!("atomic_json_write"))
            .call_named::<Value>("", (near.given("path"), near.given("record")), named)
            .await
            .map(drop)
    }),
    inner!(mail!("deliver_to_live_owner"), |call| async {
        let near = near(call);
        let named = json!({
            "delivery_id": near.given("delivery_id"), "author": near.given("author"),
            "notification_category": near.given("notification_category"),
        });
        door(&near, mail!("authority_delivery"), named).await
    }),
    inner!(mail!("settle_held_delivery"), |call| async {
        let near = near(call);
        let named =
            json!({"delivery_id": near.given("delivery_id"), "author": near.given("author")});
        door(&near, mail!("authority_settle"), named).await
    }),
    inner!(mail!("_door"), |call,
                            profile_home: AnyPath,
                            owner: Value,
                            message: Value| async {
        let letter = Letter {
            home: profile_home.0,
            owner,
            message,
            id: call.get("delivery_id").unwrap_or_default(),
            author: call.get("author").unwrap_or_default(),
            category: call.get("notification_category").unwrap_or_default(),
        };
        send(&near(call), letter).await
    }),
    inner!(
        mail!("read_delivery_result"),
        |call, profile_home: AnyPath, delivery_id: Value| async {
            let (near, key) = (near(call), key(&delivery_id)?);
            let root = root(&profile_home.0);
            if !root.is_dir() {
                return Ok(None);
            }
            // The lock of the writer: without it a reader can see half of a file.
            let lock = lock(&near, &root).await?;
            let read = receipt(&near, &root.join(format!("{key}.json"))).await;
            let record = lock.leave(read).await?;
            let is_admitted = |record: &Receipt| record.get("admission_id").is_some_and(is_true);
            let record = record.map(|record| {
                if is_admitted(&record) {
                    waiting(record)
                } else {
                    record
                }
            });
            Ok(record.map(from_file))
        }
    ),
    inner!(
        mail!("_poll_receipt"),
        |call, profile_home: AnyPath, delivery_id: Value| async {
            let file = root(&profile_home.0).join(format!("{}.json", key(&delivery_id)?));
            let record = receipt(&near(call), &file).await?;
            Ok(record.map(waiting).map(from_file))
        }
    ),
    function!(mail!("await_delivery_async"), |call| {
        let timeout: Option<f64> = call.get("timeout")?;
        until_end(&near(&call), timeout).await
    }),
];

fn near(call: &Call) -> Live<'_> {
    Live::name(call, mail!("log"))
}

/// A file can have any names in it, also those that the wire uses.
fn from_file(record: Receipt) -> Plain {
    Plain(record.into())
}

fn path(path: PathBuf) -> HermesPath {
    HermesPath { path }
}

fn root(home: &Path) -> PathBuf {
    resolve(home).join("runtime").join("bot_live_delivery")
}

fn wrong(text: impl Into<Value>) -> HermesError {
    HermesError::new("builtins:ValueError", text)
}

async fn has_store<'a>(near: &Live<'a>, home: &Path) -> Step<bool> {
    let scope = near.other("persistence_assembly:profile_scope");
    let scope = scope
        .part_of_named("", (), json!({"home": path(home.into())}))
        .await?;
    near.function("persistence_assembly:store_exists", [scope])
        .await
}

/// The last part of the Bot Chat, or `None` when the profile has none.
async fn tip(near: &Live<'_>, home: &Path) -> Step<Option<String>> {
    if !has_store(near, home).await? {
        return Ok(None);
    }
    let open = near.other("persistence_assembly:open_persistence_reader");
    let scope = open.open("", [path(home.into())], json!({})).await?;
    let store = scope.object()?;
    let work = async {
        let row = store.make("sessions.get_by_title", ["Bot Chat"]).await?;
        let Some(row) = row else {
            return Ok(None);
        };
        let find = store.other(mail!("bot_chat_target"));
        let args = (&store, row.part("session_id").await?);
        find.part_of("", args).await?.field("tip").await
    };
    let found = work.await;
    scope.leave(found).await
}

/// Who answers in a chat, and the last part of it. After a reset the first part of the chat has the title, and a later
/// one has the turn. `member` is a part that must belong to the same chat.
async fn target<'a>(
    store: &Live<'a>,
    chat: &Live<'a>,
    member: Option<Live<'a>>,
) -> Step<Option<Live<'a>>> {
    if !chat.is_true().await? {
        return Ok(None);
    }
    let (owner, parts): (Object, Object) = (
        object(&store.part("bindings.lineage_owner").await?)?,
        object(&store.part("lineage.current_segments").await?)?,
    );
    let find = store.other(mail!("BotChatHead.resolve"));
    let head = find.part_of("", (chat, &owner, &parts)).await?;
    if let Some(member) = member {
        let other = find.part_of("", (member, &owner, &parts)).await?;
        if !head.call::<bool>("matches", [other]).await? {
            return Ok(None);
        }
    }
    Ok(Some(head))
}

fn object(live: &Live<'_>) -> Step<Object> {
    serde_json::from_value(json!(live))
        .map_err(|error| HermesError::new("builtins:TypeError", error.to_string()))
}

async fn owner(near: &Live<'_>, home: &Path) -> Step<Option<Value>> {
    let find = near.other("hermes_cli.gateway_runtime:discover_gateway_endpoint");
    let args = [path(home.into())];
    let found = find.part_of_named("", args, json!({"timeout": 5})).await?;
    let gateway = ready(&found).await?;
    if !has_store(near, home).await? {
        return Ok(None);
    }
    let tip: Option<String> = near
        .function(mail!("_bot_chat_tip"), [path(home.into())])
        .await?;
    let tip = tip.unwrap_or_default();
    Ok(Some(json!({
        "profile_home": home, "session_id": tip, "canonical": true,
        "lease_id": gateway.field::<Value>("instance_id").await?, "live_session_id": tip,
    })))
}

/// The address of a gateway that runs.
async fn ready<'a>(found: &Live<'a>) -> Step<Live<'a>> {
    let state: String = found.field("state").await?;
    let gateway = found.child("endpoint").await?;
    gateway
        .filter(|_| state == "ready")
        .ok_or_else(|| wrong("profile authority is not ready"))
}

async fn ask(near: &Live<'_>, method: &str) -> Step<Value> {
    let args = (near.given("home"), method, near.given("params"));
    near.function(mail!("_authority_rpc"), args).await
}

async fn rpc(near: &Live<'_>, known: Value) -> Step<Value> {
    let work = near.callback(REQUEST, known, &[]).await?;
    let work = work.ok_or_else(|| wrong("no request"))?;
    let work = work.later("", ()).await?;
    // A tool call of the agent has an event loop in its own thread, and there can be only one.
    let run = match near.made_by("asyncio:get_running_loop", ()).await {
        Ok(_) => "tools.context:run_async",
        Err(error) if is_a(near, &error, &["builtins:RuntimeError"]).await? => "asyncio:run",
        Err(error) => return Err(error),
    };
    near.function(run, [work]).await
}

/// Asks the gateway that runs for this home. It never starts one.
async fn request(near: &Live<'_>) -> Step<Value> {
    const CLIENT: &str = "hermes_cli.gateway_client";
    let away = near.other("asyncio:to_thread");
    let home = near.given("home");
    let find = near.other("hermes_cli.gateway_runtime:discover_gateway_endpoint");
    let found = away
        .part_of_named("", (find, &home), json!({"timeout": 5}))
        .await?;
    let gateway = ready(&found).await?;
    let client = |name: &str| near.other(&format!("{CLIENT}:{name}"));
    let ticket = (client("_session_ticket"), &home, &gateway);
    let ticket = away.part_of("", ticket).await?;
    let address = client("gateway_ws_target");
    let address = address.part_of("", (&gateway, ticket)).await?;
    // The gateway is on this computer, so the connection never goes through a proxy.
    let named = json!({"subprotocols": address.item(1).await?, "open_timeout": 10, "proxy": null});
    let dial = near.other("websockets.asyncio.client:connect");
    let socket = dial.open("", [address.item(0).await?], named).await?;
    let talk = async {
        let wire = socket.object()?;
        let own: Value = wire.field("subprotocol").await?;
        let wanted: Value = client("GATEWAY_WS_PROTOCOL").field("").await?;
        if own != wanted {
            return Err(wrong("authority protocol mismatch"));
        }
        let scope = client("GatewayClient").open("", [wire], json!({})).await?;
        let ask = async {
            // After this, nobody knows whether the gateway let the message in.
            near.given("started")
                .call::<Value>("append", [true])
                .await?;
            let params = near.given("params").field::<Receipt>("").await?;
            let rpc = scope.object()?;
            rpc.call_named("rpc", [near.given("method")], params.into())
                .await
        };
        let done = ask.await;
        scope.leave(done).await
    };
    let done = talk.await;
    socket.leave(done).await
}

fn pinned(home: &Path, owner: &Value) -> Step<Receipt> {
    let owner = texts(owner).unwrap_or_default();
    let pin = |name: &str| {
        let value = owner.get(name).and_then(Value::as_str)?;
        // Without a text here the profile has no Bot Chat yet. The gateway makes it.
        let can_be_empty = matches!(name, "session_id" | "live_session_id");
        (can_be_empty || !value.is_empty()).then(|| (name.to_owned(), value.into()))
    };
    let pins: Option<Receipt> = OWNER.into_iter().map(pin).collect();
    let pins = pins.ok_or_else(|| {
        wrong("owner requires profile_home, session_id, lease_id and live_session_id")
    })?;
    if pins["profile_home"].as_str().map(Path::new) != Some(&resolve(home)) {
        return Err(wrong("owner belongs to a different profile home"));
    }
    Ok(pins)
}

fn key(value: &Value) -> Step<&str> {
    let is_key = |text: &&str| {
        (32..=64).contains(&text.len())
            && text
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
    };
    let text = value.as_str().filter(is_key);
    text.ok_or_else(|| wrong("delivery id must be 32 to 64 lowercase hex characters"))
}

/// The name of the user who owns a folder, for the log.
fn folder_owner(folder: &Path) -> String {
    let number = match stat(folder) {
        Ok(state) => state.st_uid,
        Err(error) => {
            let error = HermesError::os(&error.into()).with("filename", json!(folder));
            return format!("unknown ({})", error.text());
        }
    };
    let user = nix::unistd::User::from_uid(number.into()).ok().flatten();
    user.map_or_else(|| format!("uid {number}"), |user| user.name)
}

/// Says once in the log that this program cannot use the folder, and how to repair it.
async fn unusable<'a>(near: &Live<'a>, root: &Path) -> Step<Live<'a>> {
    let (folder, error) = (path(root.into()), near.given("exc"));
    let remedy: String = near
        .function(mail!("unusable_dir_remedy"), [&folder])
        .await?;
    let level = level(near, "_warned_unusable", &folder).await?;
    let text = "bot_live_delivery: mailbox directory %s (owner %s) is not usable by this process (%s); \
                Bot Chat deliveries are paused until it is repaired, other clients are unaffected. To repair, %s";
    let args = (level, text, &folder, folder_owner(root), &error, remedy);
    near.call::<Value>("log", args).await?;
    let text: String = near.function("builtins:str", [&error]).await?;
    let text = format!("bot mailbox directory is not usable: {text}");
    let args = (error.part("errno").await?, text, root);
    near.other(mail!("MailboxUnusable")).part_of("", args).await
}

/// How loud a line in the log is: a warning the first time for this folder.
async fn level(near: &Live<'_>, known: &str, folder: &HermesPath) -> Step<Value> {
    let known = near.other(&format!("bots.live_delivery:{known}"));
    let is_known: bool = known.call("__contains__", [folder]).await?;
    known.call::<Value>("add", [folder]).await?;
    let level = if is_known { "DEBUG" } else { "WARNING" };
    near.other(&format!("logging:{level}")).field("").await
}

/// Makes the folder and the file of its lock, for this user only.
async fn prepare(near: &Live<'_>, root: &Path) -> Step<PathBuf> {
    let is_new = !root.is_dir();
    let parent = root.parent().unwrap_or(root);
    let make = near.other(mail!("make_user_dir"));
    let named = json!({"parents": true, "exist_ok": true});
    make.call_named::<Value>("", [path(parent.into())], named)
        .await?;
    let named = json!({"mode": 0o700, "exist_ok": true});
    let folder = path(root.into());
    make.call_named::<Value>("", [&folder], named).await?;
    let close = near
        .function::<Value>("pathlib:Path.chmod", (&folder, 0o700))
        .await;
    if let Err(error) = close {
        if !is_a(near, &error, &["builtins:OSError"]).await? {
            return Err(error);
        }
        let user: u32 = near.function("os:getuid", ()).await?;
        let of_user = stat(root).map_err(|error| HermesError::os(&error.into()))?;
        if of_user.st_uid != user {
            // Another user controls this folder.
            return Err(error);
        }
        let level = level(near, "_warned_unhardened", &folder).await?;
        let text = "bot_live_delivery: could not harden mailbox directory %s (%s)";
        near.call::<Value>("log", (level, text, &folder, &error))
            .await?;
    }
    if is_new {
        for folder in [Some(parent), parent.parent()].into_iter().flatten() {
            near.function::<Value>(mail!("fsync_directory"), [path(folder.into())])
                .await?;
        }
    }
    let lock = root.join(".lock");
    let mut open = OpenOptions::new();
    let open = open.create(true).truncate(false).write(true).mode(0o600);
    match open.open(&lock) {
        Ok(_) => Ok(lock),
        Err(error) => Err(HermesError::os(&error).with("filename", json!(lock))),
    }
}

/// Holds the folder for this program.
async fn lock<'a>(near: &Live<'a>, root: &Path) -> Step<Scope<'a>> {
    let enter = async {
        let file = near
            .function::<HermesPath>(mail!("_prepare"), [path(root.into())])
            .await?;
        near.other(mail!("_FileLock"))
            .open("", [file], json!({}))
            .await
    };
    match enter.await {
        Ok(scope) => {
            let known = near.other(mail!("_warned_unusable"));
            known.call::<Value>("discard", [path(root.into())]).await?;
            Ok(scope)
        }
        Err(error) if is_a(near, &error, &["builtins:PermissionError"]).await? => {
            let refusal = near.other(mail!("_unusable"));
            let refusal = refusal.part_of("", (path(root.into()), &error)).await?;
            Err(HermesError::made(mail!("MailboxUnusable"), &refusal).because(&error))
        }
        Err(error) => Err(error),
    }
}

/// What a file says about a message, or `None` when it is not there.
async fn receipt(near: &Live<'_>, file: &Path) -> Step<Option<Receipt>> {
    let text = match fs::read(file) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(HermesError::os(&error).with("filename", json!(file))),
    };
    let text = str::from_utf8(&text).map_err(|error| wrong(error.to_string()))?;
    let text = text.trim_start_matches('\u{feff}');
    let record: Value = match crate::python::parse(text) {
        Ok(record) => record,
        // Python has the error with the place in the text.
        Err(_) => near.function::<Plain>("json:loads", [text]).await?.0,
    };
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    match record {
        Value::Object(record) => Ok(Some(record)),
        record => Err(wrong(format!(
            "ticket {name} is not a JSON object ({})",
            class_name(&record)
        ))),
    }
}

/// Why nobody can use this file, or `None` when it is good.
fn shape_error(file: &Path, record: &Receipt) -> Option<String> {
    let name = file.file_stem().unwrap_or_default().to_string_lossy();
    let has = |field: &str, value: &Value| {
        let known = record.get(field).unwrap_or(&Value::Null);
        equal(known, value)
    };
    if !(has("delivery_id", &json!(name)) && has("id", &json!(name))) {
        return Some("id does not match filename".into());
    }
    let status = record.get("status").unwrap_or(&Value::Null);
    let is_known = |status: &str| matches!(status, "queued" | "claimed") || ENDED.contains(&status);
    if !status.as_str().is_some_and(is_known) {
        return Some(format!("unknown status {}", repr(status)));
    }
    let made = record.get("created_at");
    let is_whole =
        |value: Option<&Value>| value.is_some_and(|value| value.is_i64() || value.is_u64());
    if !(is_whole(made) && is_whole(record.get("sequence").or(made))) {
        return Some("created_at/sequence are not integers".into());
    }
    let owner = record.get("owner").and_then(texts).unwrap_or_default();
    let is_text = |name: &&str| {
        let value = owner.get(*name).and_then(Value::as_str);
        value.is_some_and(|value| !value.is_empty())
    };
    (!OWNER.iter().all(is_text)).then(|| "owner pin is incomplete".into())
}

/// An older gateway wrote another word for a message that waits.
fn waiting(mut record: Receipt) -> Receipt {
    if record
        .get("status")
        .is_some_and(|status| status == "canonical")
    {
        record.insert("status".into(), "queued".into());
    }
    record
}

async fn door(near: &Live<'_>, ask: &str, named: Value) -> Step<Value> {
    let args = (
        Object::name(ask),
        near.given("profile_home"),
        near.given("owner"),
        near.given("message"),
    );
    near.other(mail!("_door")).call_named("", args, named).await
}

struct Letter {
    home: PathBuf,
    owner: Value,
    message: Value,
    id: Value,
    author: Value,
    category: Value,
}

/// Gives the message to the gateway of the profile. The same id gives the state of the same message again.
async fn send(near: &Live<'_>, letter: Letter) -> Step<Receipt> {
    let owner = pinned(&letter.home, &letter.owner)?;
    if !letter.message.is_string() {
        return Err(wrong("message must be a string"));
    }
    let is_diagnostic = match letter.category.as_str() {
        Some("result") | None if letter.category.is_string() || letter.category.is_null() => false,
        Some("diagnostic") => true,
        _ => return Err(wrong("invalid notification category")),
    };
    let home = resolve(&letter.home);
    let is_named = home.parent().and_then(Path::file_name) == Some("profiles".as_ref());
    let profile = match home.file_name() {
        Some(name) if is_named => name.to_string_lossy().into_owned(),
        _ => "default".into(),
    };
    let id = if letter.id.is_null() {
        near.other("uuid:uuid4")
            .part_of("", ())
            .await?
            .field("hex")
            .await?
    } else {
        letter.id
    };
    let mut params = Receipt::from_iter([
        ("id".into(), key(&id)?.into()),
        ("profile".into(), profile.into()),
        ("message".into(), letter.message),
    ]);
    if owner["session_id"] != "" {
        params.insert("session_id".into(), owner["session_id"].clone());
    }
    if is_true(&letter.author) {
        params.insert("author".into(), letter.author);
    }
    if is_diagnostic {
        params.insert("notification_category".into(), "diagnostic".into());
    }
    let ask = near.given("call");
    let answer = ask.part_of("", (path(home), params)).await?;
    let mut answer: Receipt = near.function("builtins:dict", [answer]).await?;
    if is_diagnostic {
        answer.insert("notification_category".into(), "diagnostic".into());
    }
    Ok(answer)
}

/// Reads the file again and again until the message has an end, the time is over, or the caller wants to stop.
async fn until_end(near: &Live<'_>, timeout: Option<f64>) -> Step<Value> {
    let clock = async || near.function::<f64>("time:monotonic", ()).await;
    let end = match timeout {
        Some(timeout) => Some(clock().await? + timeout),
        None => None,
    };
    let away = near.other("asyncio:to_thread");
    let stop = near.given_or_none("should_stop");
    loop {
        let args = (
            Object::name(mail!("_poll_receipt")),
            near.given("profile_home"),
            near.given("delivery_id"),
        );
        let record: Value = away.call("", args).await?;
        let is_open = matches!(record["status"].as_str(), Some("queued" | "claimed"));
        if !is_open {
            return Ok(record);
        }
        if let Some(stop) = &stop
            && stop.part_of("", ()).await?.is_true().await?
        {
            return Ok(record);
        }
        let step: f64 = near.other(mail!("_POLL_SECONDS")).field("").await?;
        let step = match end {
            None => step,
            Some(end) => {
                let rest = end - clock().await?;
                if rest <= 0.0 {
                    return Ok(record);
                }
                step.min(rest)
            }
        };
        near.function::<Value>("asyncio:sleep", [step]).await?;
    }
}
