//! Files that go out over the relay. The connector sends only files from an address, so a file of this computer goes to
//! the connector first.

use serde_json::{Map, Value, json};

use super::{
    BASE, FILE, bot,
    chats::{Able, app_of, name_of, own},
    drafts::{has_line, note_refusal},
    slack::prepare,
};
use crate::gateway::rules::values::NEW;
use crate::gateway::{
    apps::kit::{failed, sent},
    commands::step::{Step, except, log_error, read},
    python::{is_true, str_of},
    relay::{
        egress::{is_refused, why},
        small::with_scope,
    },
    rules::{
        Rule,
        live::Live,
        values::{Truth, Tuple},
    },
};

type Known = Map<String, Value>;

/// A method that sends a file of this computer. The usual adapter sends only a text about it.
macro_rules! local {
    ($name:literal, $kind:literal, $path:ident $(, $filename:ident)?) => {
        bot!(
            $name,
            |bot,
             chat_id: Value,
             $path: Value,
             caption: Value,
             $($filename: Value,)?
             reply_to: Value,
             metadata: Option<Known>,
             kwargs: Known| async {
                let mut named = kwargs;
                for (name, value) in [
                    ("caption", &caption),
                    ("reply_to", &reply_to),
                    ("metadata", &json!(metadata)),
                    $((stringify!($filename), &$filename),)?
                ] {
                    named.insert(name.to_owned(), value.clone());
                }
                let base = bot.other(concat!("gateway.platforms.base:BasePlatformAdapter.", $name));
                let notice = base.part_of_named("", (bot, &chat_id, &$path), Value::Object(named));
                let file = File {
                    chat: &chat_id,
                    kind: $kind,
                    source: &$path,
                    is_local: true,
                    caption,
                    name: [Value::Null, $($filename)?].into_iter().next_back().unwrap_or_default(),
                    reply_to,
                    known: metadata.unwrap_or_default(),
                };
                send_or_say(bot, file, notice).await
            }
        )
    };
}

pub(in crate::gateway) const RULES: &[Rule] = &[
    bot!("_get_media_client", |bot| async {
        if let Some(client) = bot.child("_media_client").await? {
            return Ok(Some(client));
        }
        match except(new_client(bot).await)? {
            Ok(client) => Ok(client),
            Err(error) => {
                log_error(bot, FILE, "debug", "relay media client init failed", &error).await?;
                Ok(None)
            }
        }
    }),
    bot!(
        "_send_media",
        |bot,
         chat_id: Value,
         media_kind: String,
         source: Value,
         source_is_path: bool,
         caption: Value,
         filename: Value,
         reply_to: Value,
         metadata: Option<Known>| async {
            let file = File {
                chat: &chat_id,
                kind: &media_kind,
                source: &source,
                is_local: source_is_path,
                caption,
                name: filename,
                reply_to,
                known: metadata.unwrap_or_default(),
            };
            Ok(match send(bot, file).await? {
                Outcome::Done(result) => result,
                Outcome::NoWay => Value::Null,
                Outcome::Lost(why) => json!({
                    (NEW.as_str()): "gateway.relay.adapter:_MediaNotDelivered", "args": [why], "named": {},
                }),
            })
        }
    ),
    bot!(
        "send_image",
        |bot,
         chat_id: Value,
         image_url: Value,
         caption: Value,
         reply_to: Value,
         metadata: Option<Known>| async {
            let named = json!({"caption": caption, "reply_to": reply_to, "metadata": metadata});
            let file = File {
                chat: &chat_id,
                kind: "image",
                source: &image_url,
                is_local: false,
                caption,
                name: Value::Null,
                reply_to,
                known: metadata.unwrap_or_default(),
            };
            if let Outcome::Done(result) = send(bot, file).await? {
                return Ok(result);
            }
            let base = bot.other(&format!("{BASE}.send_image"));
            let result = base
                .make_named("", (bot, &chat_id, &image_url), named)
                .await?;
            Ok(json!(result))
        }
    ),
    local!("send_image_file", "image", image_path),
    local!("send_voice", "voice", audio_path),
    local!("send_video", "video", video_path),
    local!("send_document", "document", file_path, file_name),
    bot!(
        "_send_local_media",
        |bot,
         chat_id: Value,
         media_kind: String,
         path: Value,
         caption: Value,
         reply_to: Value,
         metadata: Option<Known>,
         filename: Value| async {
            let file = File {
                chat: &chat_id,
                kind: &media_kind,
                source: &path,
                is_local: true,
                caption,
                name: filename,
                reply_to,
                known: metadata.unwrap_or_default(),
            };
            let notice = bot.given("fallback");
            send_or_say(bot, file, async { notice.part_of("", ()).await }).await
        }
    ),
];

