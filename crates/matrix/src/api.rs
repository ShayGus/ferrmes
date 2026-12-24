//! `mautrix.api.HTTPAPI`: requests to the Matrix server. The session of Hermes sends them.

use std::collections::BTreeMap;
use std::sync::{
    Arc, Mutex, PoisonError,
    atomic::{AtomicU64, Ordering::Relaxed},
};
use std::time::SystemTime;

use ferrmes_objects::{Args, Error, Names, Native, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use ruma::api::{
    IncomingResponseExt, OutgoingBody, OutgoingRequest, SupportedVersions,
    path_builder::VersionHistory,
};
use serde_json::{Value, json};
use url::Url;

use crate::errors::{self, CONNECTION, value};

pub(crate) const NAMES: Names = &[(
    "mautrix.api:HTTPAPI",
    Native::Class {
        bases: &[],
        make: |args, world| Box::pin(async move { Api::made(&args, world).await }),
    },
)];

/// The characters that `quote(text, safe="")` of Python leaves as they are.
const PART: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'_')
    .remove(b'.')
    .remove(b'-')
    .remove(b'~');

/// A path from parts that a person or another server can have written.
pub(crate) fn path(parts: &[&str]) -> String {
    let parts: Vec<_> = parts
        .iter()
        .map(|part| utf8_percent_encode(part, PART).to_string())
        .collect();
    format!("_matrix/client/v3/{}", parts.join("/"))
}

pub(crate) struct Api {
    /// The address of the server with its path, and a `/` at the end.
    base: String,
    token: Mutex<String>,
    session: Val,
    messages: AtomicU64,
    requests: AtomicU64,
}

/// What a request carries.
pub(crate) enum Load {
    Json(Value),
    Bytes { bytes: Val, kind: Option<String> },
}

impl Api {
    async fn made(args: &Args, world: &World) -> Result {
        let base = args.need(0, "base_url")?.to_text();
        let token = args.get(1, "token").map_or_else(String::new, Val::to_text);
        let session = if let Some(session) = args.named("client_session") {
            session.clone()
        } else {
            let class = world.name("aiohttp:ClientSession")?;
            world.call(&class, "__call__", Args::default()).await?
        };
        Ok(Val::object(Self {
            base: with_slash(&base),
            token: Mutex::new(token),
            session,
            messages: AtomicU64::new(0),
            requests: AtomicU64::new(0),
        }))
    }

    pub(crate) fn token(&self) -> String {
        let token = self.token.lock().unwrap_or_else(PoisonError::into_inner);
        token.clone()
    }

    pub(crate) fn set_token(&self, token: String) {
        *self.token.lock().unwrap_or_else(PoisonError::into_inner) = token;
    }

