//! The compression of web sockets, `permessage-deflate` (RFC 7692). `tungstenite` has none: it sends a frame that is
//! ready, but it refuses a compressed one. So [`super::frames`] opens these frames before `tungstenite` sees them, and
//! `flate2` does the compression.

use std::io::{self, Write as _};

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

use super::{
    frames::Fault,
    handshake::{Reader, Refusal},
};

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

/// The answer of a server to the request of a client, for its header and for this side.
pub(super) fn accept(headers: &HeaderMap) -> Result<Option<(HeaderValue, Deflate)>, Refusal> {
    let of_client = Reader::extensions(headers)?;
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

/// What a server answered to a client of `websockets`.
pub(super) fn agree(is_asked: bool, headers: &HeaderMap) -> Result<Option<Deflate>, Refusal> {
    if !is_asked && headers.contains_key(header::SEC_WEBSOCKET_EXTENSIONS) {
        return Err(Refusal::negotiation("no extensions supported"));
    }
    let mut agreed = None;
    for (name, parameters) in Reader::extensions(headers)? {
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
            return Err(Refusal::negotiation(format!(
                "Unsupported extension: name = {name}, params = [{shown}]"
            )));
        };
        agreed = Some(Deflate { own, other });
    }
    Ok(agreed)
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

/// Opens the compressed messages of the other side.
pub(super) struct Unzip {
    way: Way,
    /// The most bytes of a message.
    most: usize,
    decoder: Decompress,
}

impl Unzip {
    pub(super) fn new(deflate: Deflate, most: usize) -> Self {
        Self {
            way: deflate.other,
            most,
            decoder: Self::decoder(deflate.other),
        }
    }

    fn decoder(way: Way) -> Decompress {
        // The library has no window of 8 bits. A larger one reads it too.
        Decompress::new_with_window_bits(false, way.window.max(9))
    }

    /// Adds the content of a frame to its message.
    pub(super) fn open(
        &mut self,
        bytes: &[u8],
        is_first: bool,
        is_final: bool,
        message: &mut Vec<u8>,
    ) -> Result<(), Fault> {
        if is_first && self.way.forgets {
            self.decoder = Self::decoder(self.way);
        }
        let known = (!is_first).then_some(message.len());
        self.unzip(bytes, known, message)?;
        if is_final {
            self.unzip(&END, known, message)?;
        }
        Ok(())
    }

    fn unzip(
        &mut self,
        mut bytes: &[u8],
        known: Option<usize>,
        into: &mut Vec<u8>,
    ) -> Result<(), Fault> {
        loop {
            into.reserve(ROOM);
            let before = self.decoder.total_in();
            let sync = FlushDecompress::Sync;
            let status = self.decoder.decompress_vec(bytes, into, sync);
            let status = status.map_err(|_| Fault::broken())?;
            let read = usize::try_from(self.decoder.total_in() - before);
            bytes = &bytes[read.unwrap_or(bytes.len())..];
            if into.len() > self.most {
                return Err(Fault::too_large(None, known, self.most));
            }
            let has_all = into.len() < into.capacity();
            if status == Status::StreamEnd || (bytes.is_empty() && has_all) {
                return Ok(());
            }
            if status == Status::BufError && has_all {
                return Err(Fault::broken());
            }
        }
    }
}
