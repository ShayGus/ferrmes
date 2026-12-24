//! The messages that a person typed in all programs of a profile. The terminal and the desktop app complete new text from
//! them. Only the owner of the computer can read them, and a text with a password in it is not one of them.

use std::{collections::HashSet, io, path::Path};

use serde_json::{Value, json};
use tokio::{
    fs::{self, OpenOptions},
    io::AsyncWriteExt,
};

use super::{
    super::{
        picker::has,
        step::{Step, refusal},
    },
    Params, bound, check_names, in_thread,
};
use crate::gateway::{
    python::strip,
    rules::{HermesError, Rule, live::Live, values::is_true},
};

pub(super) const RULES: &[Rule] = &[
    function!("gateway.session_prompt_history:handlers", |call| {
        let client = Live::argument(&call, "connection");
        let all = [("prompt.history.list", LIST), ("prompt.history.add", ADD)];
        Ok(bound(&client, &all))
    }),
    function!("gateway.session_prompt_history:_history_file", |call| {
        let client = Live::argument(&call, "connection");
        file(&client, &call.get("params")?).await
    }),
    function!(
        "gateway.session_prompt_history:_carries_credential",
        |call| {
            let any = Live::name(&call, REDACT);
            has_secret(&any, &call.get::<String>("text")?).await
        }
    ),
    function!(READ, |call| {
        let path = Live::argument(&call, "path");
        read(&path).await
    }),
    function!(
        "gateway.session_prompt_history:_ensure_owner_only",
        |call| {
            let path = Live::argument(&call, "path");
            let protected = async {
                let path: String = path.function("builtins:str", [&path]).await?;
                protect(Path::new(&path)).await;
                Ok(Value::Null)
            };
            protected.await
        }
    ),
    function!(APPEND, |call| {
        let path = Live::argument(&call, "path");
        append(&path, &call.get::<String>("text")?).await
    }),
    function!(LIST, |call| {
        let client = Live::argument(&call, "connection");
        let params: Params = call.get("params")?;
        let list = async {
            check_names(&params, &["profile"])?;
            let path = file(&client, &params).await?;
            let all: Value = in_thread(&client, (client.other(READ), path)).await?;
            Ok(json!({"entries": all}))
        };
        list.await
    })
    .in_step(),
    function!(ADD, |call| {
        let client = Live::argument(&call, "connection");
        add(&client, &call.get("params")?).await
    })
    .in_step(),
];

const LIST: &str = "gateway.session_prompt_history:list_history";
const ADD: &str = "gateway.session_prompt_history:add_history";
const READ: &str = "gateway.session_prompt_history:_read";
const APPEND: &str = "gateway.session_prompt_history:_append";
const REDACT: &str = "agent.redact:redact_credential_shapes";
/// How many messages a client gets. The newest ones come first.
const MOST: usize = 1000;
/// A longer message is no help for a person who types.
const LONGEST: usize = 2000;

/// The file of the profile.
async fn file(client: &Live<'_>, params: &Params) -> Step<Value> {
    let (authority, actor) = (client.part("authority").await?, client.part("actor").await?);
    let owner = "gateway.owner_identity:host_owner_subject";
    let is_owner = async {
        let owner: Value = client.function(owner, ()).await?;
        let person: Value = actor.field("subject").await?;
        let same = "gateway.owner_identity:same_owner";
        Step::Ok(is_true(&client.function(same, (owner, person)).await?))
    };
    if !has(&actor, "session:submit").await?
        || actor.field::<Value>("profile_id").await?
            != authority.field::<Value>("profile_id").await?
        || !is_owner.await?
    {
        return Err(refusal("permission_denied"));
    }
    let home = authority.other("gateway.session_tui_ops:_profile_home");
    let home = home.part_of("", [&authority]).await?;
    if let Some(profile) = params.get("profile").filter(|profile| is_true(profile)) {
        let matches = "hermes_cli.profiles:profile_matches_home";
        if !is_true(&client.function(matches, (profile, &home)).await?) {
            return Err(refusal("profile_mismatch"));
        }
    }
    let file = home.part_of("__truediv__", [".hermes_history"]).await?;
    Ok(json!(file))
}

