//! The bot of the library: each method of the Telegram interface is a method of this object.

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use ferrmes_objects::{Args, Error, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use serde_json::Value;

use super::{error_of, failure, fields, no_method, request::RequestObject, value};
use crate::{
    bot::Bot,
    client::{Client, Own, OwnLimits, Settings},
    error::{Kind, TelegramError},
    form::Field,
    methods,
    net::Net,
};

/// A bot. A clone is the same bot.
#[derive(Clone)]
pub(super) struct BotObject(Arc<Inner>);

struct Inner {
    bot: Bot<Net>,
    updates: Val,
    others: Val,
    has_connections: AtomicBool,
    is_known: AtomicBool,
}

impl BotObject {
    /// The requests for new messages have their own connections. Without them they share those of the others.
    pub(super) fn new(
        settings: Settings,
        updates: &Arc<RequestObject>,
        others: &Arc<RequestObject>,
    ) -> Self {
        let client = Client {
            settings,
            updates: Arc::clone(&updates.0),
            others: Arc::clone(&others.0),
        };
        Self(Arc::new(Inner {
            bot: Bot::new(client),
            updates: Val::Object(Arc::clone(updates) as _),
            others: Val::Object(Arc::clone(others) as _),
            has_connections: AtomicBool::new(false),
            is_known: AtomicBool::new(false),
        }))
    }

    pub(super) fn client(&self) -> &Client<Net> {
        &self.0.bot.client
    }

    /// Opens the connections and asks Telegram who the bot is. That also checks the token.
    pub(super) async fn begin(&self) -> std::result::Result<(), TelegramError> {
        if self.is_known() {
            return Ok(());
        }
        if !self.0.has_connections.swap(true, Ordering::SeqCst) {
            self.client().updates.open();
            self.client().others.open();
        }
        let me = self.0.bot.call("get_me", Vec::new(), Vec::new()).await;
        if let Some(Err(crate::bot::Failure::Telegram(error))) = me {
            if error.kind != Kind::InvalidToken {
                return Err(error);
            }
            let token = &self.client().settings.token;
            let text = format!("The token `{token}` was rejected by the server.");
            return Err(TelegramError::new(Kind::InvalidToken, &text));
        }
        self.0.is_known.store(true, Ordering::SeqCst);
        Ok(())
    }

    pub(super) fn end(&self) {
        if self.0.has_connections.swap(false, Ordering::SeqCst) {
            self.client().updates.close();
            self.client().others.close();
            self.0.is_known.store(false, Ordering::SeqCst);
        }
    }

    fn is_known(&self) -> bool {
        self.0.has_connections.load(Ordering::SeqCst) && self.0.is_known.load(Ordering::SeqCst)
    }

    /// The work of one method.
    pub(super) fn start(&self, name: &str, args: Args, world: &World) -> Val {
        let (bot, near, name) = (self.clone(), world.clone(), name.to_owned());
        world.later(async move {
            let (items, named) = fields(&args, &near).await?;
            let answer = bot.0.bot.call(&name, items, named).await;
            let answer = answer.ok_or_else(|| no_method(bot.class(), &name))?;
            Ok(value(answer.map_err(failure)?, &bot))
        })
    }

    /// The content of a file that Telegram has.
    pub(super) async fn load(&self, path: &str, args: &Args) -> Result {
        let limit = |name| {
            let value = args.named.iter().find(|(own, _)| own == name);
            value.map_or(Own::Usual, |(_, value)| {
                Own::Is(super::request::seconds(value))
            })
        };
        let own = OwnLimits {
            connect: limit("connect_timeout"),
            read: limit("read_timeout"),
            write: limit("write_timeout"),
            pool: limit("pool_timeout"),
        };
        let content = self.0.bot.load(path, own).await;
        Ok(content.map_err(|error| error_of(&error))?.to_vec().into())
    }

    /// `do_api_request`: a request that the library does not know.
    fn raw(&self, args: Args, world: &World) -> Val {
        let (bot, near) = (self.clone(), world.clone());
        world.later(async move {
            let endpoint = args.text(0, "endpoint")?.to_owned();
            let given = args.get(1, "api_kwargs").cloned().unwrap_or_default();
            let Field::Plain(given) = super::field(&given, &near).await? else {
                let text = "a request that the library does not know cannot have a file";
                return Err(Error::new("builtins:TypeError", text));
            };
            let class = args.get(2, "return_type").map(Val::to_text);
            let answer = bot.0.bot.call_raw(&endpoint, given, OwnLimits::default());
            let answer = answer.await.map_err(failure)?;
            let thing = class.and_then(|class| {
                let class = class
                    .rsplit([':', '.', '\''])
                    .find(|part| !part.is_empty() && *part != ">")?;
                crate::things::Thing::new(class, answer.clone())
            });
            Ok(thing.map_or_else(
                || Val::from_json(answer),
                |thing| super::thing::ThingObject::val(thing, &bot),
            ))
        })
    }
}

impl Object for BotObject {
    fn class(&self) -> &'static str {
        "telegram.ext:ExtBot"
    }

    fn get(&self, name: &str) -> Option<Val> {
        let settings = &self.client().settings;
        Some(match name {
            "token" => settings.token.as_str().into(),
            "base_url" => settings.whole_base().into(),
            "base_file_url" => settings.whole_base_files().into(),
            "local_mode" => settings.is_local.into(),
            "request" => self.0.others.clone(),
            "_request" => Val::tuple([self.0.updates.clone(), self.0.others.clone()]),
            "defaults" | "private_key" | "rate_limiter" | "callback_data_cache" => Val::None,
            "_initialized" => self.is_known().into(),
            "bot" => super::thing::ThingObject::val(self.0.bot.me()?, self),
            _ => match self.0.bot.me()?.part(name)? {
                crate::things::Part::Plain(Value::Null) if !NAMES.contains(&name) => return None,
                part => value(part, self),
            },
        })
    }

    fn has(&self, name: &str) -> bool {
        const OWN: [&str; 6] = [
            "initialize",
            "shutdown",
            "do_api_request",
            "__aenter__",
            "__aexit__",
            "to_dict",
        ];
        OWN.contains(&name) || methods::is_known(name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let bot = (*self).clone();
            Ok(match name {
                "initialize" => world.later(async move {
                    bot.begin().await.map_err(|error| error_of(&error))?;
                    Ok(Val::None)
                }),
                "__aenter__" => world.later(async move {
                    let begin = bot.begin().await;
                    if begin.is_err() {
                        bot.end();
                    }
                    begin.map_err(|error| error_of(&error))?;
                    Ok(Val::Object(self))
                }),
                "shutdown" | "__aexit__" => world.later(async move {
                    bot.end();
                    Ok(Val::None)
                }),
                "do_api_request" => bot.raw(args, world),
                _ if methods::is_known(name) => bot.start(name, args, world),
                _ => return Err(no_method(self.class(), name)),
            })
        })
    }

    fn key(&self) -> Option<Val> {
        let me = self.0.bot.me()?;
        let id = me.data().get("id")?.as_i64()?;
        Some(Val::tuple(["Bot".into(), id.into()]))
    }

    /// The token stays out of each text.
    fn repr(&self) -> Option<String> {
        Some("ExtBot[...]".to_owned())
    }
}

