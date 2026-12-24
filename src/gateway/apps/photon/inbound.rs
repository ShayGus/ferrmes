//! What people write to the bot in iMessage.

use serde::de::IgnoredAny;
use serde_json::{Map, Value, json};

use super::{
    HERE,
    content::{get, has_voice, kind, label, link_in, own_part, shown, text, typed},
    files::light,
    react::{is_picture_of_new_link, remember_last, remember_link},
};
use crate::gateway::{
    apps::things::{calls_the_bot, without_the_call},
    commands::{
        function,
        step::{Step, except, is_a, new},
    },
    python::{is_true, str_of, strip},
    rules::{Rule, live::Live, values::Tuple},
};

macro_rules! bot {
    ($name:literal, |$call:ident, $me:ident| $work:expr) => {
        function!(
            concat!("plugins.platforms.photon.adapter:PhotonAdapter.", $name),
            |$call| {
                let $me = Live::argument(&$call, "self");
                $work
            }
        )
    };
}

pub(super) const RULES: &[Rule] = &[
    bot!("_message_matches_mention_patterns", |call, me| {
        let text: Option<String> = call.get("text")?;
        calls_the_bot(&me, &text.unwrap_or_default()).await
    }),
    bot!("_clean_mention_text", |call, me| {
        let text: Option<String> = call.get("text")?;
        without_the_call(&me, &text.unwrap_or_default()).await
    }),
    // In step: a message must have its place in the list before the next one comes.
    bot!("_on_inbound_line", |_call, me| take(&me).await)
        .keeps(&["line"])
        .in_step(),
    bot!("_reaction_to_own_message", |call, me| {
        let content: Value = call.get("content")?;
        is_own(&me, &content).await
    }),
    bot!("_backlog_notice_needed", |call, me| {
        let (content, voice): (Value, Value) = (call.get("content")?, call.get("transcribes")?);
        wants_an_answer(&me, &content, is_true(&voice)).await
    }),
    bot!("_report_backlog_drop", |call, me| {
        let (content, voice): (Value, Value) = (call.get("content")?, call.get("transcribes")?);
        let chat: String = call.get("chat")?;
        let args = Drop {
            content,
            has_voice: is_true(&voice),
        };
        drop_it(&me, &me.given("event"), &chat, args).await
    })
    .keeps(&["event"])
    .in_step(),
    bot!("_gate_stt_chat", |_call, me| {
        async {
            let event = me.given("event");
            let space = get(&event, &["space"]).await?.pop().unwrap_or_default();
            let content = content_of(&event)
                .await?
                .map_or(Value::Null, |(_, small)| small);
            let is_voice = must_listen(&me, &space, own_part(&content)).await?;
            let chat = space.get("id").filter(|chat| is_true(chat));
            Step::Ok(json!({"$tuple": [chat.map_or("".into(), Value::clone), is_voice]}))
        }
        .await
    })
    .keeps(&["event"]),
    bot!("_fffc_timeout_handler", |_call, me| {
        async {
            let time = me.other(&format!("{HERE}_FFFC_WAIT_SECONDS"));
            me.function::<IgnoredAny>(&format!("{HERE}asyncio.sleep"), [time])
                .await?;
            let chat: Value = me.given("chat_key").field("").await?;
            let waiting = me.later("_pending_fffc.pop", (&chat, Value::Null)).await?;
            if waiting.is_some() {
                let id: Value = me.given("message_id").field("").await?;
                tracing::warn!(
                    "[photon] wait for attachment was too long, can't retrieve attachment data (message {}, chat {})",
                    str_of(&id),
                    str_of(&chat)
                );
            }
            Step::Ok(())
        }
        .await
    }),
    bot!("_cancel_pending_fffc", |call, me| {
        let chat: Value = call.get("chat_key")?;
        no_longer_waits(&me, &chat).await
    }),
    bot!("_dispatch_inbound", |_call, me| {
        receive(&me, &me.given("event")).await
    })
    .keeps(&["event"]),
];

/// iMessage sends this sign first when a file comes later.
const PLACE_OF_A_FILE: &str = "\u{fffc}";

/// The content of an event, and the same without the bytes of its files. The message that it answers, if there is one,
/// is around the own part.
async fn content_of<'a>(event: &Live<'a>) -> Step<Option<(Live<'a>, Value)>> {
    let content = match event.make("get", ["content"]).await? {
        Some(content) if content.is_true().await? => content,
        _ => return Ok(None),
    };
    let mut small = light(&content).await?;
    if kind(&small) == "reply"
        && let Some(part) = content.make("get", ["content"]).await?
        && part.is_one_of(&["builtins:dict"]).await?
    {
        small["content"] = light(&part).await?;
    }
    Ok(Some((content, small)))
}

