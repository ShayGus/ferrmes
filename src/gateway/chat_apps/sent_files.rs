//! The files that the model sent earlier in a chat. An answer that only mentions one of them does not send it again.
//!
//! The rules and the log lines are from Hermes (MIT, see test-kit/HERMES-LICENSE): `gateway/platforms/base.py` and
//! `gateway/run_media_append.py`.

use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, LazyLock},
    time::Duration,
};

use ferrmes_types::{Content, Message, StoredMessage, ToolCall};
use regex::Regex;
use serde_json::Value;
use tokio::{sync::Semaphore, time::timeout};
use tracing::{error, warn};

use super::chats::{self, Place};
use crate::gateway::{
    Gateway,
    media_extract::{MediaPolicy, extract_media},
};

const BASE: &str = "gateway.platforms.base";
/// A file of `state.db` that does not answer must not hold an answer back.
const LIMIT: Duration = Duration::from_secs(5);
static LOOKUPS: Semaphore = Semaphore::const_new(2);
/// What these tools answer names the file in the first of these fields that has a text.
const FIELDS: [(&str, &[&str]); 2] = [
    (
        "image_generate",
        &["host_image", "image", "agent_visible_image"],
    ),
    ("video_generate", &["video"]),
];
static MEDIA: LazyLock<Regex> = LazyLock::new(|| {
    let endings = "png|jpe?g|gif|webp|mp4|mov|avi|mkv|webm|ogg|opus|mp3|wav|m4a|flac|epub|pdf|zip|rar|7z|docx?|xlsx?|pptx?|txt|csv|apk|ipa";
    let pattern = format!(r"(?i)MEDIA:((?:[a-z]:[/\\]|/|~/)[^\s\x1c-\x1f]+\.(?:{endings}))");
    #[expect(clippy::expect_used, reason = "the pattern is fixed")]
    Regex::new(&pattern).expect("the pattern of a file")
});

/// The files of the turns before this one (`_bounded_history_media_paths_for_session`).
pub(super) async fn of_earlier_turns(
    gateway: &Arc<Gateway>,
    app: &str,
    place: &Place,
    policy: &MediaPolicy,
) -> HashSet<String> {
    let without = |reason: &str| {
        warn!(
            target: BASE,
            "[{app}] {reason} {}; delivering bare local file path(s) without history dedup",
            place.route,
        );
        HashSet::new()
    };
    let Ok(permit) = LOOKUPS.try_acquire() else {
        return without("Media-delivery history lookup capacity exhausted for");
    };
    let lookup = {
        let (gateway, place, policy) = (Arc::clone(gateway), place.clone(), policy.clone());
        // It keeps its permit also when nobody waits for it any more.
        tokio::spawn(async move {
            let _permit = permit;
            look_up(&gateway, &place, policy).await
        })
    };
    match timeout(LIMIT, lookup).await {
        Ok(Ok(files)) => files,
        Ok(Err(_)) => without("Media-delivery history lookup failed for"),
        Err(_) => without("Timed out loading media-delivery history for"),
    }
}

async fn look_up(gateway: &Gateway, place: &Place, policy: MediaPolicy) -> HashSet<String> {
    let Some(chat) = chats::id(gateway, place).await else {
        return HashSet::new();
    };
    let of_chat = chat.clone();
    let files = gateway.storage.read(move |reader| {
        let last = reader.compression_tip(&of_chat)?;
        let messages = reader.active_messages(&last)?.unwrap_or_default();
        Ok(files_before(&messages, &policy))
    });
    files.await.unwrap_or_else(|problem| {
        error!(
            target: "gateway.session",
            "Transcript read failed for session {chat}; refusing to treat the conversation as empty: {}",
            problem.log_message(),
        );
        warn!(
            target: BASE,
            "Transcript read failed for session {}; media dedup runs with no history this turn (#100788)",
            place.route,
        );
        HashSet::new()
    })
}

