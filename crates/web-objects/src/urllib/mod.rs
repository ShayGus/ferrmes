//! `urllib.request`, `urllib.error` and `http.client`, with the rules of Hermes for requests that have a secret
//! (`hermes_cli.urllib_security`).

mod answer;
mod peer;
mod place;
mod request;
#[cfg(test)]
mod tests;

use std::{collections::HashMap, sync::Arc};

use ferrmes_net::{
    body::Body,
    client::{Client, Options, Timeouts},
    error::Library,
    proxy::{self, Proxies, is_in_no_proxy},
    reply::Reply,
};
use ferrmes_objects::{Args, Error, Names, Native, Object, Result, Val, World};
use ferrmes_stdlib::{environ, urllib_parse::Server};
use futures_util::future::BoxFuture;
use hyper::{Method, body::Bytes};
use url::Url;

use self::{
    answer::{Answer, http_error, on_answer, raised, url_error},
    place::{Origin, dials_loopback, may_have_secret, path_of, scheme_of},
    request::{Request, bytes_of},
};
use crate::{
    common::{given, lock, no_field, raise, seconds},
    record::{Record, field},
    ssl::trust_of,
};

/// The texts for a connection that fails are the ones of Python itself in this library too.
const LIBRARY: Library = Library::Websockets;
/// A request ends when it was sent so many times to another address, and so many times to the same one.
const MOST_REDIRECTS: usize = 10;
const MOST_REPEATS: usize = 4;
const NO_REDIRECT: &str = "hermes_cli.urllib_security:NoRedirectHandler";
/// The headers that another server may get.
const NOT_SECRET: [&str; 2] = ["accept", "user-agent"];

macro_rules! class {
    ($name:literal of [$($base:literal),*], $make:expr) => {
        (
            $name,
            Native::Class {
                bases: &[$($base),*],
                make: |args, _| Box::pin(async move { $make(&args) }),
            },
        )
    };
}

pub(crate) const NAMES: Names = &[
    class!("urllib.request:Request" of [], Request::make),
    (
        "urllib.request:urlopen",
        Native::Function(|args, _| {
            Box::pin(async move { open(&args, 2, &Policy::default()).await })
        }),
    ),
    class!("urllib.request:build_opener" of [], opener),
    (
        "urllib.request:url2pathname",
        Native::Function(|args, _| {
            Box::pin(async move { Ok(path_of(args.text(0, "url")?)?.into()) })
        }),
    ),
    (
        "urllib.request:getproxies_environment",
        Native::Function(|_, _| Box::pin(async { Ok(proxies_in_environment()) })),
    ),
    (
        "urllib.request:proxy_bypass_environment",
        Native::Function(|args, world| {
            Box::pin(async move {
                let proxies = args.get(1, "proxies").filter(|proxies| !proxies.is_none());
                let proxies = proxies.cloned().unwrap_or_else(proxies_in_environment);
                let excluded = world
                    .call(&proxies, "get", Args::new(["no".into()]))
                    .await?;
                let host = args.text(0, "host")?;
                Ok(excluded
                    .text()
                    .is_some_and(|excluded| is_in_no_proxy(host, excluded))
                    .into())
            })
        }),
    ),
    (
        "urllib.error:URLError",
        Native::Error(&["builtins:OSError"]),
    ),
    (
        "urllib.error:HTTPError",
        Native::Error(&["urllib.error:URLError"]),
    ),
    (
        "urllib.error:HTTPError.read",
        Native::Function(|args, world| Box::pin(on_answer("read", args, world))),
    ),
    (
        "urllib.error:HTTPError.close",
        Native::Function(|args, world| Box::pin(on_answer("close", args, world))),
    ),
    (
        "urllib.error:HTTPError.read1",
        Native::Function(|args, world| Box::pin(on_answer("read1", args, world))),
    ),
    (
        "http.client:HTTPException",
        Native::Error(&["builtins:Exception"]),
    ),
    (
        "http.client:InvalidURL",
        Native::Error(&["http.client:HTTPException"]),
    ),
    (
        "http.client:BadStatusLine",
        Native::Error(&["http.client:HTTPException"]),
    ),
    (
        "http.client:IncompleteRead",
        Native::Error(&["http.client:HTTPException"]),
    ),
    (
        "http.client:RemoteDisconnected",
        Native::Error(&["builtins:ConnectionResetError", "http.client:BadStatusLine"]),
    ),
    (
        NO_REDIRECT,
        Native::Class {
            bases: &[],
            make: |_, _| Box::pin(async { Ok(Record::of(NO_REDIRECT, [])) }),
        },
    ),
    (
        "hermes_cli.urllib_security:url_origin",
        Native::Function(|args, _| {
            Box::pin(async move { Ok(Origin::of(args.text(0, "url")?)?.into()) })
        }),
    ),
    (
        "hermes_cli.urllib_security:dials_loopback",
        Native::Function(|args, _| {
            Box::pin(async move { Ok(dials_loopback(args.text(0, "url")?)?.into()) })
        }),
    ),
    (
        "hermes_cli.urllib_security:require_tls_or_loopback",
        Native::Function(|args, _| {
            Box::pin(async move {
                let url = args.get(0, "url").cloned().unwrap_or_default();
                let text = url.text().unwrap_or_default();
                may_have_secret(text)?;
                Ok(url)
            })
        }),
    ),
    (
        "hermes_cli.urllib_security:open_credentialed_url",
        Native::Function(|args, _| Box::pin(open_with_secret(args, false))),
    ),
    (
        "hermes_cli.urllib_security:open_tls_or_loopback_url",
        Native::Function(|args, _| Box::pin(open_with_secret(args, true))),
    ),
    (
        "tui_gateway.hosted_room_peer_deadline:open_peer_url",
        Native::Function(|args, _| Box::pin(peer::open(args))),
    ),
    (
        peer::READ,
        Native::Function(|args, world| Box::pin(peer::read(args, world))),
    ),
    (peer::TOO_LARGE, Native::Error(&["builtins:ValueError"])),
    (peer::TOO_LATE, Native::Error(&["builtins:TimeoutError"])),
];

