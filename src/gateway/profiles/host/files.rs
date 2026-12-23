//! The files of the gateway of this computer: its record, and the secret of its web app. They belong to the user, and
//! no other user may write or read them.

use std::{
    fs::{self, Permissions},
    io::{self, Write},
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::Path,
};

use base16ct::lower;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tempfile::Builder;

use super::{attach, meeting};
use crate::gateway::{
    profiles::{
        http::{ask, is_a, later, made, part_of, together},
        served::quiet,
    },
    python::{is_true, strip},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{HermesPath, Object, PlainRef, Truth},
    },
};

const FOLDER: &str = meeting!("host_state_dir");
const MAKE_FOLDER: &str = meeting!("ensure_host_state_dir");
const RECORD: &str = meeting!("record_path");
const TOKEN: &str = meeting!("token_path");
const READ: &str = meeting!("read_record");
const WRITE_TOKEN: &str = meeting!("_write_private_text");
const FORGET: &str = meeting!("_invalidate_attach_cache");
const VERSION: &str = meeting!("HOST_PROTOCOL_VERSION");

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(MAKE_FOLDER, &[], |call| {
        Box::pin(async move { Some(Answer::result(folder(&call).await)) })
    }),
    Rule::flow(meeting!("_record_is_own"), &[], |call| {
        Box::pin(async move {
            let HermesPath { path } = call.get("path")?;
            Some(Answer::result(is_own(&call, &path).await))
        })
    }),
    Rule::plain(RECORD, &[], |_| Some(file("json").into())),
    Rule::plain(meeting!("lock_path"), &[], |_| Some(file("lock").into())),
    Rule::plain(TOKEN, &[], |_| Some(file("token").into())),
    Rule::plain(meeting!("token_fingerprint"), &[], |call| {
        let token: String = call.get("token")?;
        Some(fingerprint(&token).into())
    }),
    Rule::flow(READ, &[], |call| {
        Box::pin(async move { Some(Answer::result(read(&call).await)) })
    }),
    Rule::flow(meeting!("read_token"), &[], |call| {
        Box::pin(async move { Some(Answer::result(token(&call).await)) })
    }),
    Rule::flow(meeting!("record_token_is_consistent"), &[], |call| {
        Box::pin(async move { Some(Answer::result(has_its_token(&call).await)) })
    }),
    Rule::plain(WRITE_TOKEN, &[], |call| {
        let HermesPath { path } = call.get("path")?;
        let text: String = call.get("text")?;
        let done = write_private(&path, &text).map(|()| Value::Null);
        Some(Answer::result(
            done.map_err(|error| HermesError::os(&error)),
        ))
    }),
    Rule::flow(meeting!("publish_record"), &[VERSION], |call| {
        Box::pin(async move { Some(Answer::result(publish(&call).await)) })
    }),
    Rule::flow(FORGET, &[], |call| {
        Box::pin(async move { Some(Answer::result(forget(&call).await)) })
    }),
    Rule::flow(meeting!("discard_dead_record"), &[], |call| {
        Box::pin(async move { Some(Answer::result(discard(&call).await)) })
    }),
    Rule::flow(meeting!("clear_record"), &[], |call| {
        Box::pin(async move { Some(Answer::result(clear(&call).await)) })
    }),
];

/// The file of a role in the folder of the records.
fn file(kind: &str) -> Value {
    let role = made(
        meeting!("_validated_role"),
        json!([Object::argument("role")]),
    );
    let name = made("builtins:format", json!([role, ""]));
    let name = made("operator:concat", json!(["host-", name]));
    let name = made("operator:concat", json!([name, format!(".{kind}")]));
    made("operator:truediv", json!([made(FOLDER, json!([])), name]))
}

/// Makes the folder of the records, only for its user. A program of the same group could replace a record in an open one
/// and so choose what the next gateway does.
async fn folder(call: &Call) -> Result<Value, HermesError> {
    let folder: Value = ask(call, FOLDER, json!([])).await?;
    let make = Live::name(call, meeting!("make_user_dir"));
    let named = json!({"parents": true, "exist_ok": true, "mode": 0o700});
    make.call_named::<Value>("", [&folder], named).await?;
    if let Ok(HermesPath { path }) = serde_json::from_value(folder.clone())
        && fs::metadata(&path).is_ok_and(|folder| folder.mode() & 0o077 != 0)
    {
        // Another try comes with the next record.
        fs::set_permissions(&path, Permissions::from_mode(0o700)).ok();
    }
    Ok(folder)
}

