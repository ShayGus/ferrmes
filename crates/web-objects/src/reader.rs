//! The body of an answer, in the pieces that Python asks for.

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};

use encoding_rs::{CoderResult, Decoder, Encoding, UTF_8};
use ferrmes_net::{
    error::Library,
    reply::Reply,
    server::{
        self,
        axum::body::{Body, BodyDataStream, HttpBody as _},
    },
};
use ferrmes_objects::{Args, Error, Object, Result, Val, World};
use futures_util::{StreamExt as _, future::BoxFuture};
use hyper::body::Bytes;
use tokio::sync::Mutex as Turn;

use crate::common::{answer, itself, lock, lost, raise};

pub(crate) struct Reader {
    library: Library,
    url: String,
    source: Turn<Option<Source>>,
    /// What came, and what nobody took yet.
    kept: Mutex<Bytes>,
}

/// Where the bytes come from.
enum Source {
    Reply(Box<Reply>),
    /// A request to our own server.
    Request(BodyDataStream),
}

impl Reader {
    pub(crate) fn new(library: Library, reply: Reply) -> Self {
        let url = reply.url().to_string();
        Self {
            library,
            url,
            source: Turn::new(Some(Source::Reply(Box::new(reply)))),
            kept: Mutex::default(),
        }
    }

    /// Bytes that are here already.
    pub(crate) fn of_bytes(bytes: &[u8]) -> Self {
        let kept = Mutex::new(Bytes::copy_from_slice(bytes));
        Self {
            library: Library::Httpx,
            url: String::new(),
            source: Turn::new(None),
            kept,
        }
    }

    pub(crate) fn empty() -> Self {
        Self::of_bytes(b"")
    }

    /// The body of a request to our own server.
    pub(crate) fn of_body(body: Body) -> Self {
        let source = (!body.is_end_stream()).then(|| Source::Request(body.into_data_stream()));
        Self {
            library: Library::Aiohttp,
            source: Turn::new(source),
            ..Self::empty()
        }
    }

    /// The next bytes. `None` is the end.
    pub(crate) async fn more(&self) -> Result<Option<Bytes>> {
        let kept = std::mem::take(&mut *lock(&self.kept));
        if !kept.is_empty() {
            return Ok(Some(kept));
        }
        let mut source = self.source.lock().await;
        let next = match source.as_mut() {
            None => return Ok(None),
            Some(Source::Reply(reply)) => {
                let next = reply.chunk().await;
                next.map_err(|error| lost(&error, self.library, &self.url))
            }
            Some(Source::Request(body)) => {
                let next = body.next().await.transpose();
                next.map_err(|_| {
                    raise(
                        "aiohttp.client_exceptions:ClientConnectionResetError",
                        "Connection lost",
                    )
                })
            }
        };
        if !matches!(next, Ok(Some(_))) {
            // The connection can take the next request, or it is broken.
            *source = None;
        }
        next
    }

    /// Gives the bytes as they came, also when they are packed.
    pub(crate) async fn leave_packed(&self) {
        if let Some(Source::Reply(reply)) = self.source.lock().await.as_mut() {
            reply.leave_packed();
        }
    }

    /// Nobody wants the rest of the body of a request.
    pub(crate) async fn drop_rest(&self) {
        if let Some(Source::Request(body)) = self.source.lock().await.take() {
            server::drop_rest(body);
        }
    }

    fn keep(&self, bytes: Bytes) {
        *lock(&self.kept) = bytes;
    }

    /// Not more than so many bytes, and nothing at the end.
    async fn up_to(&self, most: usize) -> Result<Bytes> {
        let Some(mut bytes) = self.more().await? else {
            return Ok(Bytes::new());
        };
        if bytes.len() > most {
            self.keep(bytes.split_off(most));
        }
        Ok(bytes)
    }

    /// So many bytes, and fewer only at the end.
    pub(crate) async fn exactly(&self, count: usize) -> Result<Vec<u8>> {
        let mut all = Vec::new();
        while all.len() < count {
            let more = self.up_to(count - all.len()).await?;
            if more.is_empty() {
                break;
            }
            all.extend_from_slice(&more);
        }
        Ok(all)
    }

    /// One line with its end.
    async fn line(&self) -> Result<Vec<u8>> {
        let mut line = Vec::new();
        while let Some(mut bytes) = self.more().await? {
            if let Some(end) = bytes.iter().position(|byte| *byte == b'\n') {
                self.keep(bytes.split_off(end + 1));
                line.extend_from_slice(&bytes);
                break;
            }
            line.extend_from_slice(&bytes);
        }
        Ok(line)
    }

