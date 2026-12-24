//! The calls to the web address of Slack, as `AsyncWebClient` of `slack_sdk` makes them.

use std::{fmt, sync::Arc, time::Duration};

use ferrmes_base::python::{class_name, repr};
use futures_util::FutureExt;
use reqwest::{
    Method, StatusCode, Url,
    header::{AUTHORIZATION, CONTENT_TYPE, HeaderMap, HeaderValue, USER_AGENT},
};
use serde_json::{Map, Value};

use crate::{
    error::{Error, Kind},
    json, methods,
    net::{Net, Reply, Request, SocketError, WebSocket},
};

/// The arguments of a call, by name.
pub type Named = Map<String, Value>;

/// The place of the calls.
pub const SLACK: &str = "https://slack.com/api/";

/// How long `slack_sdk` waits for an answer.
pub const TIME_LIMIT: Duration = Duration::from_secs(30);

/// A client for one workspace. A copy is the same client.
#[derive(Clone, Debug)]
pub struct Client(Arc<Inner>);

#[derive(Debug)]
struct Inner {
    token: Token,
    base: Url,
    agent: HeaderValue,
    limit: Duration,
    net: Net,
}

/// The token of a bot. `{:?}` does not show it.
#[derive(Clone)]
struct Token(String);

impl fmt::Debug for Token {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        to.write_str("Token(..)")
    }
}

/// What a [`Client`] needs.
#[derive(Clone, Copy, Debug)]
pub struct Settings<'a> {
    pub token: &'a str,
    /// The name of the program for Slack, for example `HermesAgent/1.0.8`.
    pub agent: &'a str,
    /// Without one, the calls go straight to Slack, also when the environment has a proxy.
    pub proxy: Option<&'a str>,
    /// [`SLACK`], or a test server.
    pub base: &'a str,
    /// For one call, with its answer. See [`TIME_LIMIT`].
    pub limit: Duration,
}

/// One call. Slack takes most arguments from the address, and long ones as JSON.
#[derive(Clone, Debug)]
pub struct Call<'a> {
    /// The name in the docs of Slack, for example `chat.postMessage`.
    pub method: &'a str,
    pub verb: Verb,
    pub params: Option<Named>,
    pub json: Option<Named>,
    pub data: Option<Named>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verb {
    Get,
    Post,
}

impl<'a> Call<'a> {
    /// The arguments go into the address.
    #[must_use]
    pub const fn with_params(method: &'a str, verb: Verb, params: Named) -> Self {
        Self {
            method,
            verb,
            params: Some(params),
            json: None,
            data: None,
        }
    }

    /// The arguments go as JSON.
    #[must_use]
    pub const fn with_json(method: &'a str, json: Named) -> Self {
        Self {
            method,
            verb: Verb::Post,
            params: None,
            json: Some(json),
            data: None,
        }
    }
}

impl Client {
    pub fn new(settings: Settings<'_>) -> Result<Self, Error> {
        let base = format!("{}/", settings.base.trim_end_matches('/'));
        let base = Url::parse(&base).map_err(|_| Error::new(Kind::Address, base))?;
        let agent = format!(
            "{} ferrmes-slack/{}",
            settings.agent,
            env!("CARGO_PKG_VERSION")
        );
        let agent = HeaderValue::from_str(&agent)
            .map_err(|error| Error::new(Kind::Request, error.to_string()))?;
        Ok(Self(Arc::new(Inner {
            token: Token(settings.token.trim().to_owned()),
            base,
            agent,
            limit: settings.limit,
            net: Net::new(settings.proxy)?,
        })))
    }

    #[must_use]
    pub fn token(&self) -> &str {
        &self.0.token.0
    }

