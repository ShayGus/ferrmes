//! Gives each message of Slack to the function that wants it, as `AsyncApp` of `slack_bolt` does.

use std::{
    fmt,
    sync::{Arc, PoisonError, RwLock},
    time::Duration,
};

use ferrmes_base::python::repr;
use futures_util::{FutureExt, future::BoxFuture};
use regex::Regex;
use serde_json::{Map, Value, json};
use tokio::sync::{OnceCell, oneshot};

use crate::{
    body,
    client::{Client, Named},
    error::{Error, Kind},
};

/// How long Slack waits for an answer.
const TIME_FOR_ACK: Duration = Duration::from_secs(3);

/// Slack shows this text to the person when the token of the bot is no longer good.
const NO_INSTALLATION: &str = ":warning: We apologize, but for some unknown reason, your installation with this app is no longer available. Please reinstall this app into your workspace :bow:";

/// These events come when the app is gone, so its token does not work.
const WITHOUT_TOKEN: [&str; 3] = ["app_uninstalled", "tokens_revoked", "team_access_revoked"];

/// The bot wants these events also about itself.
const ABOUT_ITSELF: [&str; 2] = ["member_joined_channel", "member_left_channel"];

/// The name of what a listener wants.
#[derive(Clone, Debug)]
pub enum Name {
    Is(String),
    /// The pattern can be anywhere in the name.
    Has(Regex),
}

impl Name {
    fn fits(&self, name: &str) -> bool {
        match self {
            Self::Is(own) => own == name,
            Self::Has(pattern) => pattern.is_match(name),
        }
    }
}

/// What a listener wants.
#[derive(Clone, Debug)]
pub enum Wants {
    /// An event with this type.
    Event(Name),
    /// A slash command.
    Command(Name),
    /// A button or a choice.
    Action(Name),
    /// A form that a person sent.
    View(Name),
}

/// One message for a listener.
#[derive(Debug)]
pub struct Message {
    /// All of it.
    pub body: Arc<Value>,
    wants: Wants,
    /// Slack waits for this answer. An event has its answer already.
    pub ack: Ack,
}

impl Message {
    /// The part that the listener is for: the event, the button or the form. A command has no such part.
    #[must_use]
    pub fn payload(&self) -> &Value {
        let body = &self.body;
        let part = match self.wants {
            Wants::Event(_) => body::event(body),
            Wants::Command(_) => None,
            Wants::Action(_) => body::action(body).map(|(action, _)| action),
            Wants::View(_) => body::view(body).map(|(view, _)| view),
        };
        part.unwrap_or(body)
    }
}

/// The answer to Slack. Only the first one goes out.
#[derive(Debug)]
pub struct Ack(Option<oneshot::Sender<Reply>>);

impl Ack {
    /// Tells Slack that the message is here, with what the person sees: nothing for an empty map.
    pub fn send(&mut self, answer: Map<String, Value>) {
        let body = if answer.is_empty() {
            Said::Nothing
        } else {
            Said::Json(Value::Object(answer))
        };
        if let Some(sender) = self.0.take() {
            // Nobody waits any more when the 3 seconds are over.
            sender.send(Reply { status: 200, body }).ok();
        }
    }
}

/// An error of a listener, for the log.
pub type Problem = Box<dyn std::error::Error + Send + Sync>;

type Listen = Box<dyn Fn(Message) -> BoxFuture<'static, Result<(), Problem>> + Send + Sync>;

struct Listener {
    /// For the log.
    name: String,
    wants: Wants,
    listen: Listen,
}

/// The listeners of a bot.
pub struct App {
    client: Client,
    listeners: RwLock<Vec<Arc<Listener>>>,
    who: OnceCell<Who>,
}

impl fmt::Debug for App {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        let listeners = self.listeners();
        let names: Vec<_> = listeners.iter().map(|listener| &listener.name).collect();
        to.debug_struct("App")
            .field("listeners", &names)
            .finish_non_exhaustive()
    }
}

/// The bot itself.
#[derive(Clone, Debug, Default)]
pub(crate) struct Who {
    user: Option<String>,
    bot: Option<String>,
}

/// What goes back to Slack.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Reply {
    pub(crate) status: u16,
    pub(crate) body: Said,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Said {
    Nothing,
    Text(String),
    Json(Value),
}

impl fmt::Display for Said {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Nothing => Ok(()),
            Self::Text(text) => to.write_str(text),
            Self::Json(value) => value.fmt(to),
        }
    }
}

impl Reply {
    const EMPTY: Self = Self {
        status: 200,
        body: Said::Nothing,
    };
    const FAILED: Self = Self {
        status: 500,
        body: Said::Nothing,
    };

    fn unknown() -> Self {
        Self {
            status: 404,
            body: Said::Json(json!({"error": "unhandled request"})),
        }
    }
}

/// The answer to Slack, and the work that comes after it.
pub(crate) struct Done {
    pub(crate) reply: Reply,
    pub(crate) then: Option<BoxFuture<'static, ()>>,
}

impl From<Reply> for Done {
    fn from(reply: Reply) -> Self {
        Self { reply, then: None }
    }
}

impl App {
    /// `client` belongs to the bot that has the listeners.
    #[must_use]
    pub const fn new(client: Client) -> Self {
        Self {
            client,
            listeners: RwLock::new(Vec::new()),
            who: OnceCell::const_new(),
        }
    }

