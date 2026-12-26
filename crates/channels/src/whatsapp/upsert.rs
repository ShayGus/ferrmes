//! Early admission, before downloading any message attachment.
use chrono::Utc;
use serde_json::{Value, json};
use tracing::warn;

use super::{
    LOG,
    bridge::Bridge,
    extract,
    identity::device_free,
    on, s,
    settings::{Mode, Policy},
    transport::{Input, Stored, Vote},
};

fn redact(value: &str) -> String {
    if value.is_empty() {
        return String::new();
    }
    let (part, domain) = value.split_once('@').unwrap_or((value, ""));
    let bare = part.split(':').next().unwrap_or_default();
    let digits: String = bare.chars().filter(char::is_ascii_digit).collect();
    let text = if digits.is_empty() { bare } else { &digits };
    let suffix: String = text
        .chars()
        .skip(text.chars().count().saturating_sub(4))
        .collect();
    if domain.is_empty() {
        format!("…{suffix}")
    } else {
        format!("…{suffix}@{domain}")
    }
}

struct Envelope<'a> {
    chat: &'a str,
    id: &'a str,
    sender: &'a str,
    alternate: String,
    from_me: bool,
    group: bool,
}

impl<'a> Envelope<'a> {
    fn new(key: &'a Value) -> Self {
        let chat = s(&key["remoteJid"]);
        let alternate = key["participantAlt"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| s(&key["remoteJidAlt"]));
        Self {
            chat,
            id: s(&key["id"]),
            sender: key["participant"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or(chat),
            alternate: device_free(alternate),
            from_me: on(&key["fromMe"]),
            group: chat.ends_with("@g.us"),
        }
    }

    fn resolved(&self) -> &str {
        if self.alternate.ends_with("@s.whatsapp.net") {
            &self.alternate
        } else {
            self.sender
        }
    }

    fn self_chat(&self, bot_ids: &[String]) -> bool {
        let user = self.chat.split('@').next().unwrap_or_default();
        !user.is_empty() && bot_ids.iter().any(|id| id.split('@').next() == Some(user))
    }
}

impl Bridge {
    async fn debug(&self, mut data: Value) {
        if self.settings.debug {
            data["event"] = json!("debug");
            self.log(data).await;
        }
    }
    /// Some(true) identifies a human reply from the linked phone.
    async fn admit(&self, from: &Envelope<'_>, ids: &[String]) -> Option<bool> {
        let settings = &self.settings;
        let chat = from.chat;
        if from.from_me {
            if from.group || chat.contains("status") {
                self.debug(json!({"stage":"ignored","reason":if from.group{"from_me_group"}else{"from_me_status"},"chatId":redact(chat)})).await;
                return None;
            }
            if settings.mode == Mode::SelfChat {
                let matched = from.self_chat(ids);
                self.debug(json!({"stage":"self_chat_check","matched":matched,"chatId":redact(chat),"accountId":ids.first().map_or_default(|s|redact(s)),"accountLid":ids.get(1).map_or_default(|s|redact(s))})).await;
                if !matched {
                    self.debug(json!({"stage":"ignored","reason":"self_chat_mismatch","chatId":redact(chat),"senderId":redact(from.sender)})).await;
                }
                return matched.then_some(false);
            }
            if self.state().sent(from.id) || !settings.forward_owner {
                return None;
            }
            if !settings.bridge_matches(&settings.direct.ids, chat).await {
                self.log(json!({"event":"ignored","reason":"allowlist_mismatch_owner_chat","chatId":chat,"senderId":from.sender})).await;
                return None;
            }
            return Some(true);
        }
        if settings.mode == Mode::SelfChat {
            self.log(
                json!({"event":"ignored","reason":"self_chat_mode_rejects_non_self",
                "chatId":redact(chat),"senderId":redact(from.sender)}),
            )
            .await;
            return None;
        }
        let accepted = if from.group {
            match settings.groups.policy {
                Policy::Pairing | Policy::Disabled => false,
                Policy::AllowList => settings.bridge_matches(&settings.groups.ids, chat).await,
                Policy::Open => true,
            }
        } else {
            settings.direct.policy == Policy::Pairing
                || settings
                    .bridge_matches(&settings.direct.ids, from.sender)
                    .await
                || settings
                    .bridge_matches(&settings.direct.ids, &from.alternate)
                    .await
        };
        if !accepted {
            self.log(json!({"event":"ignored","reason":if from.group {"group_policy_rejected"}else{"allowlist_mismatch"},
                "chatId":chat,"senderId":from.sender,"senderAltId":from.alternate})).await;
            return None;
        }
        Some(false)
    }