    /// Whether both are the same client, and not only alike.
    #[must_use]
    pub fn is(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    /// Calls the Python method with this name, such as `chat_postMessage` or `files_upload_v2`.
    pub async fn call(&self, name: &str, named: Named) -> Result<Answer, Error> {
        // One of these calls makes more of them, for a file.
        methods::call(self, name, named).boxed().await
    }

    /// `api_call`: any method of Slack, by the name in its docs.
    pub async fn api_call(&self, call: Call<'_>) -> Result<Answer, Error> {
        if call.json.is_some() && call.verb == Verb::Get {
            let text = "Json data can only be submitted as POST requests. GET requests should use the 'params' argument.";
            return Err(Error::new(Kind::Request, text));
        }
        let mut token = self.token().to_owned();
        let mut address = self.address(call.method)?;
        if let Some(mut params) = call.params {
            if let Some(other) = params.shift_remove("token") {
                token = text_of(&other);
            }
            add_params(&mut address, &params)?;
        }
        let mut kind = "application/x-www-form-urlencoded";
        let mut body = Vec::new();
        if let Some(mut json) = call.json {
            if let Some(other) = json.shift_remove("token") {
                token = text_of(&other);
            }
            kind = "application/json;charset=utf-8";
            body = serde_json::to_vec(&json)
                .map_err(|error| Error::new(Kind::Request, error.to_string()))?;
        } else if let Some(data) = call.data {
            let mut form = self.0.base.clone();
            add_params(&mut form, &data)?;
            body = form.query().unwrap_or_default().into();
        }
        let mut headers = HeaderMap::new();
        headers.insert(CONTENT_TYPE, HeaderValue::from_static(kind));
        if !token.is_empty() {
            let mut key = HeaderValue::from_str(&format!("Bearer {token}")).map_err(|_| {
                Error::new(Kind::Request, "The token has letters that no token has")
            })?;
            key.set_sensitive(true);
            headers.insert(AUTHORIZATION, key);
        }
        let verb = match call.verb {
            Verb::Get => Method::GET,
            Verb::Post => Method::POST,
        };
        self.send(verb, &address, headers, body).await?.checked()
    }

    fn address(&self, method: &str) -> Result<Url, Error> {
        let method = method.trim_start_matches('/');
        let wrong = |_| Error::new(Kind::Address, method);
        self.0.base.join(method).map_err(wrong)
    }

    /// Sends the bytes of a file to the address that Slack gave for it.
    pub(crate) async fn send_file(&self, address: &str, file: Vec<u8>) -> Result<Answer, Error> {
        let address = Url::parse(address).map_err(|_| Error::new(Kind::Address, address))?;
        let mut headers = HeaderMap::new();
        let kind = HeaderValue::from_static("application/octet-stream");
        headers.insert(CONTENT_TYPE, kind);
        self.send(Method::POST, &address, headers, file).await
    }

    pub(crate) async fn open_socket(&self, address: &str) -> Result<WebSocket, SocketError> {
        self.0.net.socket(address).await
    }

    /// Sends a request, and one more time after a problem with the connection.
    async fn send(
        &self,
        method: Method,
        address: &Url,
        mut headers: HeaderMap,
        body: Vec<u8>,
    ) -> Result<Answer, Error> {
        headers.insert(USER_AGENT, self.0.agent.clone());
        let request = |headers, body| Request {
            method: method.clone(),
            address,
            headers,
            body,
            limit: self.0.limit,
        };
        let first = self
            .0
            .net
            .send(request(headers.clone(), body.clone()))
            .await;
        let reply = match first {
            Err(error) if error.kind.is_worth_another_try() => {
                const PAUSE: f64 = 0.5;
                tokio::time::sleep(Duration::from_secs_f64(PAUSE + chance())).await;
                tracing::info!(
                    "Going to retry the same request: {method} {}",
                    without_query(address)
                );
                self.0.net.send(request(headers, body)).await?
            }
            first => first?,
        };
        Answer::read(address, &reply)
    }
}

/// A number from 0 to 1. Many bots that lost their connection at the same time must not come back at the same time.
fn chance() -> f64 {
    let mut bytes = [0; 4];
    match rustix::rand::getrandom(&mut bytes, rustix::rand::GetRandomFlags::empty()) {
        Ok(_) => f64::from(u32::from_le_bytes(bytes)) / f64::from(u32::MAX),
        Err(_) => 0.5,
    }
}

fn without_query(address: &Url) -> Url {
    let mut address = address.clone();
    address.set_query(None);
    address
}

/// Adds arguments as Python writes them. Slack wants `1` and `0` for yes and no, and nothing for no value.
fn add_params(address: &mut Url, params: &Named) -> Result<(), Error> {
    let mut pairs = address.query_pairs_mut();
    let mut is_empty = true;
    for (name, value) in params {
        let values = match value {
            Value::Null => continue,
            Value::Bool(value) => vec![u8::from(*value).to_string()],
            Value::Array(values) => values.iter().map(text_of).collect(),
            Value::Object(_) => {
                let text = "Invalid variable type: value should be str, int or float, got {} of type <class 'dict'>";
                return Err(Error::new(
                    Kind::Request,
                    text.replacen("{}", &repr(value), 1),
                ));
            }
            value => vec![text_of(value)],
        };
        for value in values {
            is_empty = false;
            pairs.append_pair(name, &value);
        }
    }
    drop(pairs);
    if is_empty {
        address.set_query(None);
    }
    Ok(())
}

pub(crate) fn text_of(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        value => repr(value),
    }
}

