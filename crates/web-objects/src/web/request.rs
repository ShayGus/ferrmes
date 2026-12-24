//! A request, as the handlers of Hermes see it.

use std::{
    net::SocketAddr,
    sync::{Arc, Mutex},
};

use ferrmes_net::server::axum::{
    extract::{ConnectInfo, Request as Wire},
    http::Version,
    response::Response,
};
use ferrmes_objects::{Args, Error, Key, Object, Result, Table, Val, World};
use futures_util::future::BoxFuture;
use hyper::{HeaderMap, body::Bytes};
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};
use tokio::sync::{Mutex as Turn, oneshot};
use url::form_urlencoded;

use super::{answer::Answer, too_large};
use crate::{
    common::{content_type, decoded, from_json, given, lock, no_field, raise},
    headers::{Headers, QUERY},
    reader::{Content, Reader},
};

/// The letters that `yarl` leaves in a path.
const IN_PATH: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~')
    .remove(b'!')
    .remove(b'$')
    .remove(b'\'')
    .remove(b'(')
    .remove(b')')
    .remove(b'*')
    .remove(b',')
    .remove(b'+')
    .remove(b'&')
    .remove(b'=')
    .remove(b';')
    .remove(b'@')
    .remove(b':')
    .remove(b'/');

/// The address of a request without the server, as it came.
#[derive(Clone)]
pub(super) struct Target {
    path: String,
    query: Option<String>,
}

impl Target {
    /// The path in plain letters. `%2F` and `%25` stay, because they are no `/` and no `%` for the routes.
    pub(super) fn safe_path(&self) -> String {
        let kept = self.path.replace("%25", "%2525");
        let kept = kept.replace("%2F", "%252F").replace("%2f", "%252F");
        let plain = percent_decode_str(&kept).decode_utf8();
        plain.map_or_else(|_| self.path.clone(), Into::into)
    }

    fn plain_path(&self) -> String {
        self.safe_path().replace("%2F", "/").replace("%25", "%")
    }

    fn query(&self) -> Val {
        let pairs = form_urlencoded::parse(self.query.as_deref().unwrap_or_default().as_bytes());
        Val::object(Headers::new(QUERY, pairs.into_owned().collect()))
    }

    fn whole(&self) -> String {
        match &self.query {
            Some(query) if !query.is_empty() => format!("{}?{query}", self.path),
            _ => self.path.clone(),
        }
    }

    fn field(&self, name: &str) -> Option<Val> {
        Some(match name {
            "path" => self.plain_path().into(),
            "query" => self.query(),
            "query_string" => {
                let query = self.query.as_deref().unwrap_or_default();
                let plain = percent_decode_str(query).decode_utf8_lossy();
                plain.replace('+', " ").into()
            }
            _ => return None,
        })
    }
}

/// `request.rel_url`
impl Object for Target {
    fn class(&self) -> &'static str {
        "yarl:URL"
    }

    fn get(&self, name: &str) -> Option<Val> {
        self.field(name)
    }

    fn has(&self, name: &str) -> bool {
        name == "with_path"
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, args: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if name != "with_path" {
                return Err(no_field(self.class(), name));
            }
            let path = utf8_percent_encode(args.text(0, "path")?, IN_PATH).to_string();
            let keeps_query = given(&args, "keep_query").is_some_and(Val::is_true);
            let query = self.query.clone().filter(|_| keeps_query);
            Ok(Val::object(Self { path, query }))
        })
    }

    fn text(&self) -> Option<String> {
        Some(self.whole())
    }

    fn repr(&self) -> Option<String> {
        Some(format!("URL({})", Val::from(self.whole()).repr()))
    }

    fn key(&self) -> Option<Val> {
        Some(self.whole().into())
    }
}

/// The way of the answer back to the client. The first answer goes out.
pub(super) struct Door {
    way: Mutex<Option<oneshot::Sender<Response>>>,
    /// The answer whose body Hermes writes piece by piece.
    pub(super) open: Mutex<Option<Arc<Answer>>>,
}

impl Door {
    pub(super) fn send(&self, answer: Response) {
        if let Some(way) = lock(&self.way).take() {
            // A client that went away gets no answer. The handler sees that when it writes the next piece.
            way.send(answer).ok();
        }
    }
}

