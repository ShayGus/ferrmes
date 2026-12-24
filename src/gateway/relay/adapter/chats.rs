//! The real chat app of a chat, and what the connector can do there.

use serde_json::{Map, Value, json};

use super::{
    BASE, FILE, bot,
    slack::{hints, is_slack},
};
use crate::gateway::{
    apps::kit::{is_set, sent, text_of},
    commands::step::{Step, except, read},
    python::{is_true, str_of},
    rules::{
        Rule,
        live::Live,
        macros::{flow, plain},
        values::{Object, Truth, Tuple},
    },
};

/// What each connector can do, also an old one that sends no list.
const OLD_ORDERS: [&str; 4] = ["send", "edit", "typing", "follow_up"];

pub(in crate::gateway) const RULES: &[Rule] = &[
    plain!(
        "gateway.relay.adapter:_utf16_len",
        &[],
        |call, text: String| text.encode_utf16().count()
    ),
    plain!("gateway.relay.adapter:_send_result", &[], |call,
                                                       result: Map<
        String,
        Value,
    >,
                                                       extra: Map<
        String,
        Value,
    >| {
        let mut fields = answer_of(&json!(result));
        fields.extend(extra);
        sent(&Value::Object(fields))
    }),
    flow!("gateway.relay.adapter:_event_ids", |call| async {
        let (message, chat) = ids_of(&Live::argument(call, "event")).await?;
        Ok(Tuple {
            items: (message, chat),
        })
    }),
    flow!(
        "gateway.relay.adapter:_profile_from_session_key",
        |call, session_key: Option<String>| async {
            let any = Live::name(call, "gateway.relay.adapter:logger");
            profile_in(&any, &session_key.unwrap_or_default()).await
        }
    ),
    bot!("authorization_is_upstream", |bot| async {
        // The connector checks the writers of the messages before it sends them here.
        let _: &Live<'_> = bot;
        Ok(true)
    }),
    bot!("message_len_fn", |bot| async {
        Ok(measure(&Able::first(bot).await?))
    }),
    bot!("supports_status_text", |bot| async {
        Ok(is_slack(&Able::first(bot).await?.text("platform")))
    }),
    bot!("_negotiated_descriptor", |bot, platform: Value| async {
        if !is_true(&platform) {
            return Ok(None);
        }
        let known = bot.make("_transport.descriptor_for_platform", [platform]);
        Ok(except(known.await)?.ok().flatten())
    }),
    bot!("_chat_platform", |bot, chat_id: Value| async {
        app_or_first(bot, &str_of(&chat_id)).await
    }),
    bot!("_metrics_platform", |bot, chat_id: Value| async {
        if let Some(app) = app_of(bot, &str_of(&chat_id)).await? {
            return Ok(Some(app));
        }
        let mut apps = names(bot).await?;
        apps.dedup();
        apps.sort();
        apps.dedup();
        if apps.len() > 1 {
            return Ok(None);
        }
        Ok(Some(Able::first(bot).await?.text("platform")))
    }),
    bot!(
        "warning_notifications_enabled",
        |bot, logical_platform: Value, chat_id: Value, metadata: Option<Map<String, Value>>| async {
            let known = metadata.unwrap_or_default();
            let known = known.get("_relay_logical_platform");
            let app = [Some(&logical_platform), known];
            let app = app.into_iter().flatten().find(|app| is_true(app));
            let app = match app {
                Some(app) => app.clone(),
                None => json!(app_or_first(bot, &str_of(&chat_id)).await?),
            };
            let ask = bot.other(&format!("{BASE}.warning_notifications_enabled"));
            ask.call::<Value>("", (bot, app)).await
        }
    ),
    bot!(
        "_descriptor_for_chat",
        |bot, chat_id: Value, platform: Option<String>| async {
            let app = match platform.filter(|app| !app.is_empty()) {
                Some(app) => Some(app),
                None => app_of(bot, &str_of(&chat_id)).await?,
            };
            if let Some(app) = app {
                let known = bot.make("_transport.descriptor_for_platform", [app]);
                if let Some(known) = except(known.await)?.ok().flatten() {
                    return Ok(known);
                }
            }
            bot.part("descriptor").await
        }
    ),
    bot!("max_message_length_for_chat", |bot, chat_id: Value| async {
        let able = Able::of_chat(bot, &str_of(&chat_id), None).await?;
        Ok(able.0.get("max_message_length").cloned())
    }),
    bot!("message_len_fn_for_chat", |bot, chat_id: Value| async {
        let able = Able::of_chat(bot, &str_of(&chat_id), None).await?;
        Ok(measure(&able))
    }),
    bot!("supports_draft_streaming", |bot, chat_id: Value| async {
        let chat = (!chat_id.is_null()).then(|| str_of(&chat_id));
        can_draft(bot, chat.as_deref()).await
    }),
    bot!(
        "prefers_fresh_final_streaming",
        |bot, content: Option<String>, metadata: Value, chat_id: Value| async {
            let mut app = Value::Null;
            if !chat_id.is_null() {
                app = json!(app_of(bot, &str_of(&chat_id)).await?);
            }
            if app.is_null() {
                app = metadata.get("platform").cloned().unwrap_or_default();
            }
            let app = if app.is_null() {
                Able::first(bot).await?.text("platform")
            } else {
                str_of(&app)
            };
            // Slack makes the preview of a link only for a new message, and not for a change of an old one.
            let hints = hints(bot, &app).await?;
            Ok(hints.values().any(|hint| *hint == json!(true))
                && has_link(&content.unwrap_or_default()))
        }
    ),
    bot!("stream_is_message_for_chat", |bot, chat_id: Value| async {
        is_message(bot, &str_of(&chat_id)).await
    }),
    bot!("supports_native_task_cards", |bot| async {
        Ok(Able::first(bot).await?.lists("task_card"))
    }),
    bot!("native_task_cards_enabled", |bot| async {
        Ok(Able::first(bot).await?.lists("task_card"))
    }),
    bot!("fronts_platform", |bot, platform: Value| async {
        let app = text_of(Some(&name_of(&platform)));
        Ok(!app.is_empty() && names(bot).await?.contains(&app))
    }),
    bot!(
        "supports_inchannel_continuable_for_platform",
        |bot, platform: Value| async {
            let app = text_of(Some(&name_of(&platform)));
            if let Some(able) = Able::of_app(bot, &app).await? {
                return Ok(able.is("supports_inchannel_continuable"));
            }
            let is_able: Truth = bot.field("supports_inchannel_continuable").await?;
            Ok(is_able.0)
        }
    ),
];