/// Whether the text can have a password or a key in it. The screen of a chat can be shared, so such a text never shows.
async fn has_secret(any: &Live<'_>, text: &str) -> Step<bool> {
    let named = json!({"force": true, "redact_url_credentials": true, "keep_phone_numbers": true});
    let shown: Value = any.other(REDACT).call_named("", [text], named).await?;
    Ok(shown != text)
}

fn is_missing(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::NotFound
}

/// All messages of the file, and the newest one is the first. The form is that of the Python package `prompt_toolkit`:
/// each line of a message starts with a plus.
async fn stored(path: &Live<'_>) -> Step<Vec<String>> {
    let path: String = path.function("builtins:str", [path]).await?;
    let bytes = match fs::read(&path).await {
        Err(error) if is_missing(&error) => return Ok(Vec::new()),
        bytes => bytes.map_err(|error| HermesError::os(&error))?,
    };
    let text = String::from_utf8_lossy(&bytes);
    let mut all = Vec::new();
    let mut lines: Vec<&str> = Vec::new();
    for line in text.split('\n').chain([""]) {
        if let Some(line) = line.strip_prefix('+') {
            lines.push(line);
        } else if !lines.is_empty() {
            all.push(lines.join("\n"));
            lines.clear();
        }
    }
    all.reverse();
    Ok(all)
}

/// The messages that a client can show, each one once.
async fn read(path: &Live<'_>) -> Step<Vec<String>> {
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    for message in stored(path).await? {
        let message = strip(&message);
        if message.is_empty()
            || message.chars().count() > LONGEST
            || seen.contains(message)
            || has_secret(path, message).await?
        {
            continue;
        }
        seen.insert(message.to_owned());
        found.push(message.to_owned());
        if found.len() == MOST {
            break;
        }
    }
    Ok(found)
}

/// Only the owner can read the file, also when an older version made it for all. An error must not stop a message.
async fn protect(path: &Path) {
    let make = async {
        let mut options = OpenOptions::new();
        options.append(true).create(true);
        #[cfg(unix)]
        options.mode(0o600);
        let file = options.open(path).await?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut rights = file.metadata().await?.permissions();
            if rights.mode() & 0o077 != 0 {
                rights.set_mode(0o600);
                file.set_permissions(rights).await?;
            }
        }
        Ok(())
    };
    let done: io::Result<()> = make.await;
    if let Err(error) = done {
        tracing::debug!("Could not protect the file of the typed messages: {error}");
    }
}

/// Whether the text is the newest message in the file now. A text with a password in it does not go there.
async fn append(path: &Live<'_>, message: &str) -> Step<bool> {
    if has_secret(path, message).await? {
        return Ok(false);
    }
    let name: String = path.function("builtins:str", [path]).await?;
    protect(Path::new(&name)).await;
    // The terminal does not store a message two times in a row.
    if stored(path)
        .await?
        .first()
        .is_some_and(|last| last == message)
    {
        return Ok(true);
    }
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.6f");
    let mut text = format!("\n# {now}\n");
    for line in message.split('\n') {
        text.extend(["+", line, "\n"]);
    }
    let write = async {
        let mut file = OpenOptions::new()
            .append(true)
            .create(true)
            .open(&name)
            .await?;
        file.write_all(text.as_bytes()).await?;
        file.flush().await
    };
    write.await.map_err(|error| HermesError::os(&error))?;
    Ok(true)
}

async fn add(client: &Live<'_>, params: &Params) -> Step<Value> {
    check_names(params, &["profile", "text"])?;
    let Some(message) = params.get("text").and_then(Value::as_str) else {
        return Err(refusal("invalid_params"));
    };
    let path = file(client, params).await?;
    let message = strip(message);
    let is_stored =
        !message.is_empty() && in_thread(client, (client.other(APPEND), path, message)).await?;
    // The client forgets a message that is not in the file.
    Ok(json!({"ok": true, "remembered": is_stored}))
}
