//! The errors, with the class names and the exact texts of `discord.py`. The gateway writes these
//! texts to its log and to the chat, and it decides by the class what to do next.

use serde_json::{Map, Value};
use std::fmt;

/// The class of an error in `discord.py`. The last ones are the classes of Python and `aiohttp`
/// that a call of `discord.py` can end with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Http,
    Forbidden,
    NotFound,
    Server,
    RateLimited,
    Client,
    InvalidData,
    LoginFailure,
    ConnectionClosed,
    PrivilegedIntents,
    InteractionResponded,
    MissingApplicationId,
    GatewayNotFound,
    Value,
    Type,
    Timeout,
    Connection,
}

impl Kind {
    /// The name of the class and the names of its base classes, the nearest first.
    pub const fn classes(self) -> &'static [&'static str] {
        const HTTP: &str = "discord.errors:HTTPException";
        const CLIENT: &str = "discord.errors:ClientException";
        const ALL: &str = "discord.errors:DiscordException";
        match self {
            Self::Http => &[HTTP, ALL],
            Self::Forbidden => &["discord.errors:Forbidden", HTTP, ALL],
            Self::NotFound => &["discord.errors:NotFound", HTTP, ALL],
            Self::Server => &["discord.errors:DiscordServerError", HTTP, ALL],
            Self::RateLimited => &["discord.errors:RateLimited", ALL],
            Self::Client => &[CLIENT, ALL],
            Self::InvalidData => &["discord.errors:InvalidData", CLIENT, ALL],
            Self::LoginFailure => &["discord.errors:LoginFailure", CLIENT, ALL],
            Self::ConnectionClosed => &["discord.errors:ConnectionClosed", CLIENT, ALL],
            Self::PrivilegedIntents => &["discord.errors:PrivilegedIntentsRequired", CLIENT, ALL],
            Self::InteractionResponded => &["discord.errors:InteractionResponded", CLIENT, ALL],
            Self::MissingApplicationId => &["discord.errors:MissingApplicationID", CLIENT, ALL],
            Self::GatewayNotFound => &["discord.errors:GatewayNotFound", ALL],
            Self::Value => &["builtins:ValueError"],
            Self::Type => &["builtins:TypeError"],
            Self::Timeout => &["builtins:TimeoutError", "builtins:OSError"],
            Self::Connection => &[
                "aiohttp.client_exceptions:ClientConnectorError",
                "aiohttp.client_exceptions:ClientOSError",
                "aiohttp.client_exceptions:ClientConnectionError",
                "aiohttp.client_exceptions:ClientError",
                "builtins:OSError",
            ],
        }
    }
}

/// What Discord answered to a refused request.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Refusal {
    pub status: u16,
    /// The error code of Discord, 0 without one.
    pub code: i64,
    /// The message of Discord, with one line for each wrong field.
    pub text: String,
    pub headers: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Error {
    pub kind: Kind,
    /// `str(error)` of Python.
    pub message: String,
    pub refusal: Option<Box<Refusal>>,
    /// For how many seconds Discord wants no request, of [`Kind::RateLimited`].
    pub retry_after: Option<f64>,
    /// The code of the closed connection, of [`Kind::ConnectionClosed`].
    pub close_code: Option<i32>,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

pub type Result<T, E = Error> = std::result::Result<T, E>;

impl Error {
    pub fn new(kind: Kind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            refusal: None,
            retry_after: None,
            close_code: None,
        }
    }

    /// The refusal of a request. `answer` is the body: an object of Discord or a plain text.
    pub fn refused(kind: Kind, answer: &Answer) -> Self {
        let (code, text) = match &answer.body {
            Value::Object(body) => {
                let base = body
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let text = match body.get("errors").and_then(Value::as_object) {
                    Some(errors) if !errors.is_empty() => {
                        let mut lines = Vec::new();
                        flatten(errors, "", &mut lines);
                        format!("{base}\n{}", lines.join("\n"))
                    }
                    _ => base.to_owned(),
                };
                (body.get("code").and_then(Value::as_i64).unwrap_or(0), text)
            }
            Value::String(text) => (0, text.clone()),
            _ => (0, String::new()),
        };
        let mut message = format!("{} {} (error code: {code})", answer.status, answer.reason);
        if !text.is_empty() {
            message = format!("{message}: {text}");
        }
        let refusal = Refusal {
            status: answer.status,
            code,
            text,
            headers: answer.headers.clone(),
        };
        Self {
            refusal: Some(Box::new(refusal)),
            ..Self::new(kind, message)
        }
    }

    pub fn rate_limited(retry_after: f64) -> Self {
        let message = format!("Too many requests. Retry in {retry_after:.2} seconds.");
        Self {
            retry_after: Some(retry_after),
            ..Self::new(Kind::RateLimited, message)
        }
    }

    pub fn connection_closed(code: Option<u16>) -> Self {
        let code = code.map_or(-1, i32::from);
        let message = format!("Shard ID None WebSocket closed with {code}");
        Self {
            close_code: Some(code),
            ..Self::new(Kind::ConnectionClosed, message)
        }
    }

    pub fn privileged_intents() -> Self {
        Self::new(
            Kind::PrivilegedIntents,
            "Shard ID None is requesting privileged intents that have not been explicitly enabled in the \
             developer portal. It is recommended to go to https://discord.com/developers/applications/ and \
             explicitly enable the privileged intents within your application's page. If this is not possible, \
             then consider disabling the privileged intents instead.",
        )
    }

    pub fn missing_application_id() -> Self {
        Self::new(
            Kind::MissingApplicationId,
            "Client does not have an application_id set. Either the function was called before on_ready was \
             called or application_id was not passed to the Client constructor.",
        )
    }

    pub fn already_responded() -> Self {
        Self::new(
            Kind::InteractionResponded,
            "This interaction has already been responded to before",
        )
    }

    /// The status of a refused request.
    pub fn status(&self) -> Option<u16> {
        self.refusal.as_ref().map(|refusal| refusal.status)
    }

    /// The error code of Discord, or the code of a closed connection.
    pub fn code(&self) -> Option<i64> {
        self.refusal
            .as_ref()
            .map(|refusal| refusal.code)
            .or(self.close_code.map(i64::from))
    }

    pub fn is_http(&self) -> bool {
        self.refusal.is_some()
    }
}

