//! What an error of Telegram means for the message: refused, not sent, or maybe already in the chat
//! (`telegram_send_errors.py` of Hermes and the tests for errors in `adapter.py`).
//!
//! A message that can be in the chat never goes out again in another form. The class of an error decides this, not
//! the numbers in its text. An error can have others behind it, because the library wraps the errors of the
//! connection.

use serde_json::{Map, Value, json};

use super::{
    ADAPTER, Done,
    ids::{is_topic_gone, is_username},
    sent::{Sent, failed},
};
use crate::gateway::{
    delivery::caught,
    pattern::{Pattern, group},
    python::strip,
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::{flow, for_python},
        values::{AnyText, Object, Tuple, to_text},
    },
};

static TOLD_WAIT: Pattern = Pattern::new(r"retry\s+(?:in|after)\s+(\d+(?:\.\d+)?)", "i");

/// What an error says about the request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    /// Telegram answered with a no.
    Refused,
    /// Telegram wants a pause.
    Flood,
    /// There was no connection, so nothing left.
    Unsent,
    /// Telegram itself had a fault.
    ServerError,
    /// The request left, and no answer came.
    Lost,
    /// It is no error of Telegram or of the connection.
    Local,
}

impl Kind {
    const fn name(self) -> &'static str {
        match self {
            Self::Refused => "refused",
            Self::Flood => "flood",
            Self::Unsent => "unsent",
            Self::ServerError => "server_error",
            Self::Lost => "lost",
            Self::Local => "local",
        }
    }
}

/// An error with its text and its class in small letters.
pub(super) struct Problem<'a> {
    near: Live<'a>,
    pub(super) error: HermesError,
    pub(super) shown: String,
    pub(super) text: String,
    class: String,
}

impl<'a> Problem<'a> {
    pub(super) async fn new(near: &Live<'a>, error: HermesError) -> Done<Self> {
        let shown: String = near.function("builtins:str", [&error]).await?;
        Ok(Self {
            near: near.clone(),
            text: shown.to_lowercase(),
            class: error.class_name().to_lowercase(),
            shown,
            error,
        })
    }