pub(super) struct Request {
    pub(super) method: String,
    pub(super) target: Target,
    version: Version,
    peer: SocketAddr,
    /// The headers as they came, for the parts of a file.
    pub(super) wire_headers: Arc<HeaderMap>,
    headers: Arc<Headers>,
    body: Arc<Reader>,
    /// The body after somebody read all of it.
    read: Turn<Option<Bytes>>,
    /// The largest body.
    most: Val,
    pub(super) door: Arc<Door>,
    /// The application that answers, and the changing parts of the address.
    place: Mutex<(Val, Val)>,
    /// `request["name"]`
    kept: Mutex<Table>,
    /// Fields that Hermes adds.
    own: Mutex<Vec<(String, Val)>>,
}

impl Request {
    pub(super) fn of(wire: Wire, most: Val) -> (Arc<Self>, oneshot::Receiver<Response>) {
        let (way, answer) = oneshot::channel();
        let (head, body) = wire.into_parts();
        let ConnectInfo(peer) = head
            .extensions
            .get()
            .copied()
            .unwrap_or_else(|| ConnectInfo(SocketAddr::from(([0, 0, 0, 0], 0))));
        let request = Self {
            method: head.method.as_str().to_owned(),
            target: Target {
                path: head.uri.path().to_owned(),
                query: head.uri.query().map(str::to_owned),
            },
            version: head.version,
            peer,
            headers: Arc::new(Headers::of("multidict:CIMultiDictProxy", &head.headers)),
            wire_headers: Arc::new(head.headers),
            body: Arc::new(Reader::of_body(body)),
            read: Turn::default(),
            most,
            door: Arc::new(Door {
                way: Mutex::new(Some(way)),
                open: Mutex::default(),
            }),
            place: Mutex::default(),
            kept: Mutex::default(),
            own: Mutex::default(),
        };
        (Arc::new(request), answer)
    }

    /// The same request with another address or another limit. Both read the same body.
    fn copy(&self, args: &Args) -> Result<Self> {
        let target = match given(args, "rel_url") {
            None => self.target.clone(),
            Some(url) => {
                let url = url.as_object::<Target>();
                let url = url.ok_or_else(|| raise("builtins:TypeError", "rel_url is no URL"))?;
                (*url).clone()
            }
        };
        Ok(Self {
            method: self.method.clone(),
            target,
            version: self.version,
            peer: self.peer,
            wire_headers: Arc::clone(&self.wire_headers),
            headers: Arc::clone(&self.headers),
            body: Arc::clone(&self.body),
            read: Turn::default(),
            most: given(args, "client_max_size").unwrap_or(&self.most).clone(),
            door: Arc::clone(&self.door),
            place: Mutex::new(lock(&self.place).clone()),
            kept: Mutex::new(lock(&self.kept).clone()),
            own: Mutex::default(),
        })
    }

    pub(super) fn enter(&self, app: Val, parts: Vec<(String, String)>) {
        *lock(&self.place) = (app, parts.into_iter().collect());
    }

    pub(super) fn remote(&self) -> String {
        self.peer.ip().to_string()
    }

    pub(super) fn header(&self, name: &str) -> Option<String> {
        self.headers.value(name)
    }

    /// The first line of the request, for the log.
    pub(super) fn first_line(&self) -> String {
        format!("{} {} {:?}", self.method, self.target.whole(), self.version)
    }

    /// A client that still sends a body must be able to read the answer.
    pub(super) async fn drop_rest(&self) {
        self.body.drop_rest().await;
    }

    async fn read(&self) -> Result<Bytes> {
        let mut read = self.read.lock().await;
        if let Some(read) = &*read {
            return Ok(read.clone());
        }
        let most = self.most.int().and_then(|most| usize::try_from(most).ok());
        let mut all = Vec::new();
        while let Some(piece) = self.body.more().await? {
            all.extend_from_slice(&piece);
            if most.is_some_and(|most| most > 0 && all.len() > most) {
                self.body.drop_rest().await;
                return Err(too_large(&self.most));
            }
        }
        Ok(read.insert(all.into()).clone())
    }

    fn kind(&self) -> (String, Option<String>) {
        let header = self.headers.value("Content-Type");
        content_type(Some(
            header.as_deref().unwrap_or("application/octet-stream"),
        ))
    }

    async fn text(&self) -> Result<String> {
        let bytes = self.read().await?;
        let charset = self.kind().1;
        decoded(&bytes, charset.as_deref().unwrap_or("utf-8"), false)
    }
}

