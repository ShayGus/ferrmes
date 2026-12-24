//! Which function of Hermes gets which update.

use std::sync::Arc;

use ferrmes_base::python::is_true;
use ferrmes_objects::{Args, Error, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use serde_json::{Map, Value};

use super::{app::App, claims::object, thing::ThingObject};

const DICE: &str = "plugins.platforms.telegram.telegram_dice:handle_dice_message";
const RICH: &str = "plugins.platforms.telegram.telegram_entities:rich_message_text";

/// Updates with a message, and not for example a press of a button.
const WITH_MESSAGE: [&str; 7] = [
    "channel_post",
    "message",
    "edited_channel_post",
    "edited_message",
    "business_message",
    "edited_business_message",
    "guest_message",
];

const MEDIA: [&str; 7] = [
    "photo",
    "video",
    "video_note",
    "audio",
    "voice",
    "document",
    "sticker",
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Text,
    Command,
    Location,
    Dice,
    Contact,
    Media,
    NewTopic,
    Press,
    Inline,
    Every,
}

/// The functions of Hermes in the order in which they get an update. The first one that wants it gets it.
const ALL: [(Kind, &str); 9] = [
    (Kind::Text, "_handle_text_message"),
    (Kind::Command, "_handle_command"),
    (Kind::Location, "_handle_location_message"),
    (Kind::Dice, DICE),
    (Kind::Contact, "_handle_contact_message"),
    (Kind::Media, "_handle_media_message"),
    (Kind::NewTopic, "_handle_forum_topic_created"),
    (Kind::Press, "_handle_callback_query"),
    (Kind::Inline, "_handle_inline_query"),
];

/// This group only looks at each update, next to the others.
pub(super) const WATCHERS: i64 = 99;

/// A function of Hermes and the updates that it wants.
pub(super) struct Handler {
    kind: Kind,
    function: &'static str,
}

impl Object for Handler {
    fn class(&self) -> &'static str {
        match self.kind {
            Kind::Press => "telegram.ext:CallbackQueryHandler",
            Kind::Inline => "telegram.ext:InlineQueryHandler",
            Kind::Every => "telegram.ext:TypeHandler",
            _ => "telegram.ext:MessageHandler",
        }
    }
}

fn has(data: &Map<String, Value>, name: &str) -> bool {
    data.get(name).is_some_and(is_true)
}

impl Handler {
    async fn wants(&self, update: &ThingObject, world: &World) -> Result<bool> {
        let data = update.data();
        match self.kind {
            Kind::Every => return Ok(true),
            Kind::Press => return Ok(has(data, "callback_query")),
            Kind::Inline => return Ok(has(data, "inline_query")),
            _ if !WITH_MESSAGE.iter().any(|name| has(data, name)) => return Ok(false),
            _ => {}
        }
        let whole = update.get("effective_message").unwrap_or_default();
        let Some(message) = whole.as_object::<ThingObject>() else {
            return Ok(false);
        };
        let data = message.data();
        let first = data.get("entities").and_then(|all| all.get(0));
        let is_command =
            || first.is_some_and(|first| first["type"] == "bot_command" && first["offset"] == 0);
        Ok(match self.kind {
            Kind::Text if is_command() => false,
            Kind::Text if has(data, "text") => true,
            // A message can also have a rich text, and then it has no other one.
            Kind::Text => {
                matches!(message.get("effective_attachment"), None | Some(Val::None)) && {
                    let text = world.name(RICH)?;
                    world.run(&text, Args::new([whole])).await?.is_true()
                }
            }
            Kind::Command => is_command(),
            Kind::Location => has(data, "location") || has(data, "venue"),
            Kind::Dice => has(data, "dice"),
            Kind::Contact => has(data, "contact"),
            Kind::Media => MEDIA.iter().any(|name| has(data, name)),
            Kind::NewTopic => data
                .get("forum_topic_created")
                .is_some_and(|it| !it.is_null()),
            Kind::Press | Kind::Inline | Kind::Every => false,
        })
    }
}

/// `TelegramAdapter._register_handlers`: gives the functions of Hermes to a new app.
pub(super) async fn register(args: Args, world: &World) -> Result {
    let (adapter, app) = (args.need(0, "self")?, args.need(1, "app")?);
    let app = app.as_object::<App>();
    let app = app.ok_or_else(|| Error::new("builtins:TypeError", "it is no app of Telegram"))?;
    let numbers = world.name("builtins:id")?;
    let mut own = Vec::new();
    let watcher = (Kind::Every, "_on_platform_update");
    for (kind, function) in ALL.into_iter().chain([watcher]) {
        let handler = Val::object(Handler { kind, function });
        let group = if kind == Kind::Every { WATCHERS } else { 0 };
        app.add(group, handler.clone());
        own.push(world.run(&numbers, Args::new([handler])).await?);
    }
    // A plugin that comes later puts its functions before these.
    let set = world.name("builtins:set")?;
    let own = world
        .run(&set, Args::new([own.into_iter().collect()]))
        .await?;
    object(adapter)?.set("_core_handler_ids", own);
    Ok(Val::None)
}

/// What one function did with an update.
pub(super) enum Served {
    NotWanted,
    Done,
}

/// Gives an update to one function, if it wants it.
pub(super) fn serve<'a>(
    app: &'a App,
    handler: &'a Val,
    update: &'a Val,
    context: &'a Val,
    world: &'a World,
) -> BoxFuture<'a, Result<Served>> {
    Box::pin(async move {
        if let Some(own) = handler.as_object::<Handler>() {
            let Some(thing) = update.as_object::<ThingObject>() else {
                return Ok(Served::NotWanted);
            };
            if !own.wants(&thing, world).await? {
                return Ok(Served::NotWanted);
            }
            let adapter = app.adapter();
            if own.function == DICE {
                app.accept(world).await?;
                let args = Args::new([adapter.clone(), update.clone(), context.clone()]);
                world.run(&world.name(DICE)?, args).await?;
            } else {
                let args = Args::new([update.clone(), context.clone()]);
                world
                    .wait(world.call(adapter, own.function, args).await?)
                    .await?;
            }
            return Ok(Served::Done);
        }
        // A handler of a plugin decides itself.
        let args = Args::new([update.clone()]);
        let wants = world
            .wait(world.call(handler, "check_update", args).await?)
            .await?;
        if matches!(wants, Val::None | Val::Bool(false)) {
            return Ok(Served::NotWanted);
        }
        app.accept(world).await?;
        let args = Args::new([update.clone(), app.val(), wants, context.clone()]);
        world
            .wait(world.call(handler, "handle_update", args).await?)
            .await?;
        Ok(Served::Done)
    })
}

/// What the library gives to a function next to the update.
pub(super) struct Context {
    pub(super) app: std::sync::Weak<App>,
    pub(super) bot: Val,
    pub(super) error: Val,
}

impl Object for Context {
    fn class(&self) -> &'static str {
        "telegram.ext:CallbackContext"
    }

    fn get(&self, name: &str) -> Option<Val> {
        Some(match name {
            "bot" => self.bot.clone(),
            "application" => Val::Object(self.app.upgrade()? as Arc<dyn Object>),
            "error" => self.error.clone(),
            "args" | "match" | "matches" | "job" => Val::None,
            _ => return None,
        })
    }
}
