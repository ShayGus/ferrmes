//! What a request sends: bytes, a form, files, or a stream.

use std::{
    fmt, io,
    path::PathBuf,
    pin::Pin,
    sync::{Arc, Mutex},
    task::{Context, Poll},
};

use futures_util::{Stream, StreamExt};
use hyper::{
    body::Bytes,
    header::{self, HeaderMap, HeaderValue},
};
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use reqwest::multipart;
use tokio::fs::File;

use super::{activity::Activity, error::Library};

pub(super) type Pieces = Pin<Box<dyn Stream<Item = io::Result<Bytes>> + Send>>;

/// The connection takes so much in one step. A larger piece would hide that the server does not take it.
const AT_ONCE: usize = 64 * 1024;

/// The body of a request.
#[derive(Clone, Default)]
pub enum Body {
    #[default]
    None,
    Bytes(Bytes),
    /// `multipart/form-data`
    Form(Arc<Form>),
    /// It can go out only one time, so a redirect cannot repeat it.
    Stream(Arc<Mutex<Option<Pieces>>>),
}

impl fmt::Debug for Body {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        to.write_str(match self {
            Self::None => "None",
            Self::Bytes(_) => "Bytes",
            Self::Form(_) => "Form",
            Self::Stream(_) => "Stream",
        })
    }
}

impl Body {
    pub fn stream(pieces: impl Stream<Item = io::Result<Bytes>> + Send + 'static) -> Self {
        Self::Stream(Arc::new(Mutex::new(Some(Box::pin(pieces)))))
    }

    pub(super) fn is_empty(&self) -> bool {
        matches!(self, Self::None)
    }
}

/// The body on its way to the server. The connection takes the next piece when it has room for it, so the body knows how
/// far the request is.
pub(super) struct Frames {
    pieces: Pieces,
    /// The rest of the piece that goes out now.
    piece: Bytes,
    /// What is left. `None` is an unknown length, and the body goes out in chunks.
    length: Option<u64>,
    activity: Arc<Activity>,
}

impl Frames {
    pub(super) fn new(pieces: Pieces, length: Option<u64>, activity: Arc<Activity>) -> Self {
        Self {
            pieces,
            piece: Bytes::new(),
            length,
            activity,
        }
    }
}

impl Stream for Frames {
    type Item = io::Result<Bytes>;

    fn poll_next(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        while self.piece.is_empty() {
            match self.pieces.poll_next_unpin(context) {
                Poll::Pending => {
                    self.activity.waits();
                    return Poll::Pending;
                }
                Poll::Ready(Some(Ok(piece))) => self.piece = piece,
                Poll::Ready(end) => {
                    self.activity.is_sent();
                    return Poll::Ready(end);
                }
            }
        }
        let size = self.piece.len().min(AT_ONCE);
        let piece = self.piece.split_to(size);
        self.length = self.length.map(|left| left.saturating_sub(size as u64));
        if self.length == Some(0) {
            self.activity.is_sent();
        } else {
            self.activity.writes();
        }
        Poll::Ready(Some(Ok(piece)))
    }
}

/// `aiohttp.FormData` with files, or `data` and `files` of `httpx`. `reqwest` writes it.
#[derive(Debug)]
pub struct Form {
    library: Library,
    parts: Vec<Part>,
    /// `aiohttp` writes the name of a field with `%` codes, unless `quote_fields` is `False`.
    has_plain_names: bool,
}

#[derive(Clone, Debug)]
struct Part {
    name: String,
    file: Option<String>,
    kind: Option<String>,
    content: Content,
}

#[derive(Clone, Debug)]
enum Content {
    Bytes(Bytes),
    /// A file is read while it goes out, so its size does not count for the memory.
    File(PathBuf),
}

/// What `urllib.parse.quote(text, "")` keeps.
const PLAIN: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'_')
    .remove(b'.')
    .remove(b'-')
    .remove(b'~');

impl Form {
    pub fn new(library: Library) -> Self {
        Self {
            library,
            parts: Vec::new(),
            has_plain_names: false,
        }
    }

