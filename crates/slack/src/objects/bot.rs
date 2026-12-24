//! `AsyncApp` and `AsyncSocketModeHandler`: the functions of Hermes for the messages of Slack, and the live connection.

use std::{
    future,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use ferrmes_objects::{Args, Error, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use serde_json::{Map, Value};
use tokio::sync::Mutex as Turn;

use super::{field, text, web::WebClient, wrong_type, wrong_value};
use crate::{
    app::{Ack, App, Message, Name, Problem, Wants},
    body,
    socket::{PING_INTERVAL, Socket},
};

pub(super) const APP: &str = "slack_bolt.app.async_app:AsyncApp";
pub(super) const HANDLER: &str = "slack_bolt.adapter.socket_mode.aiohttp:AsyncSocketModeHandler";
const CONNECTION: &str = "slack_sdk.socket_mode.aiohttp:SocketModeClient";

fn no_field(class: &str, name: &str) -> Error {
    let class = class.rsplit(':').next().unwrap_or(class);
    Error::new(
        "builtins:AttributeError",
        format!("'{class}' object has no attribute '{name}'"),
    )
}

/// `AsyncApp`.
pub(super) struct Bot {
    app: Arc<App>,
    about: Arc<About>,
}

/// What a listener can ask for, next to the message.
struct About {
    name: Val,
    client: Val,
    logger: Val,
}

impl Bot {
    pub(super) async fn make(args: Args, world: &World) -> Result {
        let client = if let Some(client) = args.named("client") {
            client.clone()
        } else {
            let token = args.named("token").cloned();
            WebClient::make(&Args::default().with("token", token))?
        };
        let Some(web) = client.as_object::<WebClient>() else {
            let text = "`client` must be a slack_sdk.web.async_client.AsyncWebClient";
            return Err(Error::new("slack_bolt.error:BoltError", text));
        };
        let name = args.named("name").cloned().into();
        let logger = world.name("logging:getLogger")?;
        let own = format!("{}:AsyncApp", Val::to_text(&name));
        let logger = world.run(&logger, Args::new([own.into()])).await?;
        Ok(Val::object(Self {
            app: Arc::new(App::new(web.client.clone())),
            about: Arc::new(About {
                name,
                client,
                logger,
            }),
        }))
    }
}

impl Object for Bot {
    fn class(&self) -> &'static str {
        APP
    }

    fn get(&self, name: &str) -> Option<Val> {
        Some(match name {
            "client" => self.about.client.clone(),
            "logger" => self.about.logger.clone(),
            "name" => self.about.name.clone(),
            _ => return None,
        })
    }

    fn has(&self, name: &str) -> bool {
        ["event", "command", "action", "view"].contains(&name)
    }

    /// `app.event(name)` gives a decorator, and the decorator takes the function.
    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        _world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let (wants, own): (fn(Name) -> Wants, _) = match name {
                "event" => (Wants::Event, "event"),
                "command" => (Wants::Command, "command"),
                "action" => (Wants::Action, "constraints"),
                "view" => (Wants::View, "constraints"),
                _ => return Err(no_field(APP, name)),
            };
            Ok(Val::object(Decorator {
                app: Arc::clone(&self.app),
                about: Arc::clone(&self.about),
                wants: wants(name_of(args.need(0, own)?)?),
            }))
        })
    }
}

/// A text, or a pattern that `re.compile` made.
fn name_of(value: &Val) -> Result<Name> {
    if let Some(name) = value.text() {
        return Ok(Name::Is(name.to_owned()));
    }
    let pattern = match value {
        Val::Object(pattern) => pattern.get("pattern"),
        // `{"action_id": ..., "block_id": ...}` and the like.
        _ => None,
    };
    let pattern = pattern.as_ref().and_then(Val::text);
    let pattern = pattern.ok_or_else(|| {
        let text = format!(
            "constraints ({}) must be a text or a pattern",
            value.to_text()
        );
        Error::new("slack_bolt.error:BoltError", text)
    })?;
    let pattern = pattern.parse().map_err(|_| wrong_value("a wrong pattern"));
    pattern.map(Name::Has)
}

struct Decorator {
    app: Arc<App>,
    about: Arc<About>,
    wants: Wants,
}

