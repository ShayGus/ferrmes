//! What the adapter remembers of the messages that come in, so that an answer finds its way back.

use serde_json::{Map, Value, json};

use super::{
    bot,
    chats::{fields_of, ids_of, name_of},
};
use crate::gateway::{
    commands::step::{Step, except},
    python::{is_true, str_of},
    relay::small::with_scope,
    rules::{Rule, live::Live},
};

pub(in crate::gateway) const RULES: &[Rule] = &[
    bot!("prime_routing_cache", |bot| async {
        let Some(event) = bot.given_or_none("event") else {
            return Ok(());
        };
        if event.child("source").await?.is_some() {
            // The newer messages know it better than this old turn.
            bot.call_named::<Value>("_capture_scope", [event], json!({"fill_only": true}))
                .await?;
        }
        Ok(())
    }),
    bot!("_capture_scope", |bot, fill_only: bool| async {
        except(remember(bot, &bot.given("event"), fill_only).await)?.ok();
        Ok(())
    }),
    bot!(
        "_with_scope",
        |bot, chat_id: Value, metadata: Option<Map<String, Value>>, platform: Option<String>| async {
            let known = metadata.unwrap_or_default();
            with_scope(bot, &str_of(&chat_id), known, platform.as_deref()).await
        }
    ),
    bot!("_final_delivery_metadata", |bot,
                                      metadata: Option<
        Map<String, Value>,
    >| async {
        let mut known = metadata.unwrap_or_default();
        let source = bot.given("source");
        let names = ["scope_id", "user_id", "profile", "chat_id"];
        let values = fields_of(&source, &names).await?;
        let chat = values.last().map_or_default(str_of);
        for (name, value) in names.into_iter().zip(values).take(3) {
            if is_true(&value) {
                known.entry(name).or_insert(value);
            }
        }
        with_scope(bot, &chat, known, None).await
    }),
];

/// Keeps the chat app, the person and the server of the chat. The connector needs them to accept an answer.
pub(super) async fn remember(bot: &Live<'_>, event: &Live<'_>, is_old: bool) -> Step<()> {
    let Some(source) = event.child("source").await? else {
        return Ok(());
    };
    let names = [
        "chat_id",
        "platform",
        "user_id",
        "scope_id",
        "chat_type",
        "profile",
    ];
    let fields = fields_of(&source, &names).await?;
    let [chat, app, person, server, kind, profile] = fields.as_slice() else {
        return Ok(());
    };
    if !is_true(chat) {
        return Ok(());
    }
    let (chat, app) = (str_of(chat), name_of(app));
    let put = if is_old { "setdefault" } else { "__setitem__" };
    let has_app = is_true(&app) && app != "relay";
    if is_true(profile) {
        let none = Value::Object(Map::new());
        bot.call::<Value>("__dict__.setdefault", ("_profile_by_chat", none))
            .await?;
    }
    let (message, _) = ids_of(event).await?;
    for (list, value, is_known) in [
        ("_platform_by_chat", &app, has_app),
        ("_dm_user_by_chat", person, is_true(person)),
        ("_scope_by_chat", server, is_true(server)),
        ("_chat_type_by_chat", kind, is_true(kind)),
        ("_profile_by_chat", profile, is_true(profile)),
        ("_last_inbound_ts_by_chat", &message, is_true(&message)),
    ] {
        if is_known {
            bot.call::<Value>(&format!("{list}.{put}"), (&chat, str_of(value)))
                .await?;
        }
    }
    Ok(())
}
