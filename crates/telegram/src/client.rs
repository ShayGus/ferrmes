//! Sends requests to the Telegram server, and loads files from it.

use std::{
    fmt,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use bytes::Bytes;
use futures_util::future::BoxFuture;
use serde_json::Value;

use super::{
    HOST, answer,
    error::{Kind, TelegramError},
    form::Form,
    ways::Ways,
    wire::{Answer, Limits, Request, Wire},
};

/// The place of the token in the address of an own server.
const TOKEN: &str = "{token}";

/// Where the server is, and who the bot is.
#[derive(Clone)]
pub struct Settings {
    pub token: String,
    /// The address of the server up to the token, such as `https://api.telegram.org/bot`.
    pub base: String,
    /// The same for files: `https://api.telegram.org/file/bot`.
    pub base_files: String,
    /// An own server on this computer. It reads and gives files by their paths.
    pub is_local: bool,
}

impl Settings {
    /// An address with the token. An own server can want it in another place.
    fn with_token(&self, base: &str) -> String {
        if base.contains(TOKEN) {
            base.replace(TOKEN, &self.token)
        } else {
            format!("{base}{}", self.token)
        }
    }

    pub fn whole_base(&self) -> String {
        self.with_token(&self.base)
    }

    pub fn whole_base_files(&self) -> String {
        self.with_token(&self.base_files)
    }
}

/// The token stays out of each text.
impl fmt::Debug for Settings {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        to.debug_struct("Settings")
            .field("base", &self.base)
            .finish_non_exhaustive()
    }
}

/// How long a request may take.
#[derive(Clone, Copy, Debug)]
pub struct Usual {
    pub limits: Limits,
    /// How long a write may take when a file goes out.
    pub write_files: Option<Duration>,
}

/// Sees each answer before the client reads it.
pub type Watcher = Box<dyn Fn(Answer) -> BoxFuture<'static, ()> + Send + Sync>;

/// The connections of a bot for one kind of requests.
pub struct Connection<W> {
    ways: Ways<W>,
    usual: Usual,
    is_open: AtomicBool,
    watcher: OnceLock<Watcher>,
}

impl<W: Wire> Connection<W> {
    pub const fn new(ways: Ways<W>, usual: Usual) -> Self {
        Self {
            ways,
            usual,
            is_open: AtomicBool::new(true),
            watcher: OnceLock::new(),
        }
    }

    pub fn is_open(&self) -> bool {
        self.is_open.load(Ordering::SeqCst)
    }

    pub fn open(&self) {
        self.is_open.store(true, Ordering::SeqCst);
    }

    /// Lets go of all connections. No request goes out before [`Self::open`].
    pub fn close(&self) {
        self.is_open.store(false, Ordering::SeqCst);
        self.ways.close();
    }

    /// Lets go of all connections, and makes new ones for the next request.
    pub fn renew(&self) {
        self.ways.close();
    }

    /// Only the first watcher counts.
    pub fn watch(&self, watcher: Watcher) {
        _ = self.watcher.set(watcher);
    }

    const fn limits(&self, own: OwnLimits, has_files: bool) -> Limits {
        let usual = self.usual.limits;
        let write = if has_files {
            self.usual.write_files
        } else {
            usual.write
        };
        Limits {
            connect: own.connect.or(usual.connect),
            read: own.read.or(usual.read),
            write: own.write.or(write),
            pool: own.pool.or(usual.pool),
        }
    }

    async fn send(&self, request: &Request) -> Result<Answer, TelegramError> {
        if !self.is_open() {
            // The library has no class of its own for it.
            let text = "This HTTPXRequest is not initialized!";
            return Err(TelegramError::new(Kind::Network, text));
        }
        let is_usual = is_usual_server(&request.address);
        let answer = self.ways.send(request, is_usual).await?;
        if let Some(watcher) = self.watcher.get() {
            watcher(answer.clone()).await;
        }
        Ok(answer)
    }
}

/// A time limit of one request.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Own {
    /// The one that all requests have.
    #[default]
    Usual,
    /// Another one. `None` is no limit.
    Is(Option<Duration>),
}

impl Own {
    const fn or(self, usual: Option<Duration>) -> Option<Duration> {
        match self {
            Self::Usual => usual,
            Self::Is(own) => own,
        }
    }
}

/// The time limits that one request changes.
#[derive(Clone, Copy, Debug, Default)]
pub struct OwnLimits {
    pub connect: Own,
    pub read: Own,
    pub write: Own,
    pub pool: Own,
}

/// The Telegram server for one bot.
pub struct Client<W> {
    pub settings: Settings,
    /// The connections that wait for new messages. They are not the others, because such a request takes long.
    pub updates: Arc<Connection<W>>,
    pub others: Arc<Connection<W>>,
}

impl<W: Wire> Client<W> {
    pub(crate) fn read_limit(&self) -> Option<Duration> {
        self.updates.usual.limits.read
    }

    /// The address of a file on the server.
    pub fn file_address(&self, path: &str) -> String {
        format!("{}/{path}", self.settings.whole_base_files())
    }

    /// Sends one request and gives its result.
    pub async fn call(
        &self,
        endpoint: &str,
        form: &Form,
        own: OwnLimits,
    ) -> Result<Value, TelegramError> {
        let connection = if endpoint == "getUpdates" {
            &self.updates
        } else {
            &self.others
        };
        let request = Request {
            address: format!("{}/{endpoint}", self.settings.whole_base()),
            form: Some(form.encode()),
            limits: connection.limits(own, form.has_files()),
        };
        answer::result(&connection.send(&request).await?)
    }

    /// Loads a file from the server.
    pub async fn load(&self, address: &str, own: OwnLimits) -> Result<Bytes, TelegramError> {
        let request = Request {
            address: address.to_owned(),
            form: None,
            limits: self.others.limits(own, false),
        };
        let answer = self.others.send(&request).await?;
        if (200..300).contains(&answer.status) {
            return Ok(answer.body);
        }
        Err(answer::result(&answer)
            .err()
            .unwrap_or_else(|| TelegramError::new(Kind::Network, "")))
    }
}

/// Whether an address is one of the usual server, which has more than one IP address.
fn is_usual_server(address: &str) -> bool {
    let rest = address
        .strip_prefix("https://")
        .or_else(|| address.strip_prefix("http://"));
    let rest = rest.and_then(|rest| rest.strip_prefix(HOST));
    rest.is_some_and(|rest| rest.is_empty() || rest.starts_with(['/', ':']))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_usual_server_has_more_addresses() {
        for (address, is_usual) in [
            ("https://api.telegram.org/bot1:a/getMe", true),
            ("https://api.telegram.org:443/bot", true),
            ("https://api.telegram.org.example.org/bot", false),
            ("http://127.0.0.1:8081/bot", false),
        ] {
            assert_eq!(is_usual_server(address), is_usual, "{address}");
        }
    }
}
