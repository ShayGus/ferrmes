//! Where an answer goes: the topic of a chat, and the message that it answers. Also what the settings say about one
//! chat. The rules come from `gateway/platforms/base.py` of Hermes.

use serde_json::{Map, Value, json};

use super::{
    Result,
    objects::shown,
    python_text::strip,
    values::{dictionary, is_true},
};
use crate::gateway::rules::{
    Rule,
    live::Live,
    values::{AnyText, Dict, Tuple, to_text},
};

pub(super) const RULES: &[Rule] = &[
    flow!("gateway.platforms.base:_platform_name", &[], |call| {
        platform_name(Live::argument(call, "platform"))
    }),
    flow!(
        "gateway.platforms.base:_thread_metadata_for_source",
        &[],
        |call, reply_to_message_id: Option<Value>| {
            topic(Live::argument(call, "source"), reply_to_message_id)
        }
    ),
    flow!(
        "gateway.platforms.base:_thread_metadata_for_event",
        &[],
        |call| async {
            let event = Live::argument(call, "event");
            let anchor = anchor(&event).await?;
            topic(event.part("source").await?, anchor).await
        }
    ),
    plain!(
        "gateway.platforms.base:_mark_notify_metadata",
        &[],
        |_call, metadata: Option<Dict>| {
            let mut metadata = metadata.unwrap_or_default().0;
            metadata.insert("notify".to_owned(), true.into());
            metadata
        }
    ),
    flow!(
        "gateway.platforms.base:_reply_anchor_for_event",
        &[],
        |call| async { anchor(&Live::argument(call, "event")).await }
    ),
    plain!(
        "gateway.platforms.base:resolve_channel_prompt",
        &[],
        |_call, config_extra: Dict, channel_id: Value, parent_id: Value| {
            chat_prompt(&config_extra.0, &channel_id, &parent_id)
        }
    ),
    plain!(
        "gateway.platforms.base:resolve_channel_skills",
        &[],
        |_call, config_extra: Dict, channel_id: AnyText, parent_id: AnyText| {
            let entries = config_extra.0.get("channel_skill_bindings");
            let entries = entries.and_then(Value::as_array);
            let ids = [&channel_id.0, &parent_id.0].into_iter();
            let mut ids = ids.filter(|id| !id.is_empty());
            let skills = ids.find_map(|id| skills(entries?, id));
            skills.filter(|skills| !skills.is_empty())
        }
    ),
    plain!(
        "gateway.platforms.base:_split_post_delivery_entry",
        &[],
        |_call, entry: Value| {
            let parts: Option<Tuple<(Value, Value)>> = serde_json::from_value(entry.clone()).ok();
            parts.unwrap_or(Tuple {
                items: (Value::Null, entry),
            })
        }
    ),
];

/// The words that the owner gives the agent for a chat or a topic, else the ones of the chat around it.
pub(in crate::gateway) fn chat_prompt(
    extra: &Map<String, Value>,
    chat: &Value,
    parent: &Value,
) -> Option<String> {
    let prompts = extra.get("channel_prompts").and_then(dictionary)?;
    let of_chat = |id: &Value| -> Option<String> {
        let id = Some(id).filter(|id| is_true(id))?.as_str()?;
        let prompt = prompts.get(id).filter(|prompt| !prompt.is_null())?;
        let prompt = strip(&to_text(prompt)?).to_owned();
        Some(prompt).filter(|prompt| !prompt.is_empty())
    };
    of_chat(chat).or_else(|| of_chat(parent))
}

/// The skills that a chat always has. `None` means that the entries do not have this chat.
fn skills(entries: &[Value], id: &str) -> Option<Vec<String>> {
    entries.iter().filter_map(dictionary).find_map(|entry| {
        let entry_id = entry.get("id").map_or_else(String::new, shown);
        if entry_id != id {
            return None;
        }
        let known = |key| entry.get(key).filter(|names| is_true(names));
        match known("skills").or_else(|| known("skill"))? {
            Value::String(name) => {
                let names = [strip(name)].into_iter();
                let names = names.filter(|name| !name.is_empty());
                Some(names.map(str::to_owned).collect())
            }
            Value::Array(names) => {
                let mut skills = Vec::new();
                for name in names.iter().filter_map(Value::as_str).map(strip) {
                    if !name.is_empty() && !skills.iter().any(|skill| skill == name) {
                        skills.push(name.to_owned());
                    }
                }
                Some(skills)
            }
            _ => None,
        }
    })
}

