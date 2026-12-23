//! The chats that are gone, such as a group that somebody deleted. The gateway does not send to them any more, until
//! one message gets there again. It is all of `gateway/dead_targets.py` of Hermes, with `failures.rs`.

use std::{fs, path::Path};

use serde_json::{Map, Value, json};

use super::{
    Result,
    failures::target,
    python_text::{after_letters, strip},
    values::Text,
};
use crate::gateway::{
    python::{parse, write_pretty_json},
    rules::{Rule, live::Live, values::HermesPath},
};

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.dead_targets:DeadTargetRegistry.__init__",
        &[],
        |call, path: Option<HermesPath>| async {
            let this = Live::argument(call, "self");
            let lock = Live::name(call, "gateway.dead_targets:threading");
            this.set("_lock", lock.make("RLock", json!([])).await?)
                .await?;
            let path = if let Some(path) = path {
                path.path
            } else {
                let home = Live::name(call, "gateway.dead_targets:get_hermes_home");
                let home: HermesPath = home.call("", ()).await?;
                home.path.join("gateway/dead_targets.json")
            };
            let dead = load(&path);
            this.set("_path", HermesPath { path }).await?;
            this.set("_dead", dead).await
        }
    ),
    flow!(
        "gateway.dead_targets:DeadTargetRegistry._flush_locked",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            save(&this, &this.field("_dead").await?).await
        }
    ),
    flow!(
        "gateway.dead_targets:DeadTargetRegistry.is_dead",
        &[],
        |call, platform: Text, chat_id: Option<Text>| async {
            let Some(chat) = chat_id.filter(|chat| !chat.0.is_empty()) else {
                return Ok(false);
            };
            let key = target(&platform.0, &chat.0);
            let this = Live::argument(call, "self");
            let look = async {
                let dead: Map<String, Value> = this.field("_dead").await?;
                Ok(dead.contains_key(&key))
            };
            this.hold("_lock", look).await
        }
    ),
    flow!(
        "gateway.dead_targets:DeadTargetRegistry.mark_dead",
        &[],
        |call, platform: Text, chat_id: Option<Text>, reason: Text| async {
            let Some(chat) = chat_id.filter(|chat| !chat.0.is_empty()) else {
                return Ok(false);
            };
            let key = target(&platform.0, &chat.0);
            let time = Live::name(call, "gateway.dead_targets:time");
            let time: Value = time.call("time", json!([])).await?;
            let short = &reason.0[..after_letters(&reason.0, 200)];
            let entry = json!({
                "platform": strip(&platform.0).to_lowercase(),
                "chat_id": chat.0,
                "reason": short,
                "marked_at": time,
            });
            let this = Live::argument(call, "self");
            let add = async {
                let mut dead: Map<String, Value> = this.field("_dead").await?;
                let is_new = dead.insert(key.clone(), entry).is_none();
                this.set("_dead", &dead).await?;
                save(&this, &dead).await?;
                Ok(is_new)
            };
            let is_new = this.hold("_lock", add).await?;
            if is_new {
                let reason = Some(&*reason.0).filter(|reason| !reason.is_empty());
                let reason = reason.unwrap_or("no reason given");
                tracing::info!(
                    "dead_targets: marked {key} as unreachable ({reason}) — future deliveries to this target will be \
                     skipped until a send succeeds"
                );
            }
            Ok(is_new)
        }
    ),
    flow!(
        "gateway.dead_targets:DeadTargetRegistry.clear",
        &[],
        |call, platform: Text, chat_id: Option<Text>| async {
            let Some(chat) = chat_id.filter(|chat| !chat.0.is_empty()) else {
                return Ok(false);
            };
            let key = target(&platform.0, &chat.0);
            let this = Live::argument(call, "self");
            let remove = async {
                let mut dead: Map<String, Value> = this.field("_dead").await?;
                if dead.shift_remove(&key).is_none() {
                    return Ok(false);
                }
                this.set("_dead", &dead).await?;
                save(&this, &dead).await?;
                tracing::info!("dead_targets: cleared {key} (delivery succeeded again)");
                Ok(true)
            };
            this.hold("_lock", remove).await
        }
    ),
];

fn load(path: &Path) -> Map<String, Value> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Map::new(),
        Err(error) => {
            let path = path.display();
            tracing::debug!("dead_targets: could not load {path} ({error}) — starting empty");
            return Map::new();
        }
    };
    match parse(&text) {
        Ok(Value::Object(mut entries)) => {
            entries.retain(|_, entry| entry.is_object());
            entries
        }
        Ok(_) => Map::new(),
        Err(error) => {
            let path = path.display();
            tracing::debug!("dead_targets: could not load {path} ({error:?}) — starting empty");
            Map::new()
        }
    }
}

/// Without a file, the list still works until the gateway stops.
async fn save(this: &Live<'_>, dead: &Map<String, Value>) -> Result<()> {
    let HermesPath { path } = this.field("_path").await?;
    let write = || {
        fs::create_dir_all(path.parent().unwrap_or(&path))?;
        let mut new = path.clone().into_os_string();
        new.push(".tmp");
        let mut text = Vec::new();
        write_pretty_json(&mut text, dead)?;
        fs::write(&new, text)?;
        fs::rename(&new, &path)
    };
    if let Err(error) = write() {
        let path = path.display();
        tracing::debug!("dead_targets: could not persist {path} ({error})");
    }
    Ok(())
}
