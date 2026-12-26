//! Prompt only in a new, visible browser profile during interactive setup.
//! The browser's built-in WebAuthn chooser handles user verification. No
//! existing browser, cookies, stored credential or browser service is opened.
use std::{net::Ipv4Addr, path::Path, process::Stdio, time::Duration};

use base64::{Engine as _, prelude::BASE64_URL_SAFE_NO_PAD};
use futures_util::{SinkExt as _, StreamExt as _};
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::{
    fs,
    net::TcpStream,
    process::{Child, Command},
    task::spawn_blocking,
    time::{sleep, timeout},
};
use tokio_tungstenite::{WebSocketStream, client_async, tungstenite::Message};
use whatsapp_rust::passkey::Assertion;

use crate::whatsapp::s;

const ORIGIN: &str = "https://web.whatsapp.com";
const UNSUPPORTED: &str = "Unsupported WhatsApp passkey request";
const WRONG_PAGE: &str = "Passkey verification requires the official WhatsApp Web origin";
const MISMATCH: &str = "Passkey response does not match the WhatsApp challenge";
const CANCELLED: &str = "Passkey verification was cancelled";

fn request(raw: &str) -> Result<Value, String> {
    let value: Value = serde_json::from_str(raw).map_err(|_| UNSUPPORTED)?;
    let challenge = s(&value["challenge"]);
    if value["rpId"] != "whatsapp.com"
        || challenge.is_empty()
        || !challenge
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
    {
        return Err(UNSUPPORTED.into());
    }
    Ok(value)
}

fn checked(result: &Value, challenge: &str) -> Result<Assertion, String> {
    if result["type"] != "public-key" {
        return Err(CANCELLED.into());
    }
    let client = BASE64_URL_SAFE_NO_PAD
        .decode(s(&result["response"]["clientDataJSON"]))
        .map_err(|_| MISMATCH)?;
    let data: Value = serde_json::from_slice(&client).map_err(|_| MISMATCH)?;
    if data["type"] != "webauthn.get" || data["origin"] != ORIGIN || data["challenge"] != challenge
    {
        return Err(MISMATCH.into());
    }
    let id = BASE64_URL_SAFE_NO_PAD
        .decode(s(&result["rawId"]))
        .map_err(|_| MISMATCH)?;
    if id.is_empty() {
        return Err(MISMATCH.into());
    }
    Ok(Assertion::new(result.to_string().into_bytes(), id))
}

struct Browser {
    socket: WebSocketStream<TcpStream>,
    index: u64,
}

