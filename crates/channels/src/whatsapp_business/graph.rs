//! The Graph API of Meta: texts, cards and files go there, and files of people come from there.

use reqwest::{
    Method,
    header::{AUTHORIZATION, CONTENT_TYPE, HeaderMap, HeaderValue},
};
use serde_json::{Value, json};
use tokio::sync::Mutex;
use tracing::{debug, error, info, warn};

use super::{
    LOG, WhatsAppBusinessSettings,
    value::{WrongForm, get},
};
use crate::{
    Proxies,
    httpx::{Body, ClientOptions, Field, HttpClient, HttpError, Response, Timeouts},
    python::{json_str, mime::Scope, truth},
    text::first_characters,
    wire_json,
};

const BASE: &str = "https://graph.facebook.com";
const TIME_LIMIT: std::time::Duration = std::time::Duration::from_secs(30);
/// "Parameter value is not valid": most of the time the message is older than 30 days.
const WRONG_PARAMETER: i64 = 131_009;

pub(super) struct Graph {
    /// The address of the API with its version.
    api: String,
    phone_number_id: String,
    access_token: String,
    /// `None`: the channel is not connected.
    client: Mutex<Option<HttpClient>>,
}

/// What the log says when a message does not arrive.
#[derive(Clone, Copy)]
pub(super) enum Kind {
    Text,
    Card,
    Media(&'static str),
}

/// The ids that Meta gave to the messages, or why it did not take them.
pub(super) type Posted = Result<Vec<Value>, String>;

impl Graph {
    pub(super) fn new(settings: &WhatsAppBusinessSettings) -> Self {
        Self {
            api: format!("{BASE}/{}", settings.api_version),
            phone_number_id: settings.phone_number_id.clone(),
            access_token: settings.access_token.clone(),
            client: Mutex::default(),
        }
    }

    pub(super) async fn open(
        &self,
        settings: &WhatsAppBusinessSettings,
        proxies: Option<Proxies>,
    ) -> Result<(), HttpError> {
        let client = HttpClient::new(ClientOptions {
            timeouts: Timeouts::all(TIME_LIMIT),
            max_idle: settings.max_idle,
            keep_alive: settings.keep_alive,
            proxies,
            ..ClientOptions::default()
        })?;
        *self.client.lock().await = Some(client);
        Ok(())
    }

    pub(super) async fn close(&self) {
        let client = self.client.lock().await.take();
        if let Some(client) = client {
            client.close().await;
        }
    }

    pub(super) async fn client(&self) -> Option<HttpClient> {
        self.client.lock().await.clone()
    }

    fn headers(&self) -> Result<HeaderMap, HttpError> {
        let login = HeaderValue::from_str(&format!("Bearer {}", self.access_token));
        Ok(HeaderMap::from_iter([(
            AUTHORIZATION,
            login.map_err(HttpError::local)?,
        )]))
    }

    async fn post_json(&self, client: &HttpClient, payload: &Value) -> Result<Response, HttpError> {
        let url = format!("{}/{}/messages", self.api, self.phone_number_id);
        let mut headers = self.headers()?;
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        let body = Body::Json(wire_json::utf8(payload, true).into_bytes());
        client
            .request_limited(Method::POST, &url, headers, body, None, None)
            .await
    }

    /// Sends one message (`_post_messages`).
    pub(super) async fn post(&self, client: &HttpClient, payload: &Value, kind: Kind) -> Posted {
        let answer = match self.post_json(client, payload).await {
            Ok(answer) => answer,
            Err(error) => {
                let what = match kind {
                    Kind::Text => "send",
                    Kind::Card => "interactive send",
                    Kind::Media(_) => "media send",
                };
                error!(target: LOG, "[whatsapp_cloud] {what} failed\n{}", exception(&error));
                return Err(reason(&error));
            }
        };
        if answer.status != 200 {
            let status = answer.status;
            let reason = rejection(&answer).map_err(|error| error.to_string())?;
            match kind {
                Kind::Text => {
                    warn!(target: LOG, "[whatsapp_cloud] send rejected (status={status}): {reason}");
                }
                Kind::Card => {
                    warn!(target: LOG, "[whatsapp_cloud] interactive rejected (status={status}): {reason}");
                }
                Kind::Media(name) => {
                    warn!(target: LOG, "[whatsapp_cloud] media send rejected (status={status}, kind={name}): {reason}");
                }
            }
            return Err(reason);
        }
        // Meta took the message, also if nobody can read its answer.
        Ok(match answer.json() {
            Ok(Value::Object(mut fields)) => match fields.remove("messages") {
                Some(Value::Array(messages)) => messages,
                _ => Vec::new(),
            },
            _ => Vec::new(),
        })
    }