/// Whether this user wrote the record. Anybody could write the content of a record, so only the owner of the file and
/// of its folder counts.
async fn is_own(call: &Call, file: &Path) -> Result<bool, HermesError> {
    let owner = |path: &Path| Some(fs::metadata(path).ok()?.uid());
    let (Some(its), Some(folder)) = (owner(file), file.parent().and_then(owner)) else {
        return Ok(false);
    };
    let user: u32 = ask(call, "os:getuid", json!([])).await?;
    if its != user || folder != user {
        let file = file.display();
        tracing::warn!("ignoring host record {file}: owned by uid {its} (expected {user})");
        return Ok(false);
    }
    Ok(true)
}

/// A short text for a secret, from which nobody can get the secret. It may be in the record.
fn fingerprint(token: &str) -> String {
    if token.is_empty() {
        return String::new();
    }
    let mut hash = lower::encode_string(&Sha256::digest(token));
    hash.truncate(16);
    hash
}

/// The text of a file of the role in the arguments.
async fn text_of_file(call: &Call, path: &str) -> Result<Option<String>, HermesError> {
    let HermesPath { path } = ask(call, path, json!([Object::argument("role")])).await?;
    let text = fs::read_to_string(path).ok();
    Ok(text.map(|text| text.strip_prefix('\u{feff}').unwrap_or(&text).to_owned()))
}

/// The record of a role. An old one, whose program does not run any more, comes only for a caller that wants it.
async fn read(call: &Call) -> Result<Value, HermesError> {
    let file = json!([made(RECORD, json!([Object::argument("role")]))]);
    let Truth(is_own) = ask(call, meeting!("_record_is_own"), file).await?;
    if !is_own {
        return Ok(Value::Null);
    }
    let Some(text) = text_of_file(call, RECORD).await? else {
        return Ok(Value::Null);
    };
    let Ok(content) = serde_json::from_str::<Value>(&text) else {
        return Ok(Value::Null);
    };
    let record = Live::name(call, meeting!("HostRecord.from_json"));
    let Some(record) = record.make("", [PlainRef(&content)]).await? else {
        return Ok(Value::Null);
    };
    let Truth(with_old) = call.get("include_stale").unwrap_or_default();
    if !with_old {
        let Truth(is_old) = ask(call, meeting!("record_is_stale"), json!([record])).await?;
        if is_old {
            return Ok(Value::Null);
        }
    }
    Ok(json!(record))
}

async fn token(call: &Call) -> Result<String, HermesError> {
    let text = text_of_file(call, TOKEN).await?;
    Ok(text.map_or_else(String::new, |text| strip(&text).to_owned()))
}

/// Whether the secret in the file belongs to the record. After a start that did not end, they can come from two
/// programs.
async fn has_its_token(call: &Call) -> Result<bool, HermesError> {
    let record = Live::argument(call, "record");
    let expected: String = record.field("token_fingerprint").await?;
    if expected.is_empty() {
        return Ok(true);
    }
    let token = made(meeting!("read_token"), json!([part_of(&record, "role")]));
    let its: String = ask(call, meeting!("token_fingerprint"), json!([token])).await?;
    Ok(its == expected)
}

/// Replaces a file that only this user can read. The new file has a name that nobody can know before, so its rights are
/// not those of a file that another program left there.
fn write_private(path: &Path, text: &str) -> io::Result<()> {
    let folder = path.parent().unwrap_or(path);
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(".");
    let mut file = Builder::new()
        .prefix(&name)
        .suffix(".tmp")
        .tempfile_in(folder)?;
    file.write_all(text.as_bytes())?;
    file.as_file().sync_all().ok();
    file.persist(path)?;
    Ok(())
}

