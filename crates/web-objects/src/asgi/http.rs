//! One request over HTTP.

use std::{
    io,
    sync::{Arc, Mutex},
};

use ferrmes_net::server::axum::{
    body::{Body, Bytes},
    http::HeaderMap,
    response::Response,
};
use ferrmes_objects::{Result, Val};
use futures_util::stream;
use http_body_util::BodyExt as _;
use hyper::body::Body as _;
use tokio::sync::{Mutex as Turn, mpsc, oneshot};
use tokio_util::sync::{CancellationToken, DropGuard};
use tracing::error;

use super::{Exchange, LOG, broken, kind_of, message, part, start_of, unexpected};
use crate::common::lock;

/// A request with its answer.
pub(crate) struct Http {
    /// `None` after its end.
    body: Turn<Option<Body>>,
    answer: Mutex<Answer>,
    /// The headers of the server itself.
    own: HeaderMap,
    /// The answer is out, or the client is gone.
    over: CancellationToken,
}

type Pieces = mpsc::Receiver<io::Result<Bytes>>;

enum Answer {
    New(oneshot::Sender<(Response<()>, Pieces)>),
    Open(mpsc::Sender<io::Result<Bytes>>),
    Done,
}

impl Http {
    /// The request, and its answer. The answer has these headers of the server.
    pub(crate) fn open(
        body: Body,
        own: HeaderMap,
    ) -> (Arc<Self>, impl Future<Output = Response> + Send) {
        let (way, answer) = oneshot::channel();
        let over = CancellationToken::new();
        // The server drops the answer when the client is gone, and the guard with it.
        let guard = over.clone().drop_guard();
        let request = Self {
            body: Turn::new(Some(body)),
            answer: Mutex::new(Answer::New(way)),
            own: own.clone(),
            over,
        };
        let answer = async move {
            let Ok((start, pieces)) = answer.await else {
                let mut answer = broken();
                answer.headers_mut().extend(own);
                return answer;
            };
            let next = async |(mut pieces, guard): (Pieces, DropGuard)| {
                Some((pieces.recv().await?, (pieces, guard)))
            };
            start.map(|()| Body::from_stream(stream::unfold((pieces, guard), next)))
        };
        (Arc::new(request), answer)
    }
}

impl Exchange for Http {
    async fn receive(&self) -> Result {
        let mut body = self.body.lock().await;
        while let Some(open) = &mut *body {
            let piece = tokio::select! {
                piece = open.frame() => piece,
                () = self.over.cancelled() => break,
            };
            let (bytes, has_more) = match piece {
                Some(Ok(piece)) => match piece.into_data() {
                    Ok(bytes) => (bytes, !open.is_end_stream()),
                    // Headers after the body. Nobody reads them.
                    Err(_) => continue,
                },
                Some(Err(_)) => return Ok(message("http.disconnect", [])),
                None => (Bytes::new(), false),
            };
            if !has_more {
                *body = None;
            }
            let bytes = Val::Bytes(bytes.as_ref().into());
            let fields = [("body", bytes), ("more_body", has_more.into())];
            return Ok(message("http.request", fields));
        }
        drop(body);
        self.over.cancelled().await;
        Ok(message("http.disconnect", []))
    }

    async fn send(&self, message: Val) -> Result<()> {
        let kind = kind_of(&message);
        let pieces = {
            let mut answer = lock(&self.answer);
            if let Answer::New(_) = &*answer {
                if kind != "http.response.start" {
                    let text =
                        format!("Expected ASGI message 'http.response.start', but got '{kind}'.");
                    return Err(unexpected(text));
                }
                let (status, headers) = start_of(&message, self.own.clone())?;
                let (pieces, written) = mpsc::channel(1);
                let mut start = Response::new(());
                (*start.status_mut(), *start.headers_mut()) = (status, headers);
                if let Answer::New(way) = std::mem::replace(&mut *answer, Answer::Open(pieces)) {
                    // The client can be gone already.
                    way.send((start, written)).ok();
                }
                return Ok(());
            }
            match &*answer {
                Answer::Open(pieces) if kind == "http.response.body" => pieces.clone(),
                Answer::Open(_) => {
                    let text =
                        format!("Expected ASGI message 'http.response.body', but got '{kind}'.");
                    return Err(unexpected(text));
                }
                _ => {
                    let text = format!(
                        "Unexpected ASGI message '{kind}' sent, after response already completed."
                    );
                    return Err(unexpected(text));
                }
            }
        };
        let bytes = part(&message, "body");
        if let Some(bytes) = bytes
            .as_ref()
            .and_then(Val::bytes)
            .filter(|bytes| !bytes.is_empty())
        {
            // A client that is gone does not stop the application.
            pieces.send(Ok(Bytes::copy_from_slice(bytes))).await.ok();
        }
        if !part(&message, "more_body").is_some_and(|more| more.is_true()) {
            *lock(&self.answer) = Answer::Done;
        }
        Ok(())
    }
}

impl Http {
    /// The client is gone, or it has its answer.
    pub(crate) fn is_over(&self) -> bool {
        self.over.is_cancelled()
    }

    /// The application ended.
    pub(crate) async fn end(&self, is_failed: bool) {
        let answer = std::mem::replace(&mut *lock(&self.answer), Answer::Done);
        match answer {
            // The client gets the usual answer for an error.
            Answer::New(_) => {
                if !is_failed && !self.over.is_cancelled() {
                    error!(target: LOG, "ASGI callable returned without starting response.");
                }
            }
            Answer::Open(pieces) => {
                if !is_failed && !self.over.is_cancelled() {
                    error!(target: LOG, "ASGI callable returned without completing response.");
                }
                // The client must not take the body for a whole one.
                let why = io::Error::other("the body has no end");
                pieces.send(Err(why)).await.ok();
            }
            Answer::Done => {}
        }
    }
}
