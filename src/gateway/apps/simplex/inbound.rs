//! What people write to the bot in `SimpleX`.

use serde::de::IgnoredAny;
use serde_json::{Value, json};

use super::{
    HERE,
    files::{ONLY_FILE, complete, file_of, offered, takes_group},
    words::{hidden, name_of, number_in},
};
use crate::gateway::{
    apps::text::text_of,
    commands::{
        function,
        step::{Step, except, is_a},
    },
    python::{first_letters, is_true, str_of},
    rules::{Rule, live::Live},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.simplex.adapter:SimplexAdapter._handle_event",
        |call| {
            let event: Value = call.get("event")?;
            take(&Live::argument(&call, "self"), &event).await
        }
    ),
    function!(
        "plugins.platforms.simplex.adapter:SimplexAdapter._on_contact_request",
        |call| {
            let event: Value = call.get("resp")?;
            meet(&Live::argument(&call, "self"), &event).await
        }
    ),
    function!(
        "plugins.platforms.simplex.adapter:SimplexAdapter._on_new_chat_items",
        |call| {
            let event: Value = call.get("resp")?;
            receive_all(&Live::argument(&call, "self"), &event).await
        }
    ),
    function!(
        "plugins.platforms.simplex.adapter:SimplexAdapter._on_new_chat_item",
        |call| {
            let event: Value = call.get("resp")?;
            try_to_receive(&Live::argument(&call, "self"), &event, PROBLEM).await
        }
    ),
    function!(
        "plugins.platforms.simplex.adapter:SimplexAdapter._safe_handle_chat_item",
        |call| {
            let (item, problem): (Value, String) = (call.get("item")?, call.get("err_msg")?);
            try_to_receive(&Live::argument(&call, "self"), &item, &problem).await
        }
    ),
    function!(
        "plugins.platforms.simplex.adapter:SimplexAdapter._handle_chat_item",
        |call| {
            let item: Value = call.get("chat_item")?;
            receive(&Live::argument(&call, "self"), &item).await
        }
    ),
    function!(
        "plugins.platforms.simplex.adapter:SimplexAdapter._text_batch_key",
        |call| {
            let event = Live::argument(&call, "event");
            async {
                // In a group, the texts of two people stay two messages.
                let person: String = event
                    .function(&format!("{HERE}shared_sender_suffix"), [&event])
                    .await?;
                let app: Value = event.field("source.platform.value").await?;
                let chat: Value = event.field("source.chat_id").await?;
                Step::Ok(format!("{}:{}{person}", str_of(&app), str_of(&chat)))
            }
            .await
        }
    ),
];

const PROBLEM: &str = "SimpleX: error processing chat item";

/// Takes an event of the program.
async fn take(me: &Live<'_>, event: &Value) -> Step<()> {
    // Some versions put the parts at the top.
    let content = Some(&event["resp"]).filter(|content| content.is_object());
    let content = content.unwrap_or(event);
    let mark = &event["corrId"];
    if is_true(mark) {
        let waits = me.later("_pending_responses.pop", (mark, Value::Null));
        if let Some(waits) = waits.await? {
            if !waits.call::<bool>("done", ()).await? {
                waits.call::<IgnoredAny>("set_result", [content]).await?;
            }
            return Ok(());
        }
        if mark
            .as_str()
            .is_some_and(|mark| mark.starts_with("hermes-"))
        {
            // It is a copy of a command of the bot.
            return me
                .call::<IgnoredAny>("_pending_corr_ids.discard", [mark])
                .await
                .map(|_| ());
        }
    }
    let kind = [content, event]
        .iter()
        .map(|place| &place["type"])
        .find(|kind| is_true(kind));
    match kind.and_then(Value::as_str) {
        Some("contactRequest") => meet(me, content).await,
        Some("rcvFileDescrReady") => offered(me, content).await,
        Some("newChatItems") => receive_all(me, content).await,
        Some("newChatItem") => try_to_receive(me, content, PROBLEM).await,
        Some("rcvFileComplete") => complete(me, content).await,
        Some(kind) => {
            tracing::debug!("SimpleX: unhandled event type: {kind}");
            Ok(())
        }
        None => Ok(()),
    }
}

/// A new person wants to write to the bot.
async fn meet(me: &Live<'_>, event: &Value) -> Step<()> {
    if !me.field::<bool>("auto_accept").await? {
        tracing::debug!("SimpleX: unhandled event type: contactRequest");
        return Ok(());
    }
    let number = &event["contactRequest"]["contactRequestId"];
    if number.is_null() {
        return Ok(());
    }
    tracing::info!(
        "SimpleX: auto-accepting contact request {}",
        hidden(&str_of(number).into())
    );
    me.call::<IgnoredAny>("_send_command", [format!("/accept {}", str_of(number))])
        .await
        .map(|_| ())
}

async fn receive_all(me: &Live<'_>, event: &Value) -> Step<()> {
    match &event["chatItems"] {
        Value::Array(items) => {
            for item in items {
                try_to_receive(me, item, PROBLEM).await?;
            }
            Ok(())
        }
        item if is_true(item) => try_to_receive(me, item, PROBLEM).await,
        _ => Ok(()),
    }
}

/// Takes a message. A message with a problem does not stop the next ones.
pub(super) async fn try_to_receive(me: &Live<'_>, item: &Value, problem: &str) -> Step<()> {
    if let Err(error) = except(receive(me, item).await)? {
        tracing::error!("{problem}: {}", error.text());
    }
    Ok(())
}

