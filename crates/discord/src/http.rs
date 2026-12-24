//! The web requests to Discord, with its rate limits, the repeats and the errors of `discord.py`.

use crate::error::{Answer, Error, Kind, Refusal, Result};
use crate::net::{Body, Net, Part, Request};
use crate::seconds;
use bytes::Bytes;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, Weak};
use std::time::{Duration, Instant};
use tokio::sync::{oneshot, watch};
use twilight_http_ratelimiting::{Endpoint, Method, Permit, RateLimitHeaders, RateLimiter};

pub const API: &str = "https://discord.com/api/v10";

const TRIES: u32 = 5;
const DAY: i64 = 86_400_000;

/// What `urllib.parse.quote` with nothing safe writes with a percent sign.
const QUOTED: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'_')
    .remove(b'.')
    .remove(b'-')
    .remove(b'~');
const QUOTED_REASON: &AsciiSet = &QUOTED.remove(b'/').remove(b' ');

/// One address of Discord. The limits belong to its method and path, and to the ids of the channel,
/// the server or the webhook in it.
#[derive(Debug, Clone)]
pub struct Route {
    method: &'static str,
    path: &'static str,
    /// The path with its values.
    address: String,
    /// The path with the values that have limits of their own.
    limited: String,
    webhook: (String, String),
}

impl Route {
    pub fn new(method: &'static str, path: &'static str, values: &[(&str, &str)]) -> Self {
        let mut address = path.to_owned();
        for (name, value) in values {
            address = address.replace(
                &format!("{{{name}}}"),
                &utf8_percent_encode(value, QUOTED).to_string(),
            );
        }
        let value = |name| {
            values
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| *value)
        };
        let mut limited = path.trim_start_matches('/').to_owned();
        for name in ["channel_id", "guild_id"] {
            if let Some(value) = value(name) {
                limited = limited.replace(&format!("{{{name}}}"), value);
            }
        }
        let webhook = |name| value(name).unwrap_or_default().to_owned();
        Self {
            method,
            path,
            address,
            limited,
            webhook: (webhook("webhook_id"), webhook("webhook_token")),
        }
    }

    /// All messages of a channel share the limits, so their numbers stay out.
    fn endpoint(&self) -> Endpoint {
        Endpoint {
            method: match self.method {
                "DELETE" => Method::Delete,
                "PATCH" => Method::Patch,
                "POST" => Method::Post,
                "PUT" => Method::Put,
                _ => Method::Get,
            },
            path: self.limited.clone(),
        }
    }
}

/// A file to send.
#[derive(Debug, Clone)]
pub struct File {
    pub name: String,
    pub data: Bytes,
    pub description: Option<String>,
}

impl File {
    pub fn new(name: impl Into<String>, data: impl Into<Bytes>) -> Self {
        Self {
            name: name.into(),
            data: data.into(),
            description: None,
        }
    }

    pub async fn open(path: &Path, name: Option<&str>) -> std::io::Result<Self> {
        let data = tokio::fs::read(path).await?;
        let own = || {
            path.file_name()
                .map_or_default(|name| name.to_string_lossy().into_owned())
        };
        Ok(Self::new(name.map_or_else(own, str::to_owned), data))
    }

    /// The entry in `attachments` of a message.
    pub fn to_json(&self, index: usize) -> Value {
        // A name with several `SPOILER_` in front keeps one.
        let mut name = self.name.as_str();
        while let Some(rest) = name.strip_prefix("SPOILER_") {
            name = rest;
        }
        let spoiler = if name == self.name { "" } else { "SPOILER_" };
        let mut entry = json!({"id": index, "filename": format!("{spoiler}{name}")});
        if let Some(description) = &self.description {
            entry["description"] = json!(description);
        }
        entry
    }
}

/// The body for `payload` with these files.
pub fn with_files(payload: Value, files: &[File]) -> Body {
    if files.is_empty() {
        return Body::Json(payload);
    }
    let json = Part {
        name: "payload_json".to_owned(),
        file_name: None,
        content_type: None,
        data: payload.to_string().into(),
    };
    let files = files.iter().enumerate().map(|(index, file)| Part {
        name: format!("files[{index}]"),
        file_name: file.to_json(index)["filename"].as_str().map(str::to_owned),
        content_type: Some("application/octet-stream".to_owned()),
        data: file.data.clone(),
    });
    Body::Form(std::iter::once(json).chain(files).collect())
}

