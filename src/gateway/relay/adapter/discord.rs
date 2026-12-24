//! Commands, buttons and forms of Discord. The connector takes them from Discord and passes the request on, and here it
//! becomes a message for the gateway.

use serde_json::{Map, Value, json};

use super::{chats::fields_of, drafts::drop_oldest, life::no_time};
use crate::gateway::{
    apps::kit::{is_set, text_of, word_of},
    commands::step::{Step, except, log_error, read},
    python::{NoValue, is_true, parse, str_of, strip},
    rules::{
        Rule,
        live::Live,
        macros::{flow, plain},
        values::{Bytes, Object, Truth, Tuple, is_word},
    },
};

type Known = Map<String, Value>;

const FILE: &str = "gateway.relay.adapter_discord_interaction";
const LABELS: &str = "_discord_chat_labels";
const SAVED: &str = "_discord_labels_recorded";

macro_rules! discord {
    ($name:literal, |$bot:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        flow!(
            concat!("gateway.relay.adapter_discord_interaction:RelayDiscordInteractionMixin.", $name),
            |call $(, $param: $type)*| async move {
                let $bot = &Live::argument(call, "self");
                $work.await
            }
        )
    };
}

pub(in crate::gateway) const RULES: &[Rule] = &[
    discord!("_capture_ingress_scope", |bot| async {
        let event = bot.given("event");
        bot.call::<Value>("_capture_scope", [&event]).await?;
        if let Some(settings) = bot.child("_message_handler.__self__.config").await? {
            let has_more = settings.known_field::<Value>("multiplex_profiles").await?;
            if !has_more.is_some_and(|has_more| is_true(&has_more)) {
                // This gateway has one profile, and that one does all work.
                event.set("source.profile", Value::Null).await?;
            }
        }
        Ok(())
    }),
    discord!("_remember_discord_labels", |bot| async {
        remember(bot, &bot.given("source")).await
    }),
    discord!(
        "_discord_chat_labels_for",
        |bot, scope: String, chat_id: String| async { labels(bot, scope, chat_id).await }
    ),
    discord!("_on_passthrough", |bot| async {
        if let Err(error) = except(take(bot, &bot.given("forward")).await)? {
            let text = "relay passthrough_forward handling failed";
            log_error(bot, FILE, "warning", text, &error).await?;
        }
        Ok(())
    }),
    discord!("_interaction_admitted", |bot| async {
        let event = bot.given("event");
        let source = event.part("source").await?;
        bot.call::<Value>("_canonicalize", [&source]).await?;
        let may = bot.other("gateway.approval_actor:runner_answer_policy");
        let admins = may.part_of("", [source]).await?;
        let admins = admins.part("admin_user_ids").await?;
        let ask = "gateway.relay.admitted_authors:interaction_admitted";
        bot.function::<bool>(ask, (event, admins)).await
    }),
    discord!("_discord_interaction_to_event", |bot| async {
        read_request(bot, &bot.given("forward")).await
    }),
    plain!(
        "gateway.relay.adapter_discord_interaction:RelayDiscordInteractionMixin._decode_prompt_token",
        &[],
        |call, token: Option<String>| {
            let answer = answer_in(token.as_deref().unwrap_or_default());
            answer.map(|(question, choice)| Tuple {
                items: (question.to_owned(), choice.to_owned()),
            })
        }
    ),
    plain!(
        "gateway.relay.adapter_discord_interaction:RelayDiscordInteractionMixin._render_modal_submit",
        &[],
        |call, data: Known| text_of_form(&data)
    ),
    plain!(
        "gateway.relay.adapter_discord_interaction:RelayDiscordInteractionMixin._render_interaction_options",
        &[],
        |call, options: Value| texts_of(Some(&options))
    ),
];

type Key = Tuple<(String, String)>;

