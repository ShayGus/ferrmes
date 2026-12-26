use std::fmt::Write as _;

use reqwest::header::{CONTENT_LENGTH, CONTENT_TYPE, HeaderMap, HeaderValue};

use super::{ErrorKind, HttpError};
use crate::{python::mime, web_client};

pub(crate) enum Body {
    Empty,
    Form(Vec<(String, String)>),
    /// The application supplies the JSON bytes, including its spacing and escaping.
    Json(Vec<u8>),
    Multipart(Vec<Field>),
}

pub(crate) enum Field {
    Text(String, String),
    File {
        name: String,
        filename: String,
        content_type: Option<String>,
        scope: mime::Scope,
        bytes: Vec<u8>,
    },
}

impl Body {
    pub(super) async fn encode(
        self,
        headers: &mut HeaderMap,
        requires_length: bool,
    ) -> Result<Vec<u8>, HttpError> {
        let (content_type, bytes) = match self {
            Self::Empty => (None, Vec::new()),
            Self::Form(fields) if fields.is_empty() => (None, Vec::new()),
            Self::Form(fields) => {
                let fields: Vec<_> = fields
                    .iter()
                    .map(|(name, value)| (name.as_str(), value.as_str()))
                    .collect();
                (
                    Some(HeaderValue::from_static(
                        "application/x-www-form-urlencoded",
                    )),
                    web_client::web_form(&fields).into_bytes(),
                )
            }
            Self::Json(value) => (Some(HeaderValue::from_static("application/json")), value),
            Self::Multipart(fields) => {
                let boundary = uuid::Uuid::new_v4().simple().to_string();
                let content_type =
                    HeaderValue::from_str(&format!("multipart/form-data; boundary={boundary}"))
                        .map_err(|error| {
                            HttpError::new(ErrorKind::LocalProtocolError, error.to_string())
                        })?;
                (Some(content_type), multipart(&boundary, fields).await?)
            }
        };
        if requires_length || !bytes.is_empty() {
            headers
                .entry(CONTENT_LENGTH)
                .or_insert(HeaderValue::from(bytes.len()));
        }
        if let Some(value) = content_type {
            headers.entry(CONTENT_TYPE).or_insert(value);
        }
        Ok(bytes)
    }
}

/// httpx uses the HTML form escaping rules even for non-ASCII filenames.
fn parameter(name: &str) -> String {
    let mut output = String::with_capacity(name.len());
    for ch in name.chars() {
        match ch {
            '\\' => output.push_str("\\\\"),
            '"' | '\0'..='\u{1a}' | '\u{1c}'..='\u{1f}' => {
                let written = write!(output, "%{:02X}", u32::from(ch));
                debug_assert!(written.is_ok());
            }
            _ => output.push(ch),
        }
    }
    output
}

async fn multipart(boundary: &str, fields: Vec<Field>) -> Result<Vec<u8>, HttpError> {
    let mut body = Vec::new();
    for field in fields {
        let (name, file, content) = match field {
            Field::Text(name, value) => (name, None, value.into_bytes()),
            Field::File {
                name,
                filename,
                content_type,
                scope,
                bytes,
            } => (name, Some((filename, content_type, scope)), bytes),
        };
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"{}\"",
                parameter(&name)
            )
            .as_bytes(),
        );
        if let Some((filename, content_type, scope)) = file {
            if !filename.is_empty() {
                body.extend_from_slice(
                    format!("; filename=\"{}\"", parameter(&filename)).as_bytes(),
                );
            }
            let mime = match content_type {
                None if !filename.is_empty() => {
                    let types = mime::types().await.map_err(HttpError::local)?;
                    Some(
                        types
                            .guess(&filename, scope)
                            .unwrap_or_else(|| mime::BINARY.to_owned()),
                    )
                }
                explicit => explicit,
            };
            if let Some(mime) = mime {
                if mime.contains(['\r', '\n']) {
                    return Err(HttpError::new(
                        ErrorKind::LocalProtocolError,
                        "Invalid content type",
                    ));
                }
                body.extend_from_slice(format!("\r\nContent-Type: {mime}").as_bytes());
            }
        }
        body.extend_from_slice(b"\r\n\r\n");
        body.extend_from_slice(&content);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    Ok(body)
}