    pub(super) const fn near(&self) -> &Live<'a> {
        &self.near
    }

    fn says(&self, words: &[&str]) -> bool {
        words.iter().any(|words| self.text.contains(words))
    }

    /// Whether it is an object of one of these classes of the library, which can be missing.
    async fn is_one_of(&self, classes: &[&str]) -> bool {
        let classes = classes
            .iter()
            .map(|class| Object::name(class))
            .collect::<Vec<_>>();
        let args = (&self.error, Tuple { items: classes });
        let answer = self
            .near
            .function::<bool>("builtins:isinstance", args)
            .await;
        answer.unwrap_or(false)
    }

    /// A field of the error, or `None`.
    pub(super) async fn field(&self, name: &str) -> Done<Value> {
        let args = (&self.error, name, None::<()>);
        self.near.function("builtins:getattr", args).await
    }

    pub(super) async fn is_bad_request(&self) -> bool {
        self.class.ends_with("badrequest") || self.is_one_of(&["telegram.error:BadRequest"]).await
    }

    /// Whether Telegram does not take the bot.
    pub(super) async fn is_login(&self) -> bool {
        const CLASSES: &[&str] = &["telegram.error:InvalidToken", "telegram.error:Forbidden"];
        matches!(self.class.as_str(), "invalidtoken" | "forbidden") || self.is_one_of(CLASSES).await
    }

    /// Whether the connection had a fault that can pass.
    pub(super) async fn is_network(&self) -> bool {
        const REFUSALS: &[&str] = &[
            "telegram.error:BadRequest",
            "telegram.error:InvalidToken",
            "telegram.error:Forbidden",
            "telegram.error:RetryAfter",
        ];
        const FAULTS: &[&str] = &["telegram.error:NetworkError", "telegram.error:TimedOut"];
        match self.class.as_str() {
            "badrequest" | "invalidtoken" | "forbidden" | "retryafter" => false,
            "networkerror" | "timedout" | "connectionerror" => true,
            _ => {
                !self.is_one_of(REFUSALS).await
                    && (self.is_one_of(FAULTS).await || self.is_one_of(&["builtins:OSError"]).await)
            }
        }
    }

    /// Whether it is an error of the library for Telegram, or of the connection if there is no library.
    pub(super) async fn is_from_the_library(&self) -> Done<bool> {
        let of = |class: &str| (self.error.clone(), Object::name(class));
        let is = "builtins:isinstance";
        match caught(
            self.near
                .function(is, of("telegram.error:NetworkError"))
                .await,
        )? {
            Ok(is) => Ok(is),
            Err(_) => self.near.function(is, of("builtins:OSError")).await,
        }
    }

    /// Whether the class is that of a refusal of Telegram.
    pub(super) async fn is_refusal(&self) -> bool {
        self.is_one_of(&["telegram.error:BadRequest"]).await
    }

    /// Whether Telegram takes no answer to the press of a button, because the press is too old.
    pub(super) async fn is_old_press(&self) -> bool {
        const WORDS: &[&str] = &[
            "query is too old",
            "query id is invalid",
            "response timeout expired",
        ];
        self.says(WORDS) && self.is_refusal().await
    }

    /// Whether it is any error of the library for Telegram.
    pub(super) async fn is_of_telegram(&self) -> bool {
        self.is_one_of(&["telegram.error:TelegramError"]).await
    }

    /// The wait that Telegram wants, as it says it. A text without a number is one second.
    pub(super) async fn told_wait(&self) -> Done<Option<Value>> {
        let wait = self.field("retry_after").await?;
        let has_words = || self.text.contains("retry after").then(|| 1.0.into());
        Ok(if wait.is_null() {
            has_words()
        } else {
            Some(wait)
        })
    }

    /// The class and the text of this error and of all errors behind it, in small letters.
    async fn all(&self) -> Done<Vec<(String, String)>> {
        let near = &self.near;
        let graph = near.other(&format!("{ADAPTER}:_iter_exception_graph"));
        let graph = graph.part_of("", [&self.error]).await?;
        let graph = near.other("builtins:list").part_of("", [graph]).await?;
        let errors: Vec<HermesError> = graph.field("").await?;
        let texts = near.other("builtins:map");
        let texts = texts
            .make("", (Object::name("builtins:str"), &graph))
            .await?;
        let texts: Vec<String> = near.function("builtins:list", [texts]).await?;
        let classes = errors.iter().map(|error| error.class_name().to_lowercase());
        Ok(classes
            .zip(texts.iter().map(|text| text.to_lowercase()))
            .collect())
    }

    /// Whether this error or one behind it has these words in its class or in its text.
    async fn has(&self, class: &str, words: &[&str]) -> Done<bool> {
        let is = |(name, text): &(String, String)| {
            name.contains(class) || words.iter().any(|words| text.contains(words))
        };
        Ok(self.all().await?.iter().any(is))
    }

    /// Whether there was no connection. A normal timeout is another thing: the message can be in the chat.
    pub(super) async fn is_connect_timeout(&self) -> Done<bool> {
        self.has("connecttimeout", &["connect timeout", "connect timed out"])
            .await
    }

    /// Whether the request waited for a free connection and did not leave.
    pub(super) async fn is_pool_timeout(&self) -> Done<bool> {
        let is = |(class, text): &(String, String)| {
            class.contains("pooltimeout")
                || text.contains("pool timeout")
                || (text.contains("connection pool") && text.contains("occupied"))
        };
        Ok(self.all().await?.iter().any(is))
    }

    async fn is_timeout(&self) -> bool {
        self.text.contains("timed out") || self.is_one_of(&["telegram.error:TimedOut"]).await
    }

    pub(super) async fn kind(&self) -> Done<Kind> {
        Ok(if !self.field("retry_after").await?.is_null() {
            Kind::Flood
        } else if self.is_bad_request().await || self.is_login().await {
            Kind::Refused
        } else if self.is_connect_timeout().await?
            || self.is_pool_timeout().await?
            || self.has("connecterror", &[]).await?
        {
            Kind::Unsent
        } else if self.is_timeout().await
            || self.text.contains("timeout")
            || self.is_one_of(&["builtins:OSError"]).await
        {
            Kind::Lost
        } else if !self.is_network().await {
            Kind::Local
        } else if self.all().await?.len() > 1 {
            // An error of the connection after the message left, or an answer that is not from Telegram.
            Kind::Lost
        } else {
            Kind::ServerError
        })
    }

    pub(super) fn is_thread_missing(&self) -> bool {
        self.text.contains("thread not found")
    }

    pub(super) fn is_topic_gone(&self, chat: &str) -> bool {
        is_topic_gone(chat, &self.text)
    }

    /// Whether the message that this one answers is no longer there.
    pub(super) fn is_anchor_missing(&self) -> bool {
        self.says(&["message to be replied not found", "reply message not found"])
    }

    pub(super) fn is_not_modified(&self) -> bool {
        self.text.contains("not modified")
    }

    pub(super) fn is_too_long(&self) -> bool {
        self.says(&["message_too_long", "too long"])
    }

    /// Whether another program reads the messages of this bot.
    fn is_conflict(&self) -> bool {
        self.class == "conflict"
            || self.says(&[
                "terminated by other getupdates request",
                "another bot instance is running",
            ])
    }

    /// Whether Telegram did not understand the signs of the text, so that the same text without signs can go.
    pub(super) async fn is_wrong_text(&self, words: &[&str]) -> Done<bool> {
        Ok(self.says(words) && matches!(self.kind().await?, Kind::Refused | Kind::Local))
    }

    /// Whether this server or this library has no rich messages at all.
    pub(super) async fn is_without_rich(&self) -> Done<bool> {
        const CLASSES: &[&str] = &[
            "builtins:AttributeError",
            "builtins:TypeError",
            "builtins:NotImplementedError",
        ];
        Ok(
            matches!(self.class.as_str(), "endpointnotfound" | "invalidtoken")
                || self.is_one_of(CLASSES).await
                || self.field("error_code").await? == 404
                || (self.says(&["method", "endpoint"])
                    && self.says(&["not found", "does not exist"]))
                || self.text.contains("no such method"),
        )
    }

    /// Whether the text can go as a normal message, because the rich one is not in the chat.
    pub(super) async fn may_go_as_text(&self) -> Done<bool> {
        Ok(self.is_bad_request().await
            || self.is_without_rich().await?
            || self.says(&["unsupported", "not implemented"]))
    }

    /// The seconds that Telegram wants to wait.
    pub(super) async fn wait(&self) -> Done<Option<f64>> {
        let wait = self.field("retry_after").await?;
        if wait.is_null() {
            let told = TOLD_WAIT.first_from(&self.shown, 0);
            let told = told.as_ref().and_then(|told| group(told, 1));
            return Ok(told.and_then(|seconds| seconds.parse().ok()));
        }
        // A newer library gives a time span.
        let seconds = self.near.other("builtins:hasattr");
        let seconds = if seconds.call("", (&wait, "total_seconds")).await? {
            let read = self.near.other("operator:methodcaller");
            read.part_of("", ["total_seconds"])
                .await?
                .call("", [&wait])
                .await?
        } else {
            wait
        };
        let seconds = self.near.function("builtins:float", [&seconds]).await;
        Ok(seconds.ok())
    }

    /// The text for a log or for an answer, without secrets.
    pub(super) async fn safe_text(&self) -> String {
        if self.shown.is_empty() {
            return format!("<{}>", self.error.class_name());
        }
        safe(&self.near, &self.shown).await
    }

    /// The result for a message that did not get through. One that can be in the chat is not sent again.
    pub(super) async fn result(&self) -> Done<Sent> {
        let result = failed(self.safe_text().await);
        Ok(if self.kind().await? == Kind::Lost {
            result.with_raw(json!({"delivery_uncertain": true}))
        } else {
            result.retryable()
        })
    }

    /// The same for a rich message. `never_sent` says that nothing is in the chat.
    pub(super) async fn rich_result(&self) -> Done<Sent> {
        let result = self.result().await?;
        Ok(match self.kind().await? {
            Kind::Unsent | Kind::Flood => {
                let mut raw = result.raw().cloned().unwrap_or_default();
                raw.insert("never_sent".to_owned(), true.into());
                result.with_raw(raw)
            }
            _ => result,
        })
    }
}

