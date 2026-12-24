//! The compression of web sockets, `permessage-deflate` (RFC 7692). `tungstenite` has none: it sends a frame that is
//! ready, but it refuses a compressed one. So a [`Codec`] between `tungstenite` and the connection opens these frames,
//! and `flate2` does the compression.

use std::io::{self, Cursor, Write as _};

use flate2::{Compress, Compression, Decompress, FlushDecompress, Status, write::ZlibEncoder};
use hyper::{
    HeaderMap,
    body::Bytes,
    header::{self, HeaderValue},
};
use tokio_tungstenite::tungstenite::{
    Message,
    protocol::frame::{
        Frame, FrameHeader,
        coding::{Data, OpCode},
    },
};
use tokio_util::{
    bytes::{Buf as _, BytesMut},
    codec::{Decoder, FramedRead},
    io::StreamReader,
};

use super::socket::BoxedWire;

const NAME: &str = "permessage-deflate";
/// What a client asks for.
pub(super) const OFFER: &str = "permessage-deflate; client_max_window_bits";
/// A server compresses with a window of so many bits, and asks the client for the same.
const SERVER_WINDOW: u8 = 12;
const LARGEST_WINDOW: u8 = 15;
/// Each message ends with these bytes. They do not go over the wire.
const END: [u8; 4] = [0, 0, 0xff, 0xff];
/// So much room is there for each step.
const ROOM: usize = 16 * 1024;

/// How one side compresses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Way {
    /// The bits of its window.
    window: u8,
    /// Each message starts from nothing.
    forgets: bool,
}

/// What both sides agreed on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Deflate {
    own: Way,
    other: Way,
}

/// The name and the parameters of an extension.
type Extension = (String, Vec<(String, Option<String>)>);

/// The parameters of `permessage-deflate`.
#[derive(Default)]
struct Asked {
    server_forgets: bool,
    client_forgets: bool,
    server_window: Option<u8>,
    client_window: Option<u8>,
}

impl Asked {
    /// Nothing, if a parameter is wrong.
    fn new(parameters: &[(String, Option<String>)], of_client: bool) -> Option<Self> {
        let mut asked = Self::default();
        for (name, value) in parameters {
            let bits = || {
                let bits = value.as_deref()?.parse().ok()?;
                let is_shown = |bits: u8| value.as_deref() == Some(&bits.to_string());
                Some(bits).filter(|bits| (8..=LARGEST_WINDOW).contains(bits) && is_shown(*bits))
            };
            let is_new = match name.as_str() {
                "server_no_context_takeover" if value.is_none() => {
                    !std::mem::replace(&mut asked.server_forgets, true)
                }
                "client_no_context_takeover" if value.is_none() => {
                    !std::mem::replace(&mut asked.client_forgets, true)
                }
                "server_max_window_bits" => asked.server_window.replace(bits()?).is_none(),
                // A client that takes each window sends no value.
                "client_max_window_bits" if of_client && value.is_none() => {
                    asked.client_window.replace(LARGEST_WINDOW).is_none()
                }
                "client_max_window_bits" => asked.client_window.replace(bits()?).is_none(),
                _ => false,
            };
            if !is_new {
                return None;
            }
        }
        Some(asked)
    }

    /// How the server compresses, and how the client does.
    fn ways(&self) -> [Way; 2] {
        [
            (self.server_window, self.server_forgets),
            (self.client_window, self.client_forgets),
        ]
        .map(|(window, forgets)| Way {
            window: window.unwrap_or(LARGEST_WINDOW),
            forgets,
        })
    }
}

/// `zlib` cannot compress with the smallest window.
fn can_send(way: Way) -> bool {
    way.window > 8
}

/// The answer of a server to the request of a client, for its header and for this side. The error is the text of
/// `websockets` for a wrong header.
pub(super) fn accept(headers: &HeaderMap) -> Result<Option<(HeaderValue, Deflate)>, String> {
    let of_client = extensions(headers)?;
    Ok(of_client.into_iter().find_map(|(name, parameters)| {
        let mut asked = Asked::new(&parameters, true).filter(|_| name == NAME)?;
        let window = asked.server_window.unwrap_or(LARGEST_WINDOW);
        asked.server_window = Some(window.min(SERVER_WINDOW));
        asked.client_window = asked.client_window.map(|bits| bits.min(SERVER_WINDOW));
        let window = |name, bits: Option<u8>| bits.map(|bits| format!("{name}={bits}"));
        let word = |name: &str, is_set: bool| is_set.then(|| name.to_owned());
        let answer: Vec<_> = [
            Some(name),
            word("server_no_context_takeover", asked.server_forgets),
            word("client_no_context_takeover", asked.client_forgets),
            window("server_max_window_bits", asked.server_window),
            window("client_max_window_bits", asked.client_window),
        ]
        .into_iter()
        .flatten()
        .collect();
        let [own, other] = asked.ways();
        let answer = HeaderValue::try_from(answer.join("; ")).ok()?;
        can_send(own).then_some((answer, Deflate { own, other }))
    }))
}