/// Where Discord is, and how to get there.
#[derive(Debug, Clone)]
pub struct Options {
    pub api: String,
    pub proxy: Option<String>,
    /// A wait for a rate limit that is longer than this many seconds is an error.
    pub longest_wait: Option<f64>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            api: API.to_owned(),
            proxy: None,
            longest_wait: None,
        }
    }
}

/// A webhook gets one request after the other. This is its lock, by its id and its token.
type Webhooks = HashMap<(String, String), Weak<tokio::sync::Mutex<()>>>;

pub struct Http {
    net: Net,
    api: String,
    token: Mutex<Option<String>>,
    /// The first request makes it, because it has a task of its own.
    limits: OnceLock<RateLimiter>,
    longest_wait: Mutex<Option<f64>>,
    /// Whether Discord takes requests at all now.
    open: watch::Sender<bool>,
    webhooks: Mutex<Webhooks>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What to do after an answer that is no success.
enum Next {
    Repeat,
    End(Error),
}

fn refusal(answer: &Answer) -> Error {
    let kind = match answer.status {
        403 => Kind::Forbidden,
        404 => Kind::NotFound,
        500.. => Kind::Server,
        _ => Kind::Http,
    };
    Error::refused(kind, answer)
}

/// The error after the last try: a missing right or place is no own class there.
fn last_refusal(answer: &Answer) -> Error {
    Error::refused(
        if answer.status >= 500 {
            Kind::Server
        } else {
            Kind::Http
        },
        answer,
    )
}

/// What the headers of an answer say about the limit of the request.
fn limit_in(answer: &Answer) -> Option<RateLimitHeaders> {
    let number = |name| answer.header(name)?.parse().ok();
    let after: f64 = answer.header("X-Ratelimit-Reset-After")?.parse().ok()?;
    Some(RateLimitHeaders {
        bucket: answer.header("X-Ratelimit-Bucket")?.into(),
        limit: number("X-Ratelimit-Limit")?,
        remaining: number("X-Ratelimit-Remaining")?,
        reset_at: Instant::now() + seconds(after),
    })
}

fn pause(tries: u32) -> Duration {
    Duration::from_secs(u64::from(1 + tries * 2))
}

/// `discord.py` repeats a request after a reset connection on macOS and Windows only: it knows the
/// numbers of this error for these two.
fn is_reset(error: &Error) -> bool {
    cfg!(any(target_os = "macos", windows))
        && matches!(error.kind, Kind::Web(_))
        && error.message.contains("reset")
}

impl Http {
    pub fn new(options: &Options) -> Result<Self> {
        Ok(Self {
            net: Net::new(options.proxy.as_deref())?,
            api: options.api.clone(),
            token: Mutex::default(),
            limits: OnceLock::new(),
            longest_wait: Mutex::new(options.longest_wait),
            open: watch::channel(true).0,
            webhooks: Mutex::default(),
        })
    }

    pub fn net(&self) -> &Net {
        &self.net
    }

    /// `HTTPClient.max_ratelimit_timeout`.
    pub fn longest_wait(&self) -> Option<f64> {
        *lock(&self.longest_wait)
    }

    pub fn set_longest_wait(&self, longest: Option<f64>) {
        *lock(&self.longest_wait) = longest;
    }

    /// Asks Discord who the bot with this token is. From then on, requests have the token.
    pub async fn login(&self, token: &str) -> Result<Value> {
        let before = lock(&self.token).replace(token.to_owned());
        let me = self.get("/users/@me", &[]).await;
        if let Err(error) = &me
            && error.is_http()
        {
            *lock(&self.token) = before;
            if error.status() == Some(401) {
                return Err(Error::new(
                    Kind::LoginFailure,
                    "Improper token has been passed.",
                ));
            }
        }
        me
    }

    pub fn token(&self) -> Option<String> {
        lock(&self.token).clone()
    }

    pub async fn get(&self, path: &'static str, values: &[(&str, &str)]) -> Result<Value> {
        self.request(&Route::new("GET", path, values), &Body::Empty, "", None)
            .await
    }