/// Hides the secrets in a text.
pub(super) async fn safe(near: &Live<'_>, text: &str) -> String {
    let hide = near.other("agent.redact:redact_sensitive_text");
    let hidden = hide.call_named("", [text], json!({"force": true})).await;
    hidden.unwrap_or_else(|_| "<telegram error redacted>".to_owned())
}

/// Writes a line to the log of the adapter from a function of another file.
pub(super) async fn log(near: &Live<'_>, level: &str, line: String) -> Done<()> {
    let log = near.other(&format!("{ADAPTER}:logger"));
    log.call::<()>(level, [line]).await
}

/// The error in an argument of this call.
pub(super) async fn given<'a>(call: &'a Call, name: &str) -> Done<Problem<'a>> {
    let error = call.get(name).ok_or_else(for_python)?;
    Problem::new(&Live::argument(call, name), error).await
}

/// The result of a failed send of text. A text that is too long goes out as a new message.
pub(super) async fn failed_send(problem: &Problem<'_>, app: &str) -> Done<Sent> {
    let near = &problem.near;
    let shown = problem.safe_text().await;
    log(
        near,
        "error",
        format!("[{app}] Failed to send Telegram message: {shown}"),
    )
    .await?;
    let mut result = if problem.is_too_long() {
        let line = "send() content too long, falling back to new-message continuation";
        log(near, "debug", format!("[{app}] {line}")).await?;
        failed("message_too_long")
    } else {
        problem.result().await?
    };
    result.fields.error_kind = if problem.is_too_long() {
        "too_long".into()
    } else {
        near.function(
            "gateway.platforms.base:classify_send_error",
            [&problem.error],
        )
        .await?
    };
    Ok(result)
}

