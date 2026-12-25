//! Unpacks the body of an answer as `aiohttp` does.
//!
//! `reqwest` can unpack too. But then it does not say which packing had a mistake, and it takes no name in capital
//! letters, no `deflate` without its first bytes and no body that ends too early.

use std::io::ErrorKind;

use async_compression::tokio::bufread::{
    BrotliDecoder, DeflateDecoder, GzipDecoder, ZlibDecoder, ZstdDecoder,
};
use reqwest::{Url, header::HeaderValue};
use tokio::io::{AsyncRead, AsyncReadExt as _};

use crate::python;

/// `aiohttp` takes no body with more parts.
const MOST_PARTS: usize = 1024;

/// A body without its packing.
pub(super) struct Unpacked {
    text: Vec<u8>,
    /// `aiohttp` looks for the end of a part only in `deflate`.
    misses_end: bool,
}

impl Unpacked {
    /// Returns the text when nothing more comes from the server.
    pub(super) fn at_end(self, url: &Url) -> Result<Vec<u8>, String> {
        if self.misses_end {
            let url = python::str_repr(url.as_str());
            return Err(format!("400, message='deflate', url={url}"));
        }
        Ok(self.text)
    }
}

/// Unpacks what came of a body. A header with another packing, or with more than one, does not count.
pub(super) async fn unpack(
    body: Vec<u8>,
    encoding: Option<&HeaderValue>,
) -> Result<Unpacked, String> {
    let encoding = encoding.and_then(|encoding| encoding.to_str().ok());
    let encoding = encoding.unwrap_or_default().to_ascii_lowercase();
    let is_empty = body.is_empty();
    // The first bytes of `deflate` can be missing.
    let has_first_bytes = body.first().is_none_or(|first| first & 0xF == 8);
    let mut text = Vec::new();
    let mut rest = body.as_slice();
    for _ in 0..MOST_PARTS {
        let end = match &*encoding {
            "gzip" => read(GzipDecoder::new(&mut rest), &mut text).await,
            "deflate" if has_first_bytes => read(ZlibDecoder::new(&mut rest), &mut text).await,
            "deflate" => read(DeflateDecoder::new(&mut rest), &mut text).await,
            "br" => read(BrotliDecoder::new(&mut rest), &mut text).await,
            "zstd" => read(ZstdDecoder::new(&mut rest), &mut text).await,
            _ => {
                return Ok(Unpacked {
                    text: body,
                    misses_end: false,
                });
            }
        };
        let is_early = match end {
            End::Good => false,
            End::Early => true,
            End::Mistake => break,
        };
        if is_early || rest.is_empty() {
            return Ok(Unpacked {
                text,
                misses_end: is_early && encoding == "deflate" && !is_empty,
            });
        }
        if encoding == "br" {
            break;
        }
    }
    Err(format!(
        "400, message:\n  Can not decode content-encoding: {encoding}"
    ))
}

/// How a part of a body ends.
enum End {
    Good,
    Early,
    Mistake,
}

async fn read(mut decoder: impl AsyncRead + Unpin, text: &mut Vec<u8>) -> End {
    let Err(error) = decoder.read_to_end(text).await else {
        return End::Good;
    };
    // The library has no kind for the early end of `deflate`, only this text.
    let is_early =
        error.kind() == ErrorKind::UnexpectedEof || error.to_string() == "unexpected BufError";
    if is_early { End::Early } else { End::Mistake }
}
