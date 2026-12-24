//! An address in this program that leads to a web socket of Discord. The ready packages for the live connection and for
//! voice open their own web socket. They know no proxy, and they pick their own certificates. So they connect to an
//! address here, and our web client goes on from there. Only this computer can reach the address.

use crate::error::{Error, Kind, Result};
use crate::net::{Frame, Net, Socket};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Map, Value, json};
use std::net::Ipv4Addr;
use std::sync::{
    Arc,
    atomic::{AtomicI64, Ordering},
};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{broadcast, watch};
use tokio::task::AbortHandle;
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
                Ok((near, _)) => join(near, &far, nothing, None).await,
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
            let voice = Arc::new(Voice::new());
            while let Ok((near, _)) = listener.accept().await {
                let (net, url, say) = (net.clone(), url.clone(), say.subscribe());
                let voice = Arc::clone(&voice);
                // It ends when songbird leaves, and then it still has to say so to Discord.
                tokio::spawn(async move {
                    let far = match net.open_socket(&url).await {
                        Ok(far) => far,
                        Err(error) => {
                            tracing::warn!("Cannot connect to the voice server: {error}");
                            return;
                        }
                    };
                    if let Err(error) = join(near, &far, say, Some(&voice)).await {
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

/// What Discord and songbird say in another way about voice. The model of songbird (`serenity-voice-model` 0.3.0) reads
/// only `op` and then `d`. Discord also numbers its messages (`seq`), and wants the last number back with each sign of
/// life and with the wish to go on with an old connection.
struct Voice {
    last: AtomicI64,
    /// The number of the sound that the bot sends.
    sound: AtomicI64,
}

impl Voice {
    const NOTHING: i64 = -1;

    fn new() -> Self {
        Self {
            last: AtomicI64::new(Self::NOTHING),
            sound: AtomicI64::new(0),
        }
    }

    fn heard(&self, data: &[u8]) {
        if let Some(&[high, low]) = data.get(..2) {
            self.last
                .store(u16::from_be_bytes([high, low]).into(), Ordering::Relaxed);
        }
    }

    fn for_songbird(&self, text: String) -> String {
        let Some((op, mut message)) = read(&text) else {
            return text;
        };
        if let Some(number) = message.get("seq").and_then(Value::as_i64) {
            self.last.store(number, Ordering::Relaxed);
        }
        let mut data = message.remove("d").unwrap_or_default();
        if op == READY {
            let sound = data["ssrc"].as_i64().unwrap_or_default();
            self.sound.store(sound, Ordering::Relaxed);
        }
        if op == HEARD
            && let Some(sign) = data.get_mut("t")
        {
            data = sign.take();
        }
        json!({"op": op, "d": data}).to_string()
    }

    fn for_discord(&self, text: String) -> String {
        let Some((op, mut message)) = read(&text) else {
            return text;
        };
        let last = self.last.load(Ordering::Relaxed);
        let data = message.remove("d").unwrap_or_default();
        let data = match (op, data) {
            (ALIVE, sign) => json!({"t": sign, "seq_ack": last}),
            (GO_ON, Value::Object(mut data)) => {
                data.insert("seq_ack".to_owned(), last.into());
                data.into()
            }
            (SPEAKS, Value::Object(mut data)) => {
                data.retain(|_, value| !value.is_null());
                data.into()
            }
            (op, data) => {
                if op == BEGIN {
                    self.last.store(Self::NOTHING, Ordering::Relaxed);
                }
                data
            }
        };
        json!({"op": op, "d": data}).to_string()
    }

    /// Discord hears at the start and at the end that the bot does not speak. songbird says only when this changes.
    async fn hush(&self, far: &Socket) {
        let quiet = json!({"speaking": 0, "delay": 0, "ssrc": self.sound.load(Ordering::Relaxed)});
        let quiet = json!({"op": SPEAKS, "d": quiet}).to_string();
        if far.send_text(quiet).await.is_err() {
            tracing::debug!("The connection to the voice server ended.");
        }
    }
}

const BEGIN: i64 = 0;
const READY: i64 = 2;
const ALIVE: i64 = 3;
const KEY: i64 = 4;
const SPEAKS: i64 = 5;
const HEARD: i64 = 6;
const GO_ON: i64 = 7;

fn read(text: &str) -> Option<(i64, Map<String, Value>)> {
    let message: Map<String, Value> = serde_json::from_str(text).ok()?;
    Some((message.get("op")?.as_i64()?, message))
}

/// Passes the frames on in both directions. `voice` changes the texts, and `more` comes to this side too. An error is an
/// end without a close.
async fn join(
    near: TcpStream,
    far: &Socket,
    mut more: broadcast::Receiver<String>,
    voice: Option<&Voice>,
) -> std::result::Result<(), Broken> {
    let limits = WebSocketConfig::default()
        .max_message_size(None)
        .max_frame_size(None);
    let mut near = tokio_tungstenite::accept_async_with_config(near, Some(limits)).await?;
    loop {
        tokio::select! {
            frame = far.next() => match frame {
                Frame::Text(text) => {
                    let text = match voice {
                        Some(voice) => {
                            if read(&text).is_some_and(|(op, _)| op == KEY) {
                                voice.hush(far).await;
                            }
                            voice.for_songbird(text)
                        }
                        None => text,
                    };
                    near.send(Message::text(text)).await?;
                }
                Frame::Binary(data) => {
                    if let Some(voice) = voice {
                        voice.heard(&data);
                    }
                    near.send(Message::binary(data)).await?;
                }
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
                // songbird leaves without a close.
                if let Some(voice) = voice
                    && !matches!(frame, Some(Ok(_)))
                {
                    voice.hush(far).await;
                    far.close(1000).await;
                    return Ok(());
                }
                let sent = match frame.ok_or(Broken::ConnectionClosed)?? {
                    Message::Text(text) => {
                        let text = text.to_string();
                        let text = match voice {
                            Some(voice) => voice.for_discord(text),
                            None => text,
                        };
                        far.send_text(text).await
                    }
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
    use super::Voice;
    use serde_json::{Value, json};
    use songbird::model::Event;

    #[test]
    fn songbird_reads_a_message_with_a_number() {
        let voice = Voice::new();
        for text in [
            r#"{"op": 5, "d": {"speaking": 1, "user_id": "7", "ssrc": 3}, "seq": 3}"#,
            r#"{"seq": 3, "op": 5, "d": {"speaking": 1, "user_id": "7", "ssrc": 3}}"#,
            r#"{"d": {"speaking": 1, "user_id": "7", "ssrc": 3}, "op": 5}"#,
        ] {
            let read = serde_json::from_str(&voice.for_songbird(text.to_owned()));
            assert!(
                matches!(read, Ok(Event::Speaking(speaks)) if speaks.ssrc == 3),
                "{text}"
            );
        }
        assert_eq!(voice.for_songbird("no json".to_owned()), "no json");
    }

    #[test]
    fn discord_gets_the_number_of_its_last_message() {
        let voice = Voice::new();
        let say = |text: &str| -> Value {
            serde_json::from_str(&voice.for_discord(text.to_owned())).unwrap()
        };
        let sign = json!({"op": 3, "d": {"t": 9, "seq_ack": -1}});
        assert_eq!(say(r#"{"op": 3, "d": 9}"#), sign);
        voice.for_songbird(r#"{"op": 5, "d": {}, "seq": 4}"#.to_owned());
        let again = json!({"op": 7, "d": {"token": "x", "seq_ack": 4}});
        assert_eq!(say(r#"{"op": 7, "d": {"token": "x"}}"#), again);
        voice.heard(&[1, 2, 27]);
        let sign = json!({"op": 3, "d": {"t": 9, "seq_ack": 258}});
        assert_eq!(say(r#"{"op": 3, "d": 9}"#), sign);
        let answer = voice.for_songbird(r#"{"op": 6, "d": {"t": 9}}"#.to_owned());
        assert!(
            matches!(serde_json::from_str(&answer), Ok(Event::HeartbeatAck(ack)) if ack.nonce == 9)
        );
        assert_eq!(say(r#"{"op": 0, "d": {}}"#), json!({"op": 0, "d": {}}));
        assert_eq!(say(r#"{"op": 3, "d": 9}"#)["d"]["seq_ack"], -1);
    }
}