/// What a server answered to a client of `websockets`. The error is the text of `websockets`.
pub(super) fn agree(is_asked: bool, headers: &HeaderMap) -> Result<Option<Deflate>, String> {
    if !is_asked && headers.contains_key(header::SEC_WEBSOCKET_EXTENSIONS) {
        return Err("no extensions supported".to_owned());
    }
    let mut agreed = None;
    for (name, parameters) in extensions(headers)? {
        let asked = Asked::new(&parameters, false).filter(|_| name == NAME && agreed.is_none());
        let ways = asked.map(|asked| asked.ways());
        let Some([other, own]) = ways.filter(|[_, own]| can_send(*own)) else {
            let shown: Vec<_> = parameters
                .iter()
                .map(|(name, value)| match value {
                    Some(value) => format!("('{name}', '{value}')"),
                    None => format!("('{name}', None)"),
                })
                .collect();
            let shown = shown.join(", ");
            return Err(format!(
                "Unsupported extension: name = {name}, params = [{shown}]"
            ));
        };
        agreed = Some(Deflate { own, other });
    }
    Ok(agreed)
}

/// Reads the headers for extensions as `websockets` does.
fn extensions(headers: &HeaderMap) -> Result<Vec<Extension>, String> {
    let mut found = Vec::new();
    for value in headers.get_all(header::SEC_WEBSOCKET_EXTENSIONS) {
        let text = String::from_utf8_lossy(value.as_bytes());
        let mut reader = Reader {
            header: &text,
            at: 0,
        };
        let mut read = || {
            while reader.skip(',') {}
            loop {
                found.push(reader.extension()?);
                if reader.rest().is_empty() {
                    return Ok(());
                }
                if !reader.skip(',') {
                    return Err(reader.wrong("expected comma"));
                }
                while reader.skip(',') {}
                if reader.rest().is_empty() {
                    return Ok(());
                }
            }
        };
        read().map_err(|why| format!("invalid Sec-WebSocket-Extensions header: {why}"))?;
    }
    Ok(found)
}

struct Reader<'a> {
    header: &'a str,
    at: usize,
}

impl Reader<'_> {
    fn rest(&self) -> &str {
        &self.header[self.at..]
    }

    fn wrong(&self, what: &str) -> String {
        format!("{what} at {} in {}", self.at, self.header)
    }

    /// Goes over so many bytes and the spaces after them.
    fn go(&mut self, length: usize) {
        self.at += length;
        let rest = self.rest();
        self.at += rest.len() - rest.trim_start_matches([' ', '\t']).len();
    }

    /// Goes over this letter, if it is the next one.
    fn skip(&mut self, letter: char) -> bool {
        let is_next = self.rest().starts_with(letter);
        if is_next {
            self.go(letter.len_utf8());
        }
        is_next
    }

    fn word(&mut self) -> Result<String, String> {
        let rest = self.rest();
        let length = rest.find(|letter| !is_of_word(letter));
        let word = rest[..length.unwrap_or(rest.len())].to_owned();
        if word.is_empty() {
            return Err(self.wrong("expected token"));
        }
        self.go(word.len());
        Ok(word)
    }

    fn quoted(&mut self) -> Result<String, String> {
        let mut word = String::new();
        let mut letters = self.rest().char_indices().skip(1);
        while let Some((at, letter)) = letters.next() {
            match letter {
                '"' if word.is_empty() || !word.chars().all(is_of_word) => {
                    return Err(self.wrong("invalid quoted header content"));
                }
                '"' => {
                    self.go(at + 1);
                    return Ok(word);
                }
                '\\' => word.extend(letters.next().map(|(_, letter)| letter)),
                letter => word.push(letter),
            }
        }
        Err(self.wrong("expected quoted string"))
    }

    fn extension(&mut self) -> Result<Extension, String> {
        let name = self.word()?;
        let mut parameters = Vec::new();
        while self.skip(';') {
            let name = self.word()?;
            let value = match self.skip('=') {
                false => None,
                true if self.rest().starts_with('"') => Some(self.quoted()?),
                true => Some(self.word()?),
            };
            parameters.push((name, value));
        }
        Ok((name, parameters))
    }
}

fn is_of_word(letter: char) -> bool {
    letter.is_ascii_alphanumeric() || "-!#$%&'*+.^_`|~".contains(letter)
}

/// What is wrong with a compressed frame.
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
}

fn after(known: usize) -> String {
    match known {
        0 => String::new(),
        known => format!("after reading {known} bytes "),
    }
}

/// Compresses the messages of this side.
pub(super) struct Zip {
    way: Way,
    encoder: ZlibEncoder<Vec<u8>>,
}

impl Zip {
    pub(super) fn new(deflate: Deflate) -> Self {
        let way = deflate.own;
        let encoder = Self::encoder(way);
        Self { way, encoder }
    }

    fn encoder(way: Way) -> ZlibEncoder<Vec<u8>> {
        let compress = Compress::new_with_window_bits(Compression::default(), false, way.window);
        ZlibEncoder::new_with_compress(Vec::new(), compress)
    }