impl Object for Request {
    fn class(&self) -> &'static str {
        "aiohttp.web_request:Request"
    }

    fn get(&self, name: &str) -> Option<Val> {
        if let Some(value) = self.target.field(name) {
            return Some(value);
        }
        Some(match name {
            "method" => self.method.as_str().into(),
            "path_qs" | "raw_path" => self.target.whole().into(),
            "rel_url" => Val::object(self.target.clone()),
            "headers" => Val::Object(Arc::clone(&self.headers) as _),
            "app" => lock(&self.place).0.clone(),
            "match_info" => lock(&self.place).1.clone(),
            "remote" => self.remote().into(),
            "transport" => Val::object(Transport(self.peer)),
            "content" => Val::object(Content(Arc::clone(&self.body))),
            "content_length" => {
                let length = self.header("Content-Length");
                let length = length.and_then(|length| length.parse::<usize>().ok());
                length.into()
            }
            "content_type" => self.kind().0.into(),
            "charset" => self.kind().1.into(),
            "can_read_body" => (!self.body.is_at_end()).into(),
            "body_exists" => {
                let has = |name| self.wire_headers.contains_key(name);
                (has("content-length") || has("transfer-encoding")).into()
            }
            "scheme" => "http".into(),
            "host" => self.header("Host").into(),
            "_client_max_size" => self.most.clone(),
            name => {
                let own = lock(&self.own);
                let (_, value) = own.iter().find(|(known, _)| known == name)?;
                value.clone()
            }
        })
    }

    fn set(&self, name: &str, value: Val) -> bool {
        let mut own = lock(&self.own);
        own.retain(|(known, _)| known != name);
        own.push((name.to_owned(), value));
        true
    }

    fn has(&self, name: &str) -> bool {
        [
            "read",
            "text",
            "json",
            "clone",
            "release",
            "get",
            "__getitem__",
            "__setitem__",
            "__contains__",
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
            match name {
                "read" => Ok(world.later(async move { Ok(self.read().await?.to_vec().into()) })),
                "text" => Ok(world.later(async move { Ok(self.text().await?.into()) })),
                "json" => Ok(world.later(async move { from_json(&self.text().await?) })),
                "clone" => Ok(Val::object(self.copy(&args)?)),
                "release" => Ok(world.later(async move {
                    while self.body.more().await?.is_some() {}
                    Ok(Val::None)
                })),
                name => storage(&self.kept, name, &args)
                    .unwrap_or_else(|| Err(no_field(self.class(), name))),
            }
        })
    }

    fn repr(&self) -> Option<String> {
        let path = self.target.plain_path();
        Some(format!("<Request {} {path} >", self.method))
    }
}

/// `object["name"]` of a request and of an application.
pub(super) fn storage(kept: &Mutex<Table>, name: &str, args: &Args) -> Option<Result> {
    let mut kept = lock(kept);
    let key: Key = args.items.first().cloned().unwrap_or_default().into();
    let value = || args.items.get(1).cloned().unwrap_or_default();
    Some(match name {
        "get" => Ok(kept.get(&key).cloned().unwrap_or_else(value)),
        "__getitem__" => kept
            .get(&key)
            .cloned()
            .ok_or_else(|| Error::new("builtins:KeyError", key.0)),
        "__setitem__" => {
            kept.insert(key, value());
            Ok(Val::None)
        }
        "__contains__" => Ok(kept.contains_key(&key).into()),
        _ => return None,
    })
}

/// `request.transport`
struct Transport(SocketAddr);

impl Object for Transport {
    fn class(&self) -> &'static str {
        "asyncio:Transport"
    }

    fn has(&self, name: &str) -> bool {
        name == "get_extra_info"
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, args: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match (name, args.text(0, "name")) {
                ("get_extra_info", Ok("peername")) => Ok(address(self.0)),
                ("get_extra_info", _) => Ok(args.get(1, "default").cloned().unwrap_or_default()),
                _ => Err(no_field(self.class(), name)),
            }
        })
    }
}

/// An address as a socket of Python gives it.
pub(super) fn address(address: SocketAddr) -> Val {
    let (ip, port) = (address.ip().to_string(), usize::from(address.port()));
    match address {
        SocketAddr::V4(_) => Val::tuple([ip.into(), port.into()]),
        SocketAddr::V6(_) => Val::tuple([ip.into(), port.into(), 0.into(), 0.into()]),
    }
}