    /// A new number for a message, so that the server takes it only once.
    pub(crate) fn new_message(&self) -> String {
        let now = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |now| now.as_nanos());
        let number = self.messages.fetch_add(1, Relaxed) + 1;
        format!("mautrix-python_{now}_{number}")
    }

    pub(crate) async fn get(&self, world: &World, path: &str) -> Result<Value> {
        self.request(world, "GET", path, &[], None).await
    }

    pub(crate) async fn post(&self, world: &World, path: &str, body: Value) -> Result<Value> {
        self.request(world, "POST", path, &[], Some(Load::Json(body)))
            .await
    }

    pub(crate) async fn put(&self, world: &World, path: &str, body: Value) -> Result<Value> {
        self.request(world, "PUT", path, &[], Some(Load::Json(body)))
            .await
    }

    pub(crate) async fn request(
        &self,
        world: &World,
        method: &str,
        path: &str,
        query: &[(&'static str, String)],
        load: Option<Load>,
    ) -> Result<Value> {
        let args = self.question(method, path, query, load);
        let number = self.requests.fetch_add(1, Relaxed) + 1;
        tracing::debug!("req #{number}: {method} {path}");
        let answer = self.send(world, args).await;
        answer.map_err(|error| {
            if world.comes_from(error.class(), "aiohttp:ClientError") {
                Error::new(CONNECTION, error.text())
            } else {
                error
            }
        })
    }

    /// What the web session needs for one request.
    fn question(
        &self,
        method: &str,
        path: &str,
        query: &[(&'static str, String)],
        load: Option<Load>,
    ) -> Args {
        let mut headers: Vec<(&'static str, Val)> = Vec::new();
        let token = self.token();
        if !token.is_empty() {
            headers.push(("Authorization", format!("Bearer {token}").into()));
        }
        let url = format!("{}{}", self.base, path.trim_start_matches('/'));
        let mut args = Args::new([method.into(), url.into()]);
        if method != "GET" {
            let (data, kind) = match load.unwrap_or_else(|| Load::Json(json!({}))) {
                Load::Json(body) => (body.to_string().into_bytes().into(), None),
                Load::Bytes { bytes, kind } => (bytes, kind),
            };
            let kind = kind.unwrap_or_else(|| "application/json".to_owned());
            headers.push(("Content-Type", kind.into()));
            args = args.with("data", data);
        }
        let query: Val = query
            .iter()
            .map(|(name, value)| (*name, value.as_str()))
            .collect();
        let headers: Val = headers.into_iter().collect::<Val>();
        args.with("params", query).with("headers", headers)
    }

    async fn send(&self, world: &World, args: Args) -> Result<Value> {
        let request = world.call(&self.session, "request", args).await?;
        let response = world.call(&request, "__aenter__", Args::default()).await?;
        let response = world.wait(response).await?;
        let answer = read(world, &response).await;
        let nothing = Args::new([Val::None, Val::None, Val::None]);
        let end = world.call(&request, "__aexit__", nothing).await?;
        world.wait(end).await?;
        answer
    }

    /// The same for a request of the library `ruma`, which knows the shape of the answer.
    pub(crate) async fn exchange<R>(&self, world: &World, request: R) -> Result<R::IncomingResponse>
    where
        R: OutgoingRequest<PathBuilder = VersionHistory>,
    {
        let bad = |error: &dyn std::fmt::Display| Error::new(errors::RESPONSE, error.to_string());
        let versions = ["v1.1".to_owned()];
        let versions = SupportedVersions::from_parts(&versions, &BTreeMap::default());
        let request = request
            .try_into_http_request_inner("https://matrix", std::borrow::Cow::Owned(versions))
            .map_err(|error| bad(&error))?;
        let (parts, body) = request.into_parts();
        let body: Vec<u8> = body.try_into_buf().map_err(|error| bad(&error.into()))?;
        let load = Load::Bytes {
            bytes: body.into(),
            kind: None,
        };
        let answer = self
            .request(
                world,
                parts.method.as_str(),
                parts.uri.path(),
                &[],
                Some(load),
            )
            .await?;
        let answer = answer.to_string();
        let answer = http::Response::new(answer.as_bytes());
        R::IncomingResponse::try_from_http_response(answer).map_err(|error| bad(&error))
    }

    /// The address of a file. `authenticated` is the newer way, which needs the token.
    fn download_url(&self, file: &str, authenticated: bool) -> Result<String> {
        let (server, id) = file_parts(file)?;
        let place = if authenticated {
            "_matrix/client/v1/media/download"
        } else {
            "_matrix/media/v3/download"
        };
        let part = |text| utf8_percent_encode(text, PART).to_string();
        Ok(format!(
            "{}{place}/{}/{}",
            self.base,
            part(server),
            part(id)
        ))
    }
}

/// The server and the name of a file from `mxc://server/name`.
fn file_parts(file: &str) -> Result<(&str, &str)> {
    let rest = file
        .strip_prefix("mxc://")
        .ok_or_else(|| value("MXC URI did not begin with `mxc://`"))?;
    let parts: Vec<_> = rest.split('/').collect();
    match parts.as_slice() {
        [server, id] => Ok((server, id)),
        [_] => Err(value("not enough values to unpack (expected 2, got 1)")),
        parts => Err(value(format!(
            "too many values to unpack (expected 2, got {})",
            parts.len()
        ))),
    }
}

fn with_slash(base: &str) -> String {
    let Ok(mut url) = Url::parse(base) else {
        return format!("{}/", base.trim_end_matches('/'));
    };
    url.set_query(None);
    url.set_fragment(None);
    let text = String::from(url);
    if text.ends_with('/') {
        text
    } else {
        text + "/"
    }
}

/// The JSON of an answer, or the error of the server.
async fn read(world: &World, response: &Val) -> Result<Value> {
    let status = field(response, "status").int().unwrap_or_default();
    let read = async |name| {
        let work = world.call(response, name, Args::default()).await?;
        world.wait(work).await
    };
    if (200..300).contains(&status) {
        let answer = read("json").await?;
        return answer
            .to_json()
            .ok_or_else(|| Error::new(errors::RESPONSE, "the answer is no JSON"));
    }
    let answer = read("json").await.ok().and_then(|answer| answer.to_json());
    let answer =
        answer.filter(|answer| answer.get("errcode").is_some() && answer.get("error").is_some());
    let text = read("text").await?.to_text();
    Err(errors::refused(status, &text, answer.as_ref()))
}

/// A field of an object. `None` when it has no such field.
pub(crate) fn field(object: &Val, name: &str) -> Val {
    match object {
        Val::Object(object) => object.get(name).unwrap_or_default(),
        _ => Val::None,
    }
}

impl Object for Api {
    fn class(&self) -> &'static str {
        "mautrix.api:HTTPAPI"
    }

    fn get(&self, name: &str) -> Option<Val> {
        Some(match name {
            "token" => self.token().into(),
            "session" => self.session.clone(),
            "base_url" => self.base.as_str().into(),
            "as_user_id" => Val::None,
            _ => return None,
        })
    }

    fn set(&self, name: &str, value: Val) -> bool {
        if name == "token" {
            self.set_token(value.to_text());
        }
        name == "token"
    }

    fn has(&self, name: &str) -> bool {
        [
            "request",
            "get_txn_id",
            "get_download_url",
            "log_download_request",
            "log_download_request_done",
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
            Ok(match name {
                "request" => {
                    let method = args.need(0, "method")?.to_text();
                    let path = args.need(1, "path")?.to_text();
                    let body = args.get(2, "content").and_then(Val::to_json);
                    let near = world.clone();
                    world.later(async move {
                        let load = body.map(Load::Json);
                        let answer = self.request(&near, &method, &path, &[], load).await?;
                        Ok(Val::from_json(answer))
                    })
                }
                "get_txn_id" => self.new_message().into(),
                "get_download_url" => {
                    let is_newer = args.named("authenticated").is_some_and(Val::is_true);
                    self.download_url(&args.need(0, "mxc_uri")?.to_text(), is_newer)?
                        .into()
                }
                "log_download_request" => {
                    let number = self.requests.fetch_add(1, Relaxed) + 1;
                    let url = args.need(0, "url")?.to_text();
                    tracing::debug!("req #{number}: GET {url}");
                    number.into()
                }
                "log_download_request_done" => {
                    let number = args.need(1, "req_id")?.to_text();
                    let status = args.need(3, "status")?.to_text();
                    tracing::debug!("req #{number} completed with status {status}");
                    Val::None
                }
                _ => return Err(Error::no_field(self.class(), name)),
            })
        })
    }
}
