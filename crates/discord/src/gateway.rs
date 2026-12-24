//! The live connection to Discord: one web socket on which Discord sends each event.
//!
//! `twilight-gateway` does the work: identify, heartbeat, resume, pace and compression. It cannot use a proxy and
//! picks its own certificates, so it connects to a [`bridge`] in this program, and our web client goes on to Discord
//! from there. Each [`Link`] is one connection. Which end opens a new one is as in `Client.connect` of `discord.py`.

use crate::error::{Error, Kind, Result};
use crate::net::{Frame, Net, Socket};
use futures_util::{SinkExt, StreamExt};
use serde_json::Value;
use std::net::Ipv4Addr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, watch};
use tokio::task::AbortHandle;
use tokio::time::Instant;
use tokio_tungstenite::tungstenite::{
    Error as Broken, Message,
    protocol::{CloseFrame, WebSocketConfig},
};
use twilight_gateway::{
    CloseFrame as Goodbye, Command, ConfigBuilder, Intents, Message as Heard, MessageSender, Shard,
    ShardId, ShardState, queue::InMemoryQueue,
};
use twilight_model::{
    gateway::payload::outgoing::{
        RequestGuildMembers, UpdateVoiceState, identify::IdentifyProperties,
    },
    id::Id,
};

pub const GATEWAY: &str = "wss://gateway.discord.gg/";

