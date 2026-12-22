//! The control socket `gateway.sock`: one JSON object per line. A client finds the gateway here and gets its ticket.

use std::{
    fs::{self, Permissions},
    io,
    os::unix::fs::PermissionsExt,
    path::Path,
    process,
};

use anyhow::Result;
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::{UnixListener, UnixStream},
};

use crate::{Gateway, INSTANCE_ID, nanos};

pub fn bind(path: &Path) -> io::Result<UnixListener> {
    if let Err(error) = fs::remove_file(path)
        && error.kind() != io::ErrorKind::NotFound
    {
        return Err(error);
    }
    let listener = UnixListener::bind(path)?;
    fs::set_permissions(path, Permissions::from_mode(0o600))?;
    Ok(listener)
}

pub async fn serve(listener: UnixListener, gateway: &'static Gateway, origin: &str) -> Result<()> {
    loop {
        let (stream, _) = listener.accept().await?;
        let origin = origin.to_owned();
        tokio::spawn(async move {
            if let Err(error) = talk(stream, gateway, &origin).await {
                eprintln!("control connection: {error}");
            }
        });
    }
}

async fn talk(stream: UnixStream, gateway: &Gateway, origin: &str) -> Result<()> {
    let (reader, mut writer) = stream.into_split();
    let mut lines = BufReader::new(reader).lines();
    while let Some(line) = lines.next_line().await? {
        let request: Value = serde_json::from_str(&line)?;
        let result = match request["verb"].as_str() {
            Some("identify") => identity(gateway, origin),
            Some("session-ticket") => json!({
                "profile_id": request["params"]["profile_id"],
                "instance_id": INSTANCE_ID,
                "runtime_protocol": 1,
                "ticket": format!("t{}", nanos()),
            }),
            verb => {
                eprintln!("control verb not served: {verb:?}");
                json!({})
            }
        };
        let reply = json!({"ok": true, "protocol": 1, "id": request["id"], "result": result});
        writer.write_all(format!("{reply}\n").as_bytes()).await?;
    }
    Ok(())
}

fn identity(gateway: &Gateway, origin: &str) -> Value {
    json!({
        "protocol": 1,
        "kind": "hermes-gateway",
        "pid": process::id(),
        "hermes_home": gateway.home,
        "profile": "default",
        "supervisor": "none",
        "code_sha": gateway.code_sha,
        "code_version": "1.0.8",
        "instance_id": INSTANCE_ID,
        "runtime_protocol": 1,
        "authority_epoch": 1,
        "state": "ready",
        "api_origin": origin,
        "served_profiles": [{"profile_id": gateway.home, "home": gateway.home}],
        "parked_profiles": {},
        "capabilities": ["session-authority-v1", "durable-admission-v1", "event-replay-v1"],
    })
}