/// Telegram took the message and did not give its number, so nobody knows if it is there.
pub(super) fn without_id(app: &str, chat: &str, what: &str) -> Sent {
    tracing::warn!("[{app}] {what} for chat {chat} returned no message_id");
    failed(format!("{what} returned no message_id")).with_raw(json!({"delivery_uncertain": true}))
}

/// A better text for the error of a chat such as `@name`. Telegram knows such a name only for a public chat.
pub(super) fn explained(error: &str, chat: &str) -> Option<String> {
    let is_missing = error.to_lowercase().contains("chat not found");
    (is_missing && is_username(chat)).then(|| {
        let (error, chat) = (error.trim_end_matches(['.', ' ']), strip(chat));
        format!(
            "{error}. Telegram resolves '{chat}' only when it is a public channel or supergroup, never a private \
             chat. Use the numeric chat id instead (for the home channel: send /sethome in that chat, or set \
             TELEGRAM_HOME_CHANNEL to the id)."
        )
    })
}

/// The start of the rules that ask about one error of a method of the adapter.
macro_rules! about {
    ($name:literal, |$problem:ident| $work:expr) => {
        flow!(
            concat!("plugins.platforms.telegram.adapter:TelegramAdapter.", $name),
            |call| async {
                let $problem = given(call, "error").await?;
                Ok::<_, HermesError>($work)
            }
        )
    };
    ($name:literal, exc, |$problem:ident| $work:expr) => {
        flow!(
            concat!("plugins.platforms.telegram.adapter:TelegramAdapter.", $name),
            |call| async {
                let $problem = given(call, "exc").await?;
                Ok::<_, HermesError>($work)
            }
        )
    };
}