async fn is_needed(me: &Live<'_>) -> Step<bool> {
    me.function("builtins:bool", [me.given("self.require_mention")])
        .await
}

/// Whether the bot may look for its name in the sound of a voice message.
async fn may_listen(me: &Live<'_>) -> Step<bool> {
    let extra = me.given("self.config.extra");
    me.function(&format!("{HERE}voice_mention_gate_enabled"), [extra])
        .await
}

/// Whether the bot has to hear a message before it knows if the message is for it.
async fn must_listen(me: &Live<'_>, space: &Value, content: &Value) -> Step<bool> {
    Ok(space.get("type").is_some_and(|kind| kind == "group")
        && has_voice(content)
        && is_needed(me).await?
        && may_listen(me).await?)
}

/// Takes a line of the program of Photon. To hear a voice message takes a moment, so this work waits in a list for each
/// chat, and the messages after it wait too.
async fn take(me: &Live<'_>) -> Step<()> {
    me.call::<Value>("_note_upstream_activity", ()).await?;
    let line = me.given("line");
    let event = me
        .other(&format!("{HERE}json.loads"))
        .part_of("", [&line])
        .await;
    let event = match except(event)? {
        Ok(event) => event,
        Err(error) if is_a(me, &error, &["json:JSONDecodeError"]).await? => {
            tracing::debug!("[photon] skipping non-JSON inbound line");
            return Ok(());
        }
        Err(error) => return Err(error),
    };
    let about = get(&event, &["messageId", "space"]).await?;
    let [id, space] = <[Value; 2]>::try_from(about).unwrap_or_default();
    if is_true(&id) && me.call::<bool>("_dedup.is_duplicate", [id]).await? {
        return Ok(());
    }
    let content = content_of(&event)
        .await?
        .map_or(Value::Null, |(_, small)| small);
    let content = own_part(&content);
    let chat = space.get("id").filter(|chat| is_true(chat));
    let chat = chat.map_or_else(|| "".into(), Value::clone);
    let has_voice = must_listen(me, &space, content).await?;
    let work = me
        .other(&format!("{HERE}chat_ordered_work"))
        .part_of("", [me])
        .await?;
    if has_voice
        || is_true(&chat) && work.call("busy", [&chat]).await? && !is_urgent(me, content).await?
    {
        return wait(me, &work, &event, (chat, content, has_voice)).await;
    }
    let done = me.call::<IgnoredAny>("_dispatch_inbound", [&event]).await;
    if let Err(error) = except(done)? {
        tracing::error!("[photon] inbound dispatch failed: {}", error.text());
    }
    Ok(())
}

/// Whether the message is a command such as `/stop`, which must not wait.
async fn is_urgent(me: &Live<'_>, content: &Value) -> Step<bool> {
    if kind(content) != "text" {
        return Ok(false);
    }
    let words: Value = me
        .call("_clean_mention_text", [text(content, "text")])
        .await?;
    me.function(&format!("{HERE}bypasses_chat_order"), [words])
        .await
}

/// Puts a message into the list of its chat. A full list takes no more, because the messages are in the memory.
async fn wait(
    me: &Live<'_>,
    work: &Live<'_>,
    event: &Live<'_>,
    (chat, content, has_voice): (Value, &Value, bool),
) -> Step<()> {
    let bytes = me.given("line").part_of("encode", ["utf-8"]).await?;
    let size: u64 = bytes.call("__len__", ()).await?;
    let sizes = me.given("self._ordered_sizes");
    let used = new("builtins:dict.values", [&sizes], json!({}));
    let used: u64 = me.function("builtins:sum", [used]).await?;
    let most = async |name: &str| {
        me.other(&format!("{HERE}_MAX_ORDERED_{name}"))
            .field::<u64>("")
            .await
    };
    let count: u64 = sizes.call("__len__", ()).await?;
    if count >= most("EVENTS").await? || used + size > most("BYTES").await? {
        let args = (chat, event, content, has_voice);
        return me
            .call::<Value>("_report_backlog_drop", args)
            .await
            .map(|_| ());
    }
    let later = new(
        "functools:partial",
        (me.given("self._dispatch_inbound"), event),
        json!({}),
    );
    let task = work
        .later_named("submit", (chat, later), json!({"transcribes": has_voice}))
        .await?;
    let Some(task) = task else { return Ok(()) };
    me.put("_ordered_sizes", &task, size).await?;
    // Also a task that never starts gives its bytes back.
    task.call::<IgnoredAny>("add_done_callback", [me.given("self._ordered_sizes.pop")])
        .await
        .map(|_| ())
}

