//! The WebSocket `/api/ws`, where the clients open chats and send messages.

use std::sync::Arc;

use axum::{
    Router,
    extract::{
        State, WebSocketUpgrade,
        ws::{CloseFrame, Message, Utf8Bytes, WebSocket, close_code},
    },
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use super::{Gateway, rpc::Client, session::Outbox, wire::PROTOCOL};

const TICKET_PREFIX: &str = "hermes-gateway-ticket.";
/// The longest message from a client, as in Hermes.
const LONGEST_FRAME: usize = 8 * 1024 * 1024;
/// How many events can wait for a client that reads slowly.
const LONGEST_QUEUE: usize = 4096;

pub(super) fn router(gateway: Arc<Gateway>) -> Router {
    Router::new()
        .route("/api/ws", get(connect))
        .with_state(gateway)
}

async fn connect(
    State(gateway): State<Arc<Gateway>>,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> Response {
    // The connection counts from here, so that the gateway does not stop between ticket and chat.
    let connection = gateway.connections.token();
    gateway.note_use();
    // A browser always sends `Origin`. No web page can use this gateway.
    let is_browser = headers.contains_key(header::ORIGIN);
    let is_for_us = headers
        .get(header::HOST)
        .is_some_and(|host| host == gateway.host.as_str());
    let ticket = upgrade
        .requested_protocols()
        .find_map(|protocol| protocol.to_str().ok()?.strip_prefix(TICKET_PREFIX));
    // A gateway that stops does not even look at the ticket.
    if gateway.is_closing()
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
            if let Err(error) = converse(socket, &gateway).await {
                tracing::debug!(%error, "a connection broke");
            }
            drop(connection);
            gateway.note_use();
        })
}

/// Talks to the client until one side closes the connection.
async fn converse(mut socket: WebSocket, gateway: &Arc<Gateway>) -> Result<(), axum::Error> {
    let (frames, waiting) = mpsc::channel(LONGEST_QUEUE);
    let is_too_slow = CancellationToken::new();
    let client = Client::new(
        Arc::clone(gateway),
        Outbox::new(frames, is_too_slow.clone()),
    );
    client.greet();
    let result = tokio::select! {
        result = exchange(&mut socket, &client, waiting, &gateway.hang_up) => result,
        // The client does not read, so it cannot get a last message. The connection is dropped.
        () = is_too_slow.cancelled() => {
            tracing::warn!("a client reads too slowly, so its connection is closed");
            Ok(())
        }
    };
    client.leave_all();
    result
}

/// Reads requests and sends answers and events.
async fn exchange(
    socket: &mut WebSocket,
    client: &Client,
    mut waiting: mpsc::Receiver<Utf8Bytes>,
    hang_up: &CancellationToken,
) -> Result<(), axum::Error> {
    let (code, reason) = loop {
        tokio::select! {
            // The waiting frames come first, so that a client gets all of them before the end.
            biased;
            Some(frame) = waiting.recv() => socket.send(Message::Text(frame)).await?,
            () = hang_up.cancelled() => break (close_code::RESTART, "the gateway stops"),
            message = socket.recv() => match message.transpose()? {
                Some(Message::Text(request)) => {
                    if client.handle(&request).await.is_break() {
                        break (close_code::NORMAL, "the gateway stops");
                    }
                }
                Some(Message::Binary(_)) => break (close_code::UNSUPPORTED, "send text"),
                Some(Message::Ping(_) | Message::Pong(_)) => {}
                Some(Message::Close(_)) | None => return Ok(()),
            },
        }
    };
    let reason = reason.into();
    socket
        .send(Message::Close(Some(CloseFrame { code, reason })))
        .await
}
