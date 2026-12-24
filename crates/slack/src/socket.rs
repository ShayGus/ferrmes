//! The live connection to Slack ("Socket Mode"), as `SocketModeClient` of `slack_sdk` holds it.
//!
//! One task owns the connection. It opens a new one when Slack asks for that, when Slack closes the old one, and when
//! nothing comes any more. An answer to a message waits until there is a connection, so a change of the connection
//! loses none.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use futures_util::{SinkExt, StreamExt, future::BoxFuture};
use serde_json::{Map, Value, json};
use tokio::{
    sync::{Mutex, mpsc},
    task::JoinHandle,
    time::{Instant, MissedTickBehavior, interval_at, sleep, timeout},
};
use tokio_tungstenite::tungstenite::{Bytes, Message, Utf8Bytes};
use tokio_util::sync::CancellationToken;

use crate::{
    app::{App, Said, start},
    client::{Client, Named},
    error::{Error, Kind},
    json,
    net::{SocketError, WebSocket},
};

/// How often `slack_bolt` asks Slack if the connection still works.
pub const PING_INTERVAL: Duration = Duration::from_secs(10);

/// How long `aiohttp` waits for the other side to say goodbye.
const TIME_FOR_GOODBYE: Duration = Duration::from_secs(10);

/// How long Slack wants a program to wait when it does not say it.
const PAUSE: u64 = 30;

/// So many intervals without an answer to a ping mean that the connection is dead.
const INTERVALS_WITHOUT_ANSWER: f64 = 4.0;

const PING: &str = "sdk-ping-pong";

/// A live connection. It stops when it is dropped, and [`Socket::close`] also says goodbye to Slack.
#[derive(Debug)]
pub struct Socket {
    state: Arc<State>,
    stop: CancellationToken,
    task: Mutex<JoinHandle<()>>,
}

#[derive(Debug)]
struct State {
    is_open: AtomicBool,
    /// The bits of an `f64`: seconds since 1970. Zero is "never".
    last_ping_pong: AtomicU64,
    interval: Duration,
}

impl State {
    fn last_ping_pong(&self) -> Option<f64> {
        let bits = self.last_ping_pong.load(Ordering::Relaxed);
        (bits != 0).then(|| f64::from_bits(bits))
    }

    fn set_last_ping_pong(&self, time: Option<f64>) {
        let bits = time.map_or(0, f64::to_bits);
        self.last_ping_pong.store(bits, Ordering::Relaxed);
    }

    /// The seconds since Slack answered a ping, when these are too many.
    fn is_silent(&self) -> Option<f64> {
        let silent = (now() - self.last_ping_pong()?).trunc();
        let most = self.interval.as_secs_f64() * INTERVALS_WITHOUT_ANSWER;
        (silent >= most).then_some(silent)
    }
}

impl Socket {
    /// Starts to connect, and goes on until it works. The messages go to `app`.
    #[must_use]
    pub fn start(client: Client, app_token: &str, app: Arc<App>, interval: Duration) -> Self {
        let state = Arc::new(State {
            is_open: AtomicBool::new(false),
            last_ping_pong: AtomicU64::new(0),
            interval,
        });
        let stop = CancellationToken::new();
        let (answers, to_send) = mpsc::unbounded_channel();
        let (messages, inbox) = mpsc::unbounded_channel();
        let line = Line {
            client,
            app_token: app_token.to_owned(),
            state: Arc::clone(&state),
            messages,
            to_send,
            unsent: None,
            count: 0,
        };
        let task = tokio::spawn({
            let stop = stop.clone();
            async move {
                tokio::select! {
                    () = line.hold(stop) => {}
                    () = give(inbox, app, answers) => {}
                }
            }
        });
        Self {
            state,
            stop,
            task: Mutex::new(task),
        }
    }

    /// Says goodbye to Slack and stops. A function that has a message already goes on.
    pub async fn close(&self) {
        self.stop.cancel();
        let mut task = self.task.lock().await;
        if !task.is_finished()
            && let Err(error) = (&mut *task).await
        {
            tracing::warn!("The connection to Slack stopped with an error: {error}");
        }
    }