/// Writes the record of this program.
async fn publish(call: &Call) -> Result<Value, HermesError> {
    let role: String = ask(
        call,
        meeting!("_validated_role"),
        json!([Object::argument("role")]),
    )
    .await?;
    let token: Option<String> = call.get("token").unwrap_or_default();
    let token = token.unwrap_or_default();
    let text = |name: &str| match call.get::<Value>(name) {
        Some(text) if is_true(&text) => made("builtins:str", json!([Object::argument(name)])),
        _ => json!(""),
    };
    let port: Option<i64> = call.get("port").unwrap_or_default();
    let id = made(meeting!("os.getpid"), json!([]));
    let profiles = made(
        "builtins:map",
        json!([Object::name("builtins:str"), Object::argument("profiles")]),
    );
    let now = made(
        "datetime:datetime.now",
        json!([Object::name("datetime:UTC")]),
    );
    let fields = json!({
        "role": role,
        "pid": id,
        "create_time": made(meeting!("process_create_time"), json!([])),
        "start_time": made("gateway.status:get_process_start_time", json!([id])),
        "boot_epoch": made(meeting!("_current_boot_epoch"), json!([])),
        "host": text("host"),
        "port": port.filter(|port| *port > 0),
        "protocol_version": call.need::<Value>(VERSION),
        "token_fingerprint": made(meeting!("token_fingerprint"), json!([token])),
        "profiles": made("builtins:tuple", json!([profiles])),
        "updated_at": made("datetime:datetime.isoformat", json!([now])),
        "home": text("home"),
    });
    let record = Live::name(call, meeting!("HostRecord"))
        .part_of_named("", (), fields)
        .await?;
    let write = async {
        ask::<Value>(call, MAKE_FOLDER, json!([])).await?;
        if !token.is_empty() {
            // A record without its secret would refuse each other program for ever.
            let file = made(TOKEN, json!([role]));
            ask::<Value>(call, WRITE_TOKEN, json!([file, token])).await?;
        }
        let write = Live::name(call, meeting!("atomic_json_write"));
        let content: Value = record.call("to_json", ()).await?;
        let args = json!([made(RECORD, json!([role])), content]);
        write
            .call_named::<Value>("", args, json!({"mode": 0o600}))
            .await
    };
    if let Err(error) = write.await {
        if !is_a(call, &error, Object::name("builtins:OSError")).await {
            return Err(error);
        }
        let kind = error.class_name();
        tracing::warn!(
            "host {role} record could not be published; discovery will not find it ({kind})"
        );
        return Ok(Value::Null);
    }
    ask::<Value>(call, FORGET, json!([])).await?;
    Ok(json!(record))
}

/// The last answer about the gateway of this computer is old now.
async fn forget(call: &Call) -> Result<Value, HermesError> {
    let forget = attach!("invalidate_host_gateway_cache");
    quiet(ask::<Value>(call, forget, json!([])), |_| ()).await
}

/// Deletes the record and the secret of a role. A file that nobody can delete stays.
async fn delete(call: &Call, role: &str) -> Result<(), HermesError> {
    for path in [RECORD, TOKEN] {
        let file = made(path, json!([role]));
        let gone = later(file, "unlink", json!([]), json!({"missing_ok": true}));
        if let Err(error) = together(call, vec![gone]).await
            && !is_a(call, &error, Object::name("builtins:OSError")).await
        {
            return Err(error);
        }
    }
    Ok(())
}

async fn old_record<'a>(call: &'a Call, role: &str) -> Result<Option<Live<'a>>, HermesError> {
    let read = Live::name(call, READ);
    read.make_named("", [role], json!({"include_stale": true}))
        .await
}

async fn valid_role(call: &Call) -> Result<String, HermesError> {
    let role = json!([Object::argument("role")]);
    ask(call, meeting!("_validated_role"), role).await
}

async fn is_this_program(call: &Call, record: &Live<'_>) -> Result<bool, HermesError> {
    let id: i64 = ask(call, meeting!("os.getpid"), json!([])).await?;
    Ok(record.field::<i64>("pid").await? == id)
}

/// Deletes the record of a program that does not run any more. With an old record, the next gateway would think that
/// there is one, and would not start.
async fn discard(call: &Call) -> Result<bool, HermesError> {
    let role = valid_role(call).await?;
    let Some(record) = old_record(call, &role).await? else {
        return Ok(false);
    };
    let matches = meeting!("_record_incarnation_matches");
    let mut lock = None;
    if !is_this_program(call, &record).await?
        && ask::<Option<bool>>(call, matches, json!([record])).await? != Some(false)
    {
        // Another program can have the same number now. The gateway has its lock as long as it runs, so who gets the
        // lock knows that it ended. A new gateway cannot write its record while this one has the lock.
        let Truth(is_ours) = ask(call, meeting!("owns_host_lock"), json!([role])).await?;
        if is_ours {
            return Ok(false);
        }
        lock = Live::name(call, meeting!("_hold_lock_briefly"))
            .make("", [&role])
            .await?;
        if lock.is_none() {
            return Ok(false);
        }
    }
    let delete = async {
        if lock.is_some() && old_record(call, &role).await?.is_none() {
            return Ok(false);
        }
        delete(call, &role).await?;
        Ok(true)
    };
    let done: Result<bool, HermesError> = delete.await;
    if let Some(lock) = &lock {
        ask::<Value>(call, "gateway.status:_release_file_lock", json!([lock])).await?;
        lock.call::<Value>("close", ()).await?;
    }
    if done? {
        ask::<Value>(call, FORGET, json!([])).await?;
        return Ok(true);
    }
    Ok(false)
}

/// Deletes the record of this program at its end, and never the one of another program.
async fn clear(call: &Call) -> Result<Value, HermesError> {
    let role = valid_role(call).await?;
    if let Some(record) = old_record(call, &role).await?
        && !is_this_program(call, &record).await?
    {
        return Ok(Value::Null);
    }
    delete(call, &role).await?;
    ask::<Value>(call, FORGET, json!([])).await
}
