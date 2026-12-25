use std::io;

use async_compression::tokio::bufread::{BrotliDecoder, DeflateDecoder, GzipDecoder, ZlibDecoder};
use http_body_util::BodyExt as _;
use hyper::body::Incoming;
use reqwest::header::{CONTENT_ENCODING, CONTENT_LENGTH, HeaderMap};
use tokio::io::{AsyncRead, AsyncReadExt as _};

use super::{ErrorKind, HttpError, Response};

#[derive(Clone, Copy)]
pub(crate) struct SizeLimit {
    pub(crate) media: &'static str,
    pub(crate) bytes: u64,
}

impl SizeLimit {
    fn check(self, size: u64) -> Result<(), HttpError> {
        if size <= self.bytes {
            return Ok(());
        }
        Err(HttpError::new(
            ErrorKind::RuntimeError,
            format!(
                "Inbound {} payload is too large ({size} bytes > {} bytes)",
                self.media, self.bytes
            ),
        ))
    }
}

#[derive(Clone, Copy)]
pub(super) enum Receive {
    Buffered(Option<SizeLimit>),
    Media(Option<SizeLimit>),
    Headers,
}

impl Receive {
    pub(super) fn read_body(self, status: u16) -> bool {
        match self {
            Self::Buffered(_) => true,
            Self::Headers => false,
            Self::Media(_) => (200..300).contains(&status),
        }
    }
}

pub(super) async fn read(
    reply: hyper::Response<Incoming>,
    receive: Receive,
) -> Result<Response, HttpError> {
    let (meta, mut incoming) = reply.into_parts();
    if !receive.read_body(meta.status.as_u16()) {
        return Ok(Response {
            status: meta.status.as_u16(),
            headers: meta.headers,
            body: Vec::new(),
            #[cfg(test)]
            encoded_body: Vec::new(),
        });
    }
    let limit = match receive {
        Receive::Buffered(limit) | Receive::Media(limit) => limit,
        Receive::Headers => None,
    };
    let length = meta
        .headers
        .get(CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok()?.parse::<u64>().ok());
    let mut body = Vec::new();
    if let (Some(check), Some(size)) = (limit, length) {
        check.check(size)?;
    }
    while let Some(frame) = incoming.frame().await {
        let frame = frame.map_err(|error| HttpError::truncated(&error, body.len(), length))?;
        if let Ok(bytes) = frame.into_data() {
            if let Some(check) = limit {
                check.check(body.len() as u64 + bytes.len() as u64)?;
            }
            body.extend_from_slice(&bytes);
        }
    }
    #[cfg(test)]
    let encoded_body = body.clone();
    let body = decode(&meta.headers, body, limit).await?;
    Ok(Response {
        status: meta.status.as_u16(),
        headers: meta.headers,
        body,
        #[cfg(test)]
        encoded_body,
    })
}

async fn decoded(reader: impl AsyncRead, limit: Option<SizeLimit>) -> io::Result<Vec<u8>> {
    let mut output = Vec::new();
    let max = limit.map_or(u64::MAX, |cap| cap.bytes.saturating_add(1));
    let stream = reader.take(max);
    tokio::pin!(stream);
    stream.read_to_end(&mut output).await?;
    Ok(output)
}

async fn decode(
    headers: &HeaderMap,
    mut body: Vec<u8>,
    limit: Option<SizeLimit>,
) -> Result<Vec<u8>, HttpError> {
    let kinds: Vec<_> = headers
        .get_all(CONTENT_ENCODING)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .map(|value| value.trim().to_ascii_lowercase())
        .collect();
    for kind in kinds.iter().rev() {
        if body.is_empty() {
            break;
        }
        let data = &body[..];
        let result = match kind.as_str() {
            "gzip" => decoded(GzipDecoder::new(data), limit).await,
            "deflate" => match decoded(ZlibDecoder::new(data), limit).await {
                Ok(value) => Ok(value),
                Err(_) => decoded(DeflateDecoder::new(data), limit).await,
            },
            "br" => decoded(BrotliDecoder::new(data), limit).await,
            _ => continue,
        };
        body = result.map_err(|error| {
            let reason = if kind == "gzip" && !data.starts_with(&[0x1f, 0x8b]) {
                "Error -3 while decompressing data: incorrect header check".to_owned()
            } else {
                error.to_string()
            };
            HttpError::new(ErrorKind::DecodingError, reason)
        })?;
        if let Some(check) = limit {
            check.check(body.len() as u64)?;
        }
    }
    Ok(body)
}