/// Keeps the name and the topic of a chat. A command comes without them, and a prompt with another name of the chat
/// costs the cache of the model.
async fn remember(bot: &Live<'_>, source: &Live<'_>) -> Step<()> {
    let names = ["platform", "chat_id", "scope_id", "chat_name", "chat_topic"];
    let fields = fields_of(source, &names).await?;
    let [app, chat, server, name, topic] = fields.as_slice() else {
        return Ok(());
    };
    if !is_word(app, "discord") || !is_true(chat) {
        return Ok(());
    }
    let key = Tuple {
        items: (text_of(Some(server)), str_of(chat)),
    };
    let labels = json!(Tuple {
        items: (name, topic)
    });
    let most: usize = bot.field("_DISCORD_LABELS_MAX").await?;
    keep(bot, LABELS, &key, &labels, most).await?;
    let Some(store) = bot.child("_session_store").await? else {
        return Ok(());
    };
    if bot.call::<Value>(&format!("{SAVED}.get"), [&key]).await? == labels {
        return Ok(());
    }
    let save = async {
        let save = store.part("record_chat_labels").await?;
        own_thread(bot).call::<Truth>("", (save, source)).await
    };
    let is_saved = match except(save.await)? {
        Ok(is_saved) => is_saved.0,
        Err(error) => {
            let text = "relay: Discord chat labels not recorded";
            log_error(bot, FILE, "debug", text, &error).await?;
            false
        }
    };
    if !is_saved {
        bot.call::<Value>(&format!("{SAVED}.pop"), (key, Value::Null))
            .await?;
        return Ok(());
    }
    keep(bot, SAVED, &key, &labels, most).await
}

async fn keep(bot: &Live<'_>, list: &str, key: &Key, value: &Value, most: usize) -> Step<()> {
    bot.put(list, key, value).await?;
    drop_oldest(&bot.part(list).await?, most).await
}

/// The last known name and topic of a chat. After a start of the gateway only the saved conversations know them.
async fn labels(bot: &Live<'_>, server: String, chat: String) -> Step<Value> {
    let nothing = json!(Tuple {
        items: (Value::Null, Value::Null),
    });
    let key = Tuple {
        items: (server.clone(), chat.clone()),
    };
    let known: Value = bot.call(&format!("{LABELS}.get"), [&key]).await?;
    if !known.is_null() {
        return Ok(known);
    }
    let read = async {
        let Some(store) = bot.child("_session_store").await? else {
            return Ok(Value::Null);
        };
        let find = store.part("chat_labels").await?;
        let app = Object::name("gateway.config:Platform.DISCORD");
        own_thread(bot)
            .call::<Value>("", (find, app, server, chat))
            .await
    };
    let saved = match except(read.await)? {
        Ok(saved) => saved,
        Err(error) => {
            let text = "relay: recorded Discord chat labels unreadable";
            log_error(bot, FILE, "debug", text, &error).await?;
            return Ok(nothing);
        }
    };
    let most: usize = bot.field("_DISCORD_LABELS_MAX").await?;
    if !saved.is_null() {
        keep(bot, SAVED, &key, &saved, most).await?;
    }
    let labels = if is_true(&saved) { saved } else { nothing };
    keep(bot, LABELS, &key, &labels, most).await?;
    Ok(labels)
}

fn own_thread<'a>(bot: &Live<'a>) -> Live<'a> {
    bot.other("gateway.relay.adapter_discord_interaction:asyncio.to_thread")
}

/// Takes a request that the connector passes on. The connector has answered it already.
async fn take(bot: &Live<'_>, request: &Live<'_>) -> Step<()> {
    let app: Option<Value> = request.known_field("platform").await?;
    let app = text_of(app.as_ref());
    if app == "discord"
        && let Some(event) = bot.make("_discord_interaction_to_event", [request]).await?
    {
        return go_on(bot, request, &event).await;
    }
    let mut words = Vec::new();
    for name in ["method", "path"] {
        let word: Option<Value> = request.known_field(name).await?;
        words.push(word.map_or_else(|| "?".to_owned(), |word| str_of(&word)));
    }
    let words = words.join(" path=");
    tracing::info!("relay passthrough_forward dropped (no handler): platform={app} method={words}");
    Ok(())
}