/// The fields of the bot that Telegram can leave out.
const NAMES: [&str; 3] = ["username", "last_name", "link"];

/// `Bot(token, ...)`.
pub(super) fn make(args: &Args) -> Result {
    const HOST: &str = "https://api.telegram.org";
    let token = args.get(0, "token").map_or_else(String::new, Val::to_text);
    let place = |place, name, path: &str| {
        let given = args.get(place, name).map(Val::to_text);
        given.unwrap_or_else(|| format!("{HOST}{path}"))
    };
    let settings = Settings {
        token,
        base: place(1, "base_url", "/bot"),
        base_files: place(2, "base_file_url", "/file/bot"),
        is_local: args.named("local_mode").is_some_and(Val::is_true),
    };
    let request = |place, name| {
        let given = args
            .get(place, name)
            .and_then(Val::as_object::<RequestObject>);
        given.unwrap_or_else(RequestObject::usual)
    };
    let others = request(3, "request");
    let updates = request(4, "get_updates_request");
    Ok(Val::object(checked(settings, &updates, &others)?))
}

/// A bot needs a token.
pub(super) fn checked(
    settings: Settings,
    updates: &Arc<RequestObject>,
    others: &Arc<RequestObject>,
) -> Result<BotObject> {
    if settings.token.is_empty() {
        let text = "You must pass the token you received from https://t.me/Botfather!";
        let error = TelegramError::new(Kind::InvalidToken, text);
        return Err(error_of(&error));
    }
    Ok(BotObject::new(settings, updates, others))
}