/// What a request does with a redirect.
#[derive(Clone, Default)]
struct Policy {
    /// The caller gets the redirect as an error.
    is_refused: bool,
    /// Another server than the first one gets no header that can be a secret, and a server on this computer gets the
    /// request without a proxy.
    has_secret: bool,
    /// Each step needs TLS, or a server on this computer.
    needs_tls: bool,
}

/// `urllib.request.build_opener(...)`
struct Opener(Policy);

fn opener(args: &Args) -> Result {
    let is_refusal = |handler: &Val| match handler {
        Val::Object(handler) => {
            let name = handler
                .get("__name__")
                .map_or_default(|name| name.to_text());
            handler.class().ends_with(":NoRedirectHandler") || name == "NoRedirectHandler"
        }
        _ => false,
    };
    let is_refused = args.items.iter().any(is_refusal);
    if args.items.len() > usize::from(is_refused) {
        let text = "Rust knows only the NoRedirectHandler of Hermes";
        return Err(raise("builtins:NotImplementedError", text));
    }
    Ok(Val::object(Opener(Policy {
        is_refused,
        ..Policy::default()
    })))
}

impl Object for Opener {
    fn class(&self) -> &'static str {
        "urllib.request:OpenerDirector"
    }

    fn has(&self, name: &str) -> bool {
        name == "open"
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, args: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if name != "open" {
                return Err(no_field(self.class(), name));
            }
            open(&args, 2, &self.0).await
        })
    }
}

async fn open_with_secret(args: Args, needs_tls: bool) -> Result {
    if given(&args, "opener_factory").is_some_and(|factory| !factory.is_none()) {
        let text = "Rust has no opener_factory";
        return Err(raise("builtins:NotImplementedError", text));
    }
    if needs_tls {
        let url = field(args.need(0, "request")?, "full_url");
        may_have_secret(&url.to_text()).map_err(|why| url_error(why.text().into()))?;
    }
    let policy = Policy {
        is_refused: false,
        has_secret: true,
        needs_tls,
    };
    open(&args, usize::MAX, &policy).await
}

