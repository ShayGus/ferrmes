//! The secret of a bridge. Only the gateway and its own bridge know it, so no other program on this computer can read
//! the messages, and none can say that it is the bridge.

use std::{
    fs,
    io::{self, Write},
    os::unix::fs::OpenOptionsExt,
    path::Path,
    time::Duration,
};

use base16ct::lower;
use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD};
use hmac::{Hmac, KeyInit, Mac};
use rustix::rand::{GetRandomFlags, getrandom};
use serde_json::{Value, json};
use sha2::Sha256;
use subtle::ConstantTimeEq;

use crate::gateway::{
    access::ask::is_a,
    apps::kit::read_text,
    commands::step::Step,
    python::strip,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{HermesPath, Truth, Tuple},
    },
};

pub(in crate::gateway) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.whatsapp.adapter:_load_or_create_bridge_token",
        |call, session_path: HermesPath, rotate: Truth| async {
            let token = load(&session_path.path, rotate.0).await;
            token.map_err(|error| HermesError::os(&error))
        }
    )
    .alone(),
    plain!(
        "plugins.platforms.whatsapp.adapter:_read_bridge_token",
        &[],
        |call, session_path: HermesPath| known(&session_path.path).unwrap_or_default()
    )
    .alone(),
    plain!(
        "plugins.platforms.whatsapp.adapter:_bridge_auth_headers",
        &[],
        |call, token: String| headers(&token)
    ),
    plain!(
        "plugins.platforms.whatsapp.adapter:_bridge_auth_proof",
        &[],
        |call, token: String, challenge: String| proof(&token, &challenge)
    ),
    flow!(
        "plugins.platforms.whatsapp.adapter:_authenticated_bridge_health",
        |call, base_url: String, token: String, timeout: Value| async {
            let session = Live::argument(call, "session");
            let items = health(&session, &base_url, &token, &timeout).await?;
            Ok(Tuple { items })
        }
    ),
    flow!(
        "plugins.platforms.whatsapp.adapter:WhatsAppAdapter._probe_bridge_health",
        |call| async {
            let bot = Live::argument(call, "self");
            let scope = bot
                .other("aiohttp:ClientSession")
                .open("", (), json!({}))
                .await?;
            let work = async {
                let limit = bot.other("aiohttp:ClientTimeout");
                let limit = limit.part_of_named("", (), json!({"total": 2})).await?;
                let port: Value = bot.field("_bridge_port").await?;
                let token: Value = bot.field("_bridge_token").await?;
                let ask = "plugins.platforms.whatsapp.adapter:_authenticated_bridge_health";
                let place = format!("http://127.0.0.1:{port}");
                bot.function::<Value>(ask, (scope.object()?, place, token, limit))
                    .await
            };
            let answer = work.await;
            scope.leave(answer).await
        }
    ),
];

pub(in crate::gateway::apps::whatsapp) const FILE: &str = ".bridge-token";
/// A shorter text is a file that broke.
const LEAST_LETTERS: usize = 32;

pub(super) fn known(session: &Path) -> io::Result<String> {
    Ok(strip(&read_text(&session.join(FILE))?).to_owned())
}

/// The secret in the folder of the session. The first one who needs it makes it, and `is_new` makes another one.
async fn load(session: &Path, is_new: bool) -> io::Result<String> {
    fs::create_dir_all(session)?;
    let mut open = fs::File::options();
    let open = open.create(true).read(true).append(true).mode(0o666);
    let lock = open.open(session.join(".bridge-token.lock"))?;
    loop {
        match lock.try_lock() {
            Err(fs::TryLockError::WouldBlock) => tokio::time::sleep(Duration::from_millis(5)).await,
            Err(fs::TryLockError::Error(error)) => return Err(error),
            Ok(()) => break,
        }
    }
    if !is_new
        && let Ok(token) = known(session)
        && token.chars().count() >= LEAST_LETTERS
    {
        return Ok(token);
    }
    let token = random::<32>()?;
    // The file has the rights for only this user from its start.
    let mut file = tempfile::Builder::new()
        .prefix(".bridge-token.")
        .tempfile_in(session)?;
    file.write_all(token.as_bytes())?;
    file.as_file().sync_all()?;
    file.persist(session.join(FILE))?;
    Ok(token)
}

