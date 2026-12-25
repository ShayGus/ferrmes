//! Sends requests as `aiohttp` does, and gives its texts to the errors.

use std::{borrow::Cow, error::Error as _, io, iter, str, sync::LazyLock, time::Duration};

use encoding_rs::{Encoding, UTF_8};
use fancy_regex::Regex;
use reqwest::{
    Client, ClientBuilder, Url,
    header::{AUTHORIZATION, CONTENT_TYPE, HeaderValue},
};
use serde_json::Value;

use crate::{
    Proxies,
    python::{self, WORD},
};

#[derive(Clone)]
pub(crate) struct WebClient {
    client: Client,
    proxies: Option<Proxies>,
}

/// The answer to a request.
pub(crate) struct Answer {
    pub(crate) status: u16,
    url: Url,
    content_type: String,
    body: Vec<u8>,
}

impl WebClient {
    /// `timeout` is the time for a whole request with its answer.
    pub(crate) fn new(proxies: Option<Proxies>, timeout: Duration) -> Result<Self, reqwest::Error> {
        let client = through(Client::builder(), proxies.clone()).timeout(timeout);
        #[cfg(test)]
        let client = client.dns_resolver(NoNames);
        Ok(Self {
            client: client.build()?,
            proxies,
        })
    }

    /// Sends a web form. The error is a text for the log.
    pub(crate) async fn post_form(
        &self,
        url: Url,
        authorization: HeaderValue,
        form: &[(&str, &str)],
    ) -> Result<Answer, String> {
        let proxy = match &self.proxies {
            Some(proxies) if !proxies.is_direct(&url) => {
                proxies.log_unsupported();
                proxies.for_url(&url)?
            }
            _ => None,
        };
        let request = self
            .client
            .post(url)
            .header(AUTHORIZATION, authorization)
            .form(form);
        let describe = |error| error_text(&error, proxy.as_ref());
        let response = request.send().await.map_err(describe)?;
        let content_type = response.headers().get(CONTENT_TYPE);
        Ok(Answer {
            status: response.status().as_u16(),
            url: response.url().clone(),
            content_type: content_type.map_or_else(String::new, |value| {
                String::from_utf8_lossy(value.as_bytes()).to_lowercase()
            }),
            body: response.bytes().await.map_err(describe)?.into(),
        })
    }
}

/// Lets a client use these proxies, and no others.
fn through(client: ClientBuilder, proxies: Option<Proxies>) -> ClientBuilder {
    match proxies {
        Some(proxies) if proxies.is_empty() && cfg!(target_os = "macos") => client,
        Some(proxies) => client.no_proxy().proxy(reqwest::Proxy::custom(move |url| {
            proxies.for_url(url).ok()?
        })),
        None => client.no_proxy(),
    }
}

impl Answer {
    /// Reads the JSON of the answer. An empty answer is `null`. The error is a text for the log.
    pub(crate) fn json(&self) -> Result<Value, String> {
        if !is_json(&self.content_type) {
            return Err(format!(
                "{}, message={}, url={}",
                self.status,
                python::str_repr(&format!(
                    "Attempt to decode JSON with unexpected mimetype: {}",
                    self.content_type
                )),
                python::str_repr(self.url.as_str()),
            ));
        }
        let body = self.body.trim_ascii();
        if body.is_empty() {
            return Ok(Value::Null);
        }
        let text = self.text(body)?;
        serde_json::from_str(&text).map_err(|error| error.to_string())
    }

    fn text<'a>(&self, body: &'a [u8]) -> Result<Cow<'a, str>, String> {
        let charset = self.content_type.split(';').skip(1).find_map(|field| {
            let (name, value) = field.split_once('=')?;
            (name.trim() == "charset").then(|| value.trim().trim_matches('"'))
        });
        let encoding = charset.and_then(|name| Encoding::for_label(name.as_bytes()));
        match encoding {
            Some(encoding) if encoding != UTF_8 => Ok(encoding.decode(body).0),
            _ => str::from_utf8(body)
                .map(Into::into)
                .map_err(|error| python::utf8_error(body, error)),
        }
    }
}

/// If `aiohttp` takes this content type for JSON, for example `application/problem+json`.
fn is_json(content_type: &str) -> bool {
    #[expect(
        clippy::expect_used,
        reason = "the pattern never changes, and each answer in a test reads it"
    )]
    static JSON: LazyLock<Regex> = LazyLock::new(|| {
        let name = WORD.trim_end_matches(']');
        Regex::new(&format!(r"^application/(?:{name}.+-]+\+)?json")).expect("the pattern is wrong")
    });
    JSON.is_match(content_type).unwrap_or_default()
}

/// The text of the error in `aiohttp`. The reasons that come from a library have the words of the Rust library.
fn error_text(error: &reqwest::Error, proxy: Option<&Url>) -> String {
    // Python gives no text to a `TimeoutError`.
    if error.is_timeout() {
        return String::new();
    }
    let causes: Vec<_> = iter::successors(error.source(), |cause| (*cause).source()).collect();
    let Some(cause) = causes.last() else {
        return error.to_string();
    };
    let system = causes
        .iter()
        .find_map(|cause| cause.downcast_ref::<io::Error>());
    let reason = match system.and_then(io::Error::raw_os_error) {
        Some(number) => python::os_error_text(number),
        None => cause.to_string(),
    };
    if error.is_connect() {
        let Some(url) = proxy.or(error.url()) else {
            return reason;
        };
        // The text that Rust puts before the reason of the system.
        let reason = reason
            .strip_prefix("failed to lookup address information: ")
            .unwrap_or(&reason);
        return format!(
            "Cannot connect to host {}:{} ssl:default [{reason}]",
            url.host_str().unwrap_or_default(),
            url.port_or_known_default().unwrap_or_default(),
        );
    }
    match system.and_then(io::Error::raw_os_error) {
        Some(number) => format!("[Errno {number}] {reason}"),
        None if reason == "connection closed before message completed" => {
            "Server disconnected".to_owned()
        }
        None => reason,
    }
}

/// No test asks a name server. Some of them have an answer for each name, and then a test talks to a stranger.
#[cfg(test)]
struct NoNames;

#[cfg(test)]
impl reqwest::dns::Resolve for NoNames {
    fn resolve(&self, _name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        // The text of the standard library for a name that does not exist.
        let text = "failed to lookup address information: Name or service not known";
        Box::pin(std::future::ready(Err(io::Error::other(text).into())))
    }
}
