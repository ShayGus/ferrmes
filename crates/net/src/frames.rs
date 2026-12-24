//! What comes on a web socket, before `tungstenite` sees it. `tungstenite` cannot open compressed frames, and for wrong
//! frames, texts and goodbyes it has other rules and words than the Python libraries. So a [`Decoder`] between the
//! connection and `tungstenite` checks each frame as they do. It puts the frames of a message together, because Python
//! looks at a text only when it is complete, and it keeps each goodbye for this side to answer.

use std::io;

use futures_util::StreamExt;
use hyper::body::Bytes;
use tokio_tungstenite::tungstenite::protocol::{
    Role,
    frame::{
        FrameHeader,
        coding::{Control, Data, OpCode},
    },
};
use tokio_util::{
    bytes::BytesMut,
    codec::{Decoder, FramedRead},
    io::StreamReader,
};

use super::{
    deflate::{Deflate, Unzip},
    error::Library,
    socket::BoxedWire,
};

/// The bit of the first frame of a compressed message.
const ZIPPED: u8 = 0x40;

const WRONG: u16 = 1002;
const NO_TEXT: u16 = 1007;
const TOO_LARGE: u16 = 1009;

/// What is wrong with a frame, in the words of the Python library.
#[derive(Clone, Debug, thiserror::Error)]
#[error("{why}")]
pub(super) struct Fault {
    /// The code for the goodbye of this side.
    pub(super) code: u16,
    pub(super) why: String,
    /// A text message is not UTF-8. Python sees that later than each other fault: when somebody reads the message.
    pub(super) is_in_text: bool,
    /// The goodbye that came at the wrong time.
    pub(super) goodbye: Option<(u16, String)>,
}

impl Fault {
    pub(super) fn new(code: u16, why: impl Into<String>) -> Self {
        Self {
            code,
            why: why.into(),
            is_in_text: false,
            goodbye: None,
        }
    }

    pub(super) fn broken() -> Self {
        Self::new(WRONG, "decompression failed")
    }

    /// `PayloadTooBig` of `websockets`: the bytes of this frame, and the bytes of the message before it.
    pub(super) fn too_large(size: Option<u64>, known: Option<usize>, most: usize) -> Self {
        let size = size.map(|size| format!("with {size} bytes "));
        let known = known.map(|known| format!("after reading {known} bytes "));
        let (size, known) = (size.unwrap_or_default(), known.unwrap_or_default());
        Self::new(
            TOO_LARGE,
            format!("frame {size}{known}exceeds limit of {most} bytes"),
        )
    }
}

/// The other side says goodbye, with this code and this reason.
#[derive(Clone, Debug, thiserror::Error)]
#[error("the other side says goodbye")]
pub(super) struct Goodbye(pub(super) Option<(u16, String)>);

/// A message that has more frames.
struct Message {
    kind: Data,
    is_zipped: bool,
    bytes: Vec<u8>,
}

/// Looks at the frames of the other side.
struct Frames {
    /// The side of this program.
    role: Role,
    is_aiohttp: bool,
    /// The most bytes of a message.
    most: usize,
    unzip: Option<Unzip>,
    message: Option<Message>,
    /// The last frame with data was the end of its message. `aiohttp` tells this in one of its errors.
    is_complete: bool,
    /// `websockets` does not look at what comes after a goodbye or a fault.
    is_over: bool,
}

/// The connection for `tungstenite`. An error with a [`Fault`] or a [`Goodbye`] ends its work.
pub(super) fn open(
    wire: BoxedWire,
    role: Role,
    library: Library,
    deflate: Option<Deflate>,
    most: Option<usize>,
) -> BoxedWire {
    let most = most.unwrap_or(usize::MAX);
    let frames = Frames {
        role,
        is_aiohttp: library == Library::Aiohttp,
        most,
        unzip: deflate.map(|deflate| Unzip::new(deflate, most)),
        message: None,
        is_complete: false,
        is_over: false,
    };
    let (from, to) = tokio::io::split(wire);
    let from = FramedRead::new(from, frames).map(Result::flatten);
    let from = StreamReader::new(from);
    Box::new(tokio::io::join(from, to))
}

