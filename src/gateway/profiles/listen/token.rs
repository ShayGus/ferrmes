//! The secret with which a browser uses the web app. It is in a file that only the user of the gateway can read.

use std::{
    fs::{self, Permissions},
    io,
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::Path,
};

use rustix::process::geteuid;
use serde_json::{Value, json};

use super::webapp;
use crate::gateway::{
    profiles::{
        http::{ask, is_a, text_of},
        served::path,
    },
    python::{is_true, str_of, strip},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{HermesPath, Object, Truth},
    },
};

const FILE: &str = "webapp/session-token";
const OTHERS_READ: &str = webapp!("_readable_by_other_users");

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(webapp!("browser_session_token"), &[], |call| {
        Box::pin(async move { Some(Answer::result(token(&call).await)) })
    }),
    Rule::plain(OTHERS_READ, &[], |call| {
        Some(others_read(&call.get::<HermesPath>("path")?.path).into())
    }),
    Rule::plain(webapp!("_close_to_other_users"), &[], |call| {
        close(&call.get::<HermesPath>("folder")?.path);
        Some(Value::Null.into())
    }),
];

/// Whether another user can read the file or owns it.
fn others_read(file: &Path) -> bool {
    let user = geteuid().as_raw();
    fs::metadata(file).is_ok_and(|file| file.mode() & 0o077 != 0 || file.uid() != user)
}

/// Makes the folder readable only for its user again.
fn close(folder: &Path) {
    let close = || -> io::Result<()> {
        if fs::metadata(folder)?.mode() & 0o077 != 0 {
            fs::set_permissions(folder, Permissions::from_mode(0o700))?;
        }
        Ok(())
    };
    match close() {
        // The file with the secret stays closed.
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            let folder = folder.display();
            tracing::warn!("Could not make {folder} user-only: {error}");
        }
        _ => {}
    }
}

/// The secret in the file, if it has the right form.
fn stored(file: &Path) -> Option<String> {
    let text = fs::read_to_string(file).ok()?;
    let token = strip(text.strip_prefix('\u{feff}').unwrap_or(&text));
    let is_letter = |letter: u8| letter.is_ascii_alphanumeric() || matches!(letter, b'-' | b'_');
    let is_token = token.len() == 43 && token.bytes().all(is_letter);
    is_token.then(|| token.to_owned())
}

/// The secret of the web app of this home. A new one signs out each browser. It replaces one that is wrong or that
/// other users could read.
async fn token(call: &Call) -> Result<Value, HermesError> {
    let home = path(Object::argument("home"));
    let home: String = ask(call, "os:fspath", json!([home])).await?;
    let file = Path::new(&home).join(FILE);
    let folder = file.parent().unwrap_or(&file);
    close(folder);
    let Truth(is_new) = call.get("rotate").unwrap_or_default();
    if !is_new && let Some(token) = stored(&file) {
        let Truth(is_open) = ask(call, OTHERS_READ, json!([path(&file)])).await?;
        if !is_open {
            return Ok(token.into());
        }
    }
    let token: String = ask(call, webapp!("secrets.token_urlsafe"), json!([32])).await?;
    let store = async {
        let make = Live::name(call, "pathlib:Path.mkdir");
        let named = json!({"mode": 0o700, "parents": true, "exist_ok": true});
        make.call_named::<Value>("", [path(folder)], named).await?;
        let write = Live::name(call, "utils:atomic_write_text");
        let text = json!([path(&file), format!("{token}\n")]);
        let named = json!({"mode": 0o600});
        write.call_named::<Value>("", text, named).await
    };
    match store.await {
        Err(error) if is_os_error(call, &error).await => {
            let why: Value = ask(call, "builtins:getattr", json!([error, "strerror"])).await?;
            let why = if is_true(&why) {
                str_of(&why)
            } else {
                text_of(call, &error).await
            };
            let file = file.display();
            let text = format!("could not store the Webapp's browser credential in {file} ({why})");
            Err(HermesError::new(webapp!("BrowserCredentialError"), text).because(&error))
        }
        done => done.map(|_| token.into()),
    }
}

pub(super) async fn is_os_error(call: &Call, error: &HermesError) -> bool {
    is_a(call, error, Object::name("builtins:OSError")).await
}
