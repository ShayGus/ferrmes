//! Sends requests to the Telegram server, and loads files from it.

use std::{fmt, time::Duration};

use bytes::Bytes;
use serde_json::Value;

use super::{
    HOST, answer,
    error::{Kind, TelegramError},
    form::Form,
    ways::Ways,
    wire::{Answer, Fault, Limits, Request, Wire},
};

/// Where the server is, and how long a request may take.
#[derive(Clone)]
pub struct Settings {
    pub token: String,
    /// The address of the server up to the token, such as `https://api.telegram.org/bot`.
    pub base: String,
    /// The same for files: `https://api.telegram.org/file/bot`.
    pub base_files: String,
    pub limits: Limits,
    /// How long a write may take when a file goes out.
    pub write_files: Option<Duration>,
}

/// The token stays out of each text.
impl fmt::Debug for Settings {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        to.debug_struct("Settings")
            .field("base", &self.base)
            .field("limits", &self.limits)
            .finish_non_exhaustive()
    }
}

/// The time limits that one request changes. The inner `None` is no limit.
#[derive(Clone, Copy, Debug, Default)]
pub struct OwnLimits {
    pub connect: Option<Option<Duration>>,
    pub read: Option<Option<Duration>>,
    pub write: Option<Option<Duration>>,
    pub pool: Option<Option<Duration>>,
}

/// The Telegram server for one bot.
pub struct Client<W> {
    settings: Settings,
    /// The connections that wait for new messages. They are not the others, because such a request takes long.
    updates: Ways<W>,
    others: Ways<W>,
}

impl<W: Wire> Client<W> {
    pub const fn new(settings: Settings, updates: Ways<W>, others: Ways<W>) -> Self {
        Self {
            settings,
            updates,
            others,
        }
    }

    pub fn close(&self) {
        self.updates.close();
        self.others.close();
    }

    pub(crate) const fn read_limit(&self) -> Option<Duration> {
        self.settings.limits.read
    }

    /// The address of a file on the server.
    pub fn file_address(&self, path: &str) -> String {
        format!("{}{}/{path}", self.settings.base_files, self.settings.token)
    }

    /// Sends one request and gives its result.
    pub async fn call(
        &self,
        endpoint: &str,
        form: &Form,
        own: OwnLimits,
    ) -> Result<Value, TelegramError> {
        let usual = &self.settings.limits;
        let write = if form.has_files() {
            self.settings.write_files
        } else {
            usual.write
        };
        let request = Request {
            address: format!("{}{}/{endpoint}", self.settings.base, self.settings.token),
            form: Some(form.encode()),
            limits: Limits {
                connect: own.connect.unwrap_or(usual.connect),
                read: own.read.unwrap_or(usual.read),
                write: own.write.unwrap_or(write),
                pool: own.pool.unwrap_or(usual.pool),
            },
        };
        let ways = if endpoint == "getUpdates" {
            &self.updates
        } else {
            &self.others
        };
        answer::result(&Self::send(ways, &request).await?)
    }

    /// Loads a file from the server.
    pub async fn load(&self, address: &str, own: OwnLimits) -> Result<Bytes, TelegramError> {
        let usual = &self.settings.limits;
        let request = Request {
            address: address.to_owned(),
            form: None,
            limits: Limits {
                connect: own.connect.unwrap_or(usual.connect),
                read: own.read.unwrap_or(usual.read),
                write: own.write.unwrap_or(usual.write),
                pool: own.pool.unwrap_or(usual.pool),
            },
        };
        let answer = Self::send(&self.others, &request).await?;
        if (200..300).contains(&answer.status) {
            return Ok(answer.body);
        }
        Err(answer::result(&answer)
            .err()
            .unwrap_or_else(|| TelegramError::new(Kind::Network, "")))
    }

    async fn send(ways: &Ways<W>, request: &Request) -> Result<Answer, Fault> {
        ways.send(request, is_usual_server(&request.address)).await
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