/// The function that measures a text for the chat app.
fn measure(able: &Able) -> Object {
    Object::name(if able.text("len_unit") == "utf16" {
        "gateway.relay.adapter:_utf16_len"
    } else {
        "builtins:len"
    })
}

/// Whether the text has an address that Slack can show a preview of.
fn has_link(text: &str) -> bool {
    [
        "http://", "https://", "<http:", "<https:", "](http:", "](https:",
    ]
    .iter()
    .any(|start| text.contains(start))
}

/// The value of an enumeration, or the thing itself.
pub(super) fn name_of(value: &Value) -> Value {
    let is_word = value.get("$enum").is_some();
    let word = value.get("v").filter(|_| is_word);
    word.unwrap_or(value).clone()
}

/// The fields of `SendResult` for an answer of the connector.
pub(super) fn answer_of(result: &Value) -> Map<String, Value> {
    let fields = json!({
        "success": result.get("success").is_some_and(is_true),
        "message_id": result.get("message_id"), "error": result.get("error"),
    });
    fields.as_object().cloned().unwrap_or_default()
}

/// What the connector said that it can do for a chat app.
pub(super) struct Able(pub(super) Map<String, Value>);

impl Able {
    async fn read(bot: &Live<'_>, known: Value) -> Step<Self> {
        if let Some(fields) = known.get("f").and_then(Value::as_object) {
            return Ok(Self(fields.clone()));
        }
        // A test uses another object.
        let mut fields = Map::new();
        for name in [
            "platform",
            "max_message_length",
            "supports_draft_streaming",
            "len_unit",
            "supports_inchannel_continuable",
            "supports_block_formatting",
            "supported_ops",
        ] {
            let get = "builtins:getattr";
            let field = bot.function(get, (&known, name, Value::Null)).await?;
            fields.insert(name.to_owned(), field);
        }
        Ok(Self(fields))
    }

    /// For the first chat app of the connector.
    pub(super) async fn first(bot: &Live<'_>) -> Step<Self> {
        Self::read(bot, bot.field("descriptor").await?).await
    }

    /// For this chat app. It is `None` when the connector did not say anything about it.
    pub(super) async fn of_app(bot: &Live<'_>, app: &str) -> Step<Option<Self>> {
        if app.is_empty() {
            return Ok(None);
        }
        let known = bot.call::<Value>("_transport.descriptor_for_platform", [app]);
        match except(known.await)?.unwrap_or_default() {
            Value::Null => Ok(None),
            known => Self::read(bot, known).await.map(Some),
        }
    }

    /// For the chat app of this chat, or for the chat app that somebody named.
    pub(super) async fn of_chat(bot: &Live<'_>, chat: &str, app: Option<&str>) -> Step<Self> {
        let app = match app.filter(|app| !app.is_empty()) {
            Some(app) => app.to_owned(),
            None => app_of(bot, chat).await?.unwrap_or_default(),
        };
        match Self::of_app(bot, &app).await? {
            Some(able) => Ok(able),
            None => Self::first(bot).await,
        }
    }