    pub(super) async fn accept(&self, input: Input) {
        let from = Envelope::new(&input.key);
        let keys = || {
            input
                .content
                .as_object()
                .map(|m| m.keys().collect::<Vec<_>>())
        };
        if self.settings.debug {
            self.debug(json!({"stage":"upsert","type":"notify","fromMe":from.from_me,"chatId":redact(from.chat),"senderId":redact(from.sender),"messageKeys":keys()})).await;
        }
        let Some(owner) = self.admit(&from, &input.bot_ids).await else {
            return;
        };
        if let Some(update) = extract::content(&input.content).get("pollUpdateMessage") {
            self.poll_update(&input, &from, update).await;
            return;
        }
        let record = extract::record(self, &input, from.resolved(), owner).await;
        let text = s(&record["body"]);
        let prefix = &self.settings.bridge_prefix;
        if from.from_me
            && (!prefix.is_empty() && text.starts_with(prefix) || self.state().sent(from.id))
        {
            self.debug(json!({"stage":"ignored","reason":"agent_echo","chatId":redact(from.chat),"messageId":from.id})).await;
            return;
        }
        if text.is_empty()
            && !on(&record["hasMedia"])
            && record["quotedMediaUrls"]
                .as_array()
                .is_none_or(std::vec::Vec::is_empty)
        {
            self.debug(json!({"stage":"ignored","reason":"empty","chatId":redact(from.chat),"messageKeys":keys()})).await;
            return;
        }
        let queued=self.settings.debug.then(||json!({"stage":"queued","chatId":redact(from.chat),"senderId":redact(from.sender),"fromOwner":owner,"bodyLength":text.encode_utf16().count(),"hasMedia":record["hasMedia"],"mediaType":record["mediaType"]}));
        self.state().inbound(
            Stored {
                id: from.id.to_owned(),
                original: input.original,
            },
            record,
        );
        if let Some(mut data) = queued {
            data["queueLength"] = json!(self.state().queued());
            self.debug(data).await;
        }
    }

    async fn poll_update(&self, input: &Input, from: &Envelope<'_>, update: &Value) {
        let key = &update["pollCreationMessageKey"];
        let id = key["id"]
            .as_str()
            .or_else(|| update["key"]["id"].as_str())
            .unwrap_or(from.id);
        let stored = self.state().quote(id);
        let found = stored.is_some();
        let mut decoded = false;
        let mut vote = if let Some(creation) = stored {
            match self.transport.vote(&creation, input).await {
                Ok(value) => {
                    decoded = true;
                    value
                }
                Err(error) => {
                    warn!(target: LOG,"[bridge] failed to aggregate poll upsert: {error}");
                    Vote::default()
                }
            }
        } else {
            Vote::default()
        };
        vote.select(update);
        let summary:Vec<_>=vote.aggregation.iter().map(|v|json!({"name":s(&v["name"]),"voterCount":v["voters"].as_array().map_or(0,Vec::len)})).collect();
        self.log(json!({"event":"poll_update_decode","sourcePath":"messages.upsert","pollId":id,"pollCreationFound":found,"updateKeys":if decoded {json!(["pollUpdateMessageKey","vote","senderTimestampMs"])}else{json!(update.as_object().map(|m|m.keys().collect::<Vec<_>>()))},"hasVote":decoded || !update["vote"].is_null(),"selectedOptionsLength":vote.selected.len(),"aggregation":summary})).await;
        if !self.state().sent(id) {
            if self.settings.debug {
                self.log(json!({"event":"ignored","reason":"foreign_poll_update","pollId":id}))
                    .await;
            }
            return;
        }
        let chat = device_free(key["remoteJid"].as_str().unwrap_or(from.chat));
        let sender = device_free(key["participant"].as_str().unwrap_or(from.sender));
        let now = Utc::now().timestamp_millis();
        self.enqueue_vote(id, &chat, &sender, &vote, now);
    }

    pub(super) fn enqueue_vote(&self, id: &str, chat: &str, sender: &str, vote: &Vote, now: i64) {
        let text = if vote.selected.is_empty() {
            format!("[Poll update: {id}]")
        } else {
            vote.selected.join(", ")
        };
        let key = format!("poll:{id}:{sender}:{}", vote.selected.join("|"));
        let mut state = self.state();
        if !state.sent(id) || state.voted(key) {
            return;
        }
        state.enqueue(json!({
            "messageId":format!("{id}:update:{now}"),"chatId":chat,"senderId":sender,
            "senderName":sender.split('@').next().unwrap_or_default(),"chatName":chat.split('@').next().unwrap_or_default(),
            "isGroup":chat.ends_with("@g.us"),"body":text,"hasMedia":false,"mediaType":"poll_update",
            "mime":"","fileName":"","nativeType":"pollUpdateMessage",
            "nativeMetadata":{"pollUpdate":{"pollId":id,"selectedOptions":vote.selected,"aggregation":vote.aggregation}},
            "mediaUrls":[],"mentionedIds":[],"quotedMessageId":id,"quotedParticipant":"","quotedRemoteJid":chat,
            "quotedText":"","hasQuotedMessage":true,"botIds":[],"timestamp":now/1000,
        }));
    }
}
