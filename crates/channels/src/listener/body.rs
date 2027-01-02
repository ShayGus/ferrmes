//! The body of a request, as `aiohttp` gives it to a handler: without the compression of the sender.

use std::io;

use async_compression::tokio::bufread::{BrotliDecoder, DeflateDecoder, GzipDecoder, ZlibDecoder};
use axum::{
    body::Body,
    http::{
        HeaderMap,
        header::{CONTENT_ENCODING, CONTENT_LENGTH},
    },
};
use futures_util::TryStreamExt as _;
use tokio::io::{AsyncBufReadExt as _, AsyncRead, AsyncReadExt as _};
use tokio_util::io::StreamReader;

#[derive(Debug)]
pub(crate) enum ReadError {
    TooLarge,
    /// The connection broke, or the compression is wrong.
    Broken(io::Error),
}

pub(crate) async fn read_body(
    headers: &HeaderMap,
    body: Body,
    limit: usize,
) -> Result<Vec<u8>, ReadError> {
    let limit = limit as u64;
    if headers
        .get(CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok()?.parse::<u64>().ok())
        .is_some_and(|len| len > limit)
    {
        return Err(ReadError::TooLarge);
    }
    let mut raw = StreamReader::new(body.into_data_stream().map_err(io::Error::other));
    let encoding = headers
        .get(CONTENT_ENCODING)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let input: Box<dyn AsyncRead + Send + Unpin> = match encoding.as_str() {
        "gzip" => Box::new(GzipDecoder::new(raw)),
        "br" => Box::new(BrotliDecoder::new(raw)),
        "deflate" => {
            if raw
                .fill_buf()
                .await
                .is_ok_and(|bytes| bytes.first().is_some_and(|b| b & 15 == 8))
            {
                Box::new(ZlibDecoder::new(raw))
            } else {
                Box::new(DeflateDecoder::new(raw))
            }
        }
        _ => Box::new(raw),
    };
    let mut data = Vec::new();
    input
        .take(limit.saturating_add(1))
        .read_to_end(&mut data)
        .await
        .map_err(ReadError::Broken)?;
    if data.len() as u64 > limit {
        return Err(ReadError::TooLarge);
    }
    Ok(data)
}
