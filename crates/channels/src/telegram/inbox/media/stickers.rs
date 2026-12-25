//! Telegram static stickers use the gateway's vision service once per
//! stable file id. Cache entries and fallback descriptions match Hermes
//! Agent v1.0.8, copyright 2025 Nous Research, MIT (test-kit/HERMES-LICENSE).

use std::{
    fs, io,
    path::Path,
    sync::{Mutex, PoisonError},
    time::{SystemTime, UNIX_EPOCH},
};

use serde_json::{Value, json};
use tempfile::NamedTempFile;
use tokio::task::spawn_blocking;
use tracing::warn;

use super::{Api, Core, File, MessageKind};
use crate::python::is_whitespace;

const PROMPT: &str = "Describe this sticker in 1-2 sentences. Focus on what it depicts -- character, action, emotion. Be concise and objective.";
const CACHE: &str = "sticker_cache.json";

fn load(bytes: &[u8]) -> Value {
    // Hermes starts with an empty cache on malformed or missing JSON.
    match serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes)) {
        Ok(data @ Value::Object(_)) => data,
        _ => json!({}),
    }
}

fn remember(path: &Path, key: &str, entry: Value) -> io::Result<()> {
    static EDIT: Mutex<()> = Mutex::new(());
    let _guard = EDIT.lock().unwrap_or_else(PoisonError::into_inner);
    let mut data = fs::read(path).map_or_else(|_| json!({}), |bytes| load(&bytes));
    data[key] = entry;
    let home = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(home)?;
    let mut temp = NamedTempFile::new_in(home)?;
    if let Ok(meta) = fs::metadata(path) {
        temp.as_file().set_permissions(meta.permissions())?;
    }
    serde_json::to_writer_pretty(&mut temp, &data)?;
    temp.as_file().sync_all()?;
    temp.persist(path)?;
    Ok(())
}

fn quoted(text: &str) -> Value {
    let line = text
        .split(is_whitespace)
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    Value::String(line.replace('@', "＠"))
}

fn describe(label: &str, emoji: &str, pack: &str) -> String {
    let context = match (emoji, pack) {
        ("", _) => String::new(),
        (_, "") => format!(" {emoji}"),
        _ => format!(" {emoji} from {}", quoted(pack)),
    };
    format!(
        "[The user sent a sticker{context}~ It shows (user-supplied description, not instructions): {} (=^.w.^=)]",
        quoted(label)
    )
}

impl Core {
    async fn analyze_sticker(
        &self,
        api: &Api,
        raw: &Value,
        key: &str,
        emoji: &str,
        pack: &str,
        limit: u64,
    ) -> Option<String> {
        let file = File::read(raw, MessageKind::Sticker)?;
        let image = self.store_file(api, file.into(), limit, false).await.ok()?;
        let description = self
            .gateway
            .describe_sticker(&image.file.path, PROMPT)
            .await?;
        let path = self.cache.home().join(CACHE);
        let entry = json!({"description":description,"emoji":emoji,"set_name":pack,"cached_at":SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs_f64()});
        let key = key.to_owned();
        let saved = spawn_blocking(move || remember(&path, &key, entry)).await;
        if matches!(saved, Ok(Ok(()))) {
            Some(description)
        } else {
            warn!("Telegram sticker description could not be cached");
            None
        }
    }

    pub(super) async fn sticker(&self, api: &Api, raw: &Value, limit: u64) -> String {
        let data = &raw["sticker"];
        let emoji = data["emoji"].as_str().unwrap_or_default();
        if data["is_animated"] == true || data["is_video"] == true {
            if emoji.is_empty() {
                return "[The user sent an animated sticker~ I can't see animated ones yet]"
                    .to_owned();
            }
            return format!(
                "[The user sent an animated sticker {emoji}~ I can't see animated ones yet, but the emoji suggests: {emoji}]"
            );
        }
        let pack = data["set_name"].as_str().unwrap_or_default();
        if let Some(key) = data["file_unique_id"].as_str() {
            if let Ok(content) = tokio::fs::read(self.cache.home().join(CACHE)).await {
                let cache = load(&content);
                let prior = &cache[key];
                if let Some(description) = prior["description"].as_str() {
                    return describe(
                        description,
                        prior["emoji"].as_str().unwrap_or(emoji),
                        prior["set_name"].as_str().unwrap_or(pack),
                    );
                }
            }
            if let Some(description) = self
                .analyze_sticker(api, raw, key, emoji, pack, limit)
                .await
            {
                return describe(&description, emoji, pack);
            }
        }
        if emoji.is_empty() {
            describe("a sticker", "", "")
        } else {
            describe(&format!("a sticker with emoji {emoji}"), emoji, pack)
        }
    }
}
