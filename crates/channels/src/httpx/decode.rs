use std::io;

use async_compression::tokio::bufread::{BrotliDecoder, DeflateDecoder, GzipDecoder, ZlibDecoder};
use futures_util::TryStreamExt as _;
use http_body_util::BodyExt as _;
use hyper::body::Incoming;
use reqwest::header::{CONTENT_ENCODING, CONTENT_LENGTH, HeaderMap};
use tokio::io::{AsyncBufRead, AsyncReadExt as _, BufReader};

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
    Raw(u64),
    Headers,
}

impl Receive {
    pub(super) fn read_body(self, status: u16) -> bool {
        match self {
            Self::Buffered(_) => true,
            Self::Headers => false,
            Self::Media(_) | Self::Raw(_) => (200..300).contains(&status),
        }
    }
}

pub(super) async fn read(
    reply: hyper::Response<Incoming>,
    receive: Receive,
) -> Result<Response, HttpError> {
    let (meta, mut incoming) = reply.into_parts();
    let reason = meta
        .extensions
        .get::<hyper::ext::ReasonPhrase>()
        .map_or_else(
            || {
                meta.status
                    .canonical_reason()
                    .unwrap_or_default()
                    .to_owned()
            },
            |phrase| String::from_utf8_lossy(phrase.as_bytes()).into_owned(),
        );
    if !receive.read_body(meta.status.as_u16()) {
        return Ok(Response {
            status: meta.status.as_u16(),
            reason,
            headers: meta.headers,
            body: Vec::new(),
            #[cfg(test)]
            encoded_body: Vec::new(),
        });
    }
    let limit = match receive {
        Receive::Buffered(limit) | Receive::Media(limit) => limit,
        Receive::Raw(_) | Receive::Headers => None,
    };
    let length = meta
        .headers
        .get(CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok()?.parse::<u64>().ok());
    let mut body = Vec::new();
    if let (Some(check), Some(size)) = (limit, length) {
        check.check(size)?;
    }
    let encodings = if matches!(receive, Receive::Raw(_)) {
        Vec::new()
    } else {
        encodings(&meta.headers)
    };
    if !encodings.is_empty() && limit.is_some() {
        let reader = tokio_util::io::StreamReader::new(
            incoming.into_data_stream().map_err(io::Error::other),
        );
        let body = decode(&encodings, reader, limit).await?;
        return Ok(Response {
            status: meta.status.as_u16(),
            reason,
            headers: meta.headers,
            body,
            #[cfg(test)]
            encoded_body: Vec::new(),
        });
    }
    while let Some(frame) = incoming.frame().await {
        let frame = frame.map_err(|error| HttpError::truncated(&error, body.len(), length))?;
        if let Ok(bytes) = frame.into_data() {
            if let Receive::Raw(max) = receive
                && body.len() as u64 + bytes.len() as u64 > max
            {
                return Err(HttpError::new(
                    ErrorKind::RuntimeError,
                    format!("Response exceeds {max} bytes"),
                ));
            }
            if let Some(check) = limit {
                check.check(body.len() as u64 + bytes.len() as u64)?;
            }
            body.extend_from_slice(&bytes);
        }
    }
    #[cfg(test)]
    let encoded_body = body.clone();
    let body = if encodings.is_empty() {
        body
    } else {
        decode(&encodings, io::Cursor::new(body), None).await?
    };
    Ok(Response {
        status: meta.status.as_u16(),
        reason,
        headers: meta.headers,
        body,
        #[cfg(test)]
        encoded_body,
    })
}

fn encodings(headers: &HeaderMap) -> Vec<String> {
    headers
        .get_all(CONTENT_ENCODING)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .map(|value| value.trim().to_ascii_lowercase())
        .filter(|s| matches!(s.as_str(), "gzip" | "deflate" | "br"))
        .collect()
}

async fn decode(
    kinds: &[String],
    input: impl AsyncBufRead + Unpin + Send + 'static,
    limit: Option<SizeLimit>,
) -> Result<Vec<u8>, HttpError> {
    let failure = |e: io::Error| HttpError::new(ErrorKind::DecodingError, e.to_string());
    let mut reader: Box<dyn AsyncBufRead + Unpin + Send> = Box::new(input);
    for kind in kinds.iter().rev() {
        let mut header = [0u8; 2];
        let mut n = 0;
        while n < 2 {
            let count = reader.read(&mut header[n..]).await.map_err(failure)?;
            if count == 0 {
                break;
            }
            n += count;
        }
        if n == 0 {
            return Ok(Vec::new());
        }
        let source = io::Cursor::new(header[..n].to_vec()).chain(reader);
        reader = match kind.as_str() {
            "gzip" if header != [0x1f, 0x8b] => {
                return Err(HttpError::new(
                    ErrorKind::DecodingError,
                    "Error -3 while decompressing data: incorrect header check".to_owned(),
                ));
            }
            "gzip" => Box::new(BufReader::new(GzipDecoder::new(source))),
            "deflate" if header[0] & 15 == 8 && u16::from_be_bytes(header).is_multiple_of(31) => {
                Box::new(BufReader::new(ZlibDecoder::new(source)))
            }
            "deflate" => Box::new(BufReader::new(DeflateDecoder::new(source))),
            _ => Box::new(BufReader::new(BrotliDecoder::new(source))),
        };
    }
    let mut out = Vec::new();
    let mut buffer = vec![0; 65536];
    loop {
        let count = reader.read(&mut buffer).await.map_err(failure)?;
        if count == 0 {
            return Ok(out);
        }
        if let Some(cap) = limit {
            cap.check(out.len() as u64 + count as u64)?;
        }
        out.extend_from_slice(&buffer[..count]);
    }
}

#[cfg(test)]
#[tokio::test]
async fn hermes_media_size_uses_the_decoded_chunk() {
    use tokio::io::AsyncWriteExt as _;
    let mut gzip = async_compression::tokio::write::GzipEncoder::new(Vec::new());
    gzip.write_all(b"abcdef").await.unwrap();
    gzip.shutdown().await.unwrap();
    let bytes = gzip.into_inner();
    let kinds = ["gzip".to_owned()];
    let limit = |bytes| {
        Some(SizeLimit {
            media: "image",
            bytes,
        })
    };
    assert_eq!(
        decode(&kinds, io::Cursor::new(bytes.clone()), limit(6))
            .await
            .unwrap(),
        b"abcdef"
    );
    assert_eq!(
        decode(&kinds, io::Cursor::new(bytes), limit(2))
            .await
            .unwrap_err()
            .text,
        "Inbound image payload is too large (6 bytes > 2 bytes)"
    );
}