/// Who writes a message, and in which chat.
struct Place {
    chat: String,
    chat_name: Value,
    person: String,
    person_name: Value,
    is_group: bool,
}

/// Where a message comes from. `None` means that the bot does not take messages from there.
async fn place_of(me: &Live<'_>, item: &Value) -> Step<Option<Place>> {
    let info = &item["chatInfo"];
    let none = Value::from("");
    let place = match info["type"].as_str() {
        Some("direct") => {
            let contact = &info["contact"];
            let person = number_in(contact, "contactId");
            let name = name_of(contact, "profile", &none);
            Place {
                chat: person.clone(),
                chat_name: name.clone(),
                person,
                person_name: name,
                is_group: false,
            }
        }
        Some("group") => {
            let group = &info["groupInfo"];
            let number = number_in(group, "groupId");
            if !takes_group(me, &number).await? {
                tracing::debug!("SimpleX: group {} not in allowlist", hidden(&number.into()));
                return Ok(None);
            }
            let chat = format!("group:{number}");
            let member = &item["chatItem"]["chatDir"]["groupMember"];
            Place {
                chat_name: name_of(group, "groupProfile", &chat.clone().into()),
                chat,
                person: number_in(member, "memberId"),
                person_name: name_of(member, "memberProfile", &none),
                is_group: true,
            }
        }
        kind => {
            tracing::debug!("SimpleX: unhandled chat type: {}", kind.unwrap_or_default());
            return Ok(None);
        }
    };
    if place.person.is_empty() {
        tracing::debug!("SimpleX: ignoring message with no sender");
        return Ok(None);
    }
    Ok(Some(place))
}

/// The time of a message, or the time now.
async fn time_of<'a>(me: &Live<'a>, meta: &Value) -> Step<Live<'a>> {
    let time = ["itemTs", "createdAt"].iter().map(|key| &meta[*key]);
    if let Some(time) = time.into_iter().find(|time| is_true(time)) {
        let read = me.other(&format!("{HERE}datetime.fromisoformat"));
        match read.part_of("", [time]).await {
            Ok(time) => return Ok(time),
            Err(error) => {
                let known = ["builtins:ValueError", "builtins:AttributeError"];
                if !is_a(me, &error, &known).await? {
                    return Err(error);
                }
            }
        }
    }
    let named = json!({"tz": me.other(&format!("{HERE}UTC"))});
    me.other(&format!("{HERE}datetime.now"))
        .part_of_named("", (), named)
        .await
}

async fn receive(me: &Live<'_>, item: &Value) -> Step<()> {
    let message = &item["chatItem"];
    let content = &message["content"];
    let direction = message["chatDir"]["type"].as_str();
    // The own messages of the bot come back.
    if matches!(direction, Some("directSnd" | "groupSnd")) || content["type"] != "rcvMsgContent" {
        return Ok(());
    }
    let content = &content["msgContent"];
    let kind = content["type"].as_str().unwrap_or_default();
    let is_only_file = is_true(&item[ONLY_FILE]);
    let has_text = ["text", "file", "image", "voice", "link", "video"].contains(&kind);
    let text = if has_text && !is_only_file {
        text_of(content.get("text"))
    } else {
        String::new()
    };
    if text.is_empty() && !is_only_file && !["image", "file", "voice"].contains(&kind) {
        return Ok(());
    }
    let Some(place) = place_of(me, item).await? else {
        return Ok(());
    };
    let Some(file) = file_of(me, item, &message["file"]).await? else {
        return Ok(());
    };
    let name = if is_true(&place.person_name) {
        &place.person_name
    } else {
        &place.person.clone().into()
    };
    let named = json!({
        "chat_id": place.chat, "chat_name": place.chat_name,
        "chat_type": if place.is_group { "group" } else { "dm" }, "user_id": place.person, "user_name": name,
    });
    let source = me.part_of_named("build_source", (), named).await?;
    let word = match &file {
        None => "TEXT",
        Some(file) if file.mime.starts_with("audio/") => "VOICE",
        Some(file) if file.mime.starts_with("image/") => "PHOTO",
        // The agent gets the content of other files as a document.
        Some(_) => "DOCUMENT",
    };
    let (mut paths, mut types, mut titles) = (Vec::new(), Vec::new(), Vec::new());
    if let Some(file) = file {
        paths.push(file.path);
        types.push(file.mime);
        titles.extend(Some(file.name).filter(|name| !name.is_empty()));
    }
    let named = json!({
        "source": source, "text": text, "message_type": me.other(&format!("{HERE}MessageType.{word}")),
        "media_urls": paths, "media_types": types, "media_filenames": titles,
        "timestamp": time_of(me, &message["meta"]).await?, "raw_message": item,
    });
    let event = me
        .other(&format!("{HERE}MessageEvent"))
        .part_of_named("", (), named)
        .await?;
    tracing::debug!(
        "SimpleX: message from {} in {}: {}",
        hidden(&place.person.into()),
        first_letters(&place.chat, 20),
        first_letters(&text, 50)
    );
    // Short texts that come fast after each other become one message.
    let next = if word == "TEXT" && !text.is_empty() {
        "_enqueue_text_event"
    } else {
        "handle_message"
    };
    me.call::<IgnoredAny>(next, [event]).await.map(|_| ())
}