/// Sends a request and follows its redirects. `timeout` is the place of the time limit in the arguments.
async fn open(args: &Args, timeout: usize, policy: &Policy) -> Result {
    let request = args
        .get(0, "url")
        .or_else(|| args.named("request"))
        .or_else(|| args.named("fullurl"));
    let request = request.ok_or_else(|| raise("builtins:TypeError", "missing 'url'"))?;
    let data = args.get(1, "data").filter(|_| timeout == 2);
    let request = match request.as_object::<Request>() {
        Some(request) => request,
        None => Arc::new(Request::new(&Args::new([request.clone()]))?),
    };
    if let Some(data) = data {
        *lock(&request.data) = Some(bytes_of(data)?);
    }
    let limit = args.get(timeout, "timeout").and_then(seconds);
    let mut options = Options::new(LIBRARY);
    options.redirects = 0;
    options.proxies = Proxies::None;
    options.timeouts = Timeouts {
        connect: limit,
        read: limit,
        write: limit,
        ..Timeouts::NONE
    };
    let trust = args.named("context").or_else(|| args.named("ssl_context"));
    if let Some(trust) = trust_of(trust) {
        options.trust = trust;
    }
    Ok(Val::object(fetch(&request, &options, policy).await?))
}

async fn fetch(request: &Request, options: &Options, policy: &Policy) -> Result<Answer> {
    let mut step = Step {
        url: request.url.clone(),
        method: request.method(),
        data: lock(&request.data).clone(),
        headers: lock(&request.headers).clone(),
    };
    let first = step.scope().ok();
    let mut visited: HashMap<String, usize> = HashMap::new();
    loop {
        let reply = step.send(options, policy).await?;
        let status = reply.status();
        if (200..300).contains(&status) {
            return Ok(Answer::new(reply, step.url));
        }
        let place = reply.header("location").or_else(|| reply.header("uri"));
        let is_redirect = matches!(status, 301 | 302 | 303 | 307 | 308) && !policy.is_refused;
        let Some(place) = place.filter(|_| is_redirect) else {
            return Err(step.refused(reply, None));
        };
        step = match step.next(&place, status, policy) {
            Ok(next) => next,
            Err(Stop::Unusable) => return Err(step.refused(reply, None)),
            Err(Stop::Forbidden(url)) => {
                let reason = reply.reason();
                let why = format!("{reason} - Redirection to url '{url}' is not allowed");
                step.url = url;
                return Err(step.refused(reply, Some(why)));
            }
            Err(Stop::Refused(error)) => return Err(error),
        };
        if policy.has_secret && step.scope().ok() != first {
            step.headers
                .retain(|(name, _)| NOT_SECRET.contains(&name.to_lowercase().as_str()));
        }
        let seen = visited.get(&step.url).copied().unwrap_or(0);
        if seen >= MOST_REPEATS || visited.len() >= MOST_REDIRECTS {
            let why = "The HTTP server returned a redirect error that would lead to an infinite loop.\n\
                       The last 30x error message was:\n";
            let why = format!("{why}{}", reply.reason());
            return Err(step.refused(reply, Some(why)));
        }
        visited.insert(step.url.clone(), seen + 1);
    }
}

/// One request on the way to the answer.
struct Step {
    url: String,
    method: String,
    data: Option<Bytes>,
    headers: Vec<(String, String)>,
}

/// Why a redirect ends the request.
enum Stop {
    /// The answer is the error.
    Unusable,
    /// The next address is for something else than the web.
    Forbidden(String),
    Refused(Error),
}

