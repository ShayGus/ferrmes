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

/// Unpacks `body`. A header with another packing, or with more than one, does not count.
pub(super) async fn unpack(
    body: Vec<u8>,
    encoding: Option<&HeaderValue>,
    url: &Url,
) -> Result<Vec<u8>, String> {
    let encoding = encoding.and_then(|encoding| encoding.to_str().ok());
    let encoding = encoding.unwrap_or_default().to_ascii_lowercase();
    let packed = body.as_slice();
    let unpacked = match &*encoding {
        "gzip" => {
            let mut decoder = GzipDecoder::new(packed);
            decoder.multiple_members(true);
            read(decoder).await
        }
        // The first bytes can be missing.
        "deflate" if packed.first().is_some_and(|first| first & 0xF != 8) => {
            read(DeflateDecoder::new(packed)).await
        }
        "deflate" => read(ZlibDecoder::new(packed)).await,
        "br" => read(BrotliDecoder::new(packed)).await,
        "zstd" => read(ZstdDecoder::new(packed)).await,
        _ => return Ok(body),
    };
    match unpacked {
        // `aiohttp` looks for the end only here.
        Unpacked::Start(_) if encoding == "deflate" && !packed.is_empty() => Err(format!(
            "400, message='deflate', url={}",
            python::str_repr(url.as_str())
        )),
        Unpacked::All(text) | Unpacked::Start(text) => Ok(text),
        Unpacked::Mistake => Err(format!(
            "400, message:\n  Can not decode content-encoding: {encoding}"
        )),
    }
}

enum Unpacked {
    All(Vec<u8>),
    /// The body ended too early.
    Start(Vec<u8>),
    Mistake,
}

async fn read(mut decoder: impl AsyncRead + Unpin) -> Unpacked {
    let mut text = Vec::new();
    let Err(error) = decoder.read_to_end(&mut text).await else {
        return Unpacked::All(text);
    };
    // The library has no kind for the early end of `deflate`, only this text.
    let is_early_end =
        error.kind() == ErrorKind::UnexpectedEof || error.to_string() == "unexpected BufError";
    if is_early_end {
        Unpacked::Start(text)
    } else {
        Unpacked::Mistake
    }
}
