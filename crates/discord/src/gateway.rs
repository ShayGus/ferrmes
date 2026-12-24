//! The live connection to Discord: one web socket on which Discord sends each event. This is the
//! `DiscordWebSocket` and the `Client.connect` of `discord.py`: identify, heartbeat, resume, and
//! which closed connection opens again.

use crate::error::{Error, Kind, Result};
use crate::net::{Frame, Net, Socket};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tokio::task::AbortHandle;
use tokio::time::Instant;
use zstd::stream::raw::{Decoder, InBuffer, Operation, OutBuffer};

pub const GATEWAY: &str = "wss://gateway.discord.gg/";

/// Without a word from Discord for this time, the connection counts as dead.
const LONGEST_SILENCE: Duration = Duration::from_mins(1);
/// Discord allows one new session in 5 seconds.
const NEW_SESSION_PAUSE: Duration = Duration::from_secs(5);
/// The code for a close of our side after which the session can go on.
const RESUMABLE: u16 = 4000;

/// How many frames the bot sends in one minute. Discord ends a connection with more than 120.
const FRAMES: u32 = 110;
const FRAMES_TIME: Duration = Duration::from_mins(1);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What a new connection needs to go on where the last one ended.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Session {
    pub id: Option<String>,
    pub sequence: Option<i64>,
    /// Where Discord wants the next connection of this session.
    pub gateway: Option<String>,
}

/// Why a connection ended.
#[derive(Debug, Clone, PartialEq)]
pub enum End {
    /// Open a new one: with the old session, or with a new session.
    Again {
        resume: bool,
    },
    Failed(Error),
}

impl From<Error> for End {
    fn from(error: Error) -> Self {
        Self::Failed(error)
    }
}

/// An event of Discord, for example `MESSAGE_CREATE`.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub name: String,
    pub data: Value,
}

/// When something was last heard and sent.
#[derive(Debug, Clone, Copy)]
struct Beats {
    received: Instant,
    sent: Instant,
    answered: Instant,
    latency: Option<Duration>,
}

/// The frames that can still be sent in this minute.
#[derive(Debug)]
struct Pace {
    left: u32,
    start: Option<Instant>,
}

impl Pace {
    /// How long the next frame has to wait.
    fn wait(&mut self, now: Instant) -> Duration {
        if self.start.is_none_or(|start| now > start + FRAMES_TIME) {
            self.left = FRAMES;
        }
        if self.left == FRAMES {
            self.start = Some(now);
        }
        if self.left == 0 {
            return self.start.map_or(Duration::ZERO, |start| {
                (start + FRAMES_TIME).saturating_duration_since(now)
            });
        }
        self.left -= 1;
        Duration::ZERO
    }
}