impl Step {
    async fn send(&self, options: &Options, policy: &Policy) -> Result<Reply> {
        let scheme = scheme_of(&self.url).unwrap_or_default();
        if !matches!(scheme.as_str(), "http" | "https") {
            return Err(url_error(format!("unknown url type: {scheme}").into()));
        }
        // Python takes all of it for the name of the server. The two crates would read `http://a\@localhost/` in two ways.
        if Server::of(&self.url)?.netloc().contains(['@', '\\']) {
            return Err(url_error("[Errno -2] Name or service not known".into()));
        }
        let url = Url::parse(&self.url);
        let url =
            url.map_err(|why| raise("builtins:ValueError", &format!("Invalid URL: {why}")))?;
        if self
            .url
            .contains(|letter: char| letter.is_ascii_control() || letter == ' ')
        {
            let path = self.url.split_once("//").map_or("", |(_, rest)| rest);
            let path = path.find('/').map_or("", |start| &path[start..]);
            let text = format!(
                "URL can't contain control characters. {} (found at least {})",
                Val::from(path).repr(),
                Val::from(" ").repr()
            );
            return Err(raise("http.client:InvalidURL", &text));
        }
        let goes_direct = policy.has_secret && scheme == "http" && dials_loopback(&self.url)?;
        let mut options = options.clone();
        if !goes_direct {
            options.proxies = Proxies::as_in(Library::Aiohttp, &url)
                .map_err(|error| url_error(error.to_string().into()))?;
        }
        let client: Client = options.build();
        let method = Method::from_bytes(self.method.as_bytes());
        let method = method.map_err(|_| raise("builtins:ValueError", "the method is no word"))?;
        let mut request = client
            .request(method, &self.url)
            .header("Accept-Encoding", "identity")
            .header("User-Agent", "Python-urllib/3.14");
        if let Some(data) = &self.data {
            let kind = "application/x-www-form-urlencoded";
            request = request.typed(kind, Body::Bytes(data.clone()));
            if data.is_empty() {
                request = request.header("Content-Length", "0");
            }
        }
        for (name, value) in &self.headers {
            request = request.header(name, value);
        }
        let mut reply = request
            .header("Connection", "close")
            .send()
            .await
            .map_err(|error| raised(&error))?;
        reply.leave_packed();
        Ok(reply)
    }

    fn refused(self, reply: Reply, why: Option<String>) -> Error {
        let answer = Answer::new(reply, self.url);
        let reason = why.unwrap_or_else(|| answer.reason.clone());
        http_error(answer, reason)
    }

    /// `HTTPRedirectHandler`
    fn next(&self, place: &str, status: u16, policy: &Policy) -> std::result::Result<Self, Stop> {
        let url = Url::parse(&self.url).and_then(|url| url.join(place));
        let url = url.map_err(|_| Stop::Unusable)?;
        if !matches!(url.scheme(), "http" | "https" | "ftp") {
            return Err(Stop::Forbidden(url.into()));
        }
        let url = String::from(url);
        if policy.needs_tls {
            let is_down = self.url.starts_with("https:") && !url.starts_with("https:");
            let why = may_have_secret(&url)
                .err()
                .map(|why| why.text())
                .or_else(|| {
                    let origin = Origin::of(&url).ok().filter(|_| is_down)?;
                    Some(format!(
                        "{}://{} leaves https://",
                        origin.scheme, origin.host
                    ))
                });
            if let Some(why) = why {
                let why = format!("redirect refused: {why}");
                return Err(Stop::Refused(url_error(why.into())));
            }
        }
        let method = match (self.method.as_str(), status) {
            (method @ ("GET" | "HEAD"), _) => method,
            ("POST", 301..=303) => "GET",
            _ => return Err(Stop::Unusable),
        };
        let is_content = |name: &str| matches!(name, "Content-length" | "Content-type");
        let headers = self.headers.iter().filter(|(name, _)| !is_content(name));
        Ok(Self {
            url,
            method: method.to_owned(),
            data: None,
            headers: headers.cloned().collect(),
        })
    }

    /// The server, and whether the request goes to it without a proxy.
    fn scope(&self) -> Result<(Origin, bool)> {
        let origin = Origin::of(&self.url)?;
        let is_direct = origin.scheme == "http" && dials_loopback(&self.url)?;
        Ok((origin, is_direct))
    }
}

fn proxies_in_environment() -> Val {
    let found = proxy::all_in_environment(&environ::all());
    found.into_iter().collect()
}