    /// Waits until Discord takes another request of this kind.
    async fn permit(&self, route: &Route) -> Result<Permit> {
        let limits = self.limits.get_or_init(RateLimiter::default);
        let longest = self.longest_wait().filter(|longest| *longest != 0.0);
        let Some(longest) = longest else {
            return Ok(limits.acquire(route.endpoint()).await);
        };
        let (tell, mut too_long) = oneshot::channel();
        let permit = limits.acquire_if(route.endpoint(), move |bucket| {
            let wait = bucket
                .filter(|bucket| bucket.remaining == 0)
                .map_or(Duration::ZERO, |bucket| {
                    bucket.reset_at.saturating_duration_since(Instant::now())
                })
                .as_secs_f64();
            // Nobody listens any more when the request ended.
            wait <= longest || tell.send(wait).is_err()
        });
        permit
            .await
            .ok_or_else(|| Error::rate_limited(too_long.try_recv().unwrap_or(longest)))
    }

    /// Sends a request of the bot. `query` starts with a question mark, or it is empty.
    pub async fn request(
        &self,
        route: &Route,
        body: &Body,
        query: &str,
        reason: Option<&str>,
    ) -> Result<Value> {
        let mut headers = Vec::new();
        if let Some(token) = self.token() {
            headers.push(("Authorization", format!("Bot {token}")));
        }
        if let Some(reason) = reason.filter(|reason| !reason.is_empty()) {
            headers.push((
                "X-Audit-Log-Reason",
                utf8_percent_encode(reason, QUOTED_REASON).to_string(),
            ));
        }
        let url = format!("{}{}{query}", self.api, route.address);
        // The sender lives as long as this client, so the wait cannot fail.
        drop(self.open.subscribe().wait_for(|open| *open).await);
        let permit = self.permit(route).await?;
        let mut limit = None;
        let done = self
            .try_to_send(route, &url, &headers, body, &mut limit)
            .await;
        permit.complete(limit);
        done
    }

