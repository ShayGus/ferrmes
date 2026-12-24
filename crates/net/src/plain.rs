//! A connection as `uvicorn` treats it, where `hyper` does something else. `uvicorn` answers a request of HTTP/1.0 as one
//! of HTTP/1.1 and closes the connection, and its answer to a request that is no HTTP has a text.

use std::{
    io,
    pin::Pin,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    task::{Context, Poll, ready},
};

use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    net::TcpStream,
};
use tracing::warn;

/// The first line of a request is not longer.
const LONGEST_LINE: usize = 64 * 1024;

#[derive(Debug)]
pub struct Plain {
    wire: TcpStream,
    /// The first bytes, until their line has its end.
    start: Vec<u8>,
    is_started: bool,
    is_old: Arc<AtomicBool>,
    /// The answer in the place of the one from `hyper`, and how much of it is out.
    refusal: Option<(Vec<u8>, usize)>,
}

impl Plain {
    pub(super) fn new(wire: TcpStream) -> Self {
        Self {
            wire,
            start: Vec::new(),
            is_started: false,
            is_old: Arc::default(),
            refusal: None,
        }
    }

    pub(super) fn wire(&self) -> &TcpStream {
        &self.wire
    }

    /// Says if the request was one of HTTP/1.0.
    pub(super) fn is_old(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.is_old)
    }

    /// Reads until the first line is there.
    fn poll_start(&mut self, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        while !self.is_started {
            let mut bytes = [0; 4096];
            let mut piece = ReadBuf::new(&mut bytes);
            ready!(Pin::new(&mut self.wire).poll_read(context, &mut piece))?;
            let piece = piece.filled();
            let known = self.start.len();
            self.start.extend_from_slice(piece);
            let end = piece.iter().position(|letter| *letter == b'\n');
            self.is_started = end.is_some() || piece.is_empty() || self.start.len() > LONGEST_LINE;
            if let Some(end) = end {
                let line = &mut self.start[..known + end];
                let length = line.trim_ascii_end().len();
                if line[..length].ends_with(b" HTTP/1.0") {
                    line[length - 1] = b'1';
                    self.is_old.store(true, Ordering::Relaxed);
                }
            }
        }
        Poll::Ready(Ok(()))
    }

    fn poll_refusal(&mut self, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        while let Some((text, done)) = &mut self.refusal
            && *done < text.len()
        {
            *done += ready!(Pin::new(&mut self.wire).poll_write(context, &text[*done..]))?;
        }
        Poll::Ready(Ok(()))
    }
}

/// The answer of `uvicorn`, when this is the one that `hyper` gives to a request that it cannot read.
fn refusal(answer: &[u8]) -> Option<Vec<u8>> {
    let date = answer
        .strip_prefix(b"HTTP/1.1 400 Bad Request\r\nconnection: close\r\ncontent-length: 0\r\n")?
        .strip_suffix(b"\r\n\r\n")?;
    let is_date = date.starts_with(b"date: ") && !date.contains(&b'\n');
    let text = "Invalid HTTP request received.";
    is_date.then(|| {
        let head = format!(
            "HTTP/1.1 400 Bad Request\r\n{}\r\nserver: uvicorn\r\ncontent-type: text/plain; charset=utf-8\r\n\
             content-length: {}\r\nconnection: close\r\n\r\n{text}",
            String::from_utf8_lossy(date),
            text.len()
        );
        head.into_bytes()
    })
}

impl AsyncRead for Plain {
    fn poll_read(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
        into: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        ready!(this.poll_start(context))?;
        if this.start.is_empty() {
            return Pin::new(&mut this.wire).poll_read(context, into);
        }
        let length = this.start.len().min(into.remaining());
        into.put_slice(&this.start[..length]);
        this.start.drain(..length);
        Poll::Ready(Ok(()))
    }
}

impl AsyncWrite for Plain {
    fn poll_write(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        let this = self.get_mut();
        if let Some(text) = refusal(bytes) {
            warn!(target: "uvicorn.error", "Invalid HTTP request received.");
            this.refusal = Some((text, 0));
            return Poll::Ready(Ok(bytes.len()));
        }
        Pin::new(&mut this.wire).poll_write(context, bytes)
    }

    fn poll_flush(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        ready!(this.poll_refusal(context))?;
        Pin::new(&mut this.wire).poll_flush(context)
    }

    fn poll_shutdown(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        ready!(this.poll_refusal(context))?;
        Pin::new(&mut this.wire).poll_shutdown(context)
    }
}