/// The text of a connection is one long zstd stream. Each frame ends where Discord flushed it.
struct Inflate(Decoder<'static>);

impl Inflate {
    fn new() -> Result<Self> {
        Decoder::new()
            .map(Self)
            .map_err(|error| Error::new(Kind::Value, error.to_string()))
    }

    fn text(&mut self, data: &[u8]) -> Result<String> {
        let wrong = |error: String| Error::new(Kind::Value, error);
        let (mut input, mut text, mut part) =
            (InBuffer::around(data), Vec::new(), vec![0_u8; 64 * 1024]);
        loop {
            let mut output = OutBuffer::around(part.as_mut_slice());
            self.0
                .run(&mut input, &mut output)
                .map_err(|error| wrong(error.to_string()))?;
            let filled = output.pos();
            text.extend_from_slice(&part[..filled]);
            // A full part says that there is more inside.
            if input.pos() == data.len() && filled < part.len() {
                return String::from_utf8(text).map_err(|error| wrong(error.to_string()));
            }
        }
    }
}

pub struct Link {
    socket: Socket,
    token: String,
    session: Mutex<Session>,
    beats: Mutex<Beats>,
    pace: tokio::sync::Mutex<Pace>,
    inflate: Mutex<Inflate>,
    heart: Mutex<Option<AbortHandle>>,
    /// The code with which this side closed the connection.
    closed_with: Mutex<Option<u16>>,
}

impl Drop for Link {
    fn drop(&mut self) {
        self.stop_heart();
    }
}

impl Link {
    /// Opens a connection and says who we are. `known` is the session to go on with, `first` is false
    /// when this program had a session before.
    pub async fn open(
        net: &Net,
        gateway: &str,
        token: &str,
        intents: u64,
        known: Option<Session>,
        first: bool,
    ) -> Result<Arc<Self>, End> {
        let place = known
            .as_ref()
            .and_then(|session| session.gateway.as_deref())
            .unwrap_or(gateway);
        let place = place.trim_end_matches('/');
        let socket = net
            .open_socket(&format!("{place}/?v=10&encoding=json&compress=zstd-stream"))
            .await?;
        let now = Instant::now();
        let resume = known.is_some();
        let link = Arc::new(Self {
            socket,
            token: token.to_owned(),
            session: Mutex::new(known.unwrap_or_default()),
            beats: Mutex::new(Beats {
                received: now,
                sent: now,
                answered: now,
                latency: None,
            }),
            pace: tokio::sync::Mutex::new(Pace {
                left: FRAMES,
                start: None,
            }),
            inflate: Mutex::new(Inflate::new()?),
            heart: Mutex::default(),
            closed_with: Mutex::default(),
        });
        tracing::debug!("Created websocket connected to {gateway}");
        // The first frame is the greeting, with the time between two heartbeats.
        link.next().await?;
        if resume {
            link.resume().await?;
        } else {
            if !first {
                tokio::time::sleep(NEW_SESSION_PAUSE).await;
            }
            link.identify(intents).await?;
        }
        Ok(link)
    }

    async fn identify(&self, intents: u64) -> Result<()> {
        let properties =
            json!({"os": std::env::consts::OS, "browser": "ferrmes", "device": "ferrmes"});
        self.send(&json!({"op": 2, "d": {
            "token": self.token, "properties": properties, "compress": true, "large_threshold": 250, "intents": intents,
        }}))
        .await?;
        tracing::debug!("Shard ID None has sent the IDENTIFY payload.");
        Ok(())
    }

    async fn resume(&self) -> Result<()> {
        let session = self.session();
        self.send(&json!({"op": 6, "d": {"seq": session.sequence, "session_id": session.id, "token": self.token}}))
            .await?;
        tracing::debug!("Shard ID None has sent the RESUME payload.");
        Ok(())
    }

    pub fn session(&self) -> Session {
        lock(&self.session).clone()
    }

    pub fn is_open(&self) -> bool {
        self.socket.is_open() && lock(&self.closed_with).is_none()
    }

    /// The time between the last heartbeat and its answer. `None` before the first answer.
    pub fn latency(&self) -> Option<Duration> {
        lock(&self.beats).latency
    }

    /// When Discord last answered a heartbeat, or when it greeted this connection.
    pub fn last_answer(&self) -> Instant {
        lock(&self.beats).answered
    }

    /// Whether the connection has a heartbeat: from the greeting until the close.
    pub fn is_alive(&self) -> bool {
        lock(&self.heart).is_some()
    }

    /// Sends a frame, when the pace allows it.
    pub async fn send(&self, frame: &Value) -> Result<()> {
        {
            let mut pace = self.pace.lock().await;
            let wait = pace.wait(Instant::now());
            if !wait.is_zero() {
                let seconds = wait.as_secs_f64();
                tracing::warn!(
                    "WebSocket in shard ID None is ratelimited, waiting {seconds:.2} seconds"
                );
                tokio::time::sleep(wait).await;
            }
        }
        self.socket.send_text(frame.to_string()).await
    }

    /// Asks Discord to put the bot into a voice channel, or out of it.
    pub async fn voice_state(
        &self,
        guild: u64,
        channel: Option<u64>,
        mute: bool,
        deaf: bool,
    ) -> Result<()> {
        self.send(&json!({"op": 4, "d": {
            "guild_id": guild, "channel_id": channel, "self_mute": mute, "self_deaf": deaf,
        }}))
        .await
    }

    /// Asks for the members of a server. They come as `GUILD_MEMBERS_CHUNK` with the same `nonce`.
    pub async fn ask_for_members(&self, guild: u64, nonce: &str) -> Result<()> {
        self.send(&json!({"op": 8, "d": {
            "guild_id": guild, "presences": false, "limit": 0, "nonce": nonce, "query": "",
        }}))
        .await
    }

    /// Closes with this code. After 1000 Discord forgets the session.
    pub async fn close(&self, code: u16) {
        self.stop_heart();
        *lock(&self.closed_with) = Some(code);
        self.socket.close(code).await;
    }

    /// Drops the connection at once, for one that does not answer any more.
    pub fn abort(&self) {
        self.socket.abort();
    }

    fn stop_heart(&self) {
        if let Some(heart) = lock(&self.heart).take() {
            heart.abort();
        }
    }

    /// Waits for the next frame. Most are events, the others get their answer here.
    pub async fn next(self: &Arc<Self>) -> Result<Option<Event>, End> {
        let text = match tokio::time::timeout(LONGEST_SILENCE, self.socket.next()).await {
            Ok(Frame::Text(text)) => text,
            Ok(Frame::Binary(data)) => lock(&self.inflate).text(&data)?,
            Ok(Frame::Closed { code, reason }) => {
                self.stop_heart();
                return Err(self.after_close(code, &reason).await);
            }
            Err(_) => {
                self.stop_heart();
                self.socket.close(RESUMABLE).await;
                tracing::debug!("Timed out receiving packet. Attempting a reconnect.");
                return Err(End::Again { resume: true });
            }
        };
        let mut frame: Value = serde_json::from_str(&text)
            .map_err(|error| Error::new(Kind::Value, error.to_string()))?;
        if let Some(sequence) = frame["s"].as_i64() {
            lock(&self.session).sequence = Some(sequence);
        }
        lock(&self.beats).received = Instant::now();
        let data = frame["d"].take();
        match frame["op"].as_i64() {
            Some(0) => Ok(self.event(&frame, data)),
            Some(1) => {
                if self.is_alive() {
                    lock(&self.beats).sent = Instant::now();
                    self.send(&self.beat()).await?;
                }
                Ok(None)
            }
            Some(7) => {
                tracing::debug!("Received RECONNECT opcode.");
                self.close(RESUMABLE).await;
                Err(End::Again { resume: true })
            }
            Some(9) => {
                let resume = data == true;
                if resume {
                    self.close(RESUMABLE).await;
                } else {
                    *lock(&self.session) = Session::default();
                    tracing::info!("Shard ID None session has been invalidated.");
                    self.close(1000).await;
                }
                Err(End::Again { resume })
            }
            Some(10) => {
                let interval = data["heartbeat_interval"].as_u64().unwrap_or(41_250);
                self.send(&self.beat()).await?;
                self.start_heart(Duration::from_millis(interval));
                Ok(None)
            }
            Some(11) => {
                self.heard_answer();
                Ok(None)
            }
            other => {
                tracing::warn!(
                    "Unknown OP code {}.",
                    other.map_or_else(|| "None".to_owned(), |op| op.to_string())
                );
                Ok(None)
            }
        }
    }

    fn event(&self, frame: &Value, data: Value) -> Option<Event> {
        let name = frame["t"].as_str()?.to_owned();
        if name == "READY" {
            let text = |key: &str| data[key].as_str().map(str::to_owned);
            let mut session = lock(&self.session);
            session.id = text("session_id");
            session.gateway = text("resume_gateway_url");
            let id = session.id.as_deref().unwrap_or("None");
            tracing::info!("Shard ID None has connected to Gateway (Session ID: {id}).");
        } else if name == "RESUMED" {
            let id = self.session().id.unwrap_or_else(|| "None".to_owned());
            tracing::info!("Shard ID None has successfully RESUMED session {id}.");
        }
        Some(Event { name, data })
    }

    async fn after_close(&self, code: Option<u16>, reason: &str) -> End {
        // Without a code the connection broke. `aiohttp` calls the end of the data code 1000, and
        // `discord.py` opens a new connection after both.
        let own = *lock(&self.closed_with);
        self.socket.close(RESUMABLE).await;
        let last = own.or(code);
        let again = (own.is_none() && matches!(code, None | Some(1000)))
            || !matches!(last, Some(1000 | 4004 | 4010 | 4011 | 4012 | 4013 | 4014));
        let shown = last.map_or_else(|| "None".to_owned(), |code| code.to_string());
        if again {
            tracing::debug!("Websocket closed with {shown} ({reason}), attempting a reconnect.");
            return End::Again { resume: true };
        }
        tracing::debug!("Websocket closed with {shown} ({reason}), cannot reconnect.");
        End::Failed(Error::connection_closed(last))
    }

    fn beat(&self) -> Value {
        json!({"op": 1, "d": self.session().sequence})
    }

    fn heard_answer(&self) {
        let now = Instant::now();
        let mut beats = lock(&self.beats);
        beats.answered = now;
        let latency = now - beats.sent;
        beats.latency = Some(latency);
        if latency > Duration::from_secs(10) {
            let behind = latency.as_secs_f64();
            tracing::warn!("Can't keep up, shard ID None websocket is {behind:.1}s behind.");
        }
    }

    fn start_heart(self: &Arc<Self>, interval: Duration) {
        let now = Instant::now();
        *lock(&self.beats) = Beats {
            received: now,
            sent: now,
            answered: now,
            latency: None,
        };
        let link = Arc::downgrade(self);
        let heart = tokio::spawn(async move {
            loop {
                tokio::time::sleep(interval).await;
                let Some(link) = link.upgrade() else { return };
                let received = lock(&link.beats).received;
                if received + LONGEST_SILENCE < Instant::now() {
                    tracing::warn!(
                        "Shard ID None has stopped responding to the gateway. Closing and restarting."
                    );
                    // `close` stops this task, so another one closes.
                    tokio::spawn(async move { link.close(RESUMABLE).await });
                    return;
                }
                // The heartbeat does not wait for the pace.
                if link
                    .socket
                    .send_text(link.beat().to_string())
                    .await
                    .is_err()
                {
                    return;
                }
                lock(&link.beats).sent = Instant::now();
            }
        });
        if let Some(before) = lock(&self.heart).replace(heart.abort_handle()) {
            before.abort();
        }
    }
}

/// The pause before a new try after an error: random, and each time up to twice as long.
#[derive(Debug)]
pub struct Backoff {
    step: i32,
    last: Instant,
}

impl Default for Backoff {
    fn default() -> Self {
        Self {
            step: 0,
            last: Instant::now(),
        }
    }
}

impl Backoff {
    /// `random` is between 0 and 1.
    pub fn pause(&mut self, random: f64) -> Duration {
        let now = Instant::now();
        if now - self.last > Duration::from_secs(2048) {
            self.step = 0;
        }
        self.last = now;
        self.step = (self.step + 1).min(10);
        crate::limits::seconds(random * 2_f64.powi(self.step))
    }
}

/// A random number between 0 and 1.
pub fn random() -> f64 {
    let number = u32::try_from(uuid::Uuid::new_v4().as_u128() & 0xFFFF_FFFF).unwrap_or(0);
    f64::from(number) / f64::from(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Gateway;

    const INTENTS: u64 = 513;

    fn net() -> Net {
        Net::new(None).unwrap()
    }

    fn hello() -> Value {
        json!({"op": 10, "d": {"heartbeat_interval": 100}, "s": null, "t": null})
    }

    fn ready(number: u64) -> Value {
        json!({"op": 0, "t": "READY", "s": number, "d": {"session_id": "abc", "resume_gateway_url": "ws://later"}})
    }

    async fn open(gateway: &Gateway, known: Option<Session>) -> Arc<Link> {
        Link::open(&net(), &gateway.address, "secret", INTENTS, known, true)
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn it_says_who_it_is_and_keeps_the_session() {
        let mut gateway = Gateway::start().await;
        gateway.send(&hello());
        gateway.send_packed(&ready(4));
        let link = open(&gateway, None).await;
        assert_eq!(
            gateway.line(),
            "GET /?v=10&encoding=json&compress=zstd-stream"
        );
        assert_eq!(gateway.received().await, json!({"op": 1, "d": null}));
        let who = gateway.received().await;
        assert_eq!(
            (&who["op"], &who["d"]["token"], &who["d"]["intents"]),
            (&json!(2), &json!("secret"), &json!(INTENTS))
        );
        let event = link.next().await.unwrap().unwrap();
        assert_eq!(event.name, "READY");
        let session = Session {
            id: Some("abc".to_owned()),
            sequence: Some(4),
            gateway: Some("ws://later".to_owned()),
        };
        assert_eq!(link.session(), session);
        // The heartbeat has the number of the last event.
        assert_eq!(gateway.received().await, json!({"op": 1, "d": 4}));
        assert_eq!(link.latency(), None);
        gateway.send(&json!({"op": 11}));
        assert_eq!(link.next().await, Ok(None));
        assert!(link.latency().unwrap() < Duration::from_secs(1));
    }

    #[tokio::test]
    async fn packed_frames_are_one_stream() {
        let mut gateway = Gateway::start().await;
        gateway.send_packed(&hello());
        let link = open(&gateway, None).await;
        let long = "ä".repeat(300_000);
        for text in ["one", long.as_str(), "three"] {
            gateway.send_packed(
                &json!({"op": 0, "t": "MESSAGE_CREATE", "s": 1, "d": {"content": text}}),
            );
            assert_eq!(link.next().await.unwrap().unwrap().data["content"], text);
        }
    }

    #[tokio::test]
    async fn it_goes_on_with_a_known_session() {
        let mut gateway = Gateway::start().await;
        gateway.send(&hello());
        let known = Session {
            id: Some("abc".to_owned()),
            sequence: Some(9),
            gateway: Some(gateway.address.clone()),
        };
        let link = open(&gateway, Some(known)).await;
        assert_eq!(gateway.received().await, json!({"op": 1, "d": 9}));
        assert_eq!(
            gateway.received().await,
            json!({"op": 6, "d": {"seq": 9, "session_id": "abc", "token": "secret"}})
        );
        gateway.send(&json!({"op": 9, "d": false}));
        assert_eq!(link.next().await, Err(End::Again { resume: false }));
        assert_eq!(link.session(), Session::default());
        assert_eq!(gateway.closed().await, Some(1000));
    }

    #[tokio::test]
    async fn discord_can_ask_for_a_new_connection() {
        let mut gateway = Gateway::start().await;
        gateway.send(&hello());
        let link = open(&gateway, None).await;
        gateway.send(&json!({"op": 7, "d": null}));
        assert_eq!(link.next().await, Err(End::Again { resume: true }));
        assert_eq!(gateway.closed().await, Some(4000));
        assert!(!link.is_open());
    }

    #[tokio::test]
    async fn the_code_of_the_close_says_if_it_opens_again() {
        let failed = |code| End::Failed(Error::connection_closed(Some(code)));
        let again = || End::Again { resume: true };
        for (code, end) in [
            (1000, again()),
            (4000, again()),
            (4009, again()),
            (4004, failed(4004)),
            (4014, failed(4014)),
        ] {
            let mut gateway = Gateway::start().await;
            gateway.send(&hello());
            let link = open(&gateway, None).await;
            gateway.close(code);
            assert_eq!(link.next().await, Err(end), "{code}");
        }
    }

    #[tokio::test]
    async fn an_own_close_ends_it() {
        let mut gateway = Gateway::start().await;
        gateway.send(&hello());
        let link = open(&gateway, None).await;
        let reader = tokio::spawn({
            let link = Arc::clone(&link);
            async move { link.next().await }
        });
        tokio::time::sleep(Duration::from_millis(20)).await;
        link.close(1000).await;
        assert_eq!(
            reader.await.unwrap(),
            Err(End::Failed(Error::connection_closed(Some(1000))))
        );
        assert_eq!(gateway.closed().await, Some(1000));
    }

    #[tokio::test]
    async fn an_aborted_connection_opens_again() {
        let mut gateway = Gateway::start().await;
        gateway.send(&hello());
        let link = open(&gateway, None).await;
        link.abort();
        assert_eq!(link.next().await, Err(End::Again { resume: true }));
        assert_eq!(gateway.closed().await, None);
    }

    #[tokio::test(start_paused = true)]
    async fn the_pace_is_110_frames_in_a_minute() {
        let mut pace = Pace {
            left: FRAMES,
            start: None,
        };
        let start = Instant::now();
        assert!((0..FRAMES).all(|_| pace.wait(start).is_zero()));
        assert_eq!(
            pace.wait(start + Duration::from_secs(20)),
            Duration::from_secs(40)
        );
        assert_eq!(pace.wait(start + Duration::from_secs(61)), Duration::ZERO);
    }

    #[tokio::test(start_paused = true)]
    async fn the_pause_grows() {
        let mut backoff = Backoff::default();
        let pauses: Vec<_> = (0..12).map(|_| backoff.pause(1.0).as_secs()).collect();
        assert_eq!(
            pauses,
            [2, 4, 8, 16, 32, 64, 128, 256, 512, 1024, 1024, 1024]
        );
        tokio::time::advance(Duration::from_secs(2049)).await;
        assert_eq!(backoff.pause(0.5), Duration::from_secs(1));
    }
}