    /// The frame for a message with data. Other messages stay as they are.
    pub(super) fn frame(&mut self, message: Message) -> io::Result<Message> {
        let (kind, bytes) = match message {
            Message::Text(text) => (Data::Text, Bytes::from(text)),
            Message::Binary(bytes) => (Data::Binary, bytes),
            other => return Ok(other),
        };
        if self.way.forgets {
            self.encoder = Self::encoder(self.way);
        }
        self.encoder.write_all(&bytes)?;
        self.encoder.flush()?;
        let mut zipped = std::mem::take(self.encoder.get_mut());
        zipped.truncate(zipped.len().saturating_sub(END.len()));
        if bytes.is_empty() {
            // The encoder writes nothing for nothing, but the other side needs the start of a block.
            zipped = vec![0];
        }
        let header = FrameHeader {
            rsv1: true,
            opcode: OpCode::Data(kind),
            ..FrameHeader::default()
        };
        Ok(Message::Frame(Frame::from_payload(header, zipped.into())))
    }
}

/// Opens the compressed frames of the other side. All others go on as they are, also wrong ones: `tungstenite` finds what
/// is wrong.
struct Unzip {
    way: Way,
    /// The most bytes of a message.
    most: usize,
    decoder: Decompress,
    /// The message has more frames, and they are compressed too.
    goes_on: bool,
    /// The bytes of the message before this frame.
    known: usize,
    /// So many of the next bytes go on as they are.
    passes: u64,
}

/// The connection for `tungstenite`.
pub(super) fn open(wire: BoxedWire, deflate: Deflate, most: Option<usize>) -> BoxedWire {
    let unzip = Unzip {
        way: deflate.other,
        most: most.unwrap_or(usize::MAX),
        decoder: Unzip::decoder(deflate.other),
        goes_on: false,
        known: 0,
        passes: 0,
    };
    let (from, to) = tokio::io::split(wire);
    let from = StreamReader::new(FramedRead::new(from, unzip));
    Box::new(tokio::io::join(from, to))
}

impl Unzip {
    fn decoder(way: Way) -> Decompress {
        // The library has no window of 8 bits. A larger one reads it too.
        Decompress::new_with_window_bits(false, way.window.max(9))
    }

    fn unzip(&mut self, mut bytes: &[u8], into: &mut Vec<u8>) -> Result<(), Fault> {
        loop {
            into.reserve(ROOM);
            let before = self.decoder.total_in();
            let sync = FlushDecompress::Sync;
            let status = self.decoder.decompress_vec(bytes, into, sync);
            let status = status.map_err(|_| Fault::Broken)?;
            let read = usize::try_from(self.decoder.total_in() - before);
            bytes = &bytes[read.unwrap_or(bytes.len())..];
            if into.len() > self.most.saturating_sub(self.known) {
                let (known, most) = (self.known, self.most);
                return Err(Fault::TooLarge { known, most });
            }
            let has_all = into.len() < into.capacity();
            if status == Status::StreamEnd || (bytes.is_empty() && has_all) {
                return Ok(());
            }
            if status == Status::BufError && has_all {
                return Err(Fault::Broken);
            }
        }
    }
}

impl Decoder for Unzip {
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
            let (is_first, is_zipped) = match header.opcode {
                OpCode::Data(Data::Text | Data::Binary) => (true, header.rsv1),
                OpCode::Data(Data::Continue) => (false, self.goes_on),
                _ => (false, false),
            };
            let all = usize::try_from(start.saturating_add(length)).unwrap_or(usize::MAX);
            // A frame that is too large even like this goes on, and `tungstenite` says so.
            let is_small = length <= self.most as u64;
            if is_zipped && is_small {
                if raw.len() < all {
                    return Ok(None);
                }
                let mut bytes = raw.split_to(all);
                bytes.advance(all - usize::try_from(length).unwrap_or(all));
                if let Some(mask) = &mut header.mask {
                    for (byte, key) in bytes.iter_mut().zip(mask.iter().cycle()) {
                        *byte ^= key;
                    }
                    *mask = [0; 4];
                }
                if is_first {
                    self.known = 0;
                    if self.way.forgets {
                        self.decoder = Self::decoder(self.way);
                    }
                }
                let mut opened = Vec::new();
                self.unzip(&bytes, &mut opened)
                    .and_then(|()| {
                        let end: &[u8] = if header.is_final { &END } else { &[] };
                        self.unzip(end, &mut opened)
                    })
                    .map_err(io::Error::other)?;
                self.known += opened.len();
                self.goes_on = !header.is_final;
                header.rsv1 = false;
                let mut frame = Vec::with_capacity(opened.len() + 14);
                let length = opened.len() as u64;
                header
                    .format(length, &mut frame)
                    .map_err(io::Error::other)?;
                frame.append(&mut opened);
                return Ok(Some(frame.into()));
            }
            self.goes_on &= !is_first;
            if is_zipped {
                // Without this bit, `tungstenite` looks at the length.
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