impl Browser {
    async fn connect(profile: &TempDir, child: &mut Child) -> Result<Self, String> {
        let address = profile.path().join("DevToolsActivePort");
        let info = loop {
            if child.try_wait().map_err(|e| e.to_string())?.is_some() {
                return Err("Passkey browser closed".into());
            }
            if let Ok(info) = fs::read_to_string(&address).await
                && info.lines().count() >= 2
            {
                break info;
            }
            sleep(Duration::from_millis(50)).await;
        };
        let mut lines = info.lines();
        let port = lines
            .next()
            .and_then(|s| s.parse::<u16>().ok())
            .ok_or(WRONG_PAGE)?;
        let endpoint = lines
            .next()
            .filter(|s| s.starts_with("/devtools/browser/"))
            .ok_or(WRONG_PAGE)?;
        let stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port))
            .await
            .map_err(|_| WRONG_PAGE)?;
        let (socket, _) = client_async(format!("ws://127.0.0.1:{port}{endpoint}"), stream)
            .await
            .map_err(|_| WRONG_PAGE)?;
        Ok(Self { socket, index: 0 })
    }

    async fn command(
        &mut self,
        method: &str,
        params: Value,
        session: Option<&str>,
    ) -> Result<Value, String> {
        self.index += 1;
        let mut call = json!({"id":self.index,"method":method,"params":params});
        if let Some(id) = session {
            call["sessionId"] = json!(id);
        }
        self.socket
            .send(Message::Text(call.to_string().into()))
            .await
            .map_err(|_| CANCELLED)?;
        while let Some(message) = self.socket.next().await {
            let Message::Text(data) = message.map_err(|_| CANCELLED)? else {
                continue;
            };
            let response: Value = serde_json::from_str(&data).map_err(|_| CANCELLED)?;
            if response["id"] == self.index {
                if !response["error"].is_null() || !response["result"]["exceptionDetails"].is_null()
                {
                    return Err(CANCELLED.into());
                }
                return Ok(response["result"].clone());
            }
        }
        Err(CANCELLED.into())
    }

    async fn page(&mut self) -> Result<String, String> {
        loop {
            let result = self.command("Target.getTargets", json!({}), None).await?;
            if let Some(page) = result["targetInfos"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|v| {
                    v["type"] == "page"
                        && reqwest::Url::parse(s(&v["url"]))
                            .is_ok_and(|u| u.origin().ascii_serialization() == ORIGIN)
                })
            {
                let attach = self
                    .command(
                        "Target.attachToTarget",
                        json!({"targetId":page["targetId"],"flatten":true}),
                        None,
                    )
                    .await?;
                return attach["sessionId"]
                    .as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| WRONG_PAGE.into());
            }
            sleep(Duration::from_millis(100)).await;
        }
    }

    async fn assertion(&mut self, session: &str, options: &Value) -> Result<Assertion, String> {
        // Recheck the origin in the same evaluation as navigator.credentials.get:
        // the tab could have navigated since Target.getTargets.
        let script = format!(
            r#"(async () => {{
            if (location.origin !== "https://web.whatsapp.com") throw Error("wrong origin");
            const request = PublicKeyCredential.parseRequestOptionsFromJSON({options});
            request.userVerification = "required";
            const credential = await navigator.credentials.get({{ publicKey: request }});
            return credential.toJSON();
        }})()"#
        );
        let reply = self
            .command(
                "Runtime.evaluate",
                json!({"expression":script,"awaitPromise":true,"returnByValue":true}),
                Some(session),
            )
            .await?;
        checked(&reply["result"]["value"], s(&options["challenge"]))
    }
}