/// The first two bytes of a frame.
#[derive(Clone, Copy)]
struct Start {
    is_final: bool,
    /// The reserved bits: [`ZIPPED`], and two that nobody uses.
    reserved: u8,
    opcode: OpCode,
    has_mask: bool,
    /// The length, or the kind of the length that follows.
    length: u8,
}

impl Start {
    fn new([first, second]: [u8; 2]) -> Self {
        Self {
            is_final: first & 0x80 != 0,
            reserved: first & 0x70,
            opcode: OpCode::from(first & 0x0f),
            has_mask: second & 0x80 != 0,
            length: second & 0x7f,
        }
    }

    fn is_control(self) -> bool {
        matches!(self.opcode, OpCode::Control(_))
    }

    fn is_unknown(self) -> bool {
        matches!(
            self.opcode,
            OpCode::Control(Control::Reserved(_)) | OpCode::Data(Data::Reserved(_))
        )
    }

    /// The length and the bytes until the mask, as soon as they are there.
    fn length(self, raw: &[u8]) -> Option<(u64, usize)> {
        let rest = raw.get(2..)?;
        match self.length {
            126 => {
                let (length, _) = rest.split_first_chunk()?;
                Some((u16::from_be_bytes(*length).into(), 4))
            }
            127 => {
                let (length, _) = rest.split_first_chunk()?;
                Some((u64::from_be_bytes(*length), 10))
            }
            length => Some((length.into(), 2)),
        }
    }
}

impl Frames {
    /// The frames of a client have a mask.
    fn has_mask(&self) -> bool {
        self.role == Role::Server
    }

    /// What Python sees in the first two bytes.
    fn check_start(&self, start: Start) -> Result<(), Fault> {
        let wrong = |why: &str| Err(Fault::new(WRONG, why));
        if !self.is_aiohttp {
            return if start.is_unknown() {
                wrong("invalid opcode")
            } else if start.has_mask != self.has_mask() {
                wrong("incorrect masking")
            } else {
                Ok(())
            };
        }
        if start.reserved != 0 {
            wrong("Received frame with non-zero reserved bits")
        } else if start.is_unknown() {
            let opcode = u8::from(start.opcode);
            wrong(&format!("Unexpected opcode={opcode}"))
        } else if start.is_control() && !start.is_final {
            wrong("Received fragmented control frame")
        } else if start.is_control() && start.length > 125 {
            wrong("Control frame payload cannot be larger than 125 bytes")
        } else {
            Ok(())
        }
    }

    fn check_length(&self, start: Start, length: u64) -> Result<(), Fault> {
        let known = self.message.as_ref().map(|message| message.bytes.len());
        let room = self.most.saturating_sub(known.unwrap_or(0)) as u64;
        if !self.is_aiohttp && length > room {
            return Err(Fault::too_large(Some(length), known, self.most));
        }
        if self.is_aiohttp && !start.is_control() && length >= room {
            let size = length.saturating_add(known.unwrap_or(0) as u64);
            let why = format!("Message size {size} exceeds limit {}", self.most);
            return Err(Fault::new(TOO_LARGE, why));
        }
        Ok(())
    }

    /// What `websockets` sees when all of the frame is there.
    fn check_frame(&self, start: Start, length: u64) -> Result<(), Fault> {
        let can_be_zipped =
            self.unzip.is_some() && matches!(start.opcode, OpCode::Data(Data::Text | Data::Binary));
        let known = if can_be_zipped { ZIPPED } else { 0 };
        let why = if start.reserved & !known != 0 {
            "reserved bits must be 0"
        } else if start.is_control() && length > 125 {
            "control frame too long"
        } else if start.is_control() && !start.is_final {
            "fragmented control frame"
        } else {
            return Ok(());
        };
        Err(Fault::new(WRONG, why))
    }

