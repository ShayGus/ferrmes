//! What each request passes first: the key of the client, the web pages that may ask, and the size of the body.

use serde_json::{Map, Value, json};

use super::reply::refused;
use crate::gateway::{
    profiles::{
        headers::{HeaderText, Headers},
        http::{Halt, Made, Reply, ask, finish, or_python, tell},
        secrets::secrets_match,
    },
    python::{integer, repr, str_of, strip},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Plain, Truth, Tuple, members},
    },
};

const HEADERS: &str = ".request.headers";
const METHOD: &str = ".request.method";
const PROFILE: &str = ":_api_request_profile.get()";
const OWN_KEY: &str = "_api_key";
const PAGES: &str = "_cors_origins";
/// The size of the largest body.
const LARGEST: &str = ":MAX_REQUEST_BYTES";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._expected_api_key",
        &[PROFILE, OWN_KEY],
        |call| Box::pin(async move { finish(expected_key(&call).await) }),
    ),
    Rule::plain(
        "gateway.platforms.api_server:APIServerAdapter._auth_failed_response",
        &[],
        |_| {
            let error = json!({
                "message": "Invalid gateway API key (API_SERVER_KEY)", "type": "gateway_auth_error",
                "code": "gateway_auth_failed",
            });
            Some(Reply::error(401, error).into())
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._check_auth",
        &[PROFILE, HEADERS],
        |call| Box::pin(async move { finish(check_key(&call).await) }),
    ),
    Rule::plain(
        "gateway.platforms.api_server:APIServerAdapter._parse_cors_origins",
        &[],
        |call| {
            let Plain(value) = call.get("value")?;
            Answer::of(&Tuple {
                items: pages(&value),
            })
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server:APIServerAdapter._origin_allowed",
        &[PAGES],
        |call| {
            let page: HeaderText = call.get("origin")?;
            Some((page.bytes().is_empty() || Pages::of(&call.need(PAGES)?).allow(&page)).into())
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server:APIServerAdapter._cors_headers_for_origin",
        &[PAGES],
        |call| {
            let page: HeaderText = call.get("origin")?;
            Some(Pages::of(&call.need(PAGES)?).headers(&page)?.into())
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server:APIServerAdapter._sse_headers",
        &[HEADERS, PAGES],
        |call| {
            let headers: Headers = call.need(HEADERS)?;
            let mut result = object(json!({
                "Content-Type": "text/event-stream", "Cache-Control": "no-cache", "X-Accel-Buffering": "no",
            }));
            if let Some(page) = headers.get("Origin") {
                let pages = Pages::of(&call.need(PAGES)?).headers(page)?;
                result.extend(pages.unwrap_or_default());
            }
            result.extend(call.get::<Option<Map<_, _>>>("extra")?.unwrap_or_default());
            Some(result.into())
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server:cors_middleware",
        &[HEADERS, METHOD],
        |call| Box::pin(async move { finish(check_page(&call).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server:body_limit_middleware",
        &[HEADERS, METHOD, LARGEST],
        |call| Box::pin(async move { finish(check_size(&call).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server:security_headers_middleware",
        &[],
        |call| Box::pin(async move { Some(Answer::result(with_safe_headers(&call).await)) }),
    ),
    Rule::plain(
        "gateway.platforms.api_server:APIServerAdapter._clean_log_value",
        &[],
        |call| {
            let value: Value = call.get("value")?;
            let longest: usize = call.get("max_len")?;
            let text = match &value {
                Value::Null => String::new(),
                Value::Array(_) | Value::Object(_) => return None,
                value => str_of(value),
            };
            Some(one_line(&text, longest).into())
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._request_audit_context",
        &[HEADERS, METHOD, ".request.remote", ".request.path_qs"],
        |call| Box::pin(async move { sender(&call).await.map(Into::into) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._request_audit_log_suffix",
        &[],
        |call| {
            Box::pin(async move {
                let sender: Map<String, Value> = match about(&call).await {
                    Ok(sender) => sender,
                    Err(error) => return Some(Answer::raises(error)),
                };
                let fields = sender.iter().filter(|(_, value)| *value != "");
                let fields: Vec<_> = fields
                    .map(|(name, value)| format!("{name}={}", repr(value)))
                    .collect();
                Some(if fields.is_empty() {
                    "source='unknown'".into()
                } else {
                    fields.join(" ").into()
                })
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._cron_origin_from_request",
        &[],
        |call| {
            Box::pin(async move {
                let sender = match about(&call).await {
                    Ok(sender) => sender,
                    Err(error) => return Some(Answer::raises(error)),
                };
                let mut origin = object(json!({"platform": "api_server", "chat_id": "api"}));
                for (name, key) in [
                    ("remote", "source_ip"),
                    ("peer_ip", "peer_ip"),
                    ("forwarded_for", "forwarded_for"),
                    ("real_ip", "real_ip"),
                    ("user_agent", "user_agent"),
                    ("peer_principal", "peer_principal"),
                ] {
                    if let Some(value) = sender.get(name).filter(|value| *value != "") {
                        origin.insert(key.to_owned(), value.clone());
                    }
                }
                Some(origin.into())
            })
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server:APIServerAdapter._normalize_callback_platform",
        &[],
        |call| {
            let name: Option<String> = call.get("value")?;
            let name = strip(&name.unwrap_or_default())
                .to_lowercase()
                .replace('-', "_");
            let is_right = |letter: char| {
                letter.is_ascii_lowercase() || letter.is_ascii_digit() || letter == '_'
            };
            Some(
                if name.chars().all(is_right) {
                    name
                } else {
                    String::new()
                }
                .into(),
            )
        },
    ),
];

fn object(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(fields) => fields,
        _ => Map::new(),
    }
}

/// The key of the profile in the address. A profile without a good key of its own has no key, and never the key of
/// the first profile.
async fn expected_key(call: &Call) -> Result<Value, Halt> {
    let Some(profile) = profile(call)? else {
        return or_python(call.need(OWN_KEY));
    };
    let key = async {
        let read = "agent.secret_scope:get_secret";
        let key: Value = ask(call, read, json!(["API_SERVER_KEY", ""])).await?;
        let is_usable = Object::name("hermes_cli.auth:has_usable_secret");
        let Truth(is_usable) = call
            .python(&is_usable, "", json!([key]), json!({"min_length": 16}))
            .await?;
        Ok::<_, HermesError>(if is_usable { key } else { "".into() })
    };
    Ok(key.await.unwrap_or_else(|error| {
        // Neither the key nor the text of the error may be in the log.
        tracing::warn!(
            "Failed to resolve a usable profile-scoped API_SERVER_KEY for {}: {}",
            repr(&profile.into()),
            error.class_name()
        );
        "".into()
    }))
}

/// The profile in the address. `None` is the first profile.
fn profile(call: &Call) -> Result<Option<String>, Halt> {
    let profile: Option<String> = or_python(call.need(PROFILE))?;
    Ok(profile.filter(|name| !name.is_empty() && name != "default"))
}

/// Checks the key of the client. The answer is nothing, or a refusal.
async fn check_key(call: &Call) -> Result<Value, Halt> {
    let profile = profile(call)?;
    let headers: Headers = or_python(call.need(HEADERS))?;
    let expected: Value = tell(call, "self", "_expected_api_key", json!([])).await?;
    let expected = or_python(expected.as_str())?;
    if !expected.is_empty() {
        let header = headers.get("Authorization").map(HeaderText::text);
        // A key with bytes that are no text is wrong. Python writes it to the log as always.
        let header = or_python(header.unwrap_or(Some("")))?;
        let given = strip(header.strip_prefix("Bearer ").unwrap_or_default());
        if secrets_match(given.as_bytes(), expected.as_bytes()) {
            return Ok(Value::Null);
        }
    } else if profile.is_none() {
        // The listener does not start without a key. So this is only a test, or a setup by hand.
        return Ok(Value::Null);
    }
    let sender = Object::argument("request");
    let sender: String = tell(call, "self", "_request_audit_log_suffix", json!([sender])).await?;
    match profile {
        Some(profile) if expected.is_empty() => tracing::warn!(
            "API server rejected request for profile {}: no profile-scoped API_SERVER_KEY is configured; {sender}",
            repr(&profile.into())
        ),
        _ => tracing::warn!("API server rejected invalid API key: {sender}"),
    }
    Ok(tell(call, "self", "_auth_failed_response", json!([])).await?)
}

/// The web pages that may ask, from the settings.
fn pages(value: &Value) -> Vec<String> {
    let pages: Vec<String> = match value {
        Value::Null | Value::Bool(false) => Vec::new(),
        Value::String(text) => text.split(',').map(str::to_owned).collect(),
        Value::Array(pages) => pages.iter().map(str_of).collect(),
        other => vec![str_of(other)],
    };
    let pages = pages.iter().map(|page| strip(page));
    let pages = pages.filter(|page| !page.is_empty());
    pages.map(str::to_owned).collect()
}

/// The web pages that may ask. `*` is each page.
struct Pages<'a>(&'a [String]);

impl<'a> Pages<'a> {
    fn of(pages: &'a Tuple<Vec<String>>) -> Self {
        Self(&pages.items)
    }

    fn allow_all(&self) -> bool {
        self.0.iter().any(|page| page == "*")
    }

    fn allow(&self, page: &HeaderText) -> bool {
        self.allow_all() || self.0.iter().any(|one| one.as_bytes() == page.bytes())
    }

    /// What tells the browser that the page may read the answer. `None` is a page that only Python can write.
    #[expect(
        clippy::option_option,
        reason = "no headers and a value for Python are two things"
    )]
    fn headers(&self, page: &HeaderText) -> Option<Option<Map<String, Value>>> {
        if page.bytes().is_empty() || !self.allow(page) {
            return Some(None);
        }
        let mut headers = object(json!({
            "Access-Control-Allow-Methods": "GET, POST, DELETE, OPTIONS",
            "Access-Control-Allow-Headers": "Authorization, Content-Type, Idempotency-Key, X-Hermes-Session-Id",
        }));
        let mut add = |name: &str, value: &str| headers.insert(name.to_owned(), value.into());
        if self.allow_all() {
            add("Access-Control-Allow-Origin", "*");
        } else {
            add("Access-Control-Allow-Origin", page.text()?);
            add("Vary", "Origin");
        }
        add("Access-Control-Max-Age", "600");
        Some(Some(headers))
    }
}

/// An answer without a body.
fn empty(status: u16, headers: Option<&Value>) -> Value {
    let named = headers.map_or_else(
        || json!({"status": status}),
        |headers| json!({"status": status, "headers": headers}),
    );
    json!(Made::by("aiohttp.web:Response", [(); 0], named))
}

/// Gives the request to the next step.
async fn next(call: &Call) -> Result<Object, HermesError> {
    tell(call, "handler", "", json!([Object::argument("request")])).await
}

/// Refuses a web page that is not in the settings, and answers the question of a browser before its request.
async fn check_page(call: &Call) -> Result<Value, Halt> {
    let headers: Headers = or_python(call.need(HEADERS))?;
    let method: String = or_python(call.need(METHOD))?;
    let page = headers.get("Origin").map(HeaderText::text);
    let page = or_python(page.unwrap_or(Some("")))?;
    let app = Live::argument(call, "request.app");
    let adapter = app.make("get", json!(["api_server_adapter"]), json!({}));
    let mut extra: Option<Value> = None;
    if let Some(adapter) = adapter.await? {
        let Truth(is_allowed) = adapter
            .call("_origin_allowed", json!([page]), json!({}))
            .await?;
        if !is_allowed {
            return Ok(empty(403, None));
        }
        extra = adapter
            .call("_cors_headers_for_origin", json!([page]), json!({}))
            .await?;
    }
    if method == "OPTIONS" {
        return Ok(match &extra {
            Some(headers) => empty(200, Some(headers)),
            None => empty(403, None),
        });
    }
    let response = next(call).await?;
    if let Some(extra) = extra {
        call.python::<Value>(&response, "headers.update", json!([extra]), json!({}))
            .await?;
    }
    Ok(response.into())
}

/// Refuses a body that is too large, first by the length that the client names.
async fn check_size(call: &Call) -> Result<Value, Halt> {
    let headers: Headers = or_python(call.need(HEADERS))?;
    let method: String = or_python(call.need(METHOD))?;
    let largest: i64 = or_python(call.need(LARGEST))?;
    let too_large = || {
        refused(
            413,
            "Request body too large.",
            json!({"code": "body_too_large"}),
        )
    };
    if ["POST", "PUT", "PATCH"].contains(&method.as_str())
        && let Some(length) = headers.get("Content-Length")
    {
        let length = or_python(length.text())?;
        match integer(length) {
            Some(length) if length > largest => return Ok(too_large()),
            Some(_) => {}
            None if length.contains(|letter: char| !letter.is_ascii_digit()) => {
                let code = json!({"code": "invalid_content_length"});
                return Ok(refused(400, "Invalid Content-Length header.", code));
            }
            None => return Err(Halt::ForPython),
        }
    }
    match next(call).await {
        Ok(response) => Ok(response.into()),
        // A body in pieces does not name its length.
        Err(error) if error.is("aiohttp.web_exceptions:HTTPRequestEntityTooLarge") => {
            Ok(too_large())
        }
        Err(error) => Err(error.into()),
    }
}

/// Adds the headers that protect a browser.
async fn with_safe_headers(call: &Call) -> Result<Object, HermesError> {
    const SAFE: [(&str, &str); 7] = [
        (
            "Content-Security-Policy",
            "default-src 'none'; frame-ancestors 'none'",
        ),
        (
            "Permissions-Policy",
            "camera=(), microphone=(), geolocation=()",
        ),
        (
            "Strict-Transport-Security",
            "max-age=31536000; includeSubDomains",
        ),
        ("X-Content-Type-Options", "nosniff"),
        ("X-Frame-Options", "DENY"),
        ("X-XSS-Protection", "0"),
        ("Referrer-Policy", "no-referrer"),
    ];
    let response = next(call).await?;
    let headers: Headers = call.field(&response, "headers").await?.unwrap_or_default();
    let missing = SAFE.iter().filter(|(name, _)| headers.get(name).is_none());
    let missing: Map<_, _> = missing
        .map(|(name, value)| ((*name).to_owned(), (*value).into()))
        .collect();
    if !missing.is_empty() {
        call.python::<Value>(&response, "headers.update", json!([missing]), json!({}))
            .await?;
    }
    Ok(response)
}

/// A value of the client for the log, in one line.
fn one_line(text: &str, longest: usize) -> String {
    let text = text.replace(['\r', '\n'], " ");
    strip(&text).chars().take(longest).collect()
}

async fn about(call: &Call) -> Result<Map<String, Value>, HermesError> {
    let request = Object::argument("request");
    tell(call, "self", "_request_audit_context", json!([request])).await
}

/// Who sent a request, without its secrets. `None` is a header that is no text.
async fn sender(call: &Call) -> Option<Map<String, Value>> {
    let headers: Headers = call.need(HEADERS)?;
    let transport = Live::argument(call, "request.transport");
    let address: Result<Value, _> = transport
        .call("get_extra_info", json!(["peername"]), json!({}))
        .await;
    let address = address.unwrap_or_default();
    let address = members(&address)
        .and_then(|parts| parts.first())
        .map_or_default(str_of);
    let remote: Option<String> = call.need(".request.remote").unwrap_or_default();
    let remote = remote.filter(|remote| !remote.is_empty());
    let (method, path): (String, String) = (call.need(METHOD)?, call.need(".request.path_qs")?);
    let header = |name| match headers.get(name) {
        Some(value) => value.text(),
        None => Some(""),
    };
    let fields = [
        ("remote", remote.as_deref().unwrap_or(&address), 200),
        ("peer_ip", &address, 200),
        ("forwarded_for", header("X-Forwarded-For")?, 200),
        ("real_ip", header("X-Real-IP")?, 200),
        ("method", &method, 16),
        ("path", &path, 500),
        ("user_agent", header("User-Agent")?, 300),
        ("peer_principal", header("X-Hermes-Peer-Principal")?, 128),
    ];
    let fields = fields.into_iter();
    let fields = fields.map(|(name, text, most)| (name.to_owned(), one_line(text, most).into()));
    Some(fields.collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_page_of_the_settings_may_read() {
        let settings = pages(&json!(" https://a.example , ,https://b.example"));
        assert_eq!(settings, ["https://a.example", "https://b.example"]);
        let header = |text: &str| serde_json::from_str::<HeaderText>(&format!("{text:?}"));
        let settings = Tuple { items: settings };
        let settings = Pages::of(&settings);
        for (page, is_allowed) in [("https://a.example", true), ("https://c.example", false)] {
            let page = header(page).expect("it is a text");
            assert_eq!(settings.allow(&page), is_allowed);
            assert_eq!(settings.headers(&page).flatten().is_some(), is_allowed);
        }
    }

    #[test]
    fn a_client_cannot_add_a_line_to_the_log() {
        assert_eq!(one_line(" a\r\nb ", 200), "a  b");
        assert_eq!(one_line("abcdef", 3), "abc");
    }
}
