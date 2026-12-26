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
    async fn menu_commands(&self, limit: usize) -> Option<Rows> {
        let gateway = Arc::clone(&self.gateway);

        // Resolving skill paths can involve disk I/O or a slow network mount.
        match tokio::task::spawn_blocking(move || gateway.telegram_menu_commands(limit)).await {
            Ok(rows) => rows,
            Err(error) => {
                warn!("Telegram command discovery failed: {error}");
                None
            }
        }
    }

    pub async fn inline(&self, api: &Api, query: &Value) -> bool {
        let Some(id) = query["id"].as_str() else {
            return false;
        };
        let mut form = Form::new();
        form.set("inline_query_id", id);
        form.set("cache_time", "10");
        form.set("is_personal", "true");
        let mut results = Vec::new();
        if let Some(user) = query["from"]["id"].as_u64().filter(|id| *id != 0) {
            let actor = user.to_string();
            if self
                .control_authorized(&actor, crate::ChatKind::Direct, &actor)
                .await
            {
                let rows = self.menu_commands(usize::MAX).await.unwrap_or_default();
                let (page, next) = inline_page(
                    rows,
                    query["query"].as_str().unwrap_or_default(),
                    query["offset"].as_str().unwrap_or_default(),
                );
                results = page;
                form.set("next_offset", next);
            }
        }
        form.set_json("results", &Value::Array(results));
        if api.call("answerInlineQuery", &form).await.is_err() {
            tracing::debug!(target:super::runtime::LOG,"[Telegram] inline picker answer failed");
            return false;
        }
        true
    }

    pub async fn register_menu(&self, api: &Api) {
        let Some(rows) = self.menu_commands(self.settings.menu_limit).await else {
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
        let Some(rows) = self.menu_commands(self.settings.menu_limit).await else {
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

fn inline_page(rows: Rows, query: &str, offset: &str) -> (Vec<Value>, String) {
    let query = query.trim();
    let (term, args) = query.split_once(char::is_whitespace).unwrap_or((query, ""));
    let term = term.trim_start_matches('/').to_lowercase();
    let normalized = term.replace('-', "_");
    let mut seen = HashSet::new();
    let mut matches = Vec::new();
    for (name, description) in rows {
        if name.is_empty() || !seen.insert(name.clone()) {
            continue;
        }
        let key = name.to_lowercase().replace('-', "_");
        let rank = if key.starts_with(&normalized) {
            0
        } else if key.contains(&normalized) {
            1
        } else if description.to_lowercase().contains(&term) {
            2
        } else {
            continue;
        };
        matches.push((rank, name, description));
    }
    matches.sort_by_key(|row| row.0);
    let start = offset.trim().parse::<usize>().unwrap_or_default();
    let end = start.saturating_add(50);
    let next = if end < matches.len() {
        end.to_string()
    } else {
        String::new()
    };
    let results=matches.into_iter().skip(start).take(50).map(|(_,name,description)|{
        let title=format!("/{name}");
        let message=format!("{title} {}",args.trim());
        json!({"type":"article","id":first_characters(&format!("{start}:{name}"),64),"title":title,
        "description":first_characters(&description,100),"input_message_content":{"message_text":first_characters(message.trim_end(),4096)}})
    }).collect();
    (results, next)
}

#[test]
fn hermes_inline_pages_normalize_hyphens_and_stop_at_fifty() {
    let rows: Rows = (0..51)
        .map(|n| (format!("do_work_{n}"), String::new()))
        .collect();
    let (first, next) = inline_page(rows.clone(), "/do-work", "bad");
    assert_eq!(first.len(), 50);
    assert_eq!(next, "50");
    let (last, next) = inline_page(rows, "do_work", &next);
    assert_eq!(last.len(), 1);
    assert_eq!(last[0]["id"], "50:do_work_50");
    assert!(next.is_empty());
}
