//! The requests of the bot to Google Chat.

use std::{sync::Arc, time::Duration};

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use reqwest::{Client, Method, RequestBuilder, Response, StatusCode, Url, header};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::login::{Login, bearer};
use crate::web::{Problem, client, words_of};
use ferrmes_base::python;

const HOST: &str = "https://chat.googleapis.com";
/// How much of a file one request gets.
const PART: usize = 100 * 1024 * 1024;
/// The letters that a name keeps in an address. A name such as `spaces/A` has a `/` in it.
const NAME: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~')
    .remove(b'/')
    .remove(b':')
    .remove(b'@')
    .remove(b'!')
    .remove(b'$')
    .remove(b'&')
    .remove(b'\'')
    .remove(b'(')
    .remove(b')')
    .remove(b'*')
    .remove(b'+')
    .remove(b',')
    .remove(b';')
    .remove(b'=');

/// Google Chat for one login.
#[derive(Clone)]
pub struct Chat {
    client: Client,
    login: Arc<Login>,
}

/// A file that the bot sends.
pub struct File {
    pub name: String,
    pub mime: String,
    pub content: Vec<u8>,
}

impl Chat {
    pub const fn login(&self) -> &Arc<Login> {
        &self.login
    }

    /// Gets a new key for the login.
    pub async fn renew(&self) -> Result<(), Problem> {
        self.login.renew(&self.client).await
    }

    pub fn new(login: Arc<Login>) -> Result<Self, Problem> {
        let client = client(Duration::from_secs(30))?;
        Ok(Self { client, login })
    }

    /// Sends a message to a space. `more` has the other settings of the request, such as `messageReplyOption`.
    pub async fn create_message(
        &self,
        parent: &str,
        body: &Value,
        more: &[(&str, &str)],
    ) -> Result<Value, Problem> {
        let address = format!("v1/{}/messages", space("parent", parent)?);
        self.ask(Method::POST, &address, more, Some(body)).await
    }

    /// Changes the fields in `mask` of a message.
    pub async fn patch_message(
        &self,
        name: &str,
        mask: &str,
        body: &Value,
    ) -> Result<Value, Problem> {
        let address = format!("v1/{}", message(name)?);
        self.ask(Method::PATCH, &address, &[("updateMask", mask)], Some(body))
            .await
    }

    pub async fn delete_message(&self, name: &str) -> Result<Value, Problem> {
        let address = format!("v1/{}", message(name)?);
        self.ask(Method::DELETE, &address, &[], None).await
    }

    pub async fn get_space(&self, name: &str) -> Result<Value, Problem> {
        let address = format!("v1/{}", space("name", name)?);
        self.ask(Method::GET, &address, &[], None).await
    }

    /// The first members of a space. `count` is how many Google gives at most.
    pub async fn list_members(&self, parent: &str, count: Option<i128>) -> Result<Value, Problem> {
        let address = format!("v1/{}/members", space("parent", parent)?);
        let count = count.map(|count| count.to_string());
        let more: Vec<_> = count
            .iter()
            .map(|count| ("pageSize", count.as_str()))
            .collect();
        self.ask(Method::GET, &address, &more, None).await
    }

    /// Gives a file to Google. A message can then have it.
    pub async fn upload(&self, parent: &str, file: File) -> Result<Value, Problem> {
        let address = format!("upload/v1/{}/attachments:upload", space("parent", parent)?);
        let address = address_of(&address, &[("alt", "json"), ("uploadType", "multipart")])?;
        let line = format!("==============={}==", Uuid::new_v4().simple());
        let about = python::json_dumps(&json!({"filename": file.name}))
            .map_err(|error| Problem::Request(error.to_string()))?;
        let mut body = format!(
            "--{line}\r\nContent-Type: application/json\r\nMIME-Version: 1.0\r\n\r\n{about}\r\n\
             --{line}\r\nContent-Type: {}\r\nMIME-Version: 1.0\r\nContent-Transfer-Encoding: binary\r\n\r\n",
            file.mime.replace(['\r', '\n'], " "),
        )
        .into_bytes();
        body.extend(file.content);
        body.extend(format!("\r\n--{line}--").bytes());
        // A slow line may need long for a big file, so the limit grows with it.
        let limit = Duration::from_secs(60 + body.len() as u64 / 10_000);
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(60))
            .build()?;
        let kind = format!("multipart/related; boundary=\"{line}\"");
        let request = client.post(address.clone()).timeout(limit);
        let request = request.header(header::CONTENT_TYPE, kind).body(body);
        let answer = self.send(request).await?;
        json_of(answer, &address).await
    }

    /// One part of a file that a person sent, from this place on. Returns it, and whether it is the last one.
    pub async fn download(&self, resource: &str, start: usize) -> Result<(Vec<u8>, bool), Problem> {
        let address = format!("v1/media/{}", utf8_percent_encode(resource, NAME));
        let address = address_of(&address, &[("alt", "media")])?;
        let part = format!("bytes={start}-{}", start + PART - 1);
        let request = self.client.get(address.clone()).header(header::RANGE, part);
        let answer = self.send(request).await?;
        let total = size_of(&answer);
        match answer.status() {
            StatusCode::OK | StatusCode::PARTIAL_CONTENT => {
                let is_part = answer.status() == StatusCode::PARTIAL_CONTENT;
                let content = answer.bytes().await?;
                let is_end = !is_part || total.is_none_or(|total| start + content.len() >= total);
                let is_end = is_end || content.is_empty();
                Ok((content.into(), is_end))
            }
            StatusCode::RANGE_NOT_SATISFIABLE if total == Some(0) => Ok((Vec::new(), true)),
            _ => Err(problem(answer, &address).await),
        }
    }

    /// Gets a file from an address of Google. The caller checks whose address it is.
    pub async fn get(&self, address: &str) -> Result<(StatusCode, Vec<u8>), Problem> {
        let address = Url::parse(address).map_err(|error| Problem::Request(error.to_string()))?;
        let answer = self.send(self.client.get(address)).await?;
        Ok((answer.status(), answer.bytes().await?.into()))
    }

    async fn ask(
        &self,
        method: Method,
        address: &str,
        more: &[(&str, &str)],
        body: Option<&Value>,
    ) -> Result<Value, Problem> {
        let more = [more, &[("alt", "json")]].concat();
        let address = address_of(address, &more)?;
        let mut request = self.client.request(method, address.clone());
        if let Some(body) = body {
            request = request.json(body);
        }
        let answer = self.send(request).await?;
        json_of(answer, &address).await
    }

    /// Sends a request with the key of the login. When Google does not take the key, it gets a new one, two times at most.
    async fn send(&self, request: RequestBuilder) -> Result<Response, Problem> {
        let request = request.header(header::ACCEPT, "application/json");
        let mut tries = 0;
        loop {
            let key = self.login.key(&self.client).await?;
            let Some(again) = request.try_clone() else {
                return Err(Problem::Request("nobody can send this twice".to_owned()));
            };
            let answer = again
                .header(header::AUTHORIZATION, bearer(&key)?)
                .send()
                .await?;
            if answer.status() != StatusCode::UNAUTHORIZED || tries >= 2 {
                return Ok(answer);
            }
            self.login.renew_after(&self.client, Some(&key)).await?;
            tries += 1;
        }
    }
}

