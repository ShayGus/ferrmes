//! An address in this program that leads to a web socket of Discord. The ready packages for the live connection and for
//! voice open their own web socket. They know no proxy, and they pick their own certificates. So they connect to an
//! address here, and our web client goes on from there. Only this computer can reach the address.

use crate::error::{Error, Kind, Result};
use crate::net::{Frame, Net, Socket};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Map, Value};
use std::net::Ipv4Addr;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{broadcast, watch};
use tokio::task::{AbortHandle, JoinSet};
use tokio_tungstenite::tungstenite::{
    Error as Broken, Message,
    protocol::{CloseFrame, WebSocketConfig},
};

/// The code of a connection that broke without a close.
pub const BROKEN: u16 = 1006;

async fn listen() -> Result<(TcpListener, String)> {
    let wrong = |error: std::io::Error| Error::new(Kind::Connection, error.to_string());
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .map_err(wrong)?;
    let address = listener.local_addr().map_err(wrong)?;
    Ok((listener, format!("ws://{address}")))
}

/// The address that leads to `far`, for one connection. `is_there` ends with the connection.
pub async fn to(far: Socket, mut is_there: watch::Receiver<()>) -> Result<String> {
    let (listener, address) = listen().await?;
    tokio::spawn(async move {
        let (_, nothing) = broadcast::channel(1);
        let passed = tokio::select! {
            near = listener.accept() => match near {
                Ok((near, _)) => join(near, &far, nothing).await,
                Err(error) => Err(error.into()),
            },
            _ = is_there.changed() => Err(Broken::ConnectionClosed),
        };
        if let Err(error) = passed {
            tracing::debug!("The live connection to Discord ended: {error}");
            far.abort();
        }
    });
    Ok(address)
}

/// An address that opens the same web socket of Discord for each connection to it.
pub struct Door {
    pub address: String,
    more: broadcast::Sender<String>,
    task: AbortHandle,
}

impl Drop for Door {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Door {
    pub async fn open(net: Net, url: String) -> Result<Self> {
        let (listener, address) = listen().await?;
        let (more, _) = broadcast::channel(16);
        let say = more.clone();
        let task = tokio::spawn(async move {
            let mut open = JoinSet::new();
            while let Ok((near, _)) = listener.accept().await {
                let (net, url, say) = (net.clone(), url.clone(), say.subscribe());
                open.spawn(async move {
                    let far = match net.open_socket(&url).await {
                        Ok(far) => far,
                        Err(error) => {
                            tracing::warn!("Cannot connect to the voice server: {error}");
                            return;
                        }
                    };
                    if let Err(error) = join(near, &far, say).await {
                        tracing::debug!("The connection to the voice server ended: {error}");
                        far.abort();
                    }
                });
            }
        });
        Ok(Self {
            address,
            more,
            task: task.abort_handle(),
        })
    }

    /// Says something to this side, as if Discord said it.
    pub fn say(&self, text: String) {
        if self.more.send(text).is_err() {
            tracing::debug!("The connection to the voice server is not open.");
        }
    }
}

/// The voice model of songbird (`serenity-voice-model` 0.3.0) stops to read at `d`. So a message of Discord with its
/// number (`seq`) behind `d` is an error for it.
fn with_data_last(text: String) -> String {
    match serde_json::from_str::<Map<String, Value>>(&text) {
        Ok(mut message) if message.keys().next_back().is_some_and(|last| last != "d") => {
            match message.shift_remove("d") {
                Some(data) => {
                    message.insert("d".to_owned(), data);
                    Value::Object(message).to_string()
                }
                None => text,
            }
        }
        _ => text,
    }
}

/// Passes the frames on in both directions. `more` comes to this side too. An error is an end without a close.
async fn join(
    near: TcpStream,
    far: &Socket,
    mut more: broadcast::Receiver<String>,
) -> std::result::Result<(), Broken> {
    let limits = WebSocketConfig::default()
        .max_message_size(None)
        .max_frame_size(None);
    let mut near = tokio_tungstenite::accept_async_with_config(near, Some(limits)).await?;
    loop {
        tokio::select! {
            frame = far.next() => match frame {
                Frame::Text(text) => near.send(Message::text(with_data_last(text))).await?,
                Frame::Binary(data) => near.send(Message::binary(data)).await?,
                Frame::Closed { code: BROKEN, .. } => return Err(Broken::ConnectionClosed),
                Frame::Closed { code, reason } => {
                    let frame = CloseFrame { code: code.into(), reason: reason.into() };
                    near.close(Some(frame)).await?;
                    // The answer to the close.
                    while near.next().await.is_some_and(|frame| frame.is_ok()) {}
                    return Ok(());
                }
            },
            Ok(text) = more.recv() => near.send(Message::text(text)).await?,
            frame = near.next() => {
                let sent = match frame.ok_or(Broken::ConnectionClosed)?? {
                    Message::Text(text) => far.send_text(text.to_string()).await,
                    Message::Binary(data) => far.send_binary(data).await,
                    Message::Close(frame) => {
                        far.close(frame.map_or(1000, |frame| frame.code.into())).await;
                        // Reading sends the answer to the close.
                        while near.next().await.is_some_and(|frame| frame.is_ok()) {}
                        return Ok(());
                    }
                    _ => Ok(()),
                };
                if sent.is_err() {
                    tracing::debug!("The connection to Discord ended.");
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::with_data_last;

    #[test]
    fn the_data_of_a_message_is_its_last_part() {
        let given = [
            (
                r#"{"op": 5, "d": {"b": 1, "a": 2}, "seq": 3}"#,
                r#"{"op":5,"seq":3,"d":{"b":1,"a":2}}"#,
            ),
            (
                r#"{"seq": 3, "op": 5, "d": null}"#,
                r#"{"seq": 3, "op": 5, "d": null}"#,
            ),
            (r#"{"op": 9, "seq": 3}"#, r#"{"op": 9, "seq": 3}"#),
            ("no json", "no json"),
        ];
        for (text, wanted) in given {
            assert_eq!(with_data_last(text.to_owned()), wanted);
        }
    }
}
