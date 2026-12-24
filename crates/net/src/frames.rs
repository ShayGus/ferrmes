//! What comes on a web socket, before `tungstenite` sees it. `tungstenite` cannot open compressed frames. It also gives
//! other words than the Python libraries for a text that is not UTF-8 and for a wrong goodbye, and it does not know each
//! code of a goodbye. So a [`Decoder`] between the connection and `tungstenite` looks at these frames.

use std::io::{self, Cursor};

use hyper::body::Bytes;
use tokio_tungstenite::tungstenite::protocol::{
    Role,
    frame::{
        FrameHeader,
        coding::{CloseCode, Control, Data, OpCode},
    },
};
use tokio_util::{
    bytes::{Buf as _, BytesMut},
    codec::{Decoder, FramedRead},
    io::StreamReader,
};

use super::{
    deflate::{Deflate, Unzip},
    error::Library,
    socket::BoxedWire,
};

/// What is wrong with a frame, in the words of the Python library.
#[derive(Debug, thiserror::Error)]
pub(super) enum Fault {
    #[error("decompression failed")]
    Broken,
    #[error("frame {}exceeds limit of {most} bytes", after(*.known))]
    TooLarge {
        /// The bytes of the message before this frame.
        known: usize,
        most: usize,
    },
    /// A message or the reason of a goodbye is not UTF-8.
    #[error("{why}")]
    NoText { why: String, is_goodbye: bool },
    #[error("{0}")]
    WrongGoodbye(String),
}

fn after(known: usize) -> String {
    match known {
        0 => String::new(),
        known => format!("after reading {known} bytes "),
    }
}

/// The other side says goodbye in a right way, but `tungstenite` would give another answer than the Python library. It
/// has the code and the reason.
#[derive(Clone, Debug, thiserror::Error)]
#[error("the other side says goodbye")]
pub(super) struct Goodbye(pub(super) Option<(u16, String)>);

/// What a message is.
#[derive(Clone, Copy)]
struct Kind {
    is_text: bool,
    is_zipped: bool,
}

/// Looks at the frames of the other side. Wrong ones go on as they are when `tungstenite` finds what is wrong.
struct Frames {
    /// The frames of a client have a mask.
    has_mask: bool,
    is_aiohttp: bool,
    /// The most bytes of a message.
    most: usize,
    unzip: Option<Unzip>,
    /// The last frame with data was the end of its message. `aiohttp` tells this in one of its errors.
    is_complete: bool,
    /// The message that has more frames.
    message: Option<Kind>,
    /// The end of a text, if it is a part of a letter, and the bytes of the message before it.
    letter: (Vec<u8>, usize),
    /// So many of the next bytes go on as they are.
    passes: u64,
}

/// The connection for `tungstenite`.
pub(super) fn open(
    wire: BoxedWire,
    role: Role,
    library: Library,
    deflate: Option<Deflate>,
    most: Option<usize>,
) -> BoxedWire {
    let most = most.unwrap_or(usize::MAX);
    let frames = Frames {
        has_mask: role == Role::Server,
        is_aiohttp: library == Library::Aiohttp,
        most,
        unzip: deflate.map(|deflate| Unzip::new(deflate, most)),
        is_complete: false,
        message: None,
        letter: (Vec::new(), 0),
        passes: 0,
    };
    let (from, to) = tokio::io::split(wire);
    let from = StreamReader::new(FramedRead::new(from, frames));
    Box::new(tokio::io::join(from, to))
}

impl Frames {
    /// Looks at the next bytes of a text message.
    fn read_text(&mut self, bytes: &[u8], is_first: bool, is_final: bool) -> Result<(), Fault> {
        if is_first {
            self.letter = (Vec::new(), 0);
        }
        let (letter, before) = &mut self.letter;
        let mut joined = std::mem::take(letter);
        let text = if joined.is_empty() {
            bytes
        } else {
            joined.extend_from_slice(bytes);
            &joined
        };
        match not_utf8(text) {
            None => *before += text.len(),
            Some((place, UNFINISHED)) if !is_final => {
                *before += place;
                *letter = text[place..].to_vec();
            }
            Some((place, why)) => {
                let place = *before + place;
                return Err(self.no_text(place, why, false));
            }
        }
        Ok(())
    }

    fn no_text(&self, place: usize, why: &str, is_goodbye: bool) -> Fault {
        let why = if self.is_aiohttp {
            "Invalid UTF-8 text message".to_owned()
        } else {
            format!("{why} at position {place}")
        };
        Fault::NoText { why, is_goodbye }
    }