impl Object for Decorator {
    fn class(&self) -> &'static str {
        "builtins:function"
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if name != "__call__" {
                return Err(no_field("function", name));
            }
            let listener = args.need(0, "func")?.clone();
            let asks = world.parameters(&listener);
            let asks = asks.ok_or_else(|| wrong_type("a listener must be a function"))?;
            let (function, about, world) =
                (listener.clone(), Arc::clone(&self.about), world.clone());
            let listen = move |message: Message| {
                let args = arguments(&asks, &about, message);
                let (function, world) = (function.clone(), world.clone());
                async move {
                    let done = world.run(&function, args).await;
                    done.map(drop).map_err(|error| Problem::from(error.text()))
                }
            };
            self.app
                .listen(&listener.to_text(), self.wants.clone(), listen);
            Ok(listener)
        })
    }
}

/// The arguments that a listener asks for by their names. `slack_bolt` gives `None` for a name that it does not know.
fn arguments(asks: &[String], about: &About, message: Message) -> Args {
    let json = Arc::clone(&message.body);
    let mut ack = Some(message.ack);
    // The parts are the same objects as in the message.
    let whole = Val::from_json((*json).clone());
    let part = |name: &str| field(&whole, name).unwrap_or(Val::None);
    let kind = body::kind(&json).unwrap_or_default();
    let event = || match body::event(&json) {
        Some(_) => part("event"),
        None => Val::None,
    };
    let action = || match (body::action(&json), part("actions")) {
        (None, _) => Val::None,
        (Some(_), Val::List(actions)) => actions.items().first().cloned().into(),
        (Some(_), _) => whole.clone(),
    };
    let view = || match kind {
        "view_submission" | "view_closed" => part("view"),
        _ => Val::None,
    };
    let shortcut = || match kind {
        "shortcut" | "message_action" => whole.clone(),
        _ => Val::None,
    };
    let command = || match json.get("command") {
        Some(_) => whole.clone(),
        None => Val::None,
    };
    let is_message = body::event(&json).and_then(body::kind) == Some("message");
    let asks = asks.iter().filter(|name| !name.starts_with('*'));
    asks.fold(Args::default(), |args, name| {
        let value = match name.as_str() {
            "body" => whole.clone(),
            "event" => event(),
            "message" if is_message => event(),
            "action" => action(),
            "view" => view(),
            "shortcut" => shortcut(),
            "command" => command(),
            "payload" => [shortcut(), action(), view(), command(), event()]
                .into_iter()
                .find(Val::is_true)
                .unwrap_or_else(|| whole.clone()),
            "client" => about.client.clone(),
            "logger" => about.logger.clone(),
            "ack" => ack.take().map(Answer::make).into(),
            "say" => Val::object(Say {
                client: about.client.clone(),
                channel: channel(&json).map(str::to_owned),
            }),
            _ => {
                tracing::warn!("{name} is not a valid argument");
                Val::None
            }
        };
        args.with(name, value)
    })
}

/// The chat of a message.
fn channel(body: &Value) -> Option<&str> {
    if let Some(channel) = body.get("channel").filter(|channel| !channel.is_null()) {
        return body::id(channel);
    }
    if let Some(channel) = body.get("channel_id") {
        return channel.as_str();
    }
    if let Some(event) = body.get("event").filter(|event| event.is_object()) {
        return channel(event);
    }
    if let Some(item) = body.get("item").filter(|item| item.is_object()) {
        return channel(item);
    }
    channel(body.get("assistant_thread")?)
}

/// `ack`: the answer to Slack.
struct Answer(Mutex<Ack>);

impl Answer {
    fn make(ack: Ack) -> Val {
        Val::object(Self(Mutex::new(ack)))
    }
}

impl Object for Answer {
    fn class(&self) -> &'static str {
        "slack_bolt.context.ack.async_ack:AsyncAck"
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if name != "__call__" {
                return Err(no_field(self.class(), name));
            }
            Ok(world.later(async move {
                let answer = answer(&args)?;
                let mut ack = self.0.lock().unwrap_or_else(PoisonError::into_inner);
                ack.send(answer);
                Ok(Val::None)
            }))
        })
    }
}

