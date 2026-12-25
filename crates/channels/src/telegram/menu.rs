//! Commands apply to three global scopes. Telegram forum chats additionally
//! need a narrower registration the first time they address the bot.

use std::{collections::HashSet, sync::Arc};

use serde_json::{Value, json};
use tokio::sync::Mutex;
use tracing::warn;

use super::{Api, Core, api::Form};
use crate::text::first_characters;

type Rows = Vec<(String, String)>;

#[derive(Default)]
struct Registered {
    // The full localized rows identify the menu even when truncation hides a change.
    fingerprint: Option<(&'static str, Rows)>,
    forums: HashSet<i64>,
}

#[derive(Default)]
pub(super) struct Menu(Mutex<Registered>);

fn commands(rows: &Rows) -> Value {
    Value::Array(
        rows.iter()
            .map(|(name, text)| json!({"command":name,"description": first_characters(text, 256)}))
            .collect(),
    )
}

async fn publish(api: &Api, rows: &Value, scope: &Value) -> bool {
    let mut form = Form::new();
    form.set_json("commands", rows);
    form.set_json("scope", scope);
    if let Err(error) = api.call("setMyCommands", &form).await {
        warn!(
            "Telegram menu registration failed for {scope}: {}",
            error.text
        );
        return false;
    }
    true
}

impl Core {
    async fn menu_commands(&self) -> Option<Rows> {
        let gateway = Arc::clone(&self.gateway);
        let limit = self.settings.menu_limit;
        // Resolving skill paths can involve disk I/O or a slow network mount.
        match tokio::task::spawn_blocking(move || gateway.telegram_menu_commands(limit)).await {
            Ok(rows) => rows,
            Err(error) => {
                warn!("Telegram command discovery failed: {error}");
                None
            }
        }
    }

    pub async fn register_menu(&self, api: &Api) {
        let Some(rows) = self.menu_commands().await else {
            return;
        };
        let menu = commands(&rows);
        let fingerprint = (self.language(), rows);
        {
            let mut registered = self.menu.0.lock().await;
            if registered.fingerprint.as_ref() != Some(&fingerprint) {
                registered.fingerprint = Some(fingerprint);
                registered.forums.clear();
            }
        }
        for scope in ["default", "all_private_chats", "all_group_chats"] {
            publish(api, &menu, &json!({"type":scope})).await;
        }
    }

    pub async fn forum_menu(&self, api: &Api, chat: i64, forum: bool) {
        if !forum {
            return;
        }
        let mut registered = self.menu.0.lock().await;
        if registered.forums.contains(&chat) {
            return;
        }
        let Some(rows) = self.menu_commands().await else {
            return;
        };
        if publish(
            api,
            &commands(&rows),
            &json!({"chat_id":chat, "type":"chat"}),
        )
        .await
        {
            registered.forums.insert(chat);
        }
    }
}