/// A message that finds no place in the list.
struct Drop {
    content: Value,
    has_voice: bool,
}

async fn drop_it(me: &Live<'_>, event: &Live<'_>, chat: &str, message: Drop) -> Step<()> {
    tracing::warn!("[photon] voice check backlog full; dropping incoming event");
    let args = (&message.content, message.has_voice);
    if chat.is_empty() || !me.call::<bool>("_backlog_notice_needed", args).await? {
        return Ok(());
    }
    let about = get(event, &["sender", "messageId"]).await?;
    let [sender, id] = <[Value; 2]>::try_from(about).unwrap_or_default();
    let is_ready: Value = me
        .function(&format!("{HERE}authorization_ready"), [me])
        .await?;
    if is_true(&is_ready) {
        let args = (sender.get("id"), "group", chat);
        let may: Value = me.call("_is_sender_authorized", args).await?;
        if may != true {
            return Ok(());
        }
    }
    // A program that does not answer must not stop the bot from reading.
    let limit = me.other(&format!("{HERE}asyncio.timeout"));
    let scope = limit.open("", [2], json!({})).await?;
    let work = async {
        let text = "I'm busy and couldn't process your last message. Please resend it.";
        let sent = me
            .part_of_named("send", (chat, text), json!({"reply_to": id}))
            .await?;
        if !sent.part("success").await?.is_true().await? {
            tracing::warn!("[photon] could not send backlog notice");
        }
        Ok(())
    };
    let done = work.await;
    match except(scope.leave(done).await)? {
        Err(error) if is_a(me, &error, &["builtins:TimeoutError"]).await? => {
            tracing::warn!("[photon] backlog notice timed out");
            Ok(())
        }
        done => done,
    }
}

/// Whether a message is from the bot, as far as the bot still knows.
async fn is_own(me: &Live<'_>, content: &Value) -> Step<bool> {
    if text(content, "targetDirection") == "outbound" {
        return Ok(true);
    }
    match content.get("targetMessageId").filter(|id| is_true(id)) {
        Some(id) => me.call("_sent_message_ids.__contains__", [id]).await,
        None => Ok(false),
    }
}

/// Whether the person thinks that the bot got the message. Nobody needs to know that another message is lost.
async fn wants_an_answer(me: &Live<'_>, content: &Value, has_voice: bool) -> Step<bool> {
    match kind(content) {
        "poll_option" => Ok(!is_taken_back(content) && !strip(text(content, "title")).is_empty()),
        "reaction" => is_own(me, content).await,
        _ if has_voice => Ok(true),
        _ => {
            me.call("_message_matches_mention_patterns", [typed(content)])
                .await
        }
    }
}

/// Whether the person took a vote back.
fn is_taken_back(content: &Value) -> bool {
    content.get("selected") == Some(&Value::Bool(false))
}

/// The bot no longer waits for the file of a chat. The answer is whether it did.
async fn no_longer_waits(me: &Live<'_>, chat: &Value) -> Step<bool> {
    let waiting = me.later("_pending_fffc.pop", (chat, Value::Null)).await?;
    let Some(waiting) = waiting else {
        return Ok(false);
    };
    let Some(task) = waiting.item(1).await? else {
        return Ok(false);
    };
    if task.call("done", ()).await? {
        return Ok(false);
    }
    task.call::<IgnoredAny>("cancel", ()).await?;
    Ok(true)
}

/// Where a message comes from, and the message that it answers.
struct Place<'a> {
    chat: Value,
    kind: &'static str,
    person: Value,
    id: Value,
    time: Value,
    answered: Map<String, Value>,
    event: Live<'a>,
}

impl Place<'_> {
    async fn source(&self, me: &Live<'_>) -> Step<Value> {
        let person = Some(&self.person).filter(|person| is_true(person));
        let named = json!({
            "chat_id": self.chat, "chat_name": self.chat, "chat_type": self.kind, "user_id": self.person,
            "user_name": person, "message_id": self.id,
        });
        let source = me.part_of_named("build_source", (), named).await?;
        Ok(json!(source))
    }

    /// Gives a message to the gateway.
    async fn hand_over(&self, me: &Live<'_>, text: &str, kind: Value, more: Value) -> Step<()> {
        let mut named = json!({
            "text": text, "message_type": kind, "source": self.source(me).await?, "message_id": self.id,
            "raw_message": self.event, "timestamp": self.time,
        });
        if let Value::Object(named) = &mut named {
            named.extend(self.answered.clone());
            if let Value::Object(more) = more {
                named.extend(more);
            }
        }
        let event = me
            .other(&format!("{HERE}MessageEvent"))
            .part_of_named("", (), named)
            .await?;
        me.call::<IgnoredAny>("handle_message", [event])
            .await
            .map(|_| ())
    }
}

