//! Sends requests as `aiohttp` does, and gives its texts to the errors.

pub(crate) mod charset;
pub(crate) mod faults;
pub(crate) mod json;
pub(crate) mod names;
mod packing;

use std::{
    sync::{Arc, LazyLock, Mutex, PoisonError},
    time::Duration,
};

use fancy_regex::Regex;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use reqwest::{
    Client, ClientBuilder, Url,
    header::{
        ACCEPT, ACCEPT_ENCODING, AUTHORIZATION, CONTENT_ENCODING, CONTENT_TYPE, HeaderMap,
        HeaderValue,
    },
    redirect::Policy,
};
use serde_json::Value;
use tokio_util::{sync::CancellationToken, task::TaskTracker};

use self::{faults::Attempt, names::Names};
use crate::{
    Proxies,
    netrc::Logins,
    python::{self, WORD},
};

#[derive(Clone)]
pub(crate) struct WebClient {
    client: Client,
    names: Names,
    /// Without them, the environment does not count.
    proxies: Option<Proxies>,
    /// The logins for the proxies, as the newest request found them.
    logins: Arc<Mutex<Logins>>,
    closed: CancellationToken,
    /// The requests that have no answer yet.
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
        let (names, logins) = (Names::default(), Arc::default());
        let used = proxies.clone().unwrap_or_default();
        let client = through(Client::builder(), used, Arc::clone(&logins))
            .dns_resolver(names.clone())
            .user_agent(python::PROGRAM)
            .default_headers(usual_headers())
            // `aiohttp` stops at the tenth redirect, and it does not say where the request came from.
            .redirect(Policy::limited(9))
            .referer(false)
            .timeout(timeout);
        Ok(Self {
            client: client.build()?,
            names,
            proxies,
            logins,
            closed: CancellationToken::new(),
            open: TaskTracker::new(),
        })
    }

    /// Stops the requests of this client and of its clones, and waits for their end. New ones fail too.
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
            let logins = proxies.logins().await;
            logins.log_mistake();
            if url.host_str().and_then(|host| logins.of(host)).is_some() {
                let text = "Cannot combine AUTHORIZATION header with AUTH argument or credentials encoded in URL";
                return Err(text.to_owned());
            }
            if !proxies.is_direct(&url) {
                logins.log_mistake();
                proxies.log_unsupported();
                proxy = proxies.for_url(&url, &logins)?;
            }
            *self.logins.lock().unwrap_or_else(PoisonError::into_inner) = logins;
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
        let end = loop {
            match response.chunk().await {
                Ok(Some(part)) => body.extend(part),
                Ok(None) => break Ok(()),
                Err(error) => break Err(faults::describe_answer(&error, body.len(), length)),
            }
        };
        let encoding = response.headers().get(CONTENT_ENCODING);
        // `aiohttp` unpacks each part when it comes, so it sees a mistake there before the connection ends.
        let unpacked = packing::unpack(body, encoding).await?;
        end?;
        Ok(Answer {
            status: response.status().as_u16(),
            url: response.url().clone(),
            content_type,
            body: unpacked.at_end(response.url())?,
        })
    }
}

/// `urllib.parse.urlencode`. The standard of the web has other rules for `*` and `~`, and `form_urlencoded` has those.
pub(crate) fn web_form(form: &[(&str, &str)]) -> String {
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

/// The headers that `aiohttp` adds to each request.
fn usual_headers() -> HeaderMap {
    let encodings = HeaderValue::from_static("gzip, deflate, br, zstd");
    let all = HeaderValue::from_static("*/*");
    HeaderMap::from_iter([(ACCEPT, all), (ACCEPT_ENCODING, encodings)])
}

/// Lets a client use these proxies, and no others.
fn through(client: ClientBuilder, proxies: Proxies, logins: Arc<Mutex<Logins>>) -> ClientBuilder {
    if proxies.is_empty() && cfg!(all(target_os = "macos", not(test))) {
        return client;
    }
    let proxy = reqwest::Proxy::custom(move |url| {
        let logins = logins.lock().unwrap_or_else(PoisonError::into_inner);
        let proxy = proxies.for_url(url, &logins).ok()?;
        #[cfg(test)]
        assert_on_this_computer(proxy.as_ref().unwrap_or(url));
        proxy
    });
    client.proxy(proxy.headers(usual_headers()))
}

/// No test may send something to another computer. A name has its own guard, in `names`.
#[cfg(test)]
fn assert_on_this_computer(url: &Url) {
    let host = url.host_str().unwrap_or_default().trim_matches(['[', ']']);
    let address = host.parse::<std::net::IpAddr>();
    assert!(address.is_err() || address.is_ok_and(|address| address.is_loopback()));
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
        let text = charset::decode(body, self.charset().unwrap_or("utf-8"))?;
        json::parse(&text)
    }

    fn charset(&self) -> Option<&str> {
        self.content_type.split(';').skip(1).find_map(|field| {
            let (name, value) = field.split_once('=')?;
            (name.trim() == "charset").then(|| value.trim().trim_matches('"'))
        })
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