/// The files that `messages` sent before the last one of the person. What came after it belongs to the answer that goes
/// out now.
fn files_before(messages: &[StoredMessage], policy: &MediaPolicy) -> HashSet<String> {
    let is_question = |message: &StoredMessage| matches!(message.body, Message::User(_));
    let is_answer = |message: &StoredMessage| matches!(message.body, Message::Assistant(_));
    let mut messages: Vec<_> = messages.iter().collect();
    if let Some(question) = messages.iter().rposition(|message| is_question(message)) {
        messages.truncate(question);
    } else if let Some(answer) = messages.iter().rposition(|message| is_answer(message)) {
        messages.remove(answer);
    }
    let mut tools: HashMap<String, String> = HashMap::new();
    for message in &messages {
        if let Message::Assistant(answer) = &message.body {
            tools.extend(answer.tool_calls.iter().filter_map(id_and_name));
        }
    }
    let mut files = HashSet::new();
    for message in messages {
        let (content, tool) = match &message.body {
            Message::Assistant(answer) => (&answer.content, None),
            Message::Tool(result) => {
                let call = result.call_id.as_ref();
                let call = call.map(|id| id.as_wtf8().to_string_lossy().into_owned());
                (&result.content, call.and_then(|call| tools.get(&call)))
            }
            Message::System(_) | Message::User(_) | Message::Other(_) => continue,
        };
        let text = match content {
            Content::Text(text) => text.as_str(),
            Content::Json(json) => json.as_str(),
            Content::Empty | Content::Bytes(_) => continue,
        };
        let fields = tool.and_then(|tool| FIELDS.iter().find(|(name, _)| name == tool));
        if let Some((_, fields)) = fields {
            files.extend(made_file(text, fields));
        } else if text.contains("MEDIA:") {
            let named = MEDIA.captures_iter(text).map(|found| {
                let path = found[1].trim();
                path.trim_end_matches(['\'', '"', ',', '}']).to_owned()
            });
            files.extend(named.filter(|path| !path.is_empty()));
            let media = extract_media(text, policy).items.into_iter();
            files.extend(media.map(|item| item.path));
        }
    }
    files
}

/// `tool_name_by_call_id`.
fn id_and_name(call: &ToolCall) -> Option<(String, String)> {
    let call: Value = serde_json::from_str(call.as_json().as_str()).ok()?;
    let set = |value: &Value| {
        let text = value.as_str().filter(|text| !text.is_empty());
        text.map(str::to_owned)
    };
    let id = set(&call["id"]).or_else(|| set(&call["call_id"]))?;
    let name = set(&call["function"]["name"]).or_else(|| set(&call["name"]))?;
    Some((id, name))
}

