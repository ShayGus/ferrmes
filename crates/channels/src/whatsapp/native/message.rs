//! Project the linked-device protobuf into the fields consumed by the bridge.
use std::sync::Arc;

use serde_json::{Value, json};
use whatsapp_rust::prelude::{Client, InboundMessage, Jid, MessageExt as _, wa};

use super::Original;
use crate::whatsapp::{identity::device_free, transport::Input};

fn context(info: &wa::ContextInfo) -> Value {
    json!({
        "mentionedJid":info.mentioned_jid,"stanzaId":info.stanza_id,
        "participant":info.participant,"remoteJid":info.remote_jid,
        "quotedMessage":info.quoted_message.as_option().map(|msg|content(msg,false)),
    })
}

fn contact(message: &wa::message::ContactMessage) -> Value {
    json!({"displayName":message.display_name,"vcard":message.vcard})
}

fn key(key: &wa::MessageKey) -> Value {
    json!({"id":key.id,"remoteJid":key.remote_jid,"participant":key.participant,"fromMe":key.from_me})
}

fn poll(message: &wa::message::PollCreationMessage) -> Value {
    let options: Vec<_> = message
        .options
        .iter()
        .map(|opt| json!({"optionName":opt.option_name}))
        .collect();
    json!({"name":message.name,"options":options,"selectableOptionsCount":message.selectable_options_count})
}

fn data(msg: &wa::Message) -> (&'static str, Value) {
    if let Some(text) = msg.conversation.as_ref().filter(|s| !s.is_empty()) {
        ("conversation", json!(text))
    } else if let Some(m) = msg.extended_text_message.as_option() {
        ("extendedTextMessage", json!({"text":m.text}))
    } else if let Some(m) = msg.image_message.as_option() {
        (
            "imageMessage",
            json!({"caption":m.caption,"mimetype":m.mimetype}),
        )
    } else if let Some(m) = msg.video_message.as_option() {
        (
            "videoMessage",
            json!({"caption":m.caption,"mimetype":m.mimetype,"gifPlayback":m.gif_playback}),
        )
    } else if let Some(m) = msg.audio_message.as_option() {
        ("audioMessage", json!({"ptt":m.ptt,"mimetype":m.mimetype}))
    } else if let Some(m) = msg.document_message.as_option() {
        (
            "documentMessage",
            json!({"caption":m.caption,"mimetype":m.mimetype,"fileName":m.file_name}),
        )
    } else if let Some(m) = msg.sticker_message.as_option() {
        (
            "stickerMessage",
            json!({"isAnimated":m.is_animated,"mimetype":m.mimetype}),
        )
    } else if let Some(m) = msg.location_message.as_option() {
        (
            "locationMessage",
            json!({"degreesLatitude":m.degrees_latitude,"degreesLongitude":m.degrees_longitude,"name":m.name,"address":m.address}),
        )
    } else if let Some(m) = msg.live_location_message.as_option() {
        (
            "liveLocationMessage",
            json!({"degreesLatitude":m.degrees_latitude,"degreesLongitude":m.degrees_longitude}),
        )
    } else if let Some(m) = msg.contact_message.as_option() {
        ("contactMessage", contact(m))
    } else if let Some(m) = msg.contacts_array_message.as_option() {
        let contacts: Vec<_> = m.contacts.iter().map(contact).collect();
        ("contactsArrayMessage", json!({"contacts":contacts}))
    } else if let Some(m) = msg.reaction_message.as_option() {
        (
            "reactionMessage",
            json!({"text":m.text,"key":m.key.as_option().map(key)}),
        )
    } else if let Some(m) = msg.poll_creation_message.as_option() {
        ("pollCreationMessage", poll(m))
    } else if let Some(m) = msg.poll_creation_message_v2.as_option() {
        ("pollCreationMessageV2", poll(m))
    } else if let Some(m) = msg.poll_creation_message_v3.as_option() {
        ("pollCreationMessageV3", poll(m))
    } else if let Some(m) = msg.poll_update_message.as_option() {
        (
            "pollUpdateMessage",
            json!({"pollCreationMessageKey":m.poll_creation_message_key.as_option().map(key)}),
        )
    } else {
        ("", Value::Null)
    }
}

pub(super) fn content(message: &wa::Message, include_context: bool) -> Value {
    let msg = message.get_base_message();
    let (kind, mut data) = data(msg);
    if data.is_null() {
        return json!({});
    }
    if include_context
        && data.is_object()
        && let Some(info) = msg.context_info()
    {
        data["contextInfo"] = context(info);
    }
    json!({(kind):data})
}

fn jid(value: &Jid) -> String {
    device_free(&value.to_string())
}

pub(super) fn input(message: &InboundMessage, client: &Client) -> Input {
    let info = &message.info;
    let source = &info.source;
    let chat = jid(&source.chat);
    let sender = jid(&source.sender);
    let participant = source.is_group.then_some(sender);
    let alternate = if source.is_from_me && !source.is_group {
        source.recipient_alt.as_ref()
    } else {
        source.sender_alt.as_ref()
    };
    let bot_ids = [client.pn(), client.lid()]
        .iter()
        .flatten()
        .map(jid)
        .collect();
    Input {
        key: json!({
            "id":info.id.as_str(),"remoteJid":chat,"participant":participant,
            "participantAlt":alternate.map(jid),"fromMe":source.is_from_me,
        }),
        name: info.push_name.to_string(),
        timestamp: info.timestamp.as_secs(),
        content: content(&message.message, true),
        bot_ids,
        original: Some(Arc::new(Original {
            message: message.message.clone(),
            chat: source.chat.clone(),
            sender: source.sender.clone(),
            poll: None,
        })),
    }
}
