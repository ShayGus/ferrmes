//! Sends requests as `aiohttp` does, and gives its texts to the errors.

mod faults;
mod json_mistake;
mod names;

use std::{borrow::Cow, str, sync::LazyLock, time::Duration};

use encoding_rs::{Encoding, UTF_8};
use fancy_regex::Regex;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use reqwest::{
    Client, ClientBuilder, Url,
    header::{AUTHORIZATION, CONTENT_TYPE, HeaderValue},
    redirect::Policy,
};
use serde_json::Value;
use tokio_util::{sync::CancellationToken, task::TaskTracker};

use self::{faults::Attempt, names::Names};
use crate::{
    Proxies,
    python::{self, WORD},
};

#[derive(Clone)]
pub(crate) struct WebClient {
    client: Client,
    names: Names,
    proxies: Option<Proxies>,
    closed: CancellationToken,
    open: TaskTracker,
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
        let names = Names::default();
        let client = through(Client::builder(), proxies.clone())
            .dns_resolver(names.clone())
            // `aiohttp` stops at the tenth redirect, and it does not say where the request came from.
            .redirect(Policy::limited(9))
            .referer(false)
            .timeout(timeout);
        Ok(Self {
            client: client.build()?,
            names,
            proxies,
            closed: CancellationToken::new(),
            open: TaskTracker::new(),
        })
    }

    pub(crate) async fn close(&self) {
        self.closed.cancel();
        self.open.close();
        self.open.wait().await;
    }

    /// Sends a web form. The error is a text for the log.
    pub(crate) async fn post_form(
        &self,
        url: Url,
        authorization: HeaderValue,
        form: &[(&str, &str)],
    ) -> Result<Answer, String> {
        if self.closed.is_cancelled() {
            return Err("Session is closed".to_owned());
        }
        let answer = self.exchange(url, authorization, form);
        let answer = self
            .closed
            .run_until_cancelled(self.open.track_future(answer))
            .await;
        answer.unwrap_or_else(|| Err("Server disconnected".to_owned()))
    }

    async fn exchange(
        &self,
        url: Url,
        authorization: HeaderValue,
        form: &[(&str, &str)],
    ) -> Result<Answer, String> {
        let mut proxy = None;
        if let Some(proxies) = &self.proxies {
            // `aiohttp` reads the file for the server, and again for the proxy. It refuses to choose between two logins.
            proxies.log_netrc();
            if proxies.has_login(&url) {
                let text = "Cannot combine AUTHORIZATION header with AUTH argument or credentials encoded in URL";
                return Err(text.to_owned());
            }
            if !proxies.is_direct(&url) {
                proxies.log_netrc();
                proxies.log_unsupported();
                proxy = proxies.for_url(&url)?;
            }
        }
        let request = self
            .client
            .post(url.clone())
            .header(AUTHORIZATION, authorization)
            .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(web_form(form));
        let attempt = Attempt {
            url: &url,
            proxy: proxy.as_ref(),
            names: &self.names,
        };
        let mut response = request
            .send()
            .await
            .map_err(|error| attempt.describe(&error))?;
        let content_type = response.headers().get(CONTENT_TYPE);
        let content_type = content_type.map_or_else(String::new, |value| {
            String::from_utf8_lossy(value.as_bytes()).to_lowercase()
        });
        let length = response.content_length();
        let mut body = Vec::new();
        while let Some(part) = response
            .chunk()
            .await
            .map_err(|error| faults::describe_answer(&error, body.len(), length))?
        {
            body.extend(part);
        }
        Ok(Answer {
            status: response.status().as_u16(),
            url: response.url().clone(),
            content_type,
            body,
        })
    }
}

/// `urllib.parse.urlencode`. The standard of the web has other rules for `*` and `~`, and `form_urlencoded` has those.
fn web_form(form: &[(&str, &str)]) -> String {
    const ENCODED: &AsciiSet = &NON_ALPHANUMERIC
        .remove(b'_')
        .remove(b'.')
        .remove(b'-')
        .remove(b'~')
        .remove(b' ');
    let encoded = |text| {
        utf8_percent_encode(text, ENCODED)
            .to_string()
            .replace(' ', "+")
    };
    let fields: Vec<_> = form
        .iter()
        .map(|(name, value)| format!("{}={}", encoded(name), encoded(value)))
        .collect();
    fields.join("&")
}

/// Lets a client use these proxies, and no others.
fn through(client: ClientBuilder, proxies: Option<Proxies>) -> ClientBuilder {
    #[cfg(test)]
    let proxies = Some(proxies.unwrap_or_default());
    match proxies {
        Some(proxies) if proxies.is_empty() && cfg!(all(target_os = "macos", not(test))) => client,
        Some(proxies) => client.no_proxy().proxy(reqwest::Proxy::custom(move |url| {
            let proxy = proxies.for_url(url).ok().flatten();
            #[cfg(test)]
            if let Some(host) = proxy.as_ref().unwrap_or(url).host_str()
                && let Ok(ip) = host.trim_matches(['[', ']']).parse::<std::net::IpAddr>()
            {
                assert!(ip.is_loopback());
            }
            proxy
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
        let body = python::strip_bytes(&self.body);
        if body.is_empty() {
            return Ok(Value::Null);
        }
        let text = self.text(body)?;
        serde_json::from_str(&text)
            .map_err(|error| json_mistake::find(&text).unwrap_or_else(|| error.to_string()))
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