struct File<'b> {
    chat: &'b Value,
    kind: &'b str,
    source: &'b Value,
    is_local: bool,
    caption: Value,
    name: Value,
    reply_to: Value,
    known: Known,
}

enum Outcome {
    /// The `SendResult`.
    Done(Value),
    /// The connector cannot send files, so the usual adapter does it.
    NoWay,
    /// The connector can send files, but this one did not arrive.
    Lost(String),
}

/// Makes the client for the files of the connector. It has the same login as the line.
async fn new_client<'a>(bot: &Live<'a>) -> Step<Option<Live<'a>>> {
    let url: Option<String> = bot.function("gateway.relay:relay_url", ()).await?;
    let login = bot.other("gateway.relay:relay_connection_auth");
    let login: Tuple<(Value, Value)> = login.call("", ()).await?;
    let Some(url) = url.filter(|url| !url.is_empty()) else {
        return Ok(None);
    };
    let place = "gateway.relay.media:media_base_url";
    let place: Value = bot.function(place, [url]).await?;
    let (name, secret) = login.items;
    let client = own(bot, "RelayMediaClient").part_of("", (place, name, secret));
    let client = client.await?;
    if !client.field::<Truth>("enabled").await?.0 {
        return Ok(None);
    }
    bot.set("_media_client", &client).await?;
    Ok(Some(client))
}

async fn send(bot: &Live<'_>, file: File<'_>) -> Step<Outcome> {
    let chat = str_of(file.chat);
    let mut known = file.known;
    let app = known
        .shift_remove("_relay_logical_platform")
        .filter(is_true);
    let app = app.map(|app| str_of(&name_of(&app)));
    if let Some(app) = &app
        && !bot.call::<bool>("fronts_platform", [app]).await?
    {
        let why = format!("relay does not front platform {app}");
        return Ok(Outcome::Done(failed(why)));
    }
    if !has_line(bot).await?
        || !Able::of_chat(bot, &chat, app.as_deref())
            .await?
            .can("send_media")
    {
        return Ok(Outcome::NoWay);
    }
    let mut source = file.source.clone();
    if file.is_local {
        let Some(client) = bot.make("_get_media_client", ()).await? else {
            return Ok(Outcome::NoWay);
        };
        let named = json!({"filename": file.name});
        let place: Tuple<(Value, Value)> = client
            .call_named("upload_with_error", [&source], named)
            .await?;
        let (place, why) = place.items;
        if !is_true(&place) {
            let why = str_of(&why);
            return Ok(Outcome::Lost(format!("relay media upload failed: {why}")));
        }
        source = place;
    }
    let reply_to = prepare(bot, &chat, file.reply_to, &mut known).await?;
    let known = with_scope(bot, &chat, known, app.as_deref()).await?;
    let caption = Some(&file.caption).filter(|caption| is_true(caption));
    let mut action = json!({
        "op": "send_media", "chat_id": file.chat, "media_kind": file.kind, "source_url": source,
        "content": caption.unwrap_or(&json!("")), "reply_to": reply_to, "metadata": known,
    });
    if is_true(&file.name) {
        action["filename"] = file.name;
    }
    let order = Order {
        chat: &chat,
        action,
        app,
        subject: None,
        level: Some("warning"),
        shows_refusal: true,
        shows_doubt: true,
    };
    let Some(result) = try_order(bot, order).await? else {
        return Ok(if file.is_local {
            Outcome::Lost("connector did not deliver the attachment".to_owned())
        } else {
            Outcome::NoWay
        });
    };
    let is = |name: &str| result.get(name).is_some_and(is_true);
    let error = result.get("error").cloned().unwrap_or_default();
    Ok(Outcome::Done(if is("ambiguous") {
        // The file can be there, so nobody sends it again and nobody says that it is missing.
        let error_text = str_of(&error);
        tracing::warn!("relay send_media to {chat} unconfirmed (ack lost): {error_text}");
        sent(&json!({"success": true, "raw_response": {"ambiguous": true, "error": error}}))
    } else if is("success") {
        let message = result.get("message_id");
        sent(&json!({"success": true, "message_id": message, "raw_response": result}))
    } else {
        sent(&json!({"success": false, "error": why(&result), "raw_response": result}))
    }))
}