/// An answer of Slack.
#[derive(Clone, Debug)]
pub struct Answer {
    pub data: Data,
    /// The names have small letters.
    pub headers: Vec<(String, String)>,
    pub status: u16,
    address: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Data {
    Json(Value),
    /// The server for files writes a plain text.
    Text(String),
    /// It should be JSON, and is not.
    Broken,
}

impl Answer {
    fn read(address: &Url, reply: &Reply) -> Result<Self, Error> {
        let kind = reply.headers.get(CONTENT_TYPE);
        let kind = kind.and_then(|kind| kind.to_str().ok()).unwrap_or_default();
        let kind = kind.split(';').next().unwrap_or_default();
        let kind = kind.trim().to_ascii_lowercase();
        let headers = reply.headers.iter();
        let headers = headers.map(|(name, value)| {
            let value = String::from_utf8_lossy(value.as_bytes()).into_owned();
            (name.as_str().to_owned(), value)
        });
        let mut answer = Self {
            data: Data::Json(Value::Object(Map::new())),
            headers: headers.collect(),
            status: reply.status.as_u16(),
            address: address.to_string(),
        };
        let body = String::from_utf8_lossy(&reply.body);
        if kind == "text/plain" {
            answer.data = Data::Text(body.into_owned());
        } else if is_json(&kind) {
            answer.data = if body.trim().is_empty() {
                Data::Json(Value::Null)
            } else if let Ok(data) = json::read(&body) {
                Data::Json(data)
            } else {
                return Err(answer.broken(&body));
            };
        }
        Ok(answer)
    }

    fn broken(mut self, body: &str) -> Error {
        const MOST: usize = 100;
        self.data = Data::Broken;
        let body: String = body
            .replace('\r', "\n")
            .split('\n')
            .map(str::trim)
            .collect();
        let start: String = body.chars().take(MOST).collect();
        let more = if start.len() < body.len() { "..." } else { "" };
        // The library puts its own error into a second one.
        let message = format!(
            "Unexpectedly failed to read the response body: Received a response in a non-JSON format: \
             {start}{more}\nThe server responded with: {self}"
        );
        Error::of_answer(&message, self)
    }

    /// `validate`: Slack says `ok` in each good answer.
    fn checked(self) -> Result<Self, Error> {
        let is_good = match &self.data {
            _ if self.status != StatusCode::OK.as_u16() => false,
            Data::Json(Value::Object(data)) => {
                data.get("ok").is_some_and(ferrmes_base::python::is_true)
            }
            Data::Json(data) if ferrmes_base::python::is_true(data) => {
                return Err(no_dictionary(class_name(data)));
            }
            Data::Text(text) if !text.is_empty() => return Err(no_dictionary("str")),
            _ => false,
        };
        if is_good {
            return Ok(self);
        }
        let address = self.address.split('?').next().unwrap_or_default();
        let message = format!(
            "The request to the Slack API failed. (url: {address}, status: {})",
            self.status
        );
        Err(Error::of_answer(&message, self))
    }

    /// The value with this name.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Value> {
        match &self.data {
            Data::Json(data) => data.get(name),
            Data::Text(_) | Data::Broken => None,
        }
    }

    /// The text with this name.
    #[must_use]
    pub fn text(&self, name: &str) -> Option<&str> {
        self.get(name)?.as_str()
    }

    /// The first header with this name.
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        let mut headers = self.headers.iter();
        let found = headers.find(|(other, _)| other.eq_ignore_ascii_case(name))?;
        Some(&found.1)
    }
}

/// `str(answer)`.
impl fmt::Display for Answer {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.data {
            Data::Json(data) => to.write_str(&repr(data)),
            Data::Text(text) => to.write_str(text),
            Data::Broken => {
                let reason = StatusCode::from_u16(self.status).ok();
                let reason = reason.and_then(|status| status.canonical_reason());
                let reason = reason.unwrap_or("None");
                write!(
                    to,
                    "<ClientResponse({}) [{} {reason}]>\n<CIMultiDictProxy(",
                    self.address, self.status
                )?;
                for (count, (name, value)) in self.headers.iter().enumerate() {
                    let comma = if count == 0 { "" } else { ", " };
                    write!(to, "{comma}'{name}': '{value}'")?;
                }
                to.write_str(")>\n")
            }
        }
    }
}

fn no_dictionary(class: &str) -> Error {
    let text = format!("'{class}' object has no attribute 'get'");
    Error::new(Kind::NoDictionary, text)
}

/// `aiohttp` reads only these kinds as JSON.
fn is_json(kind: &str) -> bool {
    kind == "application/json"
        || kind
            .strip_prefix("application/")
            .and_then(|kind| kind.strip_suffix("+json"))
            .is_some_and(|name| {
                !name.is_empty()
                    && name
                        .bytes()
                        .all(|letter| letter.is_ascii_alphanumeric() || b"_.+-".contains(&letter))
            })
}