fn kind_named(me: &Live<'_>, name: &str) -> Value {
    json!(me.other(&format!("{HERE}MessageType.{name}")))
}

/// What the bot knows about the message that a person answers. Photon often does not have its text, so the bot looks
/// into its own list.
async fn answered(me: &Live<'_>, chat: &Value, content: &Value) -> Step<Map<String, Value>> {
    let id = content.get("targetMessageId").unwrap_or(&Value::Null);
    let words = content.get("targetText").filter(|text| is_true(text));
    let kept = if is_true(id) && words.is_none() {
        me.function(&format!("{HERE}_lookup_sent_text"), (chat, id))
            .await?
    } else {
        Value::Null
    };
    // After a new start the list is the only sign that the message was from the bot.
    let is_own = !kept.is_null() || is_own(me, content).await?;
    let known = json!({
        "reply_to_message_id": id, "reply_to_text": words.unwrap_or(&kept), "reply_to_is_own_message": is_own,
    });
    Ok(serde_json::from_value(known).unwrap_or_default())
}

async fn receive<'a>(me: &Live<'a>, event: &Live<'a>) -> Step<()> {
    let about = get(event, &["space", "sender", "messageId", "timestamp"]).await?;
    let [space, sender, id, time] = <[Value; 4]>::try_from(about).unwrap_or_default();
    let Some(chat) = space.get("id").filter(|chat| is_true(chat)) else {
        tracing::warn!("[photon] inbound missing space.id");
        return Ok(());
    };
    let is_group = space.get("type").is_some_and(|kind| kind == "group");
    let person = [sender.get("id"), space.get("phone")];
    let mut person = person.into_iter().flatten().filter(|id| is_true(id));
    let time = Some(time).filter(is_true).unwrap_or_else(|| "".into());
    let mut place = Place {
        chat: chat.clone(),
        kind: if is_group { "group" } else { "dm" },
        person: person.next().unwrap_or(chat).clone(),
        id,
        time: new(&format!("{HERE}_parse_timestamp"), [time], json!({})),
        answered: Map::new(),
        event: me.given("event"),
    };
    let Some((mut whole, small)) = content_of(event).await? else {
        return dispatch(me, &place, &me.given("event"), &json!({})).await;
    };
    let mut content = &small;
    let own = own_part(&small);
    let is_known = own
        .get("type")
        .is_some_and(|kind| !kind.is_null() && kind != "unknown");
    if kind(&small) == "reply" && small.get("content").is_some() && is_known {
        place.answered = answered(me, chat, &small).await?;
        content = own;
        whole = whole.part_of("get", ["content"]).await?;
    }
    dispatch(me, &place, &whole, content).await
}

/// `whole` is the content with the bytes of its files, and `content` is the same without them.
async fn dispatch(me: &Live<'_>, place: &Place<'_>, whole: &Live<'_>, content: &Value) -> Step<()> {
    let chat = str_of(&place.chat);
    match kind(content) {
        "read" | "read_receipt" => {
            let id = content.get("targetMessageId").filter(|id| is_true(id));
            let id = id.map_or_else(|| "unknown".to_owned(), str_of);
            tracing::debug!("[photon] outbound message read: {id}");
            return Ok(());
        }
        "reaction" => return react(me, place, content).await,
        "text" if strip(text(content, "text")) == PLACE_OF_A_FILE => {
            return expect_a_file(me, place).await;
        }
        "attachment" | "voice" if me.call("_cancel_pending_fffc", [&chat]).await? => {
            tracing::debug!("[photon] attachment arrived — cancelling U+FFFC timeout");
        }
        _ => {}
    }
    if is_picture_of_new_link(me, &chat, content).await? {
        let label = label(content);
        tracing::debug!("[photon] suppressing rich-link preview attachment: {label}");
        return Ok(());
    }
    remember_last(me, &chat, &place.id).await?;
    if kind(content) == "poll_option" {
        let choice = strip(text(content, "title"));
        if is_taken_back(content) {
            tracing::debug!("[photon] ignoring poll deselection");
        } else if choice.is_empty() {
            tracing::debug!("[photon] ignoring poll vote with empty title");
        } else {
            let kind = kind_named(me, "TEXT");
            place.hand_over(me, choice, kind, json!({})).await?;
        }
        return Ok(());
    }
    message(me, place, whole, content).await
}