    /// Everything until the end.
    pub(crate) async fn all(&self) -> Result<Vec<u8>> {
        let mut all = Vec::new();
        while let Some(bytes) = self.more().await? {
            all.extend_from_slice(&bytes);
        }
        Ok(all)
    }

    /// Ends the connection if the rest of the body did not come yet.
    pub(crate) async fn close(&self) {
        *self.source.lock().await = None;
    }

    pub(crate) fn is_at_end(&self) -> bool {
        lock(&self.kept).is_empty() && self.source.try_lock().is_ok_and(|source| source.is_none())
    }
}

/// `response.content` of `aiohttp`.
pub(crate) struct Content(pub(crate) Arc<Reader>);

impl Object for Content {
    fn class(&self) -> &'static str {
        "aiohttp.streams:StreamReader"
    }

    fn has(&self, name: &str) -> bool {
        [
            "read",
            "readany",
            "readline",
            "readexactly",
            "iter_chunked",
            "iter_any",
            "at_eof",
            "is_eof",
            "__aiter__",
        ]
        .contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let reader = Arc::clone(&self.0);
            let count = args
                .get(0, "n")
                .and_then(Val::int)
                .and_then(|count| usize::try_from(count).ok());
            Ok(match name {
                "read" => world.later(async move {
                    let bytes = match count {
                        Some(count) => reader.up_to(count).await?.to_vec(),
                        None => reader.all().await?,
                    };
                    Ok(bytes.into())
                }),
                "readany" => world.later(async move {
                    Ok(reader.more().await?.unwrap_or_default().to_vec().into())
                }),
                "readline" => world.later(async move { Ok(reader.line().await?.into()) }),
                "readexactly" => world.later(async move {
                    let count = count.unwrap_or_default();
                    let bytes = reader.exactly(count).await?;
                    if bytes.len() < count {
                        let text = format!(
                            "{} bytes read on a total of {count} expected bytes",
                            bytes.len()
                        );
                        return Err(Error::new("asyncio.exceptions:IncompleteReadError", text)
                            .with("partial", bytes)
                            .with("expected", count));
                    }
                    Ok(bytes.into())
                }),
                "iter_chunked" => Pieces::of(reader, Cut::UpTo(count.unwrap_or(usize::MAX)), true),
                "iter_any" => Pieces::of(reader, Cut::Any, true),
                "__aiter__" => Pieces::of(reader, Cut::BytesOfLine, true),
                "at_eof" | "is_eof" => reader.is_at_end().into(),
                _ => {
                    return Err(Error::new(
                        "builtins:AttributeError",
                        format!("'StreamReader' object has no attribute '{name}'"),
                    ));
                }
            })
        })
    }
}

/// How a loop over the body gets its pieces.
pub(crate) enum Cut {
    /// As they come.
    Any,
    UpTo(usize),
    /// Only the last piece can be shorter.
    Exactly(usize),
    /// The line with its end, as bytes.
    BytesOfLine,
    Text(Letters),
    /// The lines without their ends.
    Lines(Letters, Lines),
}

/// Bytes as text. A letter can be in two pieces.
pub(crate) struct Letters(Mutex<Option<Decoder>>);

impl Letters {
    pub(crate) fn new(encoding: &str) -> Self {
        let encoding = Encoding::for_label(encoding.as_bytes()).unwrap_or(UTF_8);
        Self(Mutex::new(Some(
            encoding.new_decoder_without_bom_handling(),
        )))
    }

    /// `None` is the end.
    fn text(&self, bytes: Option<&[u8]>) -> String {
        let mut place = lock(&self.0);
        // After the end there is no more text.
        let Some(decoder) = place.as_mut() else {
            return String::new();
        };
        let source = bytes.unwrap_or_default();
        let mut text =
            String::with_capacity(decoder.max_utf8_buffer_length(source.len()).unwrap_or(16));
        let (result, ..) = decoder.decode_to_string(source, &mut text, bytes.is_none());
        debug_assert_eq!(
            result,
            CoderResult::InputEmpty,
            "the text has room for everything"
        );
        if bytes.is_none() {
            *place = None;
        }
        text
    }
}