    /// Whether the connection is open and Slack answers.
    #[must_use]
    pub fn is_connected(&self) -> bool {
        !self.stop.is_cancelled()
            && self.state.is_open.load(Ordering::Relaxed)
            && self.state.is_silent().is_none()
    }

    /// When Slack answered a ping, in seconds since 1970.
    #[must_use]
    pub fn last_ping_pong_time(&self) -> Option<f64> {
        self.state.last_ping_pong()
    }

    #[must_use]
    pub fn ping_interval(&self) -> Duration {
        self.state.interval
    }

    /// Whether nothing holds the connection any more.
    #[must_use]
    pub fn is_finished(&self) -> bool {
        // Only `close` has the lock, and then the connection ends.
        self.task.try_lock().map_or(true, |task| task.is_finished())
    }
}

impl Drop for Socket {
    fn drop(&mut self) {
        self.stop.cancel();
    }
}

fn now() -> f64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.unwrap_or_default().as_secs_f64()
}

/// A message that Slack wants an answer to.
struct Envelope {
    id: Value,
    payload: Value,
}

/// Gives the messages to the app, in their order.
async fn give(
    mut inbox: mpsc::UnboundedReceiver<Envelope>,
    app: Arc<App>,
    answers: mpsc::UnboundedSender<Utf8Bytes>,
) {
    while let Some(Envelope { id, payload }) = inbox.recv().await {
        let (app, answers) = (Arc::clone(&app), answers.clone());
        // The messages wait together for the first answer of Slack, so they keep their order.
        let who = app.enter(&payload).await;
        start(async move {
            let done = match who {
                Ok(who) => app.dispatch(payload, &who).await,
                Err(reply) => reply.into(),
            };
            let status = done.reply.status;
            if status == 200 {
                let mut answer = Map::from_iter([("envelope_id".to_owned(), id)]);
                let payload = match done.reply.body {
                    Said::Nothing => None,
                    Said::Text(text) => Some(json!({"text": text})),
                    Said::Json(payload) => Some(payload),
                };
                answer.extend(payload.map(|payload| ("payload".to_owned(), payload)));
                // There is no reader after the end of the connection. Slack then sends the message again.
                answers.send(Value::Object(answer).to_string().into()).ok();
            } else {
                let body = done.reply.body;
                tracing::info!(
                    "Unsuccessful Bolt execution result (status: {status}, body: {body})"
                );
            }
            if let Some(then) = done.then {
                then.await;
            }
        });
    }
}

/// Why a connection is over.
enum End {
    /// Here is the address for the next one.
    Next(String),
    /// Slack closed it.
    Closed,
    /// It broke.
    Broken,
    /// The bot stops.
    Stop,
}

/// What the owner of the connection has.
struct Line {
    client: Client,
    app_token: String,
    state: Arc<State>,
    messages: mpsc::UnboundedSender<Envelope>,
    to_send: mpsc::UnboundedReceiver<Utf8Bytes>,
    /// An answer that did not get through.
    unsent: Option<Utf8Bytes>,
    /// The number of the connection, for the log.
    count: u64,
}

impl Line {
    async fn hold(mut self, stop: CancellationToken) {
        let mut address = None;
        let mut is_first = true;
        loop {
            let connect = stop.run_until_cancelled(self.connect(address.take()));
            let Some(mut socket) = connect.await else {
                break;
            };
            self.count += 1;
            self.state.is_open.store(true, Ordering::Relaxed);
            tracing::info!("A new session (s_{}) has been established", self.count);
            if std::mem::take(&mut is_first) {
                tracing::info!("⚡️ Bolt app is running!");
            }
            let end = self.serve(&mut socket, &stop).await;
            self.state.is_open.store(false, Ordering::Relaxed);
            match end {
                End::Next(next) => {
                    // Slack counts the connections, so the old one goes first.
                    stop.run_until_cancelled(goodbye(&mut socket)).await;
                    tracing::info!("The old session (s_{}) has been abandoned", self.count);
                    address = Some(next);
                }
                End::Closed => {
                    tracing::info!(
                        "Received CLOSE event from s_{}. Reconnecting...",
                        self.count
                    );
                }
                End::Broken => {
                    let count = self.count;
                    drop(socket);
                    stop.run_until_cancelled(sleep(self.state.interval)).await;
                    tracing::info!(
                        "The session (s_{count}) seems to be already closed. Reconnecting..."
                    );
                }
                End::Stop => {
                    goodbye(&mut socket).await;
                    tracing::info!(
                        "The current session (s_{}) has been abandoned by disconnect() method call",
                        self.count
                    );
                    break;
                }
            }
        }
        self.state.is_open.store(false, Ordering::Relaxed);
    }