/// What the arguments of `ack` mean for Slack, as `_set_response` of `slack_bolt` has it.
fn answer(args: &Args) -> Result<Map<String, Value>> {
    const NAMES: [&str; 11] = [
        "text",
        "blocks",
        "attachments",
        "unfurl_links",
        "unfurl_media",
        "response_type",
        "options",
        "option_groups",
        "response_action",
        "errors",
        "view",
    ];
    let get = |name: &str| -> Result<Option<Value>> {
        let place = NAMES.iter().position(|known| *known == name);
        let Some(value) = args.get(place.unwrap_or(usize::MAX), name) else {
            return Ok(None);
        };
        let json = value.to_json();
        let json = json.ok_or_else(|| wrong_type(format!("{name} is not JSON serializable")))?;
        Ok(Some(json))
    };
    let full = |name: &str| -> Result<Option<Value>> {
        Ok(get(name)?.filter(ferrmes_base::python::is_true))
    };
    let only = |name: &str, value: Value| Map::from_iter([(name.to_owned(), value)]);
    let text = match get("text")? {
        Some(Value::Object(whole)) => return Ok(whole),
        Some(text @ Value::String(_)) => text,
        None => "".into(),
        Some(other) => {
            let text = format!("{other} is unsupported");
            return Err(Error::new("slack_bolt.error:BoltError", text));
        }
    };
    let mut answer = Map::new();
    for name in ["unfurl_links", "unfurl_media"] {
        answer.extend(get(name)?.map(|value| (name.to_owned(), value)));
    }
    answer.extend(full("response_type")?.map(|kind| ("response_type".to_owned(), kind)));
    for name in ["attachments", "blocks"] {
        if let Some(value) = full(name)? {
            answer.insert("text".to_owned(), text);
            answer.insert(name.to_owned(), value);
            return Ok(answer);
        }
    }
    for name in ["options", "option_groups"] {
        if let Some(value) = get(name)? {
            return Ok(only(name, value));
        }
    }
    let errors = full("errors")?;
    if let Some(action) = full("response_action")? {
        let more = if action == "errors" {
            let missing = || wrong_value("errors field is required for response_action: errors");
            Some(("errors", errors.ok_or_else(missing)?))
        } else {
            full("view")?.map(|view| ("view", view))
        };
        let mut answer = only("response_action", action);
        answer.extend(more.map(|(name, value)| (name.to_owned(), value)));
        return Ok(answer);
    }
    if let Some(errors) = errors {
        return Ok(only("errors", errors));
    }
    // An answer without a word only says that the message came.
    if !answer.is_empty() || text != "" {
        answer.insert("text".to_owned(), text);
    }
    Ok(answer)
}

/// `say`: a message to the chat of the message.
struct Say {
    client: Val,
    channel: Option<String>,
}

impl Object for Say {
    fn class(&self) -> &'static str {
        "slack_bolt.context.say.async_say:AsyncSay"
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if name != "__call__" {
                return Err(no_field(self.class(), name));
            }
            let named = match args.get(0, "text") {
                Some(Val::Dict(whole)) => {
                    let whole = whole.items();
                    let named = whole.iter();
                    named
                        .filter_map(|(name, value)| Some((name.text()?.to_owned(), value.clone())))
                        .collect()
                }
                text => {
                    let text = text.cloned().unwrap_or_else(|| "".into());
                    let mut named = args.named.clone();
                    named.retain(|(name, _)| name != "text");
                    named.push(("text".to_owned(), text));
                    named
                }
            };
            let mut args = Args {
                items: Vec::new(),
                named,
            };
            if args.named("channel").is_none() {
                let channel = self.channel.clone();
                let channel = channel
                    .ok_or_else(|| wrong_value("say without channel_id here is unsupported"))?;
                args.named.retain(|(name, _)| name != "channel");
                args = args.with("channel", channel);
            }
            world.call(&self.client, "chat_postMessage", args).await
        })
    }
}

/// `AsyncSocketModeHandler`.
pub(super) struct Handler {
    app: Val,
    client: Val,
    connection: Arc<Connection>,
}

/// The client of the live connection.
struct Connection {
    app: Arc<App>,
    web: Arc<WebClient>,
    app_token: String,
    interval: Duration,
    socket: Turn<Option<Arc<Socket>>>,
}