    /// The listeners at this moment. A plugin can add one while the bot runs.
    fn listeners(&self) -> Vec<Arc<Listener>> {
        let listeners = self.listeners.read();
        listeners.unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Adds a listener. A message goes to the first one that wants it.
    pub fn listen<F>(
        &self,
        name: &str,
        wants: Wants,
        listen: impl Fn(Message) -> F + Send + Sync + 'static,
    ) where
        F: Future<Output = Result<(), Problem>> + Send + 'static,
    {
        let listener = Arc::new(Listener {
            name: name.to_owned(),
            wants,
            listen: Box::new(move |message| listen(message).boxed()),
        });
        let mut listeners = self
            .listeners
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        listeners.push(listener);
    }

    /// Asks Slack who the bot is, for the first message. The error is the answer for this message.
    pub(crate) async fn enter(&self, body: &Value) -> Result<Who, Reply> {
        if body.get("ssl_check").and_then(Value::as_str) == Some("1") {
            return Err(Reply::EMPTY);
        }
        match self.who(body).await {
            Ok(who) => Ok(who),
            Err(error) if error.kind == Kind::Api => {
                tracing::error!("Failed to authorize with the given token ({error})");
                let body = Said::Text(NO_INSTALLATION.to_owned());
                Err(Reply { status: 200, body })
            }
            Err(error) => {
                tracing::error!("Failed to run a middleware (error: {error})");
                Err(Reply::FAILED)
            }
        }
    }

    /// Finds the listener for a message and gives it the message.
    pub(crate) async fn dispatch(&self, body: Value, who: &Who) -> Done {
        if who.did(&body) {
            tracing::debug!("Skipped self event");
            return Reply::EMPTY.into();
        }
        if body::kind(&body) == Some("url_verification") {
            let challenge = body.get("challenge").cloned().unwrap_or_default();
            let body = Said::Json(json!({"challenge": challenge}));
            return Reply { status: 200, body }.into();
        }
        self.find(Arc::new(body)).await
    }

    async fn find(&self, body: Arc<Value>) -> Done {
        for listener in self.listeners() {
            let is_event = match &listener.wants {
                Wants::Event(name) => {
                    let event = body::event(&body).and_then(body::kind);
                    event.is_some_and(|event| name.fits(event)).then_some(true)
                }
                Wants::Command(name) => {
                    let command = body.get("command").and_then(Value::as_str);
                    command
                        .is_some_and(|command| name.fits(command))
                        .then_some(false)
                }
                Wants::Action(name) => {
                    let action = body::action(&body);
                    action.is_some_and(|(_, id)| name.fits(id)).then_some(false)
                }
                Wants::View(name) => {
                    let view = body::view(&body);
                    view.is_some_and(|(_, id)| name.fits(id)).then_some(false)
                }
            };
            let Some(is_event) = is_event else { continue };
            let (ack, answer) = oneshot::channel();
            let work = (listener.listen)(Message {
                body: Arc::clone(&body),
                wants: listener.wants.clone(),
                ack: Ack((!is_event).then_some(ack)),
            });
            if is_event {
                let work = work.map(|done| {
                    if let Err(error) = done {
                        tracing::error!("Failed to run listener function (error: {error})");
                    }
                });
                return Done {
                    reply: Reply::EMPTY,
                    then: Some(work.boxed()),
                };
            }
            let (failed, failure) = oneshot::channel();
            start(async move {
                if let Err(error) = work.await {
                    tracing::error!("Failed to run listener function (error: {error})");
                    // Nobody waits for it after an answer.
                    failed.send(()).ok();
                }
            });
            let answer = async {
                // An answer before the error counts.
                tokio::select! {
                    biased;
                    Ok(reply) = answer => reply,
                    Ok(()) = failure => Reply::FAILED,
                    else => std::future::pending().await,
                }
            };
            if let Ok(reply) = tokio::time::timeout(TIME_FOR_ACK, answer).await {
                return reply.into();
            }
            tracing::warn!("{} didn't call ack()", listener.name);
        }
        let about = repr(&body::for_the_log(&body));
        tracing::warn!("Unhandled request ({about})");
        Reply::unknown().into()
    }

    /// The bot itself. Slack says it one time for all messages.
    async fn who(&self, body: &Value) -> Result<Who, Error> {
        let kind = body::kind(body).unwrap_or_default();
        let event = body.get("event").and_then(body::kind).unwrap_or_default();
        let is_gone = kind == "event_callback" && WITHOUT_TOKEN.contains(&event);
        if is_gone || kind == "url_verification" || kind == "ssl_check" {
            return Ok(Who::default());
        }
        let ask = async || {
            let mut named = Named::new();
            if let Some(team) = body::team(body) {
                named.insert("team_id".to_owned(), team.into());
            }
            let answer = self.client.call("auth_test", named).await?;
            let is_bot = self.client.token().starts_with("xoxb-");
            Ok(Who {
                user: answer.text("user_id").filter(|_| is_bot).map(str::to_owned),
                bot: answer.text("bot_id").map(str::to_owned),
            })
        };
        self.who.get_or_try_init(ask).await.cloned()
    }
}

impl Who {
    /// Whether the event comes from the bot. It must not talk with itself.
    fn did(&self, body: &Value) -> bool {
        let Some(event) = body.get("event").filter(|event| !event.is_null()) else {
            return false;
        };
        let is_same = |own: &Option<String>, other| own.is_some() && own.as_deref() == other;
        let bot = event.get("bot_id").and_then(Value::as_str);
        let is_wanted = body::kind(event).is_some_and(|kind| ABOUT_ITSELF.contains(&kind));
        (is_same(&self.user, body::user(body)) || is_same(&self.bot, bot)) && !is_wanted
    }
}

/// Starts work now, and lets it go on alone when it must wait. So all work starts in the order of the messages.
pub(crate) fn start(work: impl Future<Output = ()> + Send + 'static) {
    let mut work = Box::pin(work);
    if work.as_mut().now_or_never().is_none() {
        tokio::spawn(work);
    }
}