    /// Opens a connection. It goes on until it works.
    async fn connect(&self, mut address: Option<String>) -> WebSocket {
        loop {
            let ready = match address.take() {
                Some(address) => Ok(address),
                None => new_address(self.client.clone(), self.app_token.clone()).await,
            };
            let error = match ready {
                Ok(ready) => match self.client.open_socket(&ready).await {
                    Ok(socket) => return socket,
                    Err(error) => {
                        // An address is good for one connection. Slack refuses it the next time.
                        if matches!(error, SocketError::Net(_)) {
                            address = Some(ready);
                        }
                        error.to_string()
                    }
                },
                Err(error) => error.to_string(),
            };
            tracing::error!("Failed to connect (error: {error}); Retrying...");
            sleep(self.state.interval).await;
        }
    }

    /// Reads and writes until the connection is over.
    async fn serve(&mut self, socket: &mut WebSocket, stop: &CancellationToken) -> End {
        let interval = self.state.interval;
        let mut tick = interval_at(Instant::now(), interval);
        tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut is_first = true;
        // `aiohttp` sends a ping after one interval without a word, and waits half an interval for an answer.
        let silence = interval + interval / 2;
        let mut last_word = Instant::now();
        let mut next: Option<BoxFuture<'_, Result<String, Error>>> = None;
        loop {
            let unsent = self.unsent.take();
            if let Some(answer) = unsent
                && let Err(error) = say(socket, Message::Text(answer.clone()), silence).await
            {
                tracing::debug!("Failed to send a message: {error}");
                self.unsent = Some(answer);
                return End::Broken;
            }
            tokio::select! {
                () = stop.cancelled() => return End::Stop,
                Some(answer) = self.to_send.recv() => self.unsent = Some(answer),
                word = socket.next() => {
                    last_word = Instant::now();
                    match word {
                        Some(Ok(Message::Text(text))) => {
                            if self.read(&text) && next.is_none() {
                                next = Some(self.next_address(Duration::ZERO));
                            }
                        }
                        Some(Ok(Message::Pong(data))) => self.answered(&data),
                        Some(Ok(Message::Close(_))) => return End::Closed,
                        // The library answers a ping itself.
                        Some(Ok(_)) => {}
                        Some(Err(error)) => {
                            tracing::debug!("The connection to Slack broke: {error}");
                            return End::Broken;
                        }
                        None => return End::Broken,
                    }
                }
                () = tokio::time::sleep_until(last_word + silence) => return End::Broken,
                _ = tick.tick() => {
                    let time = now();
                    if self.state.last_ping_pong().is_none() && !is_first {
                        self.state.set_last_ping_pong(Some(time));
                    }
                    is_first = false;
                    let ping = Bytes::from(format!("{PING}:{time}"));
                    if let Err(error) = say(socket, Message::Ping(ping), silence).await {
                        tracing::warn!("Failed to send a ping message (s_{}): {error}", self.count);
                        return End::Broken;
                    }
                    if let Some(silent) = self.state.is_silent() {
                        tracing::info!(
                            "The session (s_{}) seems to be stale. Reconnecting... reason: disconnected for {silent}+ seconds)",
                            self.count
                        );
                        self.state.set_last_ping_pong(None);
                        self.state.is_open.store(false, Ordering::Relaxed);
                        next.get_or_insert_with(|| self.next_address(Duration::ZERO));
                    }
                }
                address = async { match &mut next {
                    Some(next) => next.await,
                    None => std::future::pending().await,
                }} => match address {
                    Ok(address) => return End::Next(address),
                    Err(error) => {
                        tracing::error!("Failed to run message listeners: {error}");
                        next = Some(self.next_address(interval));
                    }
                }
            }
        }
    }

