//! HTTP and web sockets on a Unix socket, for a server on this computer that belongs to this program. A request goes out
//! exactly as it is: `reqwest` cannot do that, because its addresses drop parts such as `/../`.

use std::{io, path::Path};

use axum::body::Body;
use hyper::{
    Request, Response, StatusCode, Version,
    body::Incoming,
    client::conn::http1,
    header::{self, HeaderValue},
};
use hyper_util::rt::TokioIo;
use tokio::net::UnixStream;
use tokio_tungstenite::tungstenite::{handshake::client::generate_key, protocol::Role};

use super::socket::{Socket, SocketOptions};

/// Sends one request on a connection of its own, which ends with the answer.
pub async fn send(path: &Path, request: Request<Body>) -> io::Result<Response<Incoming>> {
    let stream = TokioIo::new(UnixStream::connect(path).await?);
    let (mut sender, connection) = http1::handshake(stream).await.map_err(io::Error::other)?;
    // The errors of the connection come with the answer too.
    tokio::spawn(connection.with_upgrades());
    sender.send_request(request).await.map_err(io::Error::other)
}

/// Asks for a web socket. An answer with another status than 101 has no web socket.
pub async fn open(
    path: &Path,
    mut request: Request<Body>,
    options: SocketOptions,
) -> io::Result<(Response<Incoming>, Option<Socket>)> {
    *request.version_mut() = Version::HTTP_11;
    let key = HeaderValue::from_str(&generate_key()).map_err(io::Error::other)?;
    let headers = request.headers_mut();
    for (name, value) in [
        (header::CONNECTION, HeaderValue::from_static("Upgrade")),
        (header::UPGRADE, HeaderValue::from_static("websocket")),
        (
            header::SEC_WEBSOCKET_VERSION,
            HeaderValue::from_static("13"),
        ),
        (header::SEC_WEBSOCKET_KEY, key),
    ] {
        headers.insert(name, value);
    }
    let mut answer = send(path, request).await?;
    if answer.status() != StatusCode::SWITCHING_PROTOCOLS {
        return Ok((answer, None));
    }
    let wire = hyper::upgrade::on(&mut answer)
        .await
        .map_err(io::Error::other)?;
    let wire = Box::new(TokioIo::new(wire));
    let socket = Socket::open(wire, Role::Client, None, options, None).await;
    Ok((answer, Some(socket)))
}