    /// `FormData(quote_fields=False)`: the names of files and fields go out as they are.
    pub fn with_plain_names(mut self) -> Self {
        self.has_plain_names = true;
        self
    }

    /// A field with a text.
    pub fn text(self, name: &str, value: impl Into<String>) -> Self {
        // Only `aiohttp` names the type of a text.
        let kind = (self.library != Library::Httpx).then_some("text/plain; charset=utf-8");
        self.part(name, None, kind, Content::Bytes(value.into().into()))
    }

    /// A field with its own type, for example JSON.
    pub fn typed(self, name: &str, value: impl Into<Bytes>, kind: &str) -> Self {
        self.part(name, None, Some(kind), Content::Bytes(value.into()))
    }

    /// A file from memory.
    pub fn bytes(self, name: &str, file: &str, bytes: impl Into<Bytes>, kind: &str) -> Self {
        self.part(name, Some(file), Some(kind), Content::Bytes(bytes.into()))
    }

    /// A file of this computer.
    pub fn file(self, name: &str, file: &str, path: impl Into<PathBuf>, kind: &str) -> Self {
        self.part(name, Some(file), Some(kind), Content::File(path.into()))
    }

    fn part(
        mut self,
        name: &str,
        file: Option<&str>,
        kind: Option<&str>,
        content: Content,
    ) -> Self {
        self.parts.push(Part {
            name: name.to_owned(),
            file: file.map(str::to_owned),
            kind: kind.map(str::to_owned),
            content,
        });
        self
    }

    /// The form for one request.
    pub(super) async fn build(&self) -> io::Result<multipart::Form> {
        let is_quoted = self.library != Library::Httpx && !self.has_plain_names;
        let is_simple = |name: &str| {
            let mut letters = name.chars();
            letters.all(|letter| letter == '\t' || (' '..='~').contains(&letter))
        };
        let form = multipart::Form::new();
        let mut form = if is_quoted && !self.parts.iter().all(|part| is_simple(&part.name)) {
            form.percent_encode_attr_chars()
        } else {
            form.percent_encode_noop()
        };
        for Part {
            name,
            file,
            kind,
            content,
        } in &self.parts
        {
            let mut part = match content {
                Content::Bytes(bytes) => {
                    multipart::Part::stream_with_length(bytes.clone(), bytes.len() as u64)
                }
                Content::File(path) => {
                    let file = File::open(path).await?;
                    let length = file.metadata().await?.len();
                    multipart::Part::stream_with_length(file, length)
                }
            };
            if let Some(kind) = kind {
                // `reqwest` takes only a right type here, and Python any text.
                part = if multipart::Part::text("").mime_str(kind).is_ok() {
                    part.mime_str(kind).map_err(io::Error::other)?
                } else {
                    let value = HeaderValue::from_str(kind).map_err(io::Error::other)?;
                    part.headers(HeaderMap::from_iter([(header::CONTENT_TYPE, value)]))
                };
            }
            if let Some(file) = file {
                // `reqwest` puts the slashes before `"` and `\`.
                part = part.file_name(match self.library {
                    Library::Httpx => as_html5(file),
                    _ if is_quoted => utf8_percent_encode(file, PLAIN).to_string(),
                    _ => without_lines(file),
                });
            }
            let slashed = |text: &str| text.replace('\\', "\\\\").replace('"', "\\\"");
            let name = match self.library {
                Library::Httpx => as_html5(name).replace('\\', "\\\\"),
                _ if is_quoted && !is_simple(name) => name.clone(),
                _ => without_lines(&slashed(name)),
            };
            form = form.part(name, part);
        }
        Ok(form)
    }
}

/// A line end in the name of a file must not start a new line of the head.
fn without_lines(text: &str) -> String {
    text.replace(['\r', '\n'], " ")
}

/// `_format_form_param` of `httpx`.
fn as_html5(text: &str) -> String {
    let replaced = |letter| match letter {
        '"' => "%22".to_owned(),
        '\0'..='\u{1f}' if letter != '\u{1b}' => format!("%{:02X}", u32::from(letter)),
        letter => letter.to_string(),
    };
    text.chars().map(replaced).collect()
}