/// Without a word from Discord for this time, the connection counts as dead.
const LONGEST_SILENCE: Duration = Duration::from_mins(1);
/// The most members of a server with which Discord sends all of them at the start.
const LARGE: u64 = 250;
/// The code of a connection that broke without a close.
const BROKEN: u16 = 1006;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What a new connection needs to go on where the last one ended.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Session {
    pub id: Option<String>,
    pub sequence: Option<u64>,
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

/// What this program knows about a connection.
#[derive(Debug)]
struct State {
    session: Session,
    latency: Option<Duration>,
    answered: Instant,
    /// Whether Discord greeted this connection, so that it has a heartbeat.
    is_greeted: bool,
    /// The code with which this side closed the connection.
    closed_with: Option<u16>,
}

pub struct Link {
    state: Arc<Mutex<State>>,
    sender: MessageSender,
    events: tokio::sync::Mutex<mpsc::UnboundedReceiver<Result<Event, End>>>,
    /// Closed as soon as the connection is gone.
    is_there: watch::Receiver<()>,
    task: AbortHandle,
}

impl Drop for Link {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Link {
    /// Opens a connection and says who we are. `known` is the session to go on with. `queue` gives new sessions the
    /// pause between them that Discord wants.
    pub async fn open(
        net: &Net,
        gateway: &str,
        token: &str,
        intents: u64,
        known: Option<Session>,
        queue: InMemoryQueue,
    ) -> Result<Arc<Self>, End> {
        let known = known.unwrap_or_default();
        let place = known.gateway.as_deref().unwrap_or(gateway);
        let place = place.trim_end_matches('/');
        let socket = net
            .open_socket(&format!("{place}/?v=10&encoding=json&compress=zstd-stream"))
            .await?;
        tracing::debug!("Created websocket connected to {gateway}");
        let (alive, is_there) = watch::channel(());
        let mut config = ConfigBuilder::new(token.to_owned(), Intents::from_bits_retain(intents))
            .identify_properties(IdentifyProperties::new(
                "ferrmes",
                "ferrmes",
                std::env::consts::OS,
            ))
            .large_threshold(LARGE)
            .proxy_url(bridge(socket, is_there.clone()).await?)
            .queue(queue);
        if let Session {
            id: Some(id),
            sequence: Some(sequence),
            ..
        } = &known
        {
            config = config.session(twilight_gateway::Session::new(*sequence, id.clone()));
        }
        let shard = Shard::with_config(ShardId::ONE, config.build());
        let state = Arc::new(Mutex::new(State {
            session: known,
            latency: None,
            answered: Instant::now(),
            is_greeted: false,
            closed_with: None,
        }));
        let (sender, (heard, events)) = (shard.sender(), mpsc::unbounded_channel());
        let reader = Reader {
            shard,
            state: Arc::clone(&state),
            events: heard,
        };
        let task = tokio::spawn(async move {
            reader.run().await;
            drop(alive);
        });
        Ok(Arc::new(Self {
            state,
            sender,
            events: tokio::sync::Mutex::new(events),
            is_there,
            task: task.abort_handle(),
        }))
    }

    pub fn session(&self) -> Session {
        lock(&self.state).session.clone()
    }

    pub fn is_open(&self) -> bool {
        self.is_there.has_changed().is_ok() && lock(&self.state).closed_with.is_none()
    }

    /// The time between the last heartbeat and its answer. `None` before the first answer.
    pub fn latency(&self) -> Option<Duration> {
        lock(&self.state).latency
    }

    /// When Discord last answered a heartbeat, or when it greeted this connection.
    pub fn last_answer(&self) -> Instant {
        lock(&self.state).answered
    }

    /// Whether the connection has a heartbeat: from the greeting until the close.
    pub fn is_alive(&self) -> bool {
        self.is_open() && lock(&self.state).is_greeted
    }

    fn command(&self, command: &impl Command) -> Result<()> {
        self.sender
            .command(command)
            .map_err(|_| Error::new(Kind::Connection, "Cannot write to closing transport"))
    }

    /// Asks Discord to put the bot into a voice channel, or out of it.
    pub fn voice_state(
        &self,
        guild: u64,
        channel: Option<u64>,
        mute: bool,
        deaf: bool,
    ) -> Result<()> {
        let Some(guild) = Id::new_checked(guild) else {
            return Ok(());
        };
        let channel = channel.and_then(Id::new_checked);
        self.command(&UpdateVoiceState::new(guild, channel, deaf, mute))
    }

    /// Asks for the members of a server. They come as `GUILD_MEMBERS_CHUNK` with the same `nonce`.
    pub fn ask_for_members(&self, guild: u64, nonce: &str) -> Result<()> {
        let Some(guild) = Id::new_checked(guild) else {
            return Ok(());
        };
        let all = RequestGuildMembers::builder(guild).nonce(nonce);
        self.command(&all.presences(false).query("", None))
    }

    /// Closes with this code. After 1000 Discord forgets the session.
    pub async fn close(&self, code: u16) {
        lock(&self.state).closed_with = Some(code);
        if self.sender.close(Goodbye::new(code, "")).is_ok() {
            // It is an error as soon as the connection is gone.
            while self.is_there.clone().changed().await.is_ok() {}
        }
    }

    /// Drops the connection at once, for one that does not answer any more.
    pub fn abort(&self) {
        self.task.abort();
    }

    /// Waits for the next event.
    pub async fn next(&self) -> Result<Event, End> {
        let heard = self.events.lock().await.recv().await;
        heard.unwrap_or_else(|| Err(after_close(lock(&self.state).closed_with, BROKEN, "")))
    }
}

/// Reads what comes in, until the connection ends.
struct Reader {
    shard: Shard,
    state: Arc<Mutex<State>>,
    events: mpsc::UnboundedSender<Result<Event, End>>,
}

impl Reader {
    async fn run(mut self) {
        // What Discord asked for before the close.
        let mut wish = None;
        let end = loop {
            let heard = match tokio::time::timeout(LONGEST_SILENCE, self.shard.next()).await {
                Ok(Some(Ok(heard))) => heard,
                Ok(Some(Err(error))) => {
                    tracing::warn!("Discord sent a frame that is not valid: {error}");
                    if !matches!(self.shard.state(), ShardState::Disconnected { .. }) {
                        continue;
                    }
                    Heard::Close(Some(Goodbye::new(BROKEN, "")))
                }
                Ok(None) => Heard::Close(Some(Goodbye::new(BROKEN, ""))),
                Err(_) => {
                    tracing::debug!("Timed out receiving packet. Attempting a reconnect.");
                    break wish.unwrap_or(End::Again { resume: true });
                }
            };
            match heard {
                Heard::Text(text) => {
                    let Some(event) = self.take(&text, &mut wish) else {
                        continue;
                    };
                    if self.events.send(Ok(event)).is_err() {
                        return;
                    }
                }
                Heard::Close(frame) => {
                    // `aiohttp` calls a close without a code 1000.
                    let frame = frame.unwrap_or(Goodbye::new(1000, ""));
                    let own = lock(&self.state).closed_with;
                    break wish.unwrap_or_else(|| after_close(own, frame.code, &frame.reason));
                }
            }
        };
        // Nobody listens any more after an own close.
        self.events.send(Err(end)).unwrap_or_default();
    }

    /// An event for the bot. The other frames change only what we know about the connection.
    fn take(&self, text: &str, wish: &mut Option<End>) -> Option<Event> {
        let mut frame: Value = serde_json::from_str(text).ok()?;
        let mut state = lock(&self.state);
        if let Some(sequence) = frame["s"].as_u64() {
            state.session.sequence = Some(sequence);
        }
        let data = frame["d"].take();
        match frame["op"].as_u64() {
            Some(0) => {
                let name = frame["t"].as_str()?.to_owned();
                if name == "READY" {
                    let text = |key: &str| data[key].as_str().map(str::to_owned);
                    state.session.id = text("session_id");
                    state.session.gateway = text("resume_gateway_url");
                }
                if name == "READY" || name == "RESUMED" {
                    let id = state.session.id.as_deref().unwrap_or("None");
                    tracing::info!("Discord: {name}, session {id}.");
                }
                return Some(Event { name, data });
            }
            Some(7) => *wish = Some(End::Again { resume: true }),
            Some(9) => {
                let resume = data == true;
                if !resume {
                    state.session = Session::default();
                    tracing::info!("Discord does not know the session any more.");
                }
                *wish = Some(End::Again { resume });
            }
            Some(10) => (state.is_greeted, state.answered) = (true, Instant::now()),
            Some(11) => {
                state.answered = Instant::now();
                state.latency = self.shard.latency().recent().first().copied();
            }
            _ => {}
        }
        None
    }
}

fn after_close(own: Option<u16>, code: u16, reason: &str) -> End {
    let last = own.unwrap_or(code);
    // `discord.py` opens a new connection when Discord closes with 1000.
    let again = (own.is_none() && code == 1000)
        || !matches!(last, 1000 | 4004 | 4010 | 4011 | 4012 | 4013 | 4014);
    if again {
        tracing::debug!("Websocket closed with {last} ({reason}), attempting a reconnect.");
        return End::Again { resume: true };
    }
    tracing::debug!("Websocket closed with {last} ({reason}), cannot reconnect.");
    End::Failed(Error::connection_closed(Some(last)))
}

/// The address in this program that leads to `far`, for one connection. Only this computer can reach it.
/// `is_there` ends with the connection.
async fn bridge(far: Socket, mut is_there: watch::Receiver<()>) -> Result<String> {
    let wrong = |error: std::io::Error| Error::new(Kind::Connection, error.to_string());
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .map_err(wrong)?;
    let address = listener.local_addr().map_err(wrong)?;
    tokio::spawn(async move {
        let passed = tokio::select! {
            near = listener.accept() => match near {
                Ok((near, _)) => join(near, &far).await,
                Err(error) => Err(error.into()),
            },
            _ = is_there.changed() => Err(Broken::ConnectionClosed),
        };
        if let Err(error) = passed {
            tracing::debug!("The live connection to Discord ended: {error}");
            far.abort();
        }
    });
    Ok(format!("ws://{address}"))
}

/// Passes the frames on in both directions. An error is an end without a close.
async fn join(near: TcpStream, far: &Socket) -> std::result::Result<(), Broken> {
    let limits = WebSocketConfig::default()
        .max_message_size(None)
        .max_frame_size(None);
    let mut near = tokio_tungstenite::accept_async_with_config(near, Some(limits)).await?;
    loop {
        tokio::select! {
            frame = far.next() => match frame {
                Frame::Text(text) => near.send(Message::text(text)).await?,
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
            frame = near.next() => match frame.ok_or(Broken::ConnectionClosed)?? {
                Message::Text(text) => {
                    if far.send_text(text.to_string()).await.is_err() {
                        tracing::debug!("The live connection to Discord ended.");
                    }
                }
                Message::Close(frame) => {
                    far.close(frame.map_or(1000, |frame| frame.code.into())).await;
                    // Reading sends the answer to the close.
                    while near.next().await.is_some_and(|frame| frame.is_ok()) {}
                    return Ok(());
                }
                _ => {}
            },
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
        crate::seconds(random * 2_f64.powi(self.step))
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
    use serde_json::json;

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
        let queue = InMemoryQueue::default();
        Link::open(&net(), &gateway.address, "secret", INTENTS, known, queue)
            .await
            .unwrap()
    }

    /// The next frame that is not a heartbeat.
    async fn said(gateway: &mut Gateway) -> Value {
        loop {
            let frame = gateway.received().await;
            if frame["op"] != 1 {
                return frame;
            }
        }
    }

    #[tokio::test]
    async fn it_says_who_it_is_and_keeps_the_session() {
        let mut gateway = Gateway::start().await;
        gateway.send(&hello());
        let link = open(&gateway, None).await;
        assert_eq!(
            gateway.line(),
            "GET /?v=10&encoding=json&compress=zstd-stream"
        );
        let who = said(&mut gateway).await;
        assert_eq!(
            (&who["op"], &who["d"]["token"], &who["d"]["intents"]),
            (&json!(2), &json!("Bot secret"), &json!(INTENTS))
        );
        gateway.send_packed(&ready(4));
        assert_eq!(link.next().await.unwrap().name, "READY");
        let session = Session {
            id: Some("abc".to_owned()),
            sequence: Some(4),
            gateway: Some("ws://later".to_owned()),
        };
        assert_eq!(link.session(), session);
        assert!(link.is_alive());
        // The heartbeat has the number of the last event.
        while gateway.received().await != json!({"op": 1, "d": 4}) {}
        assert_eq!(link.latency(), None);
        gateway.send(&json!({"op": 11}));
        while link.latency().is_none() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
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
            assert_eq!(link.next().await.unwrap().data["content"], text);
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
        assert_eq!(
            said(&mut gateway).await,
            json!({"op": 6, "d": {"seq": 9, "session_id": "abc", "token": "Bot secret"}})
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
        assert!(!link.is_open());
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

    #[tokio::test]
    async fn it_goes_through_a_proxy_also_with_a_known_session() {
        // The false Discord is the proxy too. Only a proxy knows the name.
        let mut gateway = Gateway::start().await;
        gateway.send(&hello());
        let net = Net::new(Some(&gateway.address.replace("ws:", "http:"))).unwrap();
        let known = Session {
            id: Some("abc".to_owned()),
            sequence: Some(9),
            gateway: Some("ws://later.invalid".to_owned()),
        };
        let queue = InMemoryQueue::default();
        let link = Link::open(&net, GATEWAY, "secret", INTENTS, Some(known), queue)
            .await
            .unwrap();
        assert_eq!(said(&mut gateway).await["op"], 6);
        assert_eq!(
            gateway.line(),
            "GET ws://later.invalid/?v=10&encoding=json&compress=zstd-stream"
        );
        gateway.send_packed(&json!({"op": 0, "t": "RESUMED", "s": 10, "d": {}}));
        assert_eq!(link.next().await.unwrap().name, "RESUMED");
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