/// An answer of Discord to a web request.
#[derive(Debug, Clone, Default)]
pub struct Answer {
    pub status: u16,
    pub reason: String,
    pub headers: Vec<(String, String)>,
    /// The JSON of the answer. An answer of another type is a [`Value::String`].
    pub body: Value,
}

impl Answer {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

/// One line for each wrong field: `In embeds.0.title: This field is required`.
fn flatten(errors: &Map<String, Value>, above: &str, lines: &mut Vec<String>) {
    for (name, value) in errors {
        let path = if above.is_empty() {
            name.clone()
        } else {
            format!("{above}.{name}")
        };
        match value {
            Value::Object(inner) => match inner.get("_errors").and_then(Value::as_array) {
                None => flatten(inner, &path, lines),
                Some(found) => {
                    let texts: Vec<&str> = found
                        .iter()
                        .map(|one| {
                            one.get("message")
                                .and_then(Value::as_str)
                                .unwrap_or_default()
                        })
                        .collect();
                    lines.push(format!("In {path}: {}", texts.join(" ")));
                }
            },
            Value::String(text) => lines.push(format!("In {path}: {text}")),
            other => lines.push(format!("In {path}: {other}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn answer(status: u16, reason: &str, body: Value) -> Answer {
        Answer {
            status,
            reason: reason.to_owned(),
            headers: Vec::new(),
            body,
        }
    }

    #[test]
    fn a_refusal_has_the_text_of_discord_py() {
        let body = json!({"message": "Invalid Form Body", "code": 50035, "errors": {
            "embeds": {"0": {"title": {"_errors": [{"code": "X", "message": "Too long."}, {"message": "Bad."}]}}},
            "content": {"_errors": [{"message": "This field is required"}]}}});
        let error = Error::refused(Kind::Http, &answer(400, "Bad Request", body));
        let text = "400 Bad Request (error code: 50035): Invalid Form Body\nIn embeds.0.title: Too long. Bad.\nIn content: This field is required";
        assert_eq!(error.to_string(), text);
        assert_eq!((error.status(), error.code()), (Some(400), Some(50035)));
    }

    #[test]
    fn a_refusal_can_have_no_text() {
        let error = Error::refused(
            Kind::NotFound,
            &answer(404, "Not Found", Value::String(String::new())),
        );
        assert_eq!(error.to_string(), "404 Not Found (error code: 0)");
        let error = Error::refused(
            Kind::Server,
            &answer(503, "Service Unavailable", "upstream".into()),
        );
        assert_eq!(
            error.to_string(),
            "503 Service Unavailable (error code: 0): upstream"
        );
    }

    #[test]
    fn other_errors_have_their_texts() {
        assert_eq!(
            Error::rate_limited(3.456).to_string(),
            "Too many requests. Retry in 3.46 seconds."
        );
        assert_eq!(
            Error::connection_closed(None).to_string(),
            "Shard ID None WebSocket closed with -1"
        );
        assert_eq!(Error::connection_closed(Some(4004)).code(), Some(4004));
    }
}