async fn go_on(bot: &Live<'_>, request: &Live<'_>, event: &Live<'_>) -> Step<()> {
    bot.call::<Value>("_capture_ingress_scope", [event]).await?;
    if bot
        .call::<Truth>("_consume_prompt_response", [event])
        .await?
        .0
    {
        return Ok(());
    }
    if !bot.call::<Truth>("_interaction_admitted", [event]).await?.0 {
        tracing::info!("relay: Discord interaction from a sender not admitted here dropped");
        return Ok(());
    }
    let source = event.part("source").await?;
    let names = ["message_id", "scope_id", "chat_id"];
    let known: Tuple<(Value, Value, Value)> = read(&source, &names).await?;
    let (message, server, chat) = known.items;
    event.set("message_id", message).await?;
    no_time(event).await?;
    let labels: Tuple<(Value, Value)> = bot
        .call("_discord_chat_labels_for", (text_of(Some(&server)), chat))
        .await?;
    let (name, topic) = labels.items;
    source.set("chat_name", name).await?;
    source.set("chat_topic", topic).await?;
    // The gateway must see that this event comes from the reader of the line.
    let scope = bot.other("gateway.session_ingress_context:relay_passthrough_event");
    let line = bot.child("_transport").await?;
    let work = bot.call::<Value>("handle_message", [event]);
    scope.within("", (line, request, event), work).await?;
    Ok(())
}

/// A request of Discord as a message, or `None` when it has no good content.
async fn read_request<'a>(bot: &Live<'a>, request: &Live<'a>) -> Step<Option<Live<'a>>> {
    let body = request.known_field::<Bytes>("body").await;
    let body = except(body)?.ok().flatten().unwrap_or(Bytes(Vec::new()));
    let Ok(body) = std::str::from_utf8(&body.0) else {
        return Ok(None);
    };
    let body = match parse(body) {
        Ok(body) => body,
        Err(NoValue::OnlyPython) => bot.function("json:loads", [body]).await?,
        Err(NoValue::Broken) => return Ok(None),
    };
    let Value::Object(body) = body else {
        return Ok(None);
    };
    let kind = body.get("type").and_then(Value::as_i64);
    let empty = Map::new();
    let data = body
        .get("data")
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    let mut is_order = false;
    let mut text = match kind {
        Some(2) => {
            let name = text_of(data.get("name"));
            let name = format!("/{name}").trim_end_matches('/').to_owned();
            is_order = !name.is_empty();
            if is_order {
                let mut words = vec![name];
                words.extend(texts_of(data.get("options")));
                strip(&words.join(" ")).to_owned()
            } else {
                name
            }
        }
        Some(3) => text_of(data.get("custom_id")),
        Some(5) => text_of_form(data),
        _ => String::new(),
    };
    let mut press = None;
    if kind == Some(3)
        && let Some((question, choice)) = answer_in(&text)
    {
        let message = body.get("message").and_then(|message| message.get("id"));
        let message = message.filter(|message| is_true(message)).map(str_of);
        press = Some(json!({
            "prompt_id": question, "option_id": choice, "prompt_message_id": message,
        }));
        text = format!("/{choice}");
        is_order = true;
    }
    let profile: Option<Value> = request.known_field("profile").await?;
    let source = bot.other("gateway.relay.adapter_discord_interaction:SessionSource");
    let source = source.part_of_named("", (), source_of(&body, profile.as_ref()));
    let event = json!({
        "text": text, "source": source.await?,
        "message_type": Object::name(if is_order {
            "gateway.platforms.event:MessageType.COMMAND"
        } else {
            "gateway.platforms.event:MessageType.TEXT"
        }),
    });
    let event = bot
        .other("gateway.platforms.event:MessageEvent")
        .part_of_named("", (), event);
    let event = event.await?;
    if let Some(press) = press {
        event.set("prompt_response", press).await?;
    }
    Ok(Some(event))
}