    /// Asks for the address of the next connection, while the old one still works.
    fn next_address(&self, wait: Duration) -> BoxFuture<'static, Result<String, Error>> {
        let (client, app_token) = (self.client.clone(), self.app_token.clone());
        Box::pin(async move {
            sleep(wait).await;
            new_address(client, app_token).await
        })
    }

    /// Reads a message. Gives yes when Slack wants a new connection.
    fn read(&self, text: &str) -> bool {
        // Slack also sends plain words now and then.
        if !text.starts_with('{') {
            return false;
        }
        let mut message = match json::read(text) {
            Ok(Value::Object(message)) => message,
            Ok(_) => return false,
            Err(error) => {
                // The text itself can hold a secret of a person.
                tracing::error!(
                    "Failed to process a message: {error}, session: s_{}",
                    self.count
                );
                return false;
            }
        };
        if message.get("type").and_then(Value::as_str) == Some("disconnect") {
            return true;
        }
        let parts = ["type", "envelope_id", "payload"].map(|name| message.shift_remove(name));
        let [Some(_), Some(id), Some(payload)] = parts else {
            return false;
        };
        let payload = match payload {
            payload @ Value::Object(_) => payload,
            Value::String(text) => json!({"text": text}),
            _ => {
                tracing::error!("Failed to run message listeners: Unsupported payload data type");
                return false;
            }
        };
        // The reader lives as long as this task.
        self.messages.send(Envelope { id, payload }).ok();
        false
    }

    /// Reads the time in the answer to a ping.
    fn answered(&self, data: &[u8]) {
        let time = str::from_utf8(data).ok().and_then(|data| {
            let (name, time) = data.split_once(':')?;
            (name == PING).then(|| time.parse().ok())?
        });
        if time.is_some() {
            self.state.set_last_ping_pong(time);
        }
    }
}

/// Sends a message. A dead connection can hold it back for minutes, so there is a limit.
async fn say(socket: &mut WebSocket, message: Message, limit: Duration) -> Result<(), String> {
    match timeout(limit, socket.send(message)).await {
        Ok(sent) => sent.map_err(|error| error.to_string()),
        Err(_) => Err("nobody reads".to_owned()),
    }
}

async fn goodbye(socket: &mut WebSocket) {
    let talk = async {
        if socket.close(None).await.is_ok() {
            while let Some(Ok(_)) = socket.next().await {}
        }
    };
    if timeout(TIME_FOR_GOODBYE, talk).await.is_err() {
        tracing::debug!("Slack did not say goodbye");
    }
}

/// Asks Slack for the address of a new connection. It waits when Slack wants that.
async fn new_address(client: Client, app_token: String) -> Result<String, Error> {
    loop {
        let named = Named::from_iter([("app_token".to_owned(), app_token.clone().into())]);
        let error = match client.call("apps_connections_open", named).await {
            Ok(answer) => {
                let address = answer.text("url").map(str::to_owned);
                return address.ok_or_else(|| Error::new(Kind::Request, "'url'"));
            }
            Err(error) => error,
        };
        if error.code() != Some("ratelimited") {
            if error.kind == Kind::Api {
                tracing::error!("Failed to retrieve WSS URL: {error}");
            }
            return Err(error);
        }
        let wait = error
            .answer()
            .and_then(|answer| answer.header("retry-after"));
        let wait = wait
            .and_then(|wait| wait.trim().parse().ok())
            .unwrap_or(PAUSE);
        tracing::info!("Rate limited. Retrying in {wait} seconds...");
        sleep(Duration::from_secs(wait)).await;
    }
}
