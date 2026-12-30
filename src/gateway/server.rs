//! The WebSocket `/api/ws`, where the clients open chats and send messages.

use std::{
    net::SocketAddr,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use axum::{
    Json, Router,
    extract::{
        ConnectInfo, Request as HttpRequest, State, WebSocketUpgrade,
        ws::{CloseCode, CloseFrame, Message, WebSocket, close_code},
    },
    http::{HeaderMap, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::get,
    serve::{IncomingStream, Listener as AxumListener},
};
use futures_util::{Sink, SinkExt, StreamExt, stream::SplitStream};
use tokio::{
    net::{TcpListener, TcpStream},
    sync::mpsc,
    time::timeout,
};
use tokio_util::sync::CancellationToken;

use super::{
    Gateway, TIME_TO_SAY_GOODBYE,
    outbox::Outbox,
    plugins::Plugins,
    python_gate,
    rpc::{Client, Refusal, Request},
    wire::PROTOCOL,
};

const TICKET_PREFIX: &str = "hermes-gateway-ticket.";
/// The longest message from a client, as in Hermes.
const LONGEST_FRAME: usize = 8 * 1024 * 1024;
/// A client that does not take a frame in this time gets nothing more, as in Hermes.
const LONGEST_SEND: Duration = Duration::from_secs(30);
/// How many requests can wait for the ones before them, as in Hermes. Then the gateway reads no more of them.
const MOST_REQUESTS: usize = 256;
const MOST_URGENT_REQUESTS: usize = 8;
/// When there is no room for a request in this time, the gateway ends the connection, as Hermes does.
const LONGEST_WAIT_FOR_ROOM: Duration = Duration::from_secs(60);

struct Listener {
    port: TcpListener,
    hang_up: CancellationToken,
}

impl AxumListener for Listener {
    type Io = python_gate::Stream<TcpStream>;
    type Addr = SocketAddr;

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        let (stream, address) = AxumListener::accept(&mut self.port).await;
        let stream = python_gate::Stream::new(stream, self.hang_up.clone());
        (stream, address)
    }

    fn local_addr(&self) -> std::io::Result<Self::Addr> {
        self.port.local_addr()
    }
}

#[derive(Clone)]
struct Peer {
    address: SocketAddr,
    had_a_request: Arc<AtomicBool>,
}

impl axum::extract::connect_info::Connected<IncomingStream<'_, Listener>> for Peer {
    fn connect_info(stream: IncomingStream<'_, Listener>) -> Self {
        Self {
            address: *stream.remote_addr(),
            had_a_request: stream.io().had_a_request(),
        }
    }
}

pub(super) fn start(
    gateway: Arc<Gateway>,
    plugins: Arc<Plugins>,
    listener: TcpListener,
) -> impl Future<Output = ()> {
    let shutdown = gateway.hang_up.clone().cancelled_owned();
    let listener = Listener {
        port: listener,
        hang_up: gateway.hang_up.clone(),
    };
    let clients = router(gateway, plugins).into_make_service_with_connect_info::<Peer>();
    let server = axum::serve(listener, clients).with_graceful_shutdown(shutdown);
    let task = tokio::spawn(async move {
        if let Err(error) = server.await {
            tracing::error!(target: "gateway.run", "The network port failed: {error}");
        }
    });
    async move {
        if let Err(error) = task.await {
            tracing::error!(target: "gateway.run", "HTTP server task failed: {error}");
        }
    }
}

fn router(gateway: Arc<Gateway>, plugins: Arc<Plugins>) -> Router {
    Router::new()
        .route("/api/ws", get(connect))
        .layer(middleware::from_fn_with_state(
            (Arc::clone(&gateway), plugins),
            admit,
        ))
        .with_state(gateway)
}

async fn admit(
    State((gateway, plugins)): State<(Arc<Gateway>, Arc<Plugins>)>,
    ConnectInfo(peer): ConnectInfo<Peer>,
    request: HttpRequest,
    next: Next,
) -> Response {
    peer.had_a_request.store(true, Ordering::Relaxed);
    let websocket = request
        .headers()
        .get(header::UPGRADE)
        .is_some_and(|value| value.as_bytes().eq_ignore_ascii_case(b"websocket"));
    let state = gateway.runtime_state();
    if state != "ready" {
        return if websocket {
            StatusCode::FORBIDDEN.into_response()
        } else {
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(serde_json::json!({"error": "gateway_not_ready", "state": state})),
            )
                .into_response()
        };
    }
    if !websocket {
        gateway.used.notify_one();
        if request.method() == axum::http::Method::GET && request.uri().path() == "/api/status" {
            // Uvicorn cancels a status reader still waiting on the plugin manager after its graceful shutdown window.
            let shutdown = async {
                gateway.hang_up.cancelled().await;
                tokio::time::sleep(TIME_TO_SAY_GOODBYE).await;
            };
            tokio::select! {
                () = plugins.wait_for_reloads() => {}
                () = shutdown => {
                    return (StatusCode::INTERNAL_SERVER_ERROR, "Internal Server Error").into_response();
                }
            }
        }
    }
    next.run(request).await
}