/// Sends a file of this computer. When it does not arrive, the chat gets a text about it, and the caller gets a
/// failure: nobody may write down a lost file as sent.
async fn send_or_say<'a>(
    bot: &Live<'a>,
    file: File<'_>,
    notice: impl Future<Output = Step<Live<'a>>> + Send,
) -> Step<Value> {
    let why = match send(bot, file).await? {
        Outcome::Done(result) => return Ok(result),
        Outcome::NoWay => return Ok(json!(notice.await?)),
        Outcome::Lost(why) => why,
    };
    let shown = notice.await?;
    let names = ["message_id", "success", "raw_response"];
    let fields: Tuple<(Value, Value, Value)> = read(&shown, &names).await?;
    let (message, is_shown, raw) = fields.items;
    Ok(sent(&json!({
        "success": false, "message_id": message, "error": format!("attachment not delivered: {why}"),
        "raw_response": {"failure_notice_sent": is_true(&is_shown), "fallback": raw},
    })))
}

/// An order that the connector can be too old for.
pub(super) struct Order<'b> {
    pub(super) chat: &'b str,
    pub(super) action: Value,
    pub(super) app: Option<String>,
    /// The name in the log. It is the chat when it is `None`.
    pub(super) subject: Option<&'b str>,
    /// How important a normal failure is in the log. It is `None` for no line.
    pub(super) level: Option<&'b str>,
    /// Whether the caller wants the answer when the connector refuses the chat.
    pub(super) shows_refusal: bool,
    /// Whether the caller wants the answer when nobody knows if the order was done.
    pub(super) shows_doubt: bool,
}

/// Gives the connector an order. The result is `None` when the caller must do it in another way. It is
/// `gateway.relay.adapter:RelayAdapter._gated_op` of Hermes.
pub(super) async fn try_order(bot: &Live<'_>, order: Order<'_>) -> Step<Option<Value>> {
    let name = order.action.get("op").map_or_default(str_of);
    let able = Able::of_chat(bot, order.chat, order.app.as_deref());
    if !has_line(bot).await? || !able.await?.can(&name) {
        return Ok(None);
    }
    let work = async {
        let app = match order.app {
            Some(app) if !app.is_empty() => Some(app),
            _ => app_of(bot, order.chat).await?,
        };
        let named = json!({"platform": app});
        bot.call_named::<Value>("_transport.send_outbound", [order.action], named)
            .await
    };
    let result = match except(work.await)? {
        Ok(result) => result,
        Err(error) => {
            let text = format!("relay {name} transport failure");
            log_error(bot, FILE, "debug", &text, &error).await?;
            return Ok(None);
        }
    };
    let is = |name: &str| result.get(name).is_some_and(is_true);
    if is("success") || (order.shows_doubt && is("ambiguous")) {
        return Ok(Some(result));
    }
    let subject = order.subject.unwrap_or(order.chat);
    if is_refused(&result) {
        note_refusal(bot, &name, subject, &result).await?;
        return Ok(order.shows_refusal.then_some(result));
    }
    if let Some(level) = order.level {
        let error = result
            .get("error")
            .map_or_else(|| "None".to_owned(), str_of);
        let text = format!("relay {name} declined for {subject}: {error}");
        own(bot, "logger")
            .call::<Value>(level, ("%s", text))
            .await?;
    }
    Ok(None)
}