/// Who sent the request and where. The connector makes the same key for the conversation.
fn source_of(body: &Known, profile: Option<&Value>) -> Value {
    let word = |thing: Option<&Value>| thing.filter(|thing| is_true(thing)).map(str_of);
    let member = body.get("member").and_then(Value::as_object);
    let person = member
        .and_then(|member| member.get("user"))
        .filter(|person| is_true(person));
    let person = person.or_else(|| body.get("user"));
    let of_person = |name: &str| word(person.and_then(|person| person.get(name)));
    let name = word(member.and_then(|member| member.get("nick")));
    let name = name
        .or_else(|| of_person("global_name"))
        .or_else(|| of_person("username"));
    let server = word(body.get("guild_id"));
    let chat = text_of(body.get("channel_id"));
    let channel = body.get("channel").and_then(Value::as_object);
    let kind = channel
        .and_then(|channel| channel.get("type"))
        .and_then(Value::as_i64);
    let is_topic = server.is_some() && kind.is_some_and(|kind| (10..=12).contains(&kind));
    let parent = channel.and_then(|channel| channel.get("parent_id"));
    let kind = match (&server, is_topic) {
        (_, true) => "thread",
        (Some(_), _) => "group",
        _ => "dm",
    };
    json!({
        "platform": Object::name("gateway.config:Platform.DISCORD"), "chat_id": chat, "chat_type": kind,
        "thread_id": is_topic.then_some(&chat), "parent_chat_id": word(parent.filter(|_| is_topic)),
        "user_id": of_person("id"), "user_name": name, "scope_id": server, "message_id": word(body.get("id")),
        "delivered_via_upstream_relay": true, "profile": profile,
    })
}

/// The question and the choice in the name of a button, such as `hp1:<question>:<choice>`.
fn answer_in(name: &str) -> Option<(&str, &str)> {
    let mut parts = name.split(':');
    let ("hp1", question, choice, None) =
        (parts.next()?, parts.next()?, parts.next()?, parts.next())
    else {
        return None;
    };
    let is_name = |part: &str| {
        // The `$` in the pattern of Hermes also allows a line end.
        let part = part.strip_suffix('\n').unwrap_or(part);
        let is_sign = |sign: char| sign.is_ascii_alphanumeric() || "_.-".contains(sign);
        (1..=32).contains(&part.len()) && part.chars().all(is_sign)
    };
    (is_name(question) && is_name(choice)).then_some((question, choice))
}

/// The answers in a form, one line for each.
fn text_of_form(form: &Known) -> String {
    let mut lines = vec![text_of(form.get("custom_id"))];
    let mut open: Vec<&Value> = Vec::new();
    let list = form.get("components").and_then(Value::as_array);
    open.extend(list.into_iter().flatten().rev());
    while let Some(field) = open.pop() {
        let Some(field) = field.as_object() else {
            continue;
        };
        if is_set(field, "components") {
            let inside = field.get("components").and_then(Value::as_array);
            open.extend(inside.into_iter().flatten().rev());
        } else if is_set(field, "component") {
            open.extend(field.get("component"));
        }
        let value = field.get("value").or_else(|| field.get("values"));
        let value = match value {
            Some(Value::Array(values)) => values.iter().map(str_of).collect::<Vec<_>>().join(", "),
            Some(Value::Null) | None => continue,
            Some(value) => str_of(value),
        };
        if !strip(&value).is_empty() {
            lines.push(format!("{}: {value}", text_of(field.get("custom_id"))));
        }
    }
    strip(&lines.join("\n")).to_owned()
}

/// The words after a command. A part of a command has a name and its own words.
fn texts_of(options: Option<&Value>) -> Vec<String> {
    let mut texts = Vec::new();
    let options = options.and_then(Value::as_array).into_iter().flatten();
    for option in options.filter_map(Value::as_object) {
        if matches!(option.get("type").and_then(Value::as_i64), Some(1 | 2)) {
            let name = word_of(option, "name");
            if !name.is_empty() {
                texts.push(name);
            }
            texts.extend(texts_of(option.get("options")));
        } else if let Some(value) = option.get("value").filter(|value| !value.is_null()) {
            let value = str_of(value);
            let value = strip(&value);
            if !value.is_empty() {
                texts.push(value.to_owned());
            }
        }
    }
    texts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_of_a_button_has_a_question_and_a_choice() {
        assert_eq!(answer_in("hp1:ab.12:once"), Some(("ab.12", "once")));
        assert_eq!(answer_in("hp1:ab.12:once:x"), None);
        assert_eq!(answer_in("hp1:a b:once"), None);
        assert_eq!(answer_in("hp2:ab:once"), None);
    }

    #[test]
    fn the_words_of_a_part_of_a_command_come_after_its_name() {
        let options = json!([
            {"type": 1, "name": "set", "options": [{"type": 3, "value": " fast "}]},
            {"type": 3, "value": null}, {"type": 4, "value": 7},
        ]);
        assert_eq!(texts_of(Some(&options)), ["set", "fast", "7"]);
    }
}