async fn connect(
    State(gateway): State<Arc<Gateway>>,
    ConnectInfo(Peer { address: peer, .. }): ConnectInfo<Peer>,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> Response {
    // The connection counts from here, so that the gateway does not stop between ticket and chat.
    let connection = gateway.connections.token();
    // A browser always sends `Origin`. No web page can use this gateway.
    let is_browser = headers.contains_key(header::ORIGIN);
    let is_for_us = headers
        .get(header::HOST)
        .is_some_and(|host| host == gateway.host.as_str());
    let ticket = upgrade
        .requested_protocols()
        .find_map(|protocol| protocol.to_str().ok()?.strip_prefix(TICKET_PREFIX));
    if gateway.runtime_state() != "ready"
        || is_browser
        || !is_for_us
        || !ticket.is_some_and(|ticket| gateway.tickets.redeem(ticket))
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    upgrade
        .protocols([PROTOCOL])
        .max_message_size(LONGEST_FRAME)
        .max_frame_size(LONGEST_FRAME)
        .on_upgrade(async move |socket| {
            tracing::info!(target: "tui_gateway.ws", "ws accepted peer={peer}");
            let mut seen = Seen::default();
            let ended = converse(socket, &gateway, peer, &mut seen).await;
            let reason = match (ended, seen.reason) {
                (_, Some(reason)) => reason,
                (Err(error), None) => format!("connection_failed({error})"),
                (Ok(()), None) => "closed_by_gateway".to_owned(),
            };
            tracing::info!(
                target: "tui_gateway.ws",
                "ws closed peer={peer} reason={reason} messages={} parse_errors={}",
                seen.messages,
                seen.parse_errors
            );
            drop(connection);
            // The time without work begins again.
            gateway.used.notify_one();
        })
}

/// What the log says about a connection at its end.
#[derive(Default)]
struct Seen {
    messages: usize,
    parse_errors: usize,
    /// Why it ended, if there is more to say than that the gateway ended it.
    reason: Option<String>,
}

/// The code and the reason of the last message to the client. `None` when the client has gone.
type Goodbye = Option<(CloseCode, &'static str)>;

/// Talks to the client until one side closes the connection.
async fn converse(
    socket: WebSocket,
    gateway: &Arc<Gateway>,
    peer: SocketAddr,
    seen: &mut Seen,
) -> Result<(), axum::Error> {
    let (mut to_client, mut from_client) = socket.split();
    let outbox = Outbox::default();
    let client = Client::new(Arc::clone(gateway), outbox.clone());
    client.greet();
    // A client that does not read can still send requests.
    let goodbye = tokio::select! {
        goodbye = send_all(&outbox, &mut to_client, &gateway.hang_up, peer) => goodbye,
        goodbye = receive_all(&client, &outbox, &mut from_client, &gateway.drain, peer, seen) => goodbye,
    };
    client.leave_all();
    let Some((code, reason)) = goodbye? else {
        return Ok(());
    };
    let reason = reason.into();
    let last = to_client.send(Message::Close(Some(CloseFrame { code, reason })));
    // A client that does not read does not take this message too.
    timeout(TIME_TO_SAY_GOODBYE, last).await.unwrap_or(Ok(()))
}

/// Sends what waits for the client.
async fn send_all(
    outbox: &Outbox,
    to_client: &mut (impl Sink<Message, Error = axum::Error> + Unpin),
    hang_up: &CancellationToken,
    peer: SocketAddr,
) -> Result<Goodbye, axum::Error> {
    loop {
        let frames = tokio::select! {
            // The waiting frames come first, so that a client gets all of them before the end.
            biased;
            frames = outbox.take() => frames,
            () = hang_up.cancelled() => return Ok(Some((close_code::RESTART, ""))),
        };
        let mut frames = frames.into_iter();
        while let Some(frame) = frames.next() {
            if !outbox.is_current(&frame) {
                continue;
            }
            let is_answer = frame.is_answer();
            let send = to_client.send(Message::Text(frame.text));
            if let Some(sent) = python_gate::timeout(LONGEST_SEND, send).await {
                sent?;
            } else {
                tracing::warn!(
                    target: "tui_gateway.ws",
                    "ws send deadline exceeded (socket stalled, loop responsive) peer={peer} \
                     deadline={:?}s — closing",
                    LONGEST_SEND.as_secs_f64()
                );
                let mut not_sent = frames.chain(outbox.close());
                if is_answer || not_sent.any(|frame| frame.is_answer()) {
                    return Ok(None);
                }
                return give_up(to_client, hang_up).await;
            }
            if is_answer {
                outbox.answer_is_sent();
            }
        }
    }
}

/// Sends only the close message to a client that took no event in time.
///
/// As in Hermes, the client is not gone yet, so its turns go on. It is gone when it takes this message,
/// ends the connection or asks for something, because it cannot get an answer.
async fn give_up(
    to_client: &mut (impl Sink<Message, Error = axum::Error> + Unpin),
    hang_up: &CancellationToken,
) -> Result<Goodbye, axum::Error> {
    let close = CloseFrame {
        code: close_code::ERROR,
        reason: "".into(),
    };
    tokio::select! {
        sent = to_client.send(Message::Close(Some(close))) => sent?,
        () = hang_up.cancelled() => {}
    }
    Ok(None)
}

/// Does what the client asks for.
///
/// Keep interrupts independent of ordinary requests while preserving reply order within each queue.
/// Handle pings in the reader so they can bypass both queues.
async fn receive_all(
    client: &Client,
    outbox: &Outbox,
    from_client: &mut SplitStream<WebSocket>,
    drain: &CancellationToken,
    peer: SocketAddr,
    seen: &mut Seen,
) -> Result<Goodbye, axum::Error> {
    let (current, current_urgent) = (Mutex::default(), Mutex::default());
    let (requests, waiting) = Lane::new("pending.put", MOST_REQUESTS, &current, peer);
    let (urgent_requests, waiting_urgent) = Lane::new(
        "control_pending.put",
        MOST_URGENT_REQUESTS,
        &current_urgent,
        peer,
    );
    let read = async {
        // When this ends, the requests that wait are still done.
        let (requests, urgent_requests) = (requests, urgent_requests);
        while let Some(message) = from_client.next().await {
            // A client that only listens still sees the end of its turn.
            if drain.is_cancelled() {
                return Err(Ending::With(Some((close_code::NORMAL, ""))));
            }
            let text = match message.map_err(Ending::Broken)? {
                Message::Text(text) => text,
                // Hermes cannot read it, and ends the connection.
                Message::Binary(_) => {
                    tracing::error!(target: "tui_gateway.ws", "ws receive failed peer={peer}: no text");
                    return Err(Ending::With(Some((close_code::NORMAL, ""))));
                }
                Message::Ping(_) | Message::Pong(_) => continue,
                Message::Close(frame) => {
                    // The code of a client that gives none, as in Python.
                    let (code, reason) =
                        frame.map_or((1005, "".into()), |frame| (frame.code, frame.reason));
                    seen.reason = Some(format!("client_disconnect(code={code},reason={reason})"));
                    break;
                }
            };
            if text.trim().is_empty() {
                continue;
            }
            seen.messages += 1;
            match Request::read(&text) {
                Err(refusal @ Refusal::NotJson) => {
                    // The text of a person can be in the message, so it is not in the log.
                    seen.parse_errors += 1;
                    tracing::warn!(
                        target: "tui_gateway.ws",
                        "ws parse error peer={peer} index={}",
                        seen.messages
                    );
                    client.refuse(refusal);
                }
                Ok(request) if request.is_for_a_question() => {
                    client.answer_question(&request);
                    continue;
                }
                Ok(request) if request.is_done_at_once() => client.handle(&request).await,
                request => {
                    let is_urgent = request.as_ref().is_ok_and(Request::is_urgent);
                    let lane = if is_urgent {
                        &urgent_requests
                    } else {
                        &requests
                    };
                    if let Err(ending) = lane.put(request).await {
                        seen.reason = Some("dispatch_lane_stalled".to_owned());
                        return Err(ending);
                    }
                    continue;
                }
            }
            wait_for_the_client(outbox).await?;
        }
        Ok(())
    };
    let done = tokio::try_join!(
        read,
        do_in_order(client, outbox, waiting, &current, peer),
        do_in_order(client, outbox, waiting_urgent, &current_urgent, peer),
    );
    match done {
        Ok(_) => Ok(None),
        Err(Ending::With(goodbye)) => Ok(goodbye),
        Err(Ending::Broken(error)) => Err(error),
    }
}

/// Why no more requests of a client are done.
enum Ending {
    With(Goodbye),
    Broken(axum::Error),
}

/// A request, or JSON that is none. That one waits too, so that the answers have the order of the frames.
type Frame = Result<Request, Refusal>;
/// What the log says about the request that is done now.
type Current = Mutex<Option<String>>;

/// The requests that wait for the ones before them.
struct Lane<'a> {
    /// The name in the log.
    name: &'static str,
    frames: mpsc::Sender<Frame>,
    current: &'a Current,
    peer: SocketAddr,
}

impl<'a> Lane<'a> {
    fn new(
        name: &'static str,
        size: usize,
        current: &'a Current,
        peer: SocketAddr,
    ) -> (Self, mpsc::Receiver<Frame>) {
        let (frames, waiting) = mpsc::channel(size);
        let lane = Self {
            name,
            frames,
            current,
            peer,
        };
        (lane, waiting)
    }

    /// Adds a frame when there is room. If the request at the front does not end, the client must connect again.
    async fn put(&self, frame: Frame) -> Result<(), Ending> {
        let start = Instant::now();
        if timeout(LONGEST_WAIT_FOR_ROOM, self.frames.send(frame))
            .await
            .is_ok()
        {
            // The other side ends only together with this one.
            return Ok(());
        }
        let current = self.current.lock().unwrap_or_else(PoisonError::into_inner);
        tracing::warn!(
            target: "tui_gateway.ws",
            "ws dispatch lane stalled peer={} stage={} elapsed={:.2}s queue_depth={} {} — closing",
            self.peer,
            self.name,
            start.elapsed().as_secs_f64(),
            self.frames.max_capacity(),
            current.as_deref().unwrap_or("head_method=None head_id=None")
        );
        let goodbye = (close_code::ERROR, "dispatch lane stalled");
        Err(Ending::With(Some(goodbye)))
    }
}

/// Does requests one after the other.
async fn do_in_order(
    client: &Client,
    outbox: &Outbox,
    mut frames: mpsc::Receiver<Frame>,
    current: &Current,
    peer: SocketAddr,
) -> Result<(), Ending> {
    let set_current = |label| *current.lock().unwrap_or_else(PoisonError::into_inner) = label;
    while let Some(frame) = frames.recv().await {
        match frame {
            Ok(request) => {
                set_current(Some(request.label()));
                client.handle(&request).await;
            }
            Err(refusal) => {
                tracing::error!(target: "tui_gateway.ws", "ws dispatch crash peer={peer}: not a request");
                client.refuse(refusal);
            }
        }
        wait_for_the_client(outbox).await?;
        set_current(None);
    }
    Ok(())
}

/// Waits until the client has the answers. One that cannot get them is gone, see `give_up`.
async fn wait_for_the_client(outbox: &Outbox) -> Result<(), Ending> {
    outbox.answers_are_sent().await;
    if outbox.is_closed() {
        Err(Ending::With(None))
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::{
        io::Write,
        pin::Pin,
        task::{Context, Poll},
    };

    use axum::extract::ws::Utf8Bytes;
    use futures_util::sink;
    use serde_json::{Value, json};
    use tokio::{
        io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
        net::UnixStream,
    };

    use super::*;
    use crate::gateway::ids::SessionId;

    const PEER: SocketAddr =
        SocketAddr::new(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST), 1);

    fn chat() -> SessionId {
        "chat".to_owned().into()
    }

    fn publish(outbox: &Outbox, event: &str) -> bool {
        outbox.event(&chat(), event.into(), || Utf8Bytes::from_static("gap"))
    }

    /// A connection that takes no text to its end, if it is stalled. It takes each close message.
    #[derive(Default)]
    struct Connection {
        is_stalled: bool,
        taken: Vec<Message>,
    }

    impl Sink<Message> for Connection {
        type Error = axum::Error;

        fn poll_ready(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Result<(), axum::Error>> {
            Poll::Ready(Ok(()))
        }

        fn start_send(mut self: Pin<&mut Self>, message: Message) -> Result<(), axum::Error> {
            self.taken.push(message);
            Ok(())
        }

        fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Result<(), axum::Error>> {
            match self.taken.last() {
                Some(Message::Text(_)) if self.is_stalled => Poll::Pending,
                _ => Poll::Ready(Ok(())),
            }
        }

        fn poll_close(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Result<(), axum::Error>> {
            Poll::Ready(Ok(()))
        }
    }

    /// `test_stalled_send_closes_socket_and_releases_queued_reply` in `tests/tui_gateway/test_ws_send_timeout.py` of
    /// Hermes. If an answer waits too, a real client of Hermes gets no close code.
    #[tokio::test(start_paused = true)]
    async fn a_stalled_send_closes_the_connection_and_releases_the_queued_reply() {
        for has_answer in [false, true] {
            let outbox = Outbox::default();
            publish(&outbox, "progress");
            if has_answer {
                outbox.answer("answer".into());
            }
            let mut connection = Connection {
                is_stalled: true,
                ..Connection::default()
            };
            let start = tokio::time::Instant::now();
            let goodbye = send_all(&outbox, &mut connection, &CancellationToken::new(), PEER).await;
            assert_eq!(goodbye.unwrap(), None);
            assert_eq!(start.elapsed(), LONGEST_SEND);
            outbox.answers_are_sent().await;
            assert!(outbox.is_closed());
            let codes = connection.taken.iter().filter_map(|message| match message {
                Message::Close(Some(close)) => Some(close.code),
                _ => None,
            });
            let expected = if has_answer { &[][..] } else { &[1011] };
            assert_eq!(codes.collect::<Vec<_>>(), expected);
        }
    }

    /// C code of a plugin keeps the interpreter lock during an answer. `tests/gateway/hermes/holds.json` has what a
    /// client of Hermes gets then: the 30 seconds for a send do not run during the 34 seconds of that case. A client
    /// that takes nothing after them has 30 seconds of its own.
    #[tokio::test(start_paused = true)]
    async fn the_time_for_a_send_does_not_run_while_python_is_held() {
        let answers = include_str!("../../tests/gateway/hermes/holds.json");
        let answers: Vec<Value> = serde_json::from_str(answers).unwrap();
        let of_hermes = answers
            .iter()
            .find(|answer| answer.get("words").is_some())
            .unwrap();
        let held = Duration::from_secs(34);
        for reads in [true, false] {
            let outbox = Outbox::default();
            for number in 0..30 {
                assert!(publish(&outbox, &format!("word{number}")));
            }
            let hang_up = CancellationToken::new();
            hang_up.cancel();
            // Less than one word.
            let (ours, theirs) = tokio::io::duplex(4);
            let gated = python_gate::Stream::new(ours, CancellationToken::new());
            let to_client = sink::unfold(gated, async |mut gated, message: Message| {
                if let Message::Text(text) = message {
                    let line = format!("{text}\n");
                    let sent = gated.write_all(line.as_bytes()).await;
                    sent.map_err(axum::Error::new)?;
                }
                Ok::<_, axum::Error>(gated)
            });
            let start = tokio::time::Instant::now();
            let import = python_gate::HookImport::begin();
            let send = async {
                let goodbye = send_all(&outbox, &mut Box::pin(to_client), &hang_up, PEER).await;
                (goodbye.unwrap(), start.elapsed())
            };
            let release = async {
                tokio::time::sleep(held).await;
                drop(import);
            };
            let read = async {
                let mut lines = BufReader::new(theirs).lines();
                let mut count = 0;
                while reads && count < 30 && lines.next_line().await.unwrap().is_some() {
                    count += 1;
                }
                (count, lines)
            };
            let ((goodbye, took), (), (count, _connection)) = tokio::join!(send, release, read);
            if reads {
                assert_eq!(json!(count), of_hermes["words"]);
                assert_eq!(of_hermes["close_code"], Value::Null);
                assert_eq!(goodbye, Some((close_code::RESTART, "")));
            } else {
                assert_eq!((goodbye, took), (None, held + LONGEST_SEND));
            }
        }
    }

    /// `test_progress_then_final_ordering_preserved_on_healthy_socket` in `test_ws_send_timeout.py` of Hermes.
    #[tokio::test]
    async fn a_healthy_connection_gets_progress_and_then_the_final_frames() {
        let outbox = Outbox::default();
        publish(&outbox, "progress");
        publish(&outbox, "complete");
        outbox.answer("answer".into());
        let hang_up = CancellationToken::new();
        hang_up.cancel();
        let mut connection = Connection::default();
        let goodbye = send_all(&outbox, &mut connection, &hang_up, PEER).await;
        assert_eq!(goodbye.unwrap(), Some((close_code::RESTART, "")));
        let texts = connection
            .taken
            .iter()
            .map(|message| message.to_text().unwrap());
        assert_eq!(
            texts.collect::<Vec<_>>(),
            ["progress", "complete", "answer"]
        );
    }

    /// `test_backpressure_never_blocks_later_frames_or_other_subscribers` in
    /// `tests/tui_gateway/test_multi_client_fanout.py` of Hermes, with the limit of the queue that a user has.
    #[tokio::test]
    async fn backpressure_never_blocks_later_frames_or_other_subscribers() {
        let hang_up = CancellationToken::new();
        let send = async |outbox: &Outbox, socket: UnixStream, writes: &Mutex<usize>| {
            let sink = sink::unfold(socket, async |mut socket: UnixStream, message: Message| {
                *writes.lock().unwrap() += 1;
                let line = message.into_text()?.to_string() + "\n";
                socket
                    .write_all(line.as_bytes())
                    .await
                    .map_err(axum::Error::new)?;
                Ok::<_, axum::Error>(socket)
            });
            send_all(outbox, &mut Box::pin(sink), &hang_up, PEER).await
        };
        let (healthy, slow) = (Outbox::default(), Outbox::default());
        let (to_healthy, from_healthy) = UnixStream::pair().unwrap();
        let (to_slow, _not_read) = UnixStream::pair().unwrap();
        // Fill the buffer of the kernel, and not a fake of it.
        let mut filled = to_slow.into_std().unwrap();
        while filled.write(&[b'x'; 4096]).is_ok() {}
        let to_slow = UnixStream::from_std(filled).unwrap();
        let (writes, slow_writes) = (Mutex::default(), Mutex::default());

        let act = async {
            let mut lines = BufReader::new(from_healthy).lines();
            let mut received = async || lines.next_line().await.unwrap().unwrap();
            for event in ["start", "delta", "complete"] {
                assert!(publish(&slow, event) && publish(&healthy, event));
            }
            for event in ["start", "delta", "complete"] {
                assert_eq!(received().await, event);
            }
            // Only the queue of the slow client gets full, because the other one gets each frame first.
            let mut count = 0;
            loop {
                let goes_on = publish(&slow, &count.to_string());
                assert!(publish(&healthy, &count.to_string()));
                assert_eq!(received().await, count.to_string());
                if !goes_on {
                    break;
                }
                count += 1;
            }
            assert_eq!(count, 16_384);
            for _ in 0..16 {
                slow.subscribe(&chat());
                assert!(publish(&slow, "again") && publish(&healthy, "again"));
                assert_eq!(received().await, "again");
                slow.unsubscribe(&chat());
            }
            assert_eq!(*slow_writes.lock().unwrap(), 1);
            assert!(publish(&healthy, "complete"));
            assert_eq!(received().await, "complete");
        };
        tokio::select! {
            // The slow connection takes the first three frames and no others, so the limit counts only the rest.
            biased;
            _ = send(&slow, to_slow, &slow_writes) => panic!("the slow connection ended"),
            _ = send(&healthy, to_healthy, &writes) => panic!("the healthy connection ended"),
            () = act => {}
        }
    }

    /// The case of `test_ws_lane_watchdog.py` in Hermes.
    #[tokio::test(start_paused = true)]
    async fn a_client_is_sent_away_when_its_requests_get_no_room() {
        let current = Mutex::default();
        let peer = SocketAddr::from(([127, 0, 0, 1], 1));
        let (lane, mut waiting) = Lane::new("pending.put", 1, &current, peer);
        let request = || Request::read(r#"{"id": 1, "method": "session.stats"}"#);
        assert!(lane.put(request()).await.is_ok());
        let start = tokio::time::Instant::now();
        let Err(Ending::With(goodbye)) = lane.put(request()).await else {
            panic!("there was room");
        };
        assert_eq!(goodbye, Some((1011, "dispatch lane stalled")));
        assert_eq!(start.elapsed().as_secs(), 60);
        waiting.recv().await.unwrap().unwrap();
        assert!(lane.put(request()).await.is_ok());
    }
}