pub(super) async fn verify(executable: &Path, raw: &str) -> Result<Assertion, String> {
    let options = request(raw)?;
    let profile = spawn_blocking(tempfile::tempdir)
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
    let mut command = Command::new(executable);
    command.env_clear();
    for name in [
        "PATH",
        "HOME",
        "USER",
        "LANG",
        "DISPLAY",
        "WAYLAND_DISPLAY",
        "XAUTHORITY",
        "XDG_RUNTIME_DIR",
        "DBUS_SESSION_BUS_ADDRESS",
        "SYSTEMROOT",
        "TMPDIR",
        "TEMP",
    ] {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    let mut child = command
        .arg(format!("--user-data-dir={}", profile.path().display()))
        .args([
            "--no-first-run",
            "--no-default-browser-check",
            "--disable-extensions",
            "--disable-sync",
            "--remote-debugging-address=127.0.0.1",
            "--remote-debugging-port=0",
            "--new-window",
            ORIGIN,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| e.to_string())?;
    let result = timeout(Duration::from_secs(600), async {
        let (mut browser, session) = timeout(Duration::from_secs(60), async {
            let mut browser = Browser::connect(&profile, &mut child).await?;
            let session = browser.page().await?;
            Ok::<_, String>((browser, session))
        })
        .await
        .map_err(|_| WRONG_PAGE)??;
        browser.assertion(&session, &options).await
    })
    .await;
    drop(child.kill().await);
    result.map_err(|_| "Passkey verification timed out".to_owned())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[tokio::test]
    async fn offline_passkey_browser_completes_or_cleans_up_on_cancellation() {
        use std::os::unix::fs::PermissionsExt as _;
        const REQUEST: &str = r#"{"rpId":"whatsapp.com","challenge":"abc"}"#;
        let dir = tempfile::tempdir().unwrap();
        assert!(verify(&dir.path().join("absent"), REQUEST).await.is_err());
        for phase in ["launch", "prompt", "complete"] {
            timeout(Duration::from_secs(10),async {
                let listener=tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST,0)).await.unwrap();
                let port=listener.local_addr().unwrap().port();
                let executable=dir.path().join(phase);
                let marker=executable.with_extension("profile");
                let publish=if phase=="launch"{String::new()}else{
                    format!(r#"printf '{port}\n/devtools/browser/test\n' > "$profile/DevToolsActivePort""#)
                };
                let script=format!(r#"#!/bin/sh
profile=$(printf '%s' "$1" | cut -d= -f2-)
printf '%s' "$profile" > "$0.profile"
{publish}
exec sleep 30
"#);
                fs::write(&executable,script).await.unwrap();
                fs::set_permissions(&executable,std::fs::Permissions::from_mode(0o700)).await.unwrap();
                let task=tokio::spawn(async move{verify(&executable,REQUEST).await});
                let profile=loop{
                    if let Ok(path)=fs::read_to_string(&marker).await && !path.is_empty(){break std::path::PathBuf::from(path);}
                    sleep(Duration::from_millis(10)).await;
                };
                assert!(profile.is_dir());
                if phase!="launch" {
                    let (stream,_)=listener.accept().await.unwrap();
                    let mut socket=tokio_tungstenite::accept_async(stream).await.unwrap();
                    for method in ["Target.getTargets","Target.attachToTarget","Runtime.evaluate"]{
                        let message=socket.next().await.unwrap().unwrap();
                        let call:Value=serde_json::from_str(message.to_text().unwrap()).unwrap();
                        assert_eq!(call["method"],method);
                        let result=match method{
                            "Target.getTargets"=>json!({"targetInfos":[{"type":"page","targetId":"tab","url":"https://web.whatsapp.com/"}]}),
                            "Target.attachToTarget"=>json!({"sessionId":"session"}),
                            _ if phase=="prompt"=>{task.abort();break;}
                            _=>{
                                assert_eq!(call["sessionId"],"session");
                                let data=json!({"type":"webauthn.get","origin":"https://web.whatsapp.com","challenge":"abc"});
                                json!({"result":{"value":{"type":"public-key","rawId":"YWJj","response":{"clientDataJSON":BASE64_URL_SAFE_NO_PAD.encode(data.to_string())}}}})
                            }
                        };
                        socket.send(Message::Text(json!({"id":call["id"],"result":result}).to_string().into())).await.unwrap();
                    }
                }
                if phase=="complete"{assert!(task.await.unwrap().is_ok());}
                else {task.abort();assert!(task.await.is_err_and(|e|e.is_cancelled()));}
                assert!(!profile.exists());
            }).await.unwrap();
        }
    }

    #[test]
    fn challenge_origin_and_user_verification_are_bound_to_whatsapp() {
        assert!(request(r#"{"rpId":"whatsapp.com","challenge":"hello_ab-01"}"#).is_ok());
        for raw in [
            r#"{"rpId":"example.test","challenge":"abc"}"#,
            r#"{"rpId":"whatsapp.com","challenge":"a b"}"#,
        ] {
            assert!(request(raw).is_err());
        }
        let assertion = |origin: &str| {
            let data = json!({"origin":origin,"type":"webauthn.get","challenge":"abc"});
            json!({"type":"public-key","rawId":"YWJj","response":{"clientDataJSON":BASE64_URL_SAFE_NO_PAD.encode(data.to_string())}})
        };
        assert!(checked(&assertion(ORIGIN), "abc").is_ok());
        assert!(checked(&assertion(ORIGIN), "other").is_err());
        assert!(checked(&assertion("https://example.test"), "abc").is_err());
    }
}