    fn read_goodbye(&self, bytes: &[u8]) -> io::Result<()> {
        let wrong = |why| Err(io::Error::other(Fault::WrongGoodbye(why)));
        let Some((code, reason)) = bytes.split_first_chunk() else {
            return match bytes {
                [] if self.is_aiohttp => Err(io::Error::other(Goodbye(None))),
                [] => Ok(()),
                _ if self.is_aiohttp => {
                    let shown = match bytes {
                        b"'" => "\"'\"".to_owned(),
                        b"\"" => "'\"'".to_owned(),
                        bytes => format!("'{}'", bytes.escape_ascii()),
                    };
                    let is_complete = if self.is_complete { "True" } else { "False" };
                    wrong(format!("Invalid close frame: {is_complete} 8 b{shown}"))
                }
                _ => wrong("close frame too short".to_owned()),
            };
        };
        let code = u16::from_be_bytes(*code);
        if self.is_aiohttp && !matches!(code, 1000..=1003 | 1006..=1014 | 3000..) {
            return wrong(format!("Invalid close code: {code}"));
        }
        if let Some((place, why)) = not_utf8(reason) {
            return Err(io::Error::other(self.no_text(place, why, true)));
        }
        if !self.is_aiohttp && !matches!(code, 1000..=1003 | 1007..=1014 | 3000..=4999) {
            return wrong("invalid status code".to_owned());
        }
        // `aiohttp` does not send the same code back.
        if self.is_aiohttp || !CloseCode::from(code).is_allowed() {
            let reason = String::from_utf8_lossy(reason).into_owned();
            return Err(io::Error::other(Goodbye(Some((code, reason)))));
        }
        Ok(())
    }
}

/// What Python says when a letter is not complete.
const UNFINISHED: &str = "unexpected end of data";

/// The first place that is not UTF-8, and what Python says about it.
fn not_utf8(bytes: &[u8]) -> Option<(usize, &'static str)> {
    let error = str::from_utf8(bytes).err()?;
    let place = error.valid_up_to();
    let why = match (error.error_len(), bytes.get(place)) {
        (None, _) => UNFINISHED,
        (_, Some(0xc2..=0xf4)) => "invalid continuation byte",
        _ => "invalid start byte",
    };
    Some((place, why))
}

impl Decoder for Frames {
    type Item = Bytes;
    type Error = io::Error;

    fn decode(&mut self, raw: &mut BytesMut) -> io::Result<Option<Bytes>> {
        if raw.is_empty() {
            return Ok(None);
        }
        if self.passes == 0 {
            let mut cursor = Cursor::new(&raw[..]);
            let (mut header, length) = match FrameHeader::parse(&mut cursor) {
                Ok(Some(found)) => found,
                Ok(None) => return Ok(None),
                Err(_) => (FrameHeader::default(), u64::MAX),
            };
            let start = cursor.position();
            let (message, is_first) = match header.opcode {
                OpCode::Data(kind @ (Data::Text | Data::Binary)) if self.message.is_none() => {
                    let kind = Kind {
                        is_text: kind == Data::Text,
                        is_zipped: header.rsv1 && self.unzip.is_some(),
                    };
                    (Some(kind), true)
                }
                OpCode::Data(Data::Continue) => (self.message, false),
                _ => (None, false),
            };
            let is_zipped = message.is_some_and(|message| message.is_zipped);
            if is_zipped && is_first {
                // `tungstenite` does not know this bit.
                header.rsv1 = false;
            }
            let is_text = message.is_some_and(|message| message.is_text);
            let is_control = matches!(header.opcode, OpCode::Control(_));
            let is_goodbye = header.opcode == OpCode::Control(Control::Close) && header.is_final;
            let has_mask = header.mask.is_some() == self.has_mask;
            let is_right = (has_mask || self.is_aiohttp)
                && !(header.rsv1 || header.rsv2 || header.rsv3)
                && length <= if is_control { 125 } else { self.most as u64 };
            let is_read = is_right && (is_zipped || is_text || is_goodbye || !has_mask);
            let all = usize::try_from(start.saturating_add(length)).unwrap_or(usize::MAX);
            if is_read && raw.len() < all {
                return Ok(None);
            }
            if !is_control {
                self.is_complete = header.is_final;
                self.message = message.filter(|_| !header.is_final);
            }
            if is_read {
                let mut bytes = raw.split_to(all);
                bytes.advance(all - usize::try_from(length).unwrap_or(all));
                if let Some(mask) = header.mask {
                    for (byte, key) in bytes.iter_mut().zip(mask.iter().cycle()) {
                        *byte ^= key;
                    }
                }
                // This mask changes nothing. `aiohttp` does not look if there is one.
                header.mask = self.has_mask.then_some([0; 4]);
                let bytes = match &mut self.unzip {
                    Some(unzip) if is_zipped => unzip
                        .open(&bytes, is_first, header.is_final)
                        .map_err(io::Error::other)?,
                    _ => bytes.into(),
                };
                if is_goodbye {
                    self.read_goodbye(&bytes)?;
                } else if is_text {
                    self.read_text(&bytes, is_first, header.is_final)
                        .map_err(io::Error::other)?;
                }
                let mut frame = Vec::with_capacity(bytes.len() + 14);
                header
                    .format(bytes.len() as u64, &mut frame)
                    .map_err(io::Error::other)?;
                frame.extend(bytes);
                return Ok(Some(frame.into()));
            }
            if is_zipped && is_first {
                raw[0] &= !0x40;
            }
            self.passes = start.saturating_add(length);
        }
        let length = usize::try_from(self.passes).unwrap_or(usize::MAX);
        let piece = raw.split_to(length.min(raw.len()));
        self.passes -= piece.len() as u64;
        Ok(Some(piece.freeze()))
    }

    /// The connection can end within a frame.
    fn decode_eof(&mut self, raw: &mut BytesMut) -> io::Result<Option<Bytes>> {
        self.decode(raw)
    }
}
