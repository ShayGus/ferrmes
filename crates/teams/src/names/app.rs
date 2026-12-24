//! The bot itself: `microsoft_teams.apps`.

use std::{
    env,
    sync::{Arc, LazyLock, Mutex, PoisonError},
};

use ferrmes_objects::{Args, Error, Names, Native, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use serde_json::{Map, Value, json};

use super::{
    models::{self, Model},
    raised,
};
use crate::{
    bot::Bot,
    callers::{Budget, Callers, Refusal},
};

const APP: &str = "microsoft_teams.apps:App";
const OPTIONS: &str = "microsoft_teams.common.http.client:ClientOptions";
const SENDER: &str = "microsoft_teams.apps.activity_sender:ActivitySender";
const SERVER: &str = "microsoft_teams.apps.http.http_server:HttpServer";

pub(super) const NAMES: Names = &[
    (
        APP,
        Native::Class {
            bases: &[],
            make: |args, _| Box::pin(async move { App::made(&args) }),
        },
    ),
    (
        OPTIONS,
        Native::Class {
            bases: &[],
            make: |args, _| {
                Box::pin(async move {
                    let heads = args.get(1, "headers").and_then(Val::to_json);
                    let agent = heads
                        .as_ref()
                        .and_then(|heads| heads["User-Agent"].as_str());
                    Ok(Val::object(Options(agent.unwrap_or_default().to_owned())))
                })
            },
        },
    ),
    // `httpx2` answers of this kind reach the adapter as plain tables.
    ("microsoft_teams.apps.http.adapter:HttpRequest", TABLE),
    ("microsoft_teams.apps.http.adapter:HttpResponse", TABLE),
    (
        "microsoft_teams.apps.activity_send:send_or_update_activity",
        Native::Function(|args, world| {
            Box::pin(async move {
                let app = args.need(0, "api")?.as_object::<App>();
                let app = app.ok_or_else(|| wrong("this is no API of a bot"))?;
                let args = Args::new([
                    args.need(1, "activity")?.clone(),
                    args.need(2, "ref")?.clone(),
                ]);
                Ok(world.later(async move { app.sends_to(&args).await }))
            })
        }),
    ),
];

/// A `TypedDict` is a table with the arguments.
const TABLE: Native =
    Native::Function(|args, _| Box::pin(async move { Ok(args.named.into_iter().collect()) }));

fn wrong(text: &str) -> Error {
    Error::new("builtins:TypeError", text)
}

/// The name of the program that uses the bot.
struct Options(String);

impl Object for Options {
    fn class(&self) -> &str {
        OPTIONS
    }
}

#[derive(Clone)]
struct App(Arc<Inner>);

struct Inner {
    bot: Option<Bot>,
    callers: Option<Callers>,
    /// No check of the sender, for a bot on the computer of its developer.
    is_open: bool,
    is_ready: Mutex<bool>,
    /// The kind of thing that each function wants, and the function.
    listeners: Mutex<Vec<(Listens, Val)>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Listens {
    Messages,
    Clicks,
}

impl App {
    fn made(args: &Args) -> Result {
        static BUDGET: LazyLock<Arc<Budget>> = LazyLock::new(Arc::default);
        let known = |name: &str| {
            let given = args.named(name).and_then(Val::text).map(str::to_owned);
            let given = given.filter(|given| !given.is_empty());
            given.or_else(|| {
                env::var(name.to_uppercase())
                    .ok()
                    .filter(|given| !given.is_empty())
            })
        };
        let options = args.named("client").and_then(Val::as_object::<Options>);
        let agent = options.map_or_else(String::new, |options| options.0.clone());
        let bot = match (known("client_id"), known("client_secret")) {
            (Some(id), Some(secret)) => {
                let tenant = known("tenant_id").unwrap_or_default();
                Some(Bot::new(&id, &secret, &tenant, &agent).map_err(|problem| raised(&problem))?)
            }
            _ => None,
        };
        let open = env::var("DANGEROUSLY_ALLOW_UNAUTHENTICATED_REQUESTS").unwrap_or_default();
        let callers = bot
            .as_ref()
            .map(|bot| Callers::new(&bot.login.id, bot.cloud, Arc::clone(&BUDGET)));
        Ok(Val::object(Self(Arc::new(Inner {
            bot,
            callers,
            is_open: ["1", "true", "yes", "on"].contains(&open.trim().to_lowercase().as_str()),
            is_ready: Mutex::default(),
            listeners: Mutex::default(),
        }))))
    }

    /// Sends a message to a chat on its server, and gives it with its number.
    async fn sends(
        &self,
        service: &str,
        chat: &str,
        under: Option<&str>,
        message: &Model,
    ) -> Result {
        let bot = self.0.bot.as_ref();
        let bot =
            bot.ok_or_else(|| Error::new("builtins:ValueError", "app credentials not configured"))?;
        let wire = message.wire();
        let id = bot.send(service, chat, under, &wire).await;
        let id = id.map_err(|problem| raised(&problem))?;
        Ok(Val::object(Model::new(&models::SENT).with("id", id)))
    }

    /// `send(chat, message)`, with `under` for an answer below another message.
    async fn sends_new(&self, chat: &str, under: Option<&str>, message: &Val) -> Result {
        if !*self
            .0
            .is_ready
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
        {
            let text = "app not initialized - call app.initialize() or app.start() first";
            return Err(Error::new("builtins:ValueError", text));
        }
        let bot = self.0.bot.as_ref();
        let bot =
            bot.ok_or_else(|| Error::new("builtins:ValueError", "app credentials not configured"))?;
        let message = models::message(message)?;
        message.put("from_", models::person(&bot.login.id));
        message.put("conversation", models::chat(chat));
        self.sends(&bot.service, chat, under, &message).await
    }

    /// `send(message, reference)`: to a chat where a person wrote before.
    async fn sends_to(&self, args: &Args) -> Result {
        let message = models::message(args.need(0, "activity")?)?;
        let to = args.need(1, "ref")?.as_object::<Model>();
        let to = to.ok_or_else(|| wrong("this is no reference to a chat"))?;
        message.put("from_", to.field("bot").unwrap_or_default());
        let chat = to.field("conversation").unwrap_or_default();
        message.put("conversation", chat.clone());
        let chat = chat.as_object::<Model>().and_then(|chat| chat.field("id"));
        let chat = chat.as_ref().and_then(Val::text).unwrap_or_default();
        let service = to.field("service_url");
        let service = service.as_ref().and_then(Val::text).unwrap_or_default();
        self.sends(service, chat, None, &message).await
    }

    /// Whether the head of a request can come from Microsoft. Hermes asks this before it reads the body.
    fn looks(&self, heads: &Val) -> Val {
        let token = token(heads);
        match (&self.0.callers, token) {
            _ if self.0.is_open => true.into(),
            (Some(callers), Some(token)) => callers.look(&token).is_ok().into(),
            _ => false.into(),
        }
    }

    /// One request from Teams. The answer has `status` and `body`, and `retry_after` when the sender must try again.
    /// `checked` runs when the sender is known, before the work for the message.
    async fn answers(&self, request: &Val, checked: Option<&Val>, world: &World) -> Result {
        let field = |name: &str| match request {
            Val::Dict(fields) => fields.get(name),
            _ => None,
        };
        let refused = |status: u16, text: &str| Ok(response(status, Some(json!({"error": text}))));
        let body = field("body").as_ref().and_then(Val::to_json);
        let Some(Value::Object(body)) = body else {
            tracing::error!("The body of the request is no table");
            return refused(500, "Internal server error");
        };
        if !self.0.is_open {
            let Some(callers) = &self.0.callers else {
                return refused(401, "Authentication not configured");
            };
            let Some(token) = field("headers").as_ref().and_then(token) else {
                tracing::warn!(
                    "inbound activity rejected: missing or malformed Authorization header (responding 401)"
                );
                return refused(401, "Unauthorized");
            };
            let service = body.get("serviceUrl").and_then(Value::as_str);
            if let Err(refusal) = callers.check(&token, service).await {
                tracing::warn!("JWT token validation failed: {refusal}");
                let answer = response(401, Some(json!({"error": "Unauthorized"})));
                if let (Refusal::Later(seconds), Val::Dict(answer)) = (refusal, &answer) {
                    answer.put("retry_after", Val::Int(seconds.into()));
                }
                return Ok(answer);
            }
        }
        if let Some(checked) = checked {
            world.run(checked, Args::default()).await?;
        }
        match self.handles(body, world).await {
            Ok((status, body)) => Ok(response(status, body)),
            Err(error) => {
                tracing::error!("{}: {error}", error.class());
                refused(500, "Internal server error")
            }
        }
    }

    /// Gives a message to the functions that listen to it.
    async fn handles(
        &self,
        body: Map<String, Value>,
        world: &World,
    ) -> Result<(u16, Option<Value>)> {
        let wrong = |text| Error::new("pydantic_core._pydantic_core:ValidationError", text);
        let activity = models::activity(body).map_err(wrong)?;
        let kind = match activity.class() {
            models::MESSAGE_CLASS => Some(Listens::Messages),
            models::CLICK_CLASS => Some(Listens::Clicks),
            _ => None,
        };
        let field = |name| activity.field(name).unwrap_or_default();
        let mut to = Model::new(&models::REFERENCE);
        for (name, from) in [
            ("activity_id", "id"),
            ("user", "from_"),
            ("locale", "locale"),
            ("bot", "recipient"),
            ("conversation", "conversation"),
            ("channel_id", "channel_id"),
            ("service_url", "service_url"),
        ] {
            to = to.with(name, field(from));
        }
        let context = Val::object(Context {
            activity: Val::object(activity),
            to: Val::object(to),
        });
        let listener = {
            let listeners = self.0.listeners.lock();
            let listeners = listeners.unwrap_or_else(PoisonError::into_inner);
            let mut listeners = listeners.iter();
            let listener = listeners.find(|(listens, _)| Some(*listens) == kind);
            listener.map(|(_, listener)| listener.clone())
        };
        // Only the first one runs, because the others wait for it to call `ctx.next()`.
        let Some(listener) = listener else {
            return Ok((200, None));
        };
        Ok(models::answer(
            &world.run(&listener, Args::new([context])).await?,
        ))
    }
}

fn response(status: u16, body: Option<Value>) -> Val {
    let body = body.map_or(Val::None, Val::from_json);
    [("status", Val::from(status)), ("body", body)]
        .into_iter()
        .collect()
}

/// The token in the head of a request.
fn token(heads: &Val) -> Option<String> {
    let Val::Dict(heads) = heads else {
        return None;
    };
    let known = heads.get("authorization").filter(Val::is_true);
    let known = known.or_else(|| heads.get("Authorization"))?;
    known.text()?.strip_prefix("Bearer ").map(str::to_owned)
}

impl Object for App {
    fn class(&self) -> &str {
        APP
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "id" => Some(
                self.0
                    .bot
                    .as_ref()
                    .map_or(Val::None, |bot| bot.login.id.as_str().into()),
            ),
            "api" => Some(Val::object(self.clone())),
            "activity_sender" => Some(Val::object(Part(self.clone(), SENDER))),
            "server" => Some(Val::object(Part(self.clone(), SERVER))),
            _ => None,
        }
    }

    fn has(&self, name: &str) -> bool {
        [
            "on_message",
            "on_card_action",
            "initialize",
            "send",
            "reply",
        ]
        .contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let app = Self::clone(&self);
            match name {
                "on_message" | "on_card_action" => {
                    let listener = args.need(0, "handler")?.clone();
                    let kind = if name == "on_message" {
                        Listens::Messages
                    } else {
                        Listens::Clicks
                    };
                    let mut listeners = self
                        .0
                        .listeners
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner);
                    listeners.push((kind, listener.clone()));
                    Ok(listener)
                }
                "initialize" => Ok(world.later(async move {
                    *app.0
                        .is_ready
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner) = true;
                    Ok(Val::None)
                })),
                "send" => Ok(world.later(async move {
                    let chat = args.text(0, "conversation_id")?;
                    app.sends_new(chat, None, args.need(1, "activity")?).await
                })),
                "reply" => Ok(world.later(async move {
                    let (chat, under) = (
                        args.text(0, "conversation_id")?,
                        args.text(1, "message_id")?,
                    );
                    for (name, value) in [("conversation_id", chat), ("message_id", under)] {
                        if value.trim().is_empty() {
                            let text = format!("{name} must be a non-empty string");
                            return Err(Error::new("builtins:ValueError", text));
                        }
                    }
                    app.sends_new(chat, Some(under), args.need(2, "activity")?)
                        .await
                })),
                _ => Err(Error::no_field(APP, name)),
            }
        })
    }
}

/// A part of the app that Hermes calls by its own name.
struct Part(App, &'static str);

impl Object for Part {
    fn class(&self) -> &str {
        self.1
    }

    fn has(&self, name: &str) -> bool {
        match self.1 {
            SENDER => name == "send",
            _ => ["look", "handle_request"].contains(&name),
        }
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let app = self.0.clone();
            match (self.1, name) {
                (SENDER, "send") => Ok(world.later(async move { app.sends_to(&args).await })),
                (SERVER, "look") => Ok(app.looks(args.need(0, "headers")?)),
                (SERVER, "handle_request") => {
                    let world_of_work = world.clone();
                    Ok(world.later(async move {
                        let request = args.need(0, "request")?;
                        app.answers(request, args.named("checked"), &world_of_work)
                            .await
                    }))
                }
                _ => Err(Error::no_field(self.1, name)),
            }
        })
    }
}

/// What a function of Hermes gets with a message.
struct Context {
    activity: Val,
    to: Val,
}

impl Object for Context {
    fn class(&self) -> &'static str {
        "microsoft_teams.apps.routing.activity_context:ActivityContext"
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "activity" => Some(self.activity.clone()),
            "conversation_ref" => Some(self.to.clone()),
            _ => None,
        }
    }
}