    /// Marks the message as read and shows that an answer comes, for 25 seconds at most.
    pub(super) async fn show_typing(&self, message_id: &str) {
        let Some(client) = self.client().await else {
            return;
        };
        let payload = json!({
            "messaging_product": "whatsapp",
            "status": "read",
            "message_id": message_id,
            "typing_indicator": {"type": "text"},
        });
        // The answer itself must not wait for this, so a failure has no effect.
        let Ok(answer) = self.post_json(&client, &payload).await else {
            return;
        };
        if answer.status == 200 {
            return;
        }
        let code = answer.json().ok().and_then(|body| {
            let error = get(&body, "error").ok()?;
            get(error, "code").ok().cloned()
        });
        let code = code.unwrap_or_default();
        if code.as_f64() == Some(WRONG_PARAMETER as f64) {
            info!(
                target: LOG,
                "[whatsapp_cloud] typing/read indicator rejected: wamid {message_id} likely older than 30 days",
            );
        } else {
            debug!(
                target: LOG,
                "[whatsapp_cloud] typing/read indicator returned {} ({})",
                answer.status,
                json_str(&code),
            );
        }
    }

    /// Gives a file to Meta and returns its id.
    pub(super) async fn upload(
        &self,
        client: &HttpClient,
        name: String,
        media_type: &str,
        bytes: Vec<u8>,
    ) -> Result<String, String> {
        let url = format!("{}/{}/media", self.api, self.phone_number_id);
        let text = |name: &str, value: &str| Field::Text(name.to_owned(), value.to_owned());
        let fields = vec![
            Field::File {
                name: "file".to_owned(),
                filename: name,
                content_type: Some(media_type.to_owned()),
                scope: Scope::Strict,
                bytes,
            },
            text("messaging_product", "whatsapp"),
            text("type", media_type),
        ];
        let sent = async {
            let (headers, body) = (self.headers()?, Body::Multipart(fields));
            client
                .request_limited(Method::POST, &url, headers, body, None, None)
                .await
        };
        let answer = sent.await.map_err(|error| {
            error!(target: LOG, "[whatsapp_cloud] media upload failed\n{}", exception(&error));
            error.text
        })?;
        if answer.status != 200 {
            return Err(rejection(&answer).unwrap_or_else(|error| error.to_string()));
        }
        let body = answer.json().unwrap_or_default();
        let id = get(&body, "id").ok().filter(|id| truth(id));
        id.map(json_str)
            .ok_or_else(|| "Upload response missing 'id'".to_owned())
    }

    /// Gets a file that somebody sent, with the type that Meta names.
    pub(super) async fn download(&self, media_id: &str) -> Option<(Vec<u8>, String)> {
        let client = self.client().await?;
        let about = format!("{}/{media_id}", self.api);
        let about = self.fetch(&client, &about, "metadata", media_id).await?;
        let about = about.json().unwrap_or_default();
        let field = |name| super::value::text(get(&about, name).ok());
        let url = Some(field("url")).filter(|url| !url.is_empty())?;
        // The address has a signature, but Meta wants the token too.
        let file = self.fetch(&client, &url, "bytes", media_id).await?;
        Some((file.body, field("mime_type")))
    }

    async fn fetch(
        &self,
        client: &HttpClient,
        url: &str,
        what: &str,
        media_id: &str,
    ) -> Option<Response> {
        let answer = async {
            client
                .request_limited(Method::GET, url, self.headers()?, Body::Empty, None, None)
                .await
        };
        match answer.await {
            Ok(answer) if answer.status == 200 => Some(answer),
            Ok(answer) => {
                warn!(
                    target: LOG,
                    "[whatsapp_cloud] media {what} fetch failed (id={media_id}, status={})",
                    answer.status,
                );
                None
            }
            Err(error) => {
                error!(
                    target: LOG,
                    "[whatsapp_cloud] media {what} fetch raised (id={media_id})\n{}",
                    exception(&error),
                );
                None
            }
        }
    }
}

/// Why Meta did not take something (`_response_error`).
fn rejection(answer: &Response) -> Result<String, WrongForm> {
    let status = answer.status;
    let body = answer
        .json()
        .unwrap_or_else(|_| json!({"raw": first_characters(&answer.text(), 500)}));
    let error = get(&body, "error")?;
    let message = [get(error, "message")?, get(&body, "raw")?]
        .into_iter()
        .find(|message| truth(message))
        .map_or_else(|| "unknown error".to_owned(), json_str);
    Ok(match get(error, "code")? {
        Value::Null => format!("HTTP {status}: {message}"),
        code => format!("graph error {} (HTTP {status}): {message}", json_str(code)),
    })
}

/// `str(error) or type(error).__name__`.
fn reason(error: &HttpError) -> String {
    if error.text.is_empty() {
        error.kind.as_str().to_owned()
    } else {
        error.text.clone()
    }
}

/// The last line of a traceback of Python.
fn exception(error: &HttpError) -> String {
    let name = error.kind.as_str();
    if error.text.is_empty() {
        name.to_owned()
    } else {
        format!("{name}: {}", error.text)
    }
}
