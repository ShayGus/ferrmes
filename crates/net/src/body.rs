//! What a request sends: bytes, a form, files, or a stream.

use std::{
    fmt, io,
    path::PathBuf,
    pin::Pin,
    sync::{Arc, Mutex, PoisonError},
    task::{Context, Poll, ready},
};

use futures_util::{Stream, StreamExt, TryStreamExt, stream};
use hyper::body::{self, Bytes, Frame, SizeHint};
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use tokio::fs::File;
use tokio_util::io::ReaderStream;
use uuid::Uuid;

use super::{activity::Activity, error::Library};

type Pieces = Pin<Box<dyn Stream<Item = io::Result<Bytes>> + Send>>;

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

    /// The bytes for one connection. `None` means that the stream was used before.
    pub(super) async fn frames(&self, activity: Arc<Activity>) -> io::Result<Option<Frames>> {
        let (pieces, length): (Pieces, _) = match self {
            Self::None => (Box::pin(stream::empty()), Some(0)),
            Self::Bytes(bytes) => {
                let length = bytes.len() as u64;
                (Box::pin(stream::iter([Ok(bytes.clone())])), Some(length))
            }
            Self::Form(form) => (form.pieces(), Some(form.length().await?)),
            Self::Stream(pieces) => {
                let pieces = pieces.lock().unwrap_or_else(PoisonError::into_inner).take();
                let Some(pieces) = pieces else {
                    return Ok(None);
                };
                (pieces, None)
            }
        };
        let is_empty = length == Some(0);
        if is_empty {
            activity.is_sent();
        }
        Ok(Some(Frames {
            pieces,
            length,
            is_done: is_empty,
            activity,
        }))
    }
}

/// The body on its way to the server. It tells the connection when the last byte is out.
pub(super) struct Frames {
    pieces: Pieces,
    /// What is left. `None` is an unknown length, and the body goes out in chunks.
    length: Option<u64>,
    is_done: bool,
    activity: Arc<Activity>,
}

impl fmt::Debug for Frames {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        to.debug_struct("Frames")
            .field("length", &self.length)
            .finish_non_exhaustive()
    }
}

impl body::Body for Frames {
    type Data = Bytes;
    type Error = io::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
    ) -> Poll<Option<io::Result<Frame<Bytes>>>> {
        if self.is_done {
            return Poll::Ready(None);
        }
        let next = ready!(self.pieces.poll_next_unpin(context));
        if let (Some(Ok(bytes)), Some(length)) = (&next, self.length) {
            self.length = Some(length.saturating_sub(bytes.len() as u64));
        }
        if next.is_none() || self.length == Some(0) {
            self.is_done = true;
            self.activity.is_sent();
        }
        Poll::Ready(next.map(|piece| piece.map(Frame::data)))
    }

    fn is_end_stream(&self) -> bool {
        self.is_done
    }

    fn size_hint(&self) -> SizeHint {
        self.length
            .map_or_else(SizeHint::default, SizeHint::with_exact)
    }
}

/// `aiohttp.FormData` with files, or `data` and `files` of `httpx`.
#[derive(Debug)]
pub struct Form {
    library: Library,
    boundary: String,
    parts: Vec<Part>,
    /// `aiohttp` writes the name of a field with `%` codes, unless `quote_fields` is `False`.
    has_plain_names: bool,
}

#[derive(Clone, Debug)]
struct Part {
    head: String,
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
            boundary: Uuid::new_v4().simple().to_string(),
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
        let kind = kind.map_or_else(String::new, |kind| format!("Content-Type: {kind}\r\n"));
        let place = self.place(name, file);
        let head = match self.library {
            Library::Httpx => format!("{place}{kind}"),
            Library::Aiohttp | Library::Websockets => format!("{kind}{place}"),
        };
        self.parts.push(Part { head, content });
        self
    }

    /// `Content-Disposition`
    fn place(&self, name: &str, file: Option<&str>) -> String {
        let mut line = "Content-Disposition: form-data".to_owned();
        let mut add = |key: &str, text: &str| {
            let slashed = || text.replace('\\', "\\\\").replace('"', "\\\"");
            let is_simple = text
                .chars()
                .all(|letter| letter == '\t' || (' '..='~').contains(&letter));
            let more = match self.library {
                Library::Httpx => format!("; {key}=\"{}\"", as_html5(text)),
                _ if self.has_plain_names => format!("; {key}=\"{}\"", without_lines(&slashed())),
                _ if key == "filename" => {
                    format!("; {key}=\"{}\"", utf8_percent_encode(text, PLAIN))
                }
                _ if is_simple => format!("; {key}=\"{}\"", slashed()),
                _ => format!("; {key}*=utf-8''{}", utf8_percent_encode(text, PLAIN)),
            };
            line += &more;
        };
        add("name", name);
        if let Some(file) = file {
            add("filename", file);
        }
        line + "\r\n"
    }

    pub(super) fn content_type(&self) -> String {
        format!("multipart/form-data; boundary={}", self.boundary)
    }

    fn start(&self, part: &Part) -> String {
        format!("--{}\r\n{}\r\n", self.boundary, part.head)
    }

    fn end(&self) -> String {
        format!("--{}--\r\n", self.boundary)
    }

    async fn length(&self) -> io::Result<u64> {
        let mut length = self.end().len() as u64;
        for part in &self.parts {
            let content = match &part.content {
                Content::Bytes(bytes) => bytes.len() as u64,
                Content::File(path) => tokio::fs::metadata(path).await?.len(),
            };
            length += self.start(part).len() as u64 + content + 2;
        }
        Ok(length)
    }

    fn pieces(&self) -> Pieces {
        let mut pieces: Vec<Pieces> = Vec::new();
        for part in &self.parts {
            pieces.push(one(self.start(part)));
            pieces.push(match &part.content {
                Content::Bytes(bytes) => Box::pin(stream::iter([Ok(bytes.clone())])),
                Content::File(path) => {
                    let path = path.clone();
                    let open = async move {
                        Ok::<_, io::Error>(ReaderStream::with_capacity(
                            File::open(path).await?,
                            64 * 1024,
                        ))
                    };
                    Box::pin(stream::once(open).try_flatten())
                }
            });
            pieces.push(one("\r\n".to_owned()));
        }
        pieces.push(one(self.end()));
        Box::pin(stream::iter(pieces).flatten())
    }
}

fn one(text: String) -> Pieces {
    Box::pin(stream::iter([Ok(text.into())]))
}

/// A line end in the name of a file must not start a new line of the head.
fn without_lines(text: &str) -> String {
    text.replace(['\r', '\n'], " ")
}

/// `_format_form_param` of `httpx`.
fn as_html5(text: &str) -> String {
    let replaced = |letter| match letter {
        '"' => "%22".to_owned(),
        '\\' => "\\\\".to_owned(),
        '\0'..='\u{1f}' if letter != '\u{1b}' => format!("%{:02X}", u32::from(letter)),
        letter => letter.to_string(),
    };
    text.chars().map(replaced).collect()
}