/// The name of an app in small letters, from `Platform` or from a text.
pub(super) async fn platform_name(platform: Live<'_>) -> Result<String> {
    let name: Value = match platform.known_field("value").await? {
        Some(name) => name,
        None => platform.field("").await?,
    };
    if !is_true(&name) {
        return Ok(String::new());
    }
    let name = match to_text(&name) {
        Some(name) => name,
        None => platform.function("builtins:str", [name]).await?,
    };
    Ok(name.to_lowercase())
}

/// The name of the app that an object has in its field `platform`.
pub(super) async fn platform_of(source: &Live<'_>) -> Result<String> {
    match source.child("platform").await? {
        Some(platform) => platform_name(platform).await,
        None => Ok(String::new()),
    }
}

/// What the adapter must know about the topic of a chat. `None` when the chat has no topics.
pub(super) async fn topic(
    source: Live<'_>,
    reply_to: Option<Value>,
) -> Result<Option<Map<String, Value>>> {
    let platform = platform_of(&source).await?;
    let topic: Option<Value> = source.known_field("thread_id").await?;
    let mut metadata = Map::new();
    let mut add = |name: &str, value: Value| metadata.insert(name.to_owned(), value);
    if let Some(topic) = &topic {
        add("thread_id", topic.clone());
    }
    let mut is_empty = topic.is_none();
    if platform == "slack" {
        // A gateway with several workspaces must not answer in the first one.
        let AnyText(team) = source.known_field("scope_id").await?.unwrap_or_default();
        if !team.is_empty() {
            add("slack_team_id", team.into());
            is_empty = false;
        }
    }
    if is_empty {
        return Ok(None);
    }
    let chat_type: Option<Value> = source.known_field("chat_type").await?;
    if platform == "telegram" && chat_type == Some("dm".into()) {
        add("telegram_dm_topic_reply_fallback", true.into());
        let topic = topic.as_ref().map_or_else(|| "None".to_owned(), shown);
        if !["", "1"].contains(&&*topic) {
            add("direct_messages_topic_id", topic.into());
        }
        let anchor = match reply_to.filter(is_true) {
            Some(anchor) => Some(anchor),
            None => source.known_field("message_id").await?,
        };
        if let Some(anchor) = anchor {
            add("telegram_reply_to_message_id", shown(&anchor).into());
        }
    }
    let AnyText(profile) = source.known_field("profile").await?.unwrap_or_default();
    let profile = strip(&profile);
    if !profile.is_empty() {
        add("hermes_profile", profile.into());
    }
    Ok(Some(metadata))
}

/// The message that the answer replies to, for the apps that show it so.
pub(super) async fn anchor(event: &Live<'_>) -> Result<Option<Value>> {
    let known = async |name: &str| event.known_field::<Value>(name).await;
    if let Some(anchor) = known("reply_anchor_override").await? {
        return Ok(Some(anchor));
    }
    let source = event.child("source").await?;
    let platform = match &source {
        Some(source) => platform_of(source).await?,
        None => String::new(),
    };
    // The number of a message that Hermes made is no number of the app.
    if known("internal")
        .await?
        .is_some_and(|value| is_true(&value))
    {
        return Ok(None);
    }
    if platform == "slack" {
        let message = known("raw_message").await?.unwrap_or_default();
        let is_new =
            dictionary(&message).and_then(|message| message.get("_hermes_no_thread_response"));
        if is_new.is_some_and(is_true) {
            return Ok(None);
        }
    }
    let topic = known("source.thread_id").await?.filter(is_true);
    if topic.is_some() && platform == "telegram" {
        // The topic of a group is enough. In a chat with one person, a reply shows the answer at the right place.
        if known("source.chat_type").await? != Some("dm".into()) {
            return Ok(None);
        }
        return match known("message_id").await?.filter(is_true) {
            Some(message) => Ok(Some(message)),
            None => known("reply_to_message_id").await,
        };
    }
    if topic.is_some() {
        let replied = known("reply_to_message_id").await?.filter(is_true);
        if replied.is_some() {
            let trait_of = event.other("gateway.platforms.base:_registered_trait");
            let args = json!([platform, "thread_reply_anchor", false]);
            if is_true(&trait_of.call("", args).await?) {
                return Ok(replied);
            }
        }
    }
    known("message_id").await
}