    /// Sends a request up to five times. `limit` gets what the last answer says about the limit.
    async fn try_to_send(
        &self,
        route: &Route,
        url: &str,
        headers: &[(&'static str, String)],
        body: &Body,
        limit: &mut Option<RateLimitHeaders>,
    ) -> Result<Value> {
        let mut last = None;
        for tries in 0..TRIES {
            let request = Request {
                method: route.method,
                url,
                headers: headers.to_vec(),
                body,
            };
            let answer = match self.net.send(&request).await {
                Ok(answer) => answer,
                Err(error) if tries < TRIES - 1 && is_reset(&error) => {
                    tokio::time::sleep(pause(tries)).await;
                    continue;
                }
                Err(error) => return Err(error),
            };
            tracing::debug!(
                "{} {} has returned {}",
                route.method,
                route.path,
                answer.status
            );
            if answer.status != 429 {
                *limit = limit_in(&answer).or_else(|| limit.take());
            }
            if (200..300).contains(&answer.status) {
                return Ok(answer.body);
            }
            if let Next::End(error) = self.after_refusal(route, &answer, tries).await {
                return Err(error);
            }
            last = Some(answer);
        }
        Err(last.as_ref().map_or_else(
            || Error::new(Kind::Connection, "Server disconnected"),
            last_refusal,
        ))
    }

    async fn after_refusal(&self, route: &Route, answer: &Answer, tries: u32) -> Next {
        if answer.status == 429 {
            let wait = answer.body.get("retry_after").and_then(Value::as_f64);
            // Without this header the answer is from the protection in front of Discord.
            let (Some(_), Some(wait)) = (answer.header("Via").filter(|via| !via.is_empty()), wait)
            else {
                return Next::End(Error::refused(Kind::Http, answer));
            };
            let (method, path) = (route.method, route.path);
            if self
                .longest_wait()
                .is_some_and(|longest| longest != 0.0 && wait > longest)
            {
                tracing::warn!(
                    "We are being rate limited. {method} {path} responded with 429. Timeout of {wait:.2} was too long, erroring instead."
                );
                return Next::End(Error::rate_limited(wait));
            }
            tracing::warn!(
                "We are being rate limited. {method} {path} responded with 429. Retrying in {wait:.2} seconds."
            );
            let all = answer
                .body
                .get("global")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            if all {
                tracing::warn!("Global rate limit has been hit. Retrying in {wait:.2} seconds.");
                self.open.send_replace(false);
            }
            tokio::time::sleep(seconds(wait)).await;
            if all {
                self.open.send_replace(true);
            }
            return Next::Repeat;
        }
        if matches!(answer.status, 500 | 502 | 504 | 524) {
            tokio::time::sleep(pause(tries)).await;
            return Next::Repeat;
        }
        Next::End(refusal(answer))
    }

    /// Sends a request that has its right in the address: an answer to a button, a command or a form.
    pub async fn webhook(&self, route: &Route, body: &Body, query: &str) -> Result<Value> {
        let lock = {
            let mut all = lock(&self.webhooks);
            all.retain(|_, lock| lock.strong_count() > 0);
            let known = all.get(&route.webhook).and_then(Weak::upgrade);
            known.unwrap_or_else(|| {
                let lock = Arc::default();
                all.insert(route.webhook.clone(), Arc::downgrade(&lock));
                lock
            })
        };
        let turn = lock.lock_owned().await;
        let url = format!("{}{}{query}", self.api, route.address);
        let (mut last, mut delay) = (None, None);
        for tries in 0..TRIES {
            let answer = match self
                .net
                .send(&Request {
                    method: route.method,
                    url: &url,
                    headers: Vec::new(),
                    body,
                })
                .await
            {
                Ok(answer) => answer,
                Err(error) if tries < TRIES - 1 && is_reset(&error) => {
                    tokio::time::sleep(pause(tries)).await;
                    continue;
                }
                Err(error) => {
                    last = Some(Err(error));
                    break;
                }
            };
            tracing::debug!(
                "{} {} has returned {}",
                route.method,
                route.path,
                answer.status
            );
            if answer.header("X-Ratelimit-Remaining") == Some("0") && answer.status != 429 {
                delay = answer
                    .header("X-Ratelimit-Reset-After")
                    .and_then(|after| after.parse::<f64>().ok());
            }
            if (200..300).contains(&answer.status) {
                last = Some(Ok(answer.body));
                break;
            }
            let wait = answer.body.get("retry_after").and_then(Value::as_f64);
            let pause = match (answer.status, wait) {
                (429, Some(wait)) if answer.header("Via").is_some_and(|via| !via.is_empty()) => {
                    tracing::warn!(
                        "Webhook ID {} is rate limited. Retrying in {wait:.2} seconds.",
                        route.webhook.0
                    );
                    seconds(wait)
                }
                (500.., _) => pause(tries),
                _ => {
                    last = Some(Err(refusal(&answer)));
                    break;
                }
            };
            last = Some(Err(last_refusal(&answer)));
            tokio::time::sleep(pause).await;
        }
        if let Some(delay) = delay {
            tokio::time::sleep(seconds(delay)).await;
        }
        drop(turn);
        last.unwrap_or_else(|| Err(Error::new(Kind::Connection, "Server disconnected")))
    }

    /// The content of a file that somebody sent.
    pub async fn load(&self, url: &str) -> Result<Bytes> {
        let (answer, content) = self.net.load(url).await?;
        let (kind, text) = match answer.status {
            200 => return Ok(content),
            404 => (Kind::NotFound, "asset not found"),
            403 => (Kind::Forbidden, "cannot retrieve asset"),
            _ => (Kind::Http, "failed to get asset"),
        };
        Err(Error::refused(
            kind,
            &Answer {
                body: text.into(),
                ..answer
            },
        ))
    }

    /// Deleting has other limits for a message of the last 10 seconds and for one of two weeks ago.
    pub async fn delete_message(
        &self,
        channel: &str,
        message: &str,
        reason: Option<&str>,
    ) -> Result<Value> {
        let values = [("channel_id", channel), ("message_id", message)];
        let mut route = Route::new(
            "DELETE",
            "/channels/{channel_id}/messages/{message_id}",
            &values,
        );
        let sent = message.parse().map_or(0, crate::snowflake_millis);
        route.limited += match chrono::Utc::now().timestamp_millis() - sent {
            ..=10_000 => ":sub-10-seconds",
            age if age >= 14 * DAY => ":older-than-two-weeks",
            _ => "",
        };
        self.request(&route, &Body::Empty, "", reason).await
    }
}

/// `?limit=100&before=5`, or nothing without a value.
pub fn query(values: &[(&str, Option<String>)]) -> String {
    let mut query = String::new();
    for (name, value) in values {
        if let Some(value) = value {
            let sign = if query.is_empty() { '?' } else { '&' };
            query.push(sign);
            query.push_str(name);
            query.push('=');
            query.extend(utf8_percent_encode(value, QUOTED));
        }
    }
    query
}

impl Refusal {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{Reply, Server};

    fn http(server: &Server) -> Http {
        Http::new(&Options {
            api: server.address.clone(),
            ..Options::default()
        })
        .unwrap()
    }

    const MESSAGES: &str = "/channels/{channel_id}/messages";

    fn message_route() -> Route {
        Route::new("POST", MESSAGES, &[("channel_id", "7")])
    }

    #[tokio::test]
    async fn the_token_is_in_each_request_after_the_login() {
        let server =
            Server::start(|_, _| Reply::json(200, &json!({"id": "1", "username": "bot"}))).await;
        let http = http(&server);
        assert_eq!(http.login("secret").await.unwrap()["username"], "bot");
        http.get("/users/@me", &[]).await.unwrap();
        for seen in server.seen() {
            assert_eq!(
                (seen.line.as_str(), seen.header("authorization")),
                ("GET /users/@me", Some("Bot secret"))
            );
        }
    }

    #[tokio::test]
    async fn a_wrong_token_has_its_own_error() {
        let server = Server::start(|_, _| {
            Reply::json(401, &json!({"message": "401: Unauthorized", "code": 0}))
        })
        .await;
        let http = http(&server);
        let error = http.login("wrong").await.unwrap_err();
        assert_eq!(
            (error.kind, error.to_string().as_str()),
            (Kind::LoginFailure, "Improper token has been passed.")
        );
        assert_eq!(http.token(), None);
    }

    #[tokio::test]
    async fn values_in_the_address_are_quoted() {
        let server = Server::start(|_, _| Reply::empty(204)).await;
        let values = [("channel_id", "7"), ("message_id", "8"), ("emoji", "👀/a")];
        let route = Route::new(
            "PUT",
            "/channels/{channel_id}/messages/{message_id}/reactions/{emoji}/@me",
            &values,
        );
        let answer = http(&server)
            .request(&route, &Body::Empty, "", Some("it is ä/b"))
            .await
            .unwrap();
        assert_eq!(answer, "");
        let seen = server.seen();
        assert_eq!(
            seen[0].line,
            "PUT /channels/7/messages/8/reactions/%F0%9F%91%80%2Fa/@me"
        );
        assert_eq!(seen[0].header("x-audit-log-reason"), Some("it is %C3%A4/b"));
    }

    #[tokio::test]
    async fn a_rate_limit_is_waited_for() {
        let server = Server::start(|_, number| match number {
            0 => Reply::json(
                429,
                &json!({"message": "slow", "retry_after": 0.2, "global": true}),
            )
            .header("Via", "1.1 x"),
            _ => Reply::json(200, &json!({"id": "9"})),
        })
        .await;
        let (http, start) = (http(&server), Instant::now());
        let body = Body::Json(json!({"content": "hi"}));
        assert_eq!(
            http.request(&message_route(), &body, "", None)
                .await
                .unwrap()["id"],
            "9"
        );
        assert!(start.elapsed() >= Duration::from_millis(200));
        assert_eq!(server.seen()[1].body, br#"{"content":"hi"}"#);
    }

    #[tokio::test]
    async fn a_long_rate_limit_is_an_error_when_a_longest_wait_is_set() {
        let answer = json!({"message": "slow", "retry_after": 45.0});
        let server =
            Server::start(move |_, _| Reply::json(429, &answer).header("Via", "1.1 x")).await;
        let http = http(&server);
        http.set_longest_wait(Some(30.0));
        let error = http
            .request(&message_route(), &Body::Empty, "", None)
            .await
            .unwrap_err();
        assert_eq!(
            (error.kind, error.retry_after),
            (Kind::RateLimited, Some(45.0))
        );
    }

    #[tokio::test]
    async fn a_429_that_is_not_from_discord_is_an_error() {
        let server = Server::start(|_, _| Reply::text(429, "blocked")).await;
        let error = http(&server)
            .request(&message_route(), &Body::Empty, "", None)
            .await
            .unwrap_err();
        assert_eq!(
            error.to_string(),
            "429 Too Many Requests (error code: 0): blocked"
        );
    }

    #[tokio::test]
    async fn a_full_limit_holds_the_next_request_of_its_kind() {
        let server = Server::start(|_, _| {
            let reply = Reply::json(200, &json!({})).header("X-Ratelimit-Bucket", "abc");
            reply
                .header("X-Ratelimit-Limit", "1")
                .header("X-Ratelimit-Remaining", "0")
                .header("X-Ratelimit-Reset-After", "0.3")
        })
        .await;
        let (http, start) = (http(&server), Instant::now());
        let edit = |message| {
            let values = [("channel_id", "7"), ("message_id", message)];
            Route::new(
                "PATCH",
                "/channels/{channel_id}/messages/{message_id}",
                &values,
            )
        };
        let send = async |message| http.request(&edit(message), &Body::Empty, "", None).await;
        send("1").await.unwrap();
        // A sync of the commands takes an error and no long wait.
        http.set_longest_wait(Some(0.1));
        let error = send("2").await.unwrap_err();
        assert_eq!(error.kind, Kind::RateLimited);
        http.set_longest_wait(None);
        assert!(start.elapsed() < Duration::from_millis(300));
        send("2").await.unwrap();
        assert!(start.elapsed() >= Duration::from_millis(300));
    }

    #[tokio::test]
    async fn errors_have_the_class_of_their_status() {
        let server = Server::start(|line, _| {
            let status = line
                .rsplit('/')
                .next()
                .and_then(|status| status.parse().ok())
                .unwrap();
            Reply::json(status, &json!({"message": "no", "code": 5}))
        })
        .await;
        let http = http(&server);
        for (status, kind) in [
            ("403", Kind::Forbidden),
            ("404", Kind::NotFound),
            ("503", Kind::Server),
            ("400", Kind::Http),
        ] {
            let error = http
                .get("/channels/{channel_id}", &[("channel_id", status)])
                .await
                .unwrap_err();
            assert_eq!((error.kind, error.status()), (kind, status.parse().ok()));
        }
    }

    #[tokio::test]
    async fn a_fault_of_the_server_is_repeated() {
        let server =
            Server::start(|_, number| Reply::text(if number == 0 { 502 } else { 200 }, "x")).await;
        let start = Instant::now();
        assert_eq!(http(&server).get("/gateway", &[]).await.unwrap(), "x");
        assert!(start.elapsed() >= Duration::from_secs(1));
    }

    #[tokio::test]
    async fn files_go_in_a_form() {
        let server = Server::start(|_, _| Reply::json(200, &json!({}))).await;
        let file = File {
            description: Some("a cat".to_owned()),
            ..File::new("SPOILER_SPOILER_ä.png", "PNG")
        };
        assert_eq!(
            file.to_json(0),
            json!({"id": 0, "filename": "SPOILER_ä.png", "description": "a cat"})
        );
        let body = with_files(json!({"content": "x"}), &[file]);
        http(&server)
            .request(&message_route(), &body, "", None)
            .await
            .unwrap();
        let seen = server.seen();
        let kind = seen[0].header("content-type").unwrap();
        let boundary = kind.strip_prefix("multipart/form-data; boundary=").unwrap();
        let expected = format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"payload_json\"\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n\
             {{\"content\":\"x\"}}\r\n--{boundary}\r\n\
             Content-Disposition: form-data; name=\"files[0]\"; filename=\"SPOILER_ä.png\"\r\n\
             Content-Type: application/octet-stream\r\n\r\nPNG\r\n--{boundary}--\r\n"
        );
        assert_eq!(String::from_utf8_lossy(&seen[0].body), expected);
    }

    #[tokio::test]
    async fn a_webhook_needs_no_token() {
        let server = Server::start(|_, _| Reply::empty(204)).await;
        let http = http(&server);
        *lock(&http.token) = Some("secret".to_owned());
        let values = [("webhook_id", "5"), ("webhook_token", "tok")];
        let route = Route::new(
            "POST",
            "/interactions/{webhook_id}/{webhook_token}/callback",
            &values,
        );
        http.webhook(&route, &Body::Json(json!({"type": 5})), "?with_response=1")
            .await
            .unwrap();
        let seen = server.seen();
        assert_eq!(
            (seen[0].line.as_str(), seen[0].header("authorization")),
            ("POST /interactions/5/tok/callback?with_response=1", None)
        );
    }

    #[tokio::test]
    async fn a_file_that_is_gone_has_the_text_of_discord_py() {
        let server = Server::start(|_, _| Reply::text(404, "x")).await;
        let error = http(&server)
            .load(&format!("{}/a.png", server.address))
            .await
            .unwrap_err();
        assert_eq!(
            error.to_string(),
            "404 Not Found (error code: 0): asset not found"
        );
    }

    #[test]
    fn a_query_has_only_the_values_that_are_set() {
        assert_eq!(
            query(&[
                ("limit", Some("5".to_owned())),
                ("before", None),
                ("after", Some("a b".to_owned()))
            ]),
            "?limit=5&after=a%20b"
        );
        assert_eq!(query(&[("before", None)]), "");
    }
}