/// A reaction counts only when it is on a message of the bot.
async fn react(me: &Live<'_>, place: &Place<'_>, content: &Value) -> Step<()> {
    if !me
        .call::<bool>("_reaction_to_own_message", [content])
        .await?
    {
        tracing::debug!("[photon] ignoring reaction on a message we didn't send");
        return Ok(());
    }
    let sign = content.get("emoji").filter(|sign| is_true(sign));
    let words = content.get("targetText").filter(|text| is_true(text));
    let more = json!({
        "reply_to_message_id": content.get("targetMessageId"), "reply_to_text": words,
        "reply_to_is_own_message": true,
    });
    let text = format!("reaction:added:{}", sign.map_or_default(str_of));
    let kind = kind_named(me, "TEXT");
    place.hand_over(me, &text, kind, more).await
}

/// The file of this message comes later.
async fn expect_a_file(me: &Live<'_>, place: &Place<'_>) -> Step<()> {
    me.call::<bool>("_cancel_pending_fffc", [&place.chat])
        .await?;
    let id = Some(&place.id).filter(|id| is_true(id));
    let args = (&place.chat, id.cloned().unwrap_or_else(|| "".into()));
    let wait = me.later("_fffc_timeout_handler", args).await?;
    let task = me
        .other(&format!("{HERE}asyncio.create_task"))
        .later("", [wait])
        .await?;
    let now: Value = me.function(&format!("{HERE}time.monotonic"), ()).await?;
    let waiting = json!({"$tuple": [now, task]});
    me.put("_pending_fffc", &place.chat, waiting).await?;
    tracing::debug!("[photon] U+FFFC placeholder received — waiting for attachment");
    Ok(())
}

/// The text of a message, its kind in `MessageType` of Hermes, and its files with their kinds.
type Parts = Tuple<(String, Value, Vec<String>, Vec<String>)>;

async fn message(me: &Live<'_>, place: &Place<'_>, whole: &Live<'_>, content: &Value) -> Step<()> {
    let has_gate = place.kind == "group" && is_needed(me).await?;
    let mut is_spoken = false;
    if has_gate {
        let matches = "_message_matches_mention_patterns";
        // The bot keeps no file of a message that is not for it, so it asks before it reads the files.
        if !me.call::<bool>(matches, [typed(content)]).await? {
            is_spoken = has_voice(content) && may_listen(me).await?;
            if !is_spoken {
                tracing::debug!(
                    "[photon] ignoring group message (require_mention=true, no mention pattern matched)"
                );
                return Ok(());
            }
        }
    }
    let (mut words, mut kind_of_all, paths, kinds) = if let Some(text) = shown(content) {
        (text, kind_named(me, "TEXT"), Vec::new(), Vec::new())
    } else {
        let read = me.other(&format!("{HERE}_normalize_content"));
        let parts: Parts = me
            .function(&format!("{HERE}asyncio.to_thread"), (read, whole))
            .await?;
        parts.items
    };
    if is_spoken {
        let is_sound = |kind: &str| kind.to_lowercase().starts_with("audio/");
        let files = paths.iter().zip(&kinds);
        let (sounds, others): (Vec<_>, Vec<_>) =
            files.partition(|(_, mime)| kind(content) == "voice" || is_sound(mime));
        let sounds: Vec<_> = sounds.into_iter().map(|(path, _)| path).collect();
        let named = json!({"adapter": me, "source": place.source(me).await?});
        let args = (&sounds, me.given("self._mention_patterns"));
        let heard: Value = me
            .other(&format!("{HERE}spoken_mention_clips"))
            .call_named("", args, named)
            .await?;
        if !is_true(&heard) {
            for (path, _) in others {
                if !sounds.contains(&path)
                    && let Err(error) = tokio::fs::remove_file(path).await
                {
                    tracing::debug!("[photon] a file of a message stays: {error}");
                }
            }
            tracing::debug!(
                "[photon] ignoring group voice note (require_mention=true, no wake word spoken)"
            );
            return Ok(());
        }
        // Else a message with a picture before the voice would not count as a voice message.
        kind_of_all = kind_named(me, "VOICE");
    }
    if has_gate {
        words = me.call("_clean_mention_text", [words]).await?;
    }
    let address = if let Ok(address) = link_in(content) {
        address
    } else {
        let find = format!("{HERE}_richlink_url_from_content");
        me.function(&find, [content]).await?
    };
    remember_link(
        me,
        &str_of(&place.chat),
        address.as_deref().unwrap_or(&words),
    )
    .await?;
    let more = json!({"media_urls": paths, "media_types": kinds});
    place.hand_over(me, &words, kind_of_all, more).await
}