impl Handler {
    pub(super) fn make(args: &Args) -> Result {
        let app = args.need(0, "app")?.clone();
        let wrong = || wrong_type("app is no AsyncApp");
        let bot = app.as_object::<Bot>().ok_or_else(wrong)?;
        let web = args.get(3, "web_client").unwrap_or(&bot.about.client);
        let web = web.as_object::<WebClient>();
        let interval = args.get(5, "ping_interval").and_then(Val::number);
        let interval = interval.map_or(Ok(PING_INTERVAL), Duration::try_from_secs_f64);
        let connection = Arc::new(Connection {
            app: Arc::clone(&bot.app),
            web: web.ok_or_else(|| wrong_type("web_client is no AsyncWebClient"))?,
            app_token: args.text(1, "app_token")?.to_owned(),
            interval: interval.map_err(|error| wrong_value(&error.to_string()))?,
            socket: Turn::new(None),
        });
        if let Some(proxy) = text(args, 4, "proxy") {
            connection.web.set_proxy(proxy.into());
        }
        Ok(Val::object(Self {
            app,
            client: Val::Object(connection.clone()),
            connection,
        }))
    }
}

impl Object for Handler {
    fn class(&self) -> &'static str {
        HANDLER
    }

    fn get(&self, name: &str) -> Option<Val> {
        Some(match name {
            "app" => self.app.clone(),
            "client" => self.client.clone(),
            "app_token" => self.connection.app_token.as_str().into(),
            _ => return None,
        })
    }

    fn has(&self, name: &str) -> bool {
        [
            "start_async",
            "close_async",
            "connect_async",
            "disconnect_async",
        ]
        .contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        _args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let connection = Arc::clone(&self.connection);
            Ok(match name {
                "start_async" => world.later(async move {
                    connection.open().await;
                    // Python holds its program with this. The task ends when somebody cancels it.
                    future::pending().await
                }),
                "connect_async" => world.later(async move {
                    connection.open().await;
                    Ok(Val::None)
                }),
                "close_async" | "disconnect_async" => world.later(async move {
                    connection.close().await;
                    Ok(Val::None)
                }),
                _ => return Err(no_field(HANDLER, name)),
            })
        })
    }
}

impl Connection {
    async fn open(&self) {
        let mut socket = self.socket.lock().await;
        if socket.is_none() {
            let (client, app) = (self.web.client.clone(), Arc::clone(&self.app));
            let new = Socket::start(client, &self.app_token, app, self.interval);
            *socket = Some(Arc::new(new));
        }
    }

    async fn close(&self) {
        // A connection that nobody holds stops too, so an end of this call in the middle leaves none behind.
        let socket = self.socket.lock().await.take();
        if let Some(socket) = socket {
            socket.close().await;
        }
    }

    /// The connection now. While another task opens or closes it, there is none.
    fn now(&self) -> Option<Arc<Socket>> {
        self.socket.try_lock().ok()?.clone()
    }
}

impl Object for Connection {
    fn class(&self) -> &'static str {
        CONNECTION
    }

    fn get(&self, name: &str) -> Option<Val> {
        Some(match name {
            "ping_interval" => self.interval.as_secs_f64().into(),
            "last_ping_pong_time" => self
                .now()
                .and_then(|socket| socket.last_ping_pong_time())
                .into(),
            // The web client opens the live connection too.
            "proxy" => self.web.proxy(),
            _ => return None,
        })
    }

    fn set(&self, name: &str, value: Val) -> bool {
        let is_known = name == "proxy";
        if is_known {
            self.web.set_proxy(value);
        }
        is_known
    }

    fn has(&self, name: &str) -> bool {
        ["is_connected", "connect", "disconnect", "close"].contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        _args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            Ok(match name {
                "is_connected" => world.later(async move {
                    let socket = self.now();
                    Ok(socket.is_some_and(|socket| socket.is_connected()).into())
                }),
                "connect" => world.later(async move {
                    self.open().await;
                    Ok(Val::None)
                }),
                "disconnect" | "close" => world.later(async move {
                    self.close().await;
                    Ok(Val::None)
                }),
                _ => return Err(no_field(CONNECTION, name)),
            })
        })
    }
}