pub(super) const RULES: &[Rule] = &[
    about!("_is_thread_not_found_error", |problem| problem
        .is_thread_missing()),
    about!("_is_bad_request_error", |problem| problem
        .is_bad_request()
        .await),
    about!("_is_reply_anchor_missing_error", |problem| problem
        .is_anchor_missing()),
    about!("_looks_like_polling_conflict", |problem| problem
        .is_conflict()),
    about!("_looks_like_auth_error", |problem| problem.is_login().await),
    about!("_looks_like_network_error", |problem| problem
        .is_network()
        .await),
    about!("_looks_like_connect_timeout", |problem| problem
        .is_connect_timeout()
        .await?),
    about!("_looks_like_pool_timeout", |problem| problem
        .is_pool_timeout()
        .await?),
    about!("_is_rich_capability_error", exc, |problem| problem
        .is_without_rich()
        .await?),
    about!("_is_rich_fallback_error", exc, |problem| problem
        .may_go_as_text()
        .await?),
    about!("_is_timed_out", exc, |problem| problem.is_timeout().await),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._exception_graph_matches",
        |call, name_marker: String, text_markers: Tuple<Vec<String>>| async {
            let words: Vec<&str> = text_markers.items.iter().map(String::as_str).collect();
            given(call, "error").await?.has(&name_marker, &words).await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:_redact_telegram_error_text",
        |call, error: Value, proxy_url: Option<String>| async {
            let near = Live::argument(call, "error");
            let problem = call.get::<HermesError>("error");
            if let (Some(_), Some(address)) = (&problem, proxy_url.filter(|url| !url.is_empty())) {
                let shown = near.other(&format!("{ADAPTER}:describe_proxy_error"));
                let shown: Option<String> = shown.call("", (&near, address)).await?;
                if let Some(shown) = shown.filter(|shown| !shown.is_empty()) {
                    return Ok(shown);
                }
            }
            if error.is_null() {
                return Ok(String::new());
            }
            let text: String = near.function("builtins:str", [&near]).await?;
            if text.is_empty() {
                let class: String = near.field("__class__.__name__").await?;
                return Ok(format!("<{class}>"));
            }
            Ok::<_, HermesError>(safe(&near, &text).await)
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_dm_topic_send:topic_gone",
        |call, chat_id: Value| async {
            let chat = to_text(&chat_id).ok_or_else(for_python)?;
            Ok::<_, HermesError>(given(call, "error").await?.is_topic_gone(&chat))
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_media_flood:flood_wait_seconds",
        |call| async { given(call, "error").await?.wait().await }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_send_errors:send_error_kind",
        |call| async { Ok::<_, HermesError>(given(call, "error").await?.kind().await?.name()) }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_send_errors:may_have_delivered",
        |call| async {
            let kind = given(call, "error").await?.kind().await?;
            Ok::<_, HermesError>(matches!(kind, Kind::Lost | Kind::ServerError))
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_send_errors:maybe_delivered_result",
        |call, safe_error: Value, fields: Map<String, Value>| async {
            let result = given(call, "error").await?.result().await?;
            Ok::<_, HermesError>(with_fields(result, safe_error, fields))
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_send_errors:rich_failure_result",
        |call, safe_error: Value, fields: Map<String, Value>| async {
            let result = given(call, "error").await?.rich_result().await?;
            Ok::<_, HermesError>(with_fields(result, safe_error, fields))
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_send_errors:idless_send_result",
        |call, adapter_name: String, chat_id: AnyText, what: String| async {
            Ok::<_, HermesError>(without_id(&adapter_name, &chat_id.0, &what))
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_send_errors:is_entity_parse_error",
        |call, markers: Tuple<Vec<String>>| async {
            let words: Vec<&str> = markers.items.iter().map(String::as_str).collect();
            given(call, "error").await?.is_wrong_text(&words).await
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_send_errors:classify_send_exception",
        |call| async {
            let app: String = Live::argument(call, "adapter").field("name").await?;
            failed_send(&given(call, "e").await?, &app).await
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_send_errors:explain_username_chat_not_found",
        |call, chat_id: AnyText| async {
            let result = Live::argument(call, "result");
            let is_dictionary = result.is_one_of(&["builtins:dict"]).await?;
            let error = if is_dictionary {
                result.call("get", ["error"]).await?
            } else {
                result
                    .known_field::<Value>("error")
                    .await?
                    .unwrap_or_default()
            };
            let error = to_text(&error)
                .filter(|_| !error.is_null())
                .unwrap_or_default();
            let Some(error) = explained(&error, &chat_id.0) else {
                return Ok(result);
            };
            if is_dictionary {
                let new = result.part_of("copy", ()).await?;
                new.put("", "error", error).await?;
                return Ok(new);
            }
            result.set("error", error).await?;
            Ok::<_, HermesError>(result)
        }
    ),
];

/// Gives the result the text of the caller and its other fields.
fn with_fields(mut result: Sent, error: Value, fields: Map<String, Value>) -> Sent {
    result.fields.error = error;
    for (name, value) in fields {
        match name.as_str() {
            "retry_after" => result.fields.retry_after = value,
            "error_kind" => result.fields.error_kind = value,
            "message_id" => result.fields.message_id = value,
            _ => {}
        }
    }
    result
}