/// The lines of a text that comes in pieces, cut as `str.splitlines` does.
#[derive(Default)]
pub(crate) struct Lines(Mutex<(String, VecDeque<String>)>);

impl Lines {
    fn add(&self, text: &str, is_end: bool) {
        let mut state = lock(&self.0);
        let (rest, lines) = &mut *state;
        rest.push_str(text);
        let is_line_end = |letter: char| {
            matches!(
                letter,
                '\n' | '\r' | '\x0b' | '\x0c' | '\x1c'
                    ..='\x1e' | '\u{85}' | '\u{2028}' | '\u{2029}'
            )
        };
        while let Some(end) = rest.find(is_line_end) {
            let after = &rest[end..];
            if after == "\r" && !is_end {
                // The other half of this line end can come later.
                return;
            }
            let length = if after.starts_with("\r\n") {
                2
            } else {
                after.chars().next().map_or(1, char::len_utf8)
            };
            let next = rest.split_off(end + length);
            let mut line = std::mem::replace(rest, next);
            line.truncate(end);
            lines.push_back(line);
        }
        if is_end && !rest.is_empty() {
            lines.push_back(std::mem::take(rest));
        }
    }

    fn next(&self) -> Option<String> {
        lock(&self.0).1.pop_front()
    }
}

/// A loop over the body: `async for`, or `for` with the client without `async`.
pub(crate) struct Pieces {
    reader: Arc<Reader>,
    cut: Cut,
    is_async: bool,
}

impl Pieces {
    pub(crate) fn of(reader: Arc<Reader>, cut: Cut, is_async: bool) -> Val {
        Val::object(Self {
            reader,
            cut,
            is_async,
        })
    }

    async fn next(&self) -> Result<Option<Val>> {
        let some = |bytes: Vec<u8>| (!bytes.is_empty()).then(|| bytes.into());
        Ok(match &self.cut {
            Cut::Any => self.reader.more().await?.map(|bytes| bytes.to_vec().into()),
            Cut::UpTo(most) => some(self.reader.up_to(*most).await?.to_vec()),
            Cut::Exactly(count) => some(self.reader.exactly(*count).await?),
            Cut::BytesOfLine => some(self.reader.line().await?),
            Cut::Text(letters) => loop {
                let bytes = self.reader.more().await?;
                let text = letters.text(bytes.as_deref());
                if !text.is_empty() {
                    break Some(text.into());
                }
                if bytes.is_none() {
                    break None;
                }
            },
            Cut::Lines(letters, lines) => loop {
                if let Some(line) = lines.next() {
                    break Some(line.into());
                }
                let bytes = self.reader.more().await?;
                lines.add(&letters.text(bytes.as_deref()), bytes.is_none());
                if bytes.is_none() {
                    break lines.next().map(Val::from);
                }
            },
        })
    }
}

impl Object for Pieces {
    fn class(&self) -> &'static str {
        if self.is_async {
            "builtins:async_generator"
        } else {
            "builtins:generator"
        }
    }

    fn has(&self, name: &str) -> bool {
        let names = if self.is_async {
            ["__aiter__", "__anext__", "aclose"]
        } else {
            ["__iter__", "__next__", "close"]
        };
        names.contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        _: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let is_async = self.is_async;
            match name {
                "__aiter__" | "__iter__" => Ok(itself(&self)),
                "__anext__" | "__next__" => {
                    let end = if is_async {
                        "builtins:StopAsyncIteration"
                    } else {
                        "builtins:StopIteration"
                    };
                    answer(is_async, world, async move {
                        self.next()
                            .await?
                            .ok_or_else(|| Error::with_args(end, Vec::new()))
                    })
                    .await
                }
                "aclose" | "close" => {
                    answer(is_async, world, async move {
                        self.reader.close().await;
                        Ok(Val::None)
                    })
                    .await
                }
                _ => Err(Error::new(
                    "builtins:AttributeError",
                    format!("'async_generator' object has no attribute '{name}'"),
                )),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::Lines;

    #[test]
    fn lines_come_as_from_splitlines() {
        let lines = Lines::default();
        let mut seen = Vec::new();
        for (text, is_end) in [
            ("a\r", false),
            ("\nb\n\nc", false),
            ("d\r", false),
            ("e\u{2028}f", false),
            ("", true),
        ] {
            lines.add(text, is_end);
            seen.extend(std::iter::from_fn(|| lines.next()));
        }
        assert_eq!(seen, ["a", "b", "", "cd", "e", "f"]);
    }
}