    /// The message, when this frame is its last one.
    fn read_data(
        &mut self,
        kind: Data,
        start: Start,
        bytes: &[u8],
    ) -> Result<Option<(Data, Vec<u8>)>, Fault> {
        self.is_complete = start.is_final;
        let is_first = kind != Data::Continue;
        let mut message = match (is_first, self.message.take()) {
            (true, None) => Message {
                kind,
                is_zipped: start.reserved == ZIPPED,
                bytes: Vec::new(),
            },
            (false, Some(message)) => message,
            // `aiohttp` knows only by its bytes that a message has begun.
            (true, Some(begun)) if self.is_aiohttp && start.is_final && begun.bytes.is_empty() => {
                self.message = Some(begun);
                return self.read_text(kind, bytes.to_vec()).map(Some);
            }
            (true, Some(_)) => {
                let code = u8::from(OpCode::Data(kind));
                let why = if self.is_aiohttp {
                    format!("The opcode in non-fin frame is expected to be zero, got {code}")
                } else {
                    "expected a continuation frame".to_owned()
                };
                return Err(Fault::new(WRONG, why));
            }
            (false, None) => {
                let why = if self.is_aiohttp {
                    "Continuation frame for non started message"
                } else {
                    "unexpected continuation frame"
                };
                return Err(Fault::new(WRONG, why));
            }
        };
        match &mut self.unzip {
            Some(unzip) if message.is_zipped => {
                unzip.open(bytes, is_first, start.is_final, &mut message.bytes)?;
            }
            _ => message.bytes.extend_from_slice(bytes),
        }
        if start.is_final {
            return self.read_text(message.kind, message.bytes).map(Some);
        }
        self.message = Some(message);
        Ok(None)
    }

    fn read_text(&self, kind: Data, bytes: Vec<u8>) -> Result<(Data, Vec<u8>), Fault> {
        if kind == Data::Text {
            self.check_text(&bytes).map_err(|fault| Fault {
                is_in_text: true,
                ..fault
            })?;
        }
        Ok((kind, bytes))
    }

    fn check_text(&self, bytes: &[u8]) -> Result<(), Fault> {
        let Err(error) = str::from_utf8(bytes) else {
            return Ok(());
        };
        if self.is_aiohttp {
            return Err(Fault::new(NO_TEXT, "Invalid UTF-8 text message"));
        }
        let place = error.valid_up_to();
        let why = match (error.error_len(), bytes.get(place)) {
            (None, _) => "unexpected end of data",
            (_, Some(0xc2..=0xf4)) => "invalid continuation byte",
            _ => "invalid start byte",
        };
        Err(Fault::new(NO_TEXT, format!("{why} at position {place}")))
    }

    fn read_goodbye(&self, bytes: &[u8]) -> Result<Goodbye, Fault> {
        let wrong = |why: String| Err(Fault::new(WRONG, why));
        let end = match bytes.split_first_chunk() {
            None if bytes.is_empty() => None,
            None if self.is_aiohttp => {
                let shown = match bytes {
                    b"'" => "\"'\"".to_owned(),
                    b"\"" => "'\"'".to_owned(),
                    bytes => format!("'{}'", bytes.escape_ascii()),
                };
                let is_complete = if self.is_complete { "True" } else { "False" };
                return wrong(format!("Invalid close frame: {is_complete} 8 b{shown}"));
            }
            None => return wrong("close frame too short".to_owned()),
            Some((code, reason)) => {
                let code = u16::from_be_bytes(*code);
                if self.is_aiohttp && !matches!(code, 1000..=1003 | 1006..=1014 | 3000..) {
                    return wrong(format!("Invalid close code: {code}"));
                }
                self.check_text(reason)?;
                if !self.is_aiohttp && !matches!(code, 1000..=1003 | 1007..=1014 | 3000..=4999) {
                    return wrong("invalid status code".to_owned());
                }
                Some((code, String::from_utf8_lossy(reason).into_owned()))
            }
        };
        if self.message.is_some() && !self.is_aiohttp {
            return Err(Fault {
                goodbye: Some(end.unwrap_or((1005, String::new()))),
                ..Fault::new(WRONG, "incomplete fragmented message")
            });
        }
        Ok(Goodbye(end))
    }

