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
    // Python gives a class back with the module that has its code.
    ("microsoft_teams.apps.app:App", Native::Same(APP)),
    // Hermes writes these only as the types of its arguments. Without a name here, the store asks the Python program,
    // and that one waits for the library of Microsoft.
    ("microsoft_teams.apps:ActivityContext", ONLY_A_TYPE),
    (
        "microsoft_teams.api.activities.invoke.adaptive_card:AdaptiveCardInvokeActivity",
        ONLY_A_TYPE,
    ),
    (
        "microsoft_teams.api.models.invoke_response:AdaptiveCardInvokeResponse",
        ONLY_A_TYPE,
    ),
    ("microsoft_teams.apps.http.adapter:HttpMethod", ONLY_A_TYPE),
    (
        "microsoft_teams.apps.http.adapter:HttpRouteHandler",
        ONLY_A_TYPE,
    ),
];

const ONLY_A_TYPE: Native = Native::Same("builtins:object");

/// A `TypedDict` is a table with the arguments.
const TABLE: Native =
    Native::Function(|args, _| Box::pin(async move { Ok(args.named.into_iter().collect()) }));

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
    /// The web server that brings the requests.
    routes: Val,
    guard: Mutex<Option<Guard>>,
    /// The kind of thing that each function wants, and the function.
    listeners: Mutex<Vec<(Listens, Val)>>,
}

/// What Hermes does after the check of a sender. A sender with too many new keys has to try again after some seconds, and
/// `refused` gets them.
#[derive(Clone)]
struct Guard {
    checked: Val,
    refused: Val,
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
            routes: args
                .named("http_server_adapter")
                .cloned()
                .unwrap_or_default(),
            guard: Mutex::default(),
            listeners: Mutex::default(),
        }))))
    }

    /// Asks the web server for the requests of Teams.
    async fn begins(&self, world: &World) -> Result {
        let is_new = {
            let is_ready = self.0.is_ready.lock();
            !std::mem::replace(&mut *is_ready.unwrap_or_else(PoisonError::into_inner), true)
        };
        if is_new {
            let server = Val::object(Server(self.clone()));
            let work = world.get(&server, "handle_request").await?;
            let args = Args::new(["POST".into(), "/api/messages".into(), work]);
            world.call(&self.0.routes, "register_route", args).await?;
        }
        Ok(Val::None)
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

    /// The token in the head of a request, when it can come from Microsoft. Hermes asks this before it reads the body.
    fn looks(&self, heads: &Val) -> Val {
        let callers = self.0.callers.as_ref();
        let token =
            token(heads).filter(|token| callers.is_some_and(|callers| callers.look(token).is_ok()));
        token.map_or(Val::None, Val::from)
    }

    /// One request from Teams. The answer has `status` and `body`.
    async fn answers(&self, request: &Val, world: &World) -> Result {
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
            let guard = self.0.guard.lock();
            let guard = guard.unwrap_or_else(PoisonError::into_inner).clone();
            let checked = callers.check(&token, service).await;
            if let Err(refusal) = checked {
                tracing::warn!("JWT token validation failed: {refusal}");
                if let (Refusal::Later(seconds), Some(guard)) = (refusal, guard) {
                    let seconds = Val::Int(seconds.into());
                    world.run(&guard.refused, Args::new([seconds])).await?;
                }
                return refused(401, "Unauthorized");
            }
            if let Some(guard) = guard {
                world.run(&guard.checked, Args::default()).await?;
            }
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
            "server" => Some(Val::object(Server(self.clone()))),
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
                "initialize" => {
                    let near = world.clone();
                    Ok(world.later(async move { app.begins(&near).await }))
                }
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

/// The part of the app that gets the requests.
struct Server(App);

impl Object for Server {
    fn class(&self) -> &str {
        SERVER
    }

    fn get(&self, name: &str) -> Option<Val> {
        (name == "is_open").then(|| self.0.0.is_open.into())
    }

    fn has(&self, name: &str) -> bool {
        ["look", "guard", "handle_request"].contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let app = self.0.clone();
            match name {
                "look" => Ok(app.looks(args.need(0, "headers")?)),
                "guard" => {
                    let guard = Guard {
                        checked: args.need(0, "checked")?.clone(),
                        refused: args.need(1, "refused")?.clone(),
                    };
                    *app.0.guard.lock().unwrap_or_else(PoisonError::into_inner) = Some(guard);
                    Ok(Val::None)
                }
                "handle_request" => {
                    let near = world.clone();
                    Ok(world
                        .later(async move { app.answers(args.need(0, "request")?, &near).await }))
                }
                _ => Err(Error::no_field(SERVER, name)),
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