fn address_of(path: &str, more: &[(&str, &str)]) -> Result<Url, Problem> {
    Url::parse_with_params(&format!("{HOST}/{path}"), more)
        .map_err(|error| Problem::Request(error.to_string()))
}

/// The name of a space for an address. A name with other parts could lead to another place, so it is an error.
pub fn space(field: &str, name: &str) -> Result<String, Problem> {
    match name.split('/').collect::<Vec<_>>()[..] {
        ["spaces", id] if !id.is_empty() => Ok(utf8_percent_encode(name, NAME).to_string()),
        _ => Err(wrong_name(field, name, "^spaces/[^/]+$")),
    }
}

pub fn message(name: &str) -> Result<String, Problem> {
    match name.split('/').collect::<Vec<_>>()[..] {
        ["spaces", space, "messages", id] if !space.is_empty() && !id.is_empty() => {
            Ok(utf8_percent_encode(name, NAME).to_string())
        }
        _ => Err(wrong_name("name", name, "^spaces/[^/]+/messages/[^/]+$")),
    }
}

fn wrong_name(field: &str, name: &str, pattern: &str) -> Problem {
    Problem::Request(format!(
        r#"Parameter "{field}" value "{name}" does not match the pattern "{pattern}""#
    ))
}

/// How big the whole file is, when the server says it.
fn size_of(answer: &Response) -> Option<usize> {
    let value = |name| answer.headers().get(name)?.to_str().ok();
    let size = match value(header::CONTENT_RANGE) {
        Some(range) => range.rsplit('/').next(),
        None => value(header::CONTENT_LENGTH),
    };
    size?.parse().ok()
}

async fn json_of(answer: Response, address: &Url) -> Result<Value, Problem> {
    if answer.status().as_u16() >= 300 {
        return Err(problem(answer, address).await);
    }
    if answer.status() == StatusCode::NO_CONTENT {
        return Ok(json!({}));
    }
    let text = answer.text().await?;
    serde_json::from_str(&text).map_err(|error| Problem::Connection(error.to_string()))
}

/// The error of an answer, with the text that the library of Google makes from it.
async fn problem(answer: Response, address: &Url) -> Problem {
    let status = answer.status();
    let body = match answer.bytes().await {
        Ok(body) => body,
        Err(error) => return error.into(),
    };
    let mut reason = words_of(status).to_owned();
    let mut more = Value::Null;
    match serde_json::from_slice::<Value>(&body) {
        Ok(Value::Object(body)) => {
            let error = body.get("error").and_then(Value::as_object);
            if let Some((error, text)) =
                error.and_then(|error| Some((error, error.get("message")?)))
            {
                reason = python::str_of(text);
                let names = ["detail", "details", "errors", "message"];
                more = names
                    .iter()
                    .find_map(|name| error.get(*name))
                    .cloned()
                    .unwrap_or_default();
            }
        }
        Ok(Value::Array(list)) => {
            let error = list.first().and_then(|first| first.get("error"));
            if let Some((error, text)) =
                error.and_then(|error| Some((error, error.get("message")?)))
            {
                reason = python::str_of(text);
                more = error.get("details").cloned().unwrap_or_default();
            }
        }
        Ok(other) => more = other,
        Err(_) => more = String::from_utf8(body.into()).unwrap_or_default().into(),
    }
    let (status, reason) = (status.as_u16(), python::strip(&reason));
    let more = if python::is_true(&more) {
        format!(". Details: \"{}\"", python::str_of(&more))
    } else {
        String::new()
    };
    let text =
        format!("<HttpError {status} when requesting {address} returned \"{reason}\"{more}>");
    Problem::Answer { status, text }
}