/// `secrets.token_urlsafe(SIZE)`.
fn random<const SIZE: usize>() -> io::Result<String> {
    let mut bytes = [0; SIZE];
    getrandom(&mut bytes, GetRandomFlags::empty())?;
    Ok(BASE64_URL_SAFE_NO_PAD.encode(bytes))
}

pub(in crate::gateway::apps::whatsapp) fn headers(token: &str) -> Value {
    json!({"Authorization": format!("Bearer {token}")})
}

/// What a bridge with this secret answers to a question.
fn proof(token: &str, question: &str) -> String {
    let mac = Hmac::<Sha256>::new_from_slice(token.as_bytes());
    // Each length is right for the key.
    mac.map_or_else(
        |_| String::new(),
        |mac| lower::encode_string(&mac.chain_update(question).finalize().into_bytes()),
    )
}

/// The state of the bridge. First it must show that it knows the secret, so the secret never goes to another program
/// on this port. The answer has two parts: whether the bridge is right, and what it says.
async fn health(
    session: &Live<'_>,
    place: &str,
    token: &str,
    limit: &Value,
) -> Step<(bool, Value)> {
    let question = random::<24>().map_err(|error| HermesError::os(&error))?;
    let named = json!({"headers": {"X-Hermes-Bridge-Challenge": question}, "timeout": limit});
    let bad = [
        "aiohttp:ClientError",
        "builtins:ValueError",
        "builtins:AttributeError",
    ];
    let answer = read(session, format!("{place}/auth-proof"), named, &bad).await?;
    let expected = proof(token, &question);
    let is_right = answer.is_some_and(|answer| {
        let given = answer
            .get("authProof")
            .and_then(Value::as_str)
            .unwrap_or_default();
        given.as_bytes().ct_eq(expected.as_bytes()).into()
    });
    if !is_right {
        return Ok((false, Value::Null));
    }
    let named = json!({"headers": headers(token), "timeout": limit});
    let answer = read(session, format!("{place}/health"), named, &bad[..2]).await?;
    Ok((answer.is_some(), answer.unwrap_or_default()))
}

/// The answer to a request, or nothing for another status than 200. An answer that is no JSON is `null`.
async fn read(
    session: &Live<'_>,
    place: String,
    named: Value,
    bad: &[&str],
) -> Step<Option<Value>> {
    let scope = session.open("get", [place], named).await?;
    let work = async {
        let answer = scope.object()?;
        if answer.field::<Value>("status").await? != 200 {
            return Ok(None);
        }
        match answer.call("json", ()).await {
            // An answer that never ends is no answer.
            Err(error) if error.is("builtins:TimeoutError") => Err(error),
            Err(error) if is_a(session, &error, bad).await? => Ok(Some(Value::Null)),
            answer => answer.map(Some),
        }
    };
    let answer = work.await;
    scope.leave(answer).await
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    #[tokio::test]
    async fn a_session_keeps_its_secret_until_a_new_bridge_starts() {
        let folder = tempfile::tempdir().unwrap();
        let session = folder.path().join("session");
        let first = load(&session, false).await.unwrap();
        assert_eq!(first.len(), 43);
        assert_eq!(load(&session, false).await.unwrap(), first);
        assert_ne!(load(&session, true).await.unwrap(), first);
        let rights = fs::metadata(session.join(FILE)).unwrap().permissions();
        assert_eq!(rights.mode() & 0o777, 0o600);
        fs::write(session.join(FILE), "short").unwrap();
        assert_eq!(load(&session, false).await.unwrap().len(), 43);
    }

    /// The text comes from `_bridge_auth_proof` of Hermes.
    #[test]
    fn the_proof_is_the_one_of_the_bridge() {
        assert_eq!(
            proof("token", "question"),
            "d15b632bb450f95c0e192d0f0c5db2aacfd46eb9e590756b5433b56d188f731f"
        );
    }
}