    pub(super) fn is(&self, name: &str) -> bool {
        is_set(&self.0, name)
    }

    pub(super) fn text(&self, name: &str) -> String {
        text_of(self.0.get(name))
    }

    /// Whether the connector lists this order.
    pub(super) fn lists(&self, order: &str) -> bool {
        self.orders().any(|known| known == order)
    }

    /// The same, but a connector without a list can do the old orders.
    pub(super) fn can(&self, order: &str) -> bool {
        if self.orders().next().is_none() {
            OLD_ORDERS.contains(&order)
        } else {
            self.lists(order)
        }
    }

    fn orders(&self) -> impl Iterator<Item = &Value> {
        let orders = self.0.get("supported_ops");
        let orders = orders.and_then(|orders| orders.get("$tuple").unwrap_or(orders).as_array());
        orders.into_iter().flatten()
    }
}

/// The chat app from where the last message of the chat came.
pub(super) async fn app_of(bot: &Live<'_>, chat: &str) -> Step<Option<String>> {
    let app: Option<String> = bot.call("_platform_by_chat.get", [chat]).await?;
    Ok(app.filter(|app| !app.is_empty()))
}

/// The same, or the first chat app of the connector.
pub(super) async fn app_or_first(bot: &Live<'_>, chat: &str) -> Step<String> {
    match app_of(bot, chat).await? {
        Some(app) => Ok(app),
        None => Ok(Able::first(bot).await?.text("platform")),
    }
}

/// The names of the chat apps that the connector has for this gateway.
pub(super) async fn names(bot: &Live<'_>) -> Step<Vec<String>> {
    let bots: Option<Option<Vec<_>>> = bot.known_field("_transport._identities").await?;
    let bots: Vec<Tuple<(String, Value)>> = bots.flatten().unwrap_or_default();
    Ok(bots.into_iter().map(|bot| bot.items.0).collect())
}

pub(super) async fn is_message(bot: &Live<'_>, chat: &str) -> Step<bool> {
    let able = Able::of_chat(bot, chat, None).await?;
    Ok(is_slack(&able.text("platform")))
}

/// Whether the connector can show a text while the model writes it.
pub(super) async fn can_draft(bot: &Live<'_>, chat: Option<&str>) -> Step<bool> {
    let able = match chat {
        Some(chat) => Able::of_chat(bot, chat, None).await?,
        None => Able::first(bot).await?,
    };
    if !able.is("supports_draft_streaming") || !able.lists("draft") {
        return Ok(false);
    }
    let app = match chat {
        Some(chat) => app_or_first(bot, chat).await?,
        None => able.text("platform"),
    };
    // Such a text cannot have the settings for the previews of links.
    Ok(hints(bot, &app).await?.is_empty())
}

/// The message and the chat of an event.
pub(super) async fn ids_of(event: &Live<'_>) -> Step<(Value, Value)> {
    let message: Option<Value> = event.known_field("message_id").await?;
    let message = if let Some(message) = message.filter(is_true) {
        message
    } else {
        event.part("source").await?;
        let message: Option<Value> = event.known_field("source.message_id").await?;
        message.unwrap_or_default()
    };
    let chat: Option<Value> = event.known_field("source.chat_id").await?;
    Ok((message, chat.unwrap_or_default()))
}

/// The profile in a key such as `agent:<profile>:...`. It is `None` for the usual profile.
pub(super) async fn profile_in(any: &Live<'_>, key: &str) -> Step<Option<String>> {
    let mut parts = key.split(':');
    let (Some("agent"), Some(name)) = (parts.next(), parts.next()) else {
        return Ok(None);
    };
    if name.is_empty() {
        return Ok(None);
    }
    let find = "gateway.session:profile_from_session_key_namespace";
    let profile: Option<String> = any.function(find, [name]).await?;
    Ok(profile.filter(|profile| profile != "default"))
}

/// Fields of an object. A test can make an object without some of them.
pub(super) async fn fields_of(thing: &Live<'_>, names: &[&str]) -> Step<Vec<Value>> {
    // One field alone does not come as a tuple.
    if names.len() > 1 {
        match read::<Tuple<Vec<Value>>>(thing, names).await {
            Ok(fields) => return Ok(fields.items),
            Err(error) if error.is("builtins:AttributeError") => {}
            Err(error) => return Err(error),
        }
    }
    let mut fields = Vec::new();
    for name in names {
        fields.push(thing.known_field(name).await?.unwrap_or_default());
    }
    Ok(fields)
}

/// A name in the file of the adapter.
pub(super) fn own<'a>(bot: &Live<'a>, name: &str) -> Live<'a> {
    bot.other(&format!("{FILE}:{name}"))
}
