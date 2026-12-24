//! The encodings of a body: gzip, deflate, br and zstd.

use std::io::{self, Write};

use brotli_decompressor::DecompressorWriter;
use flate2::write::{DeflateDecoder, MultiGzDecoder, ZlibDecoder};
use hyper::body::Bytes;

/// Turns the bytes of the server into the bytes of the body, piece by piece.
pub(super) enum Decoder {
    Plain,
    /// The first byte says if it has the frame of zlib. Some servers leave it out.
    DeflateAtStart,
    Gzip(Box<MultiGzDecoder<Vec<u8>>>),
    Zlib(Box<ZlibDecoder<Vec<u8>>>),
    Deflate(Box<DeflateDecoder<Vec<u8>>>),
    Brotli(Box<DecompressorWriter<Vec<u8>>>),
    Zstd(Box<zstd::stream::write::Decoder<'static, Vec<u8>>>),
    /// More than one encoding, the last one first.
    Chain(Vec<Self>),
}

impl Decoder {
    /// For the value of `Content-Encoding`. An unknown word changes nothing, as in Python.
    pub(super) fn new(encoding: &str) -> io::Result<Self> {
        let words = encoding
            .split(',')
            .map(|word| word.trim().to_ascii_lowercase());
        let mut found = Vec::new();
        for word in words {
            found.push(match word.as_str() {
                "gzip" | "x-gzip" => Self::Gzip(Box::new(MultiGzDecoder::new(Vec::new()))),
                "deflate" => Self::DeflateAtStart,
                "br" => Self::Brotli(Box::new(DecompressorWriter::new(Vec::new(), 4096))),
                "zstd" => Self::Zstd(Box::new(zstd::stream::write::Decoder::new(Vec::new())?)),
                _ => continue,
            });
        }
        found.reverse();
        Ok(match found.len() {
            0 => Self::Plain,
            1 => found.remove(0),
            _ => Self::Chain(found),
        })
    }

    pub(super) fn decode(&mut self, bytes: Bytes) -> io::Result<Bytes> {
        if bytes.is_empty() {
            return Ok(bytes);
        }
        if matches!(self, Self::DeflateAtStart) {
            *self = if bytes[0] & 0x0F == 8 {
                Self::Zlib(Box::new(ZlibDecoder::new(Vec::new())))
            } else {
                Self::Deflate(Box::new(DeflateDecoder::new(Vec::new())))
            };
        }
        Ok(match self {
            Self::Plain | Self::DeflateAtStart => bytes,
            Self::Gzip(decoder) => {
                // The library would wait for all of the head before it says that this is no gzip.
                if decoder.header().is_none()
                    && decoder.get_ref().is_empty()
                    && !b"\x1f\x8b".starts_with(&bytes[..bytes.len().min(2)])
                {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "incorrect header check",
                    ));
                }
                through(decoder, &bytes)?;
                std::mem::take(decoder.get_mut()).into()
            }
            Self::Zlib(decoder) => {
                through(decoder, &bytes)?;
                std::mem::take(decoder.get_mut()).into()
            }
            Self::Deflate(decoder) => {
                through(decoder, &bytes)?;
                std::mem::take(decoder.get_mut()).into()
            }
            Self::Brotli(decoder) => {
                through(decoder, &bytes)?;
                std::mem::take(decoder.get_mut()).into()
            }
            Self::Zstd(decoder) => {
                through(decoder, &bytes)?;
                std::mem::take(decoder.get_mut()).into()
            }
            Self::Chain(decoders) => {
                let mut bytes = bytes;
                for decoder in decoders {
                    bytes = decoder.decode(bytes)?;
                }
                bytes
            }
        })
    }
}

fn through<W: Write>(decoder: &mut W, bytes: &[u8]) -> io::Result<()> {
    decoder.write_all(bytes)?;
    decoder.flush()
}