/// `_json_payload_media_paths`. The question stands in the answer too, and the file that it names was never sent.
fn made_file(answer: &str, fields: &[&str]) -> Option<String> {
    let answer: Value = serde_json::from_str(answer).ok()?;
    ferrmes_tools::is_truthy_value(&answer["success"]).then_some(())?;
    let mut files = fields.iter().filter_map(|field| answer[*field].as_str());
    files.find(|file| !file.is_empty()).map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use ferrmes_types::{
        AssistantMessage, MessageDetails, MessageId, MessageLinks, StoredMessageId, ToolMessage,
        UserMessage,
    };
    use serde_json::json;

    use super::*;

    fn saved(row: &Value) -> Message {
        let text = row["content"].as_str().unwrap_or_default();
        match row["role"].as_str().unwrap() {
            "user" => UserMessage::new(text).into(),
            "assistant" => {
                let calls = row["tool_calls"].as_array().into_iter().flatten();
                let mut answer = AssistantMessage::new(text);
                answer.tool_calls = calls.cloned().map(ToolCall::from).collect();
                answer.into()
            }
            _ => {
                let mut result = ToolMessage::new(text);
                result.call_id = row["tool_call_id"].as_str().map(Into::into);
                result.into()
            }
        }
    }

    fn files_of(rows: &Value) -> Vec<String> {
        let rows = rows.as_array().unwrap().iter().zip(1..);
        let messages = rows.map(|(row, id)| StoredMessage {
            id: StoredMessageId::from(MessageId::new(id)),
            body: saved(row),
            timestamp: None,
            uid: None,
            details: MessageDetails::default(),
            links: MessageLinks::default(),
            unusual: BTreeMap::default(),
        });
        let policy = MediaPolicy {
            user_home: Some("/home/ada".into()),
            ..MediaPolicy::default()
        };
        let files = files_before(&messages.collect::<Vec<_>>(), &policy);
        let mut files: Vec<_> = files.into_iter().collect();
        files.sort();
        files
    }

    /// The cases are those of `test_media_extraction.py`, `test_history_media_current_turn.py`,
    /// `test_media_spaced_paths_and_history_dedupe.py` and `test_run_media_append.py` of Hermes (MIT, see
    /// test-kit/HERMES-LICENSE).
    #[test]
    fn only_a_file_that_an_earlier_turn_sent_is_known() {
        let user = |text: &str| json!({"role": "user", "content": text});
        let says = |text: &str| json!({"role": "assistant", "content": text});
        let calls = |id: &str, name: &str| json!({"role": "assistant", "tool_calls": [{"id": id, "function": {"name": name}}]});
        let gives =
            |id: &str, text: &str| json!({"role": "tool", "tool_call_id": id, "content": text});
        let (old, now) = ("/tmp/gen/old.png", "/tmp/gen/now.png");
        let made = |path: &str| json!({"success": true, "image": path}).to_string();
        let spoken = |path: &str| {
            json!({"success": true, "file_path": path, "media_tag": format!("MEDIA:{path}")})
                .to_string()
        };
        for (name, rows, files) in [
            (
                "an answer",
                json!([user("make a chart"), says("Done! MEDIA:/tmp/chart.png"), user("thanks")]),
                vec!["/tmp/chart.png"],
            ),
            (
                "the turn of now",
                json!([
                    user("the old one"), says(&format!("MEDIA:{old}")), user("a new one"),
                    calls("c", "image_generate"), gives("c", &made(now)), says(&format!("MEDIA:{now}")),
                ]),
                vec![old],
            ),
            (
                "what tools made",
                json!([
                    user("a cat"), calls("c", "image_generate"), gives("c", &made("/tmp/gen/cat.png")),
                    gives("d", "Saved MEDIA:/tmp/voice/note.ogg done"), user("thanks"),
                ]),
                vec!["/tmp/gen/cat.png", "/tmp/voice/note.ogg"],
            ),
            (
                "a voice",
                json!([user("speak"), calls("s", "text_to_speech"), gives("s", &spoken("/opt/old.mp3")), user("thanks")]),
                vec!["/opt/old.mp3"],
            ),
            (
                "a file in a question for a tool",
                json!([
                    user("a film"), calls("v", "video_generate"),
                    gives("v", &json!({"success": true, "video": "/tmp/old.mp4", "prompt": "after MEDIA:/tmp/later.mp4"}).to_string()),
                    calls("w", "video_generate"),
                    gives("w", &json!({"success": false, "prompt": "after MEDIA:/tmp/later.mp4"}).to_string()),
                    user("thanks"),
                ]),
                vec!["/tmp/old.mp4"],
            ),
            (
                "a path in quotes",
                json!([says("MEDIA:\"~/audio cache/old.ogg\""), user("thanks")]),
                vec!["/home/ada/audio cache/old.ogg"],
            ),
            (
                "a path without a mark",
                json!([user("where"), says("It is at /tmp/gen/old.png now."), user("thanks")]),
                vec![],
            ),
            (
                "no question",
                json!([says(&format!("MEDIA:{old}")), says(&format!("MEDIA:{now}"))]),
                vec![old],
            ),
            ("no chat", json!([]), vec![]),
        ] {
            assert_eq!(files_of(&rows), files, "{name}");
        }
    }
}