    /// Reads one frame. The result is what `tungstenite` gets for it.
    fn read(&mut self, raw: &mut BytesMut) -> io::Result<Option<Bytes>> {
        let Some(start) = raw.first_chunk().copied().map(Start::new) else {
            return Ok(None);
        };
        self.check_start(start).map_err(io::Error::other)?;
        let Some((length, before)) = start.length(raw) else {
            return Ok(None);
        };
        self.check_length(start, length).map_err(io::Error::other)?;
        let before = before + if start.has_mask { 4 } else { 0 };
        let all = usize::try_from(length).map_or(usize::MAX, |size| before.saturating_add(size));
        if raw.len() < all {
            return Ok(None);
        }
        let mut bytes = raw.split_to(all);
        let head = bytes.split_to(before);
        if start.has_mask {
            for (byte, key) in bytes.iter_mut().zip(head[before - 4..].iter().cycle()) {
                *byte ^= key;
            }
        }
        if !self.is_aiohttp {
            self.check_frame(start, length).map_err(io::Error::other)?;
        }
        match start.opcode {
            OpCode::Control(Control::Close) => {
                let goodbye = self.read_goodbye(&bytes).map_err(io::Error::other)?;
                Err(io::Error::other(goodbye))
            }
            OpCode::Control(_) => self.frame(start.opcode, &bytes).map(Some),
            OpCode::Data(kind) => {
                let message = self.read_data(kind, start, &bytes);
                match message.map_err(io::Error::other)? {
                    Some((kind, bytes)) => self.frame(OpCode::Data(kind), &bytes).map(Some),
                    // An empty piece goes nowhere.
                    None => Ok(Some(Bytes::new())),
                }
            }
        }
    }

    /// A frame for `tungstenite`, with a mask that changes nothing.
    fn frame(&self, opcode: OpCode, bytes: &[u8]) -> io::Result<Bytes> {
        let header = FrameHeader {
            opcode,
            mask: self.has_mask().then_some([0; 4]),
            ..FrameHeader::default()
        };
        let mut frame = Vec::with_capacity(bytes.len() + 14);
        header
            .format(bytes.len() as u64, &mut frame)
            .map_err(io::Error::other)?;
        frame.extend_from_slice(bytes);
        Ok(frame.into())
    }
}

/// A fault is an item, because after an error of its own a [`FramedRead`] does not read any more.
impl Decoder for Frames {
    type Item = io::Result<Bytes>;
    type Error = io::Error;

    fn decode(&mut self, raw: &mut BytesMut) -> io::Result<Option<io::Result<Bytes>>> {
        if self.is_over {
            raw.clear();
            return Ok(None);
        }
        let mut read = self.read(raw);
        if !self.is_aiohttp {
            // Python reads all that came in one piece before somebody looks at the text.
            while read.as_ref().is_err_and(is_in_text) {
                match self.read(raw) {
                    Ok(None) => break,
                    Err(later) if !is_in_text(&later) => read = Err(later),
                    _ => {}
                }
            }
            self.is_over = read.is_err();
        }
        Ok(read.transpose())
    }

    /// The connection can end within a frame.
    fn decode_eof(&mut self, raw: &mut BytesMut) -> io::Result<Option<io::Result<Bytes>>> {
        self.decode(raw)
    }
}

fn is_in_text(error: &io::Error) -> bool {
    let fault = error.get_ref().and_then(|error| error.downcast_ref());
    fault.is_some_and(|fault: &Fault| fault.is_in_text)
}
