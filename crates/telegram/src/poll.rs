//! Asks Telegram for new messages, again and again, and tells Telegram where to send them.

use std::{
    future::Future,
    sync::atomic::{AtomicI64, Ordering},
    time::Duration,
};

use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use super::{
    client::{Client, Own, OwnLimits},
    error::{Kind, TelegramError},
    form::{Field, Form},
    wire::Wire,
};

/// How long one question waits for a new message.
const WAIT: Duration = Duration::from_secs(10);
/// The time that Telegram gets on top of the pause that it asked for.
const SLACK: Duration = Duration::from_millis(500);
const LONGEST_PAUSE: Duration = Duration::from_secs(30);

/// How often a step may run again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Again {
    Always,
    Times(u32),
}

impl Again {
    /// Whether the step may run again after this many faults.
    const fn may(self, before: u32) -> bool {
        match self {
            Self::Always => true,
            Self::Times(most) => before < most,
        }
    }
}

/// Runs a step until it works. The pause after a fault grows, unless Telegram says how long it is.
async fn until_it_works<F: Future<Output = Result<(), TelegramError>>>(
    name: &str,
    again: Again,
    mut on_error: impl FnMut(&TelegramError),
    step: impl Fn() -> F,
) -> Result<(), TelegramError> {
    let mut pause = Duration::from_secs(1);
    for before in 0.. {
        let Err(error) = step().await else {
            return Ok(());
        };
        pause = pause_after(&error, pause)?;
        if !matches!(error.kind, Kind::RetryAfter(_) | Kind::TimedOut) {
            on_error(&error);
        }
        if !again.may(before) {
            tracing::error!(
                "Network Retry Loop ({name}): Failed run number {before}. Aborting. {error}"
            );
            return Err(error);
        }
        tokio::time::sleep(pause).await;
    }
    Ok(())
}

/// The pause before the next try. A wrong token does not get better, so there is none.
fn pause_after(error: &TelegramError, before: Duration) -> Result<Duration, TelegramError> {
    Ok(match error.kind {
        Kind::RetryAfter(seconds) => {
            SLACK + Duration::from_secs(u64::try_from(seconds).unwrap_or_default())
        }
        Kind::TimedOut => Duration::ZERO,
        Kind::InvalidToken => return Err(error.clone()),
        _ if before.is_zero() => Duration::from_secs(1),
        _ => (before * 3 / 2).min(LONGEST_PAUSE),
    })
}

fn form(fields: Value) -> Result<Form, TelegramError> {
    let mut form = Form::default();
    if let Value::Object(fields) = fields {
        for (name, value) in fields {
            form.add(&name, Field::Plain(value))
                .map_err(|error| TelegramError::new(Kind::Telegram, &error.to_string()))?;
        }
    }
    Ok(form)
}

/// How to begin: which kinds of updates the bot wants, and whether the old ones still count.
#[derive(Clone, Debug, Default)]
pub struct Begin {
    pub allowed_updates: Value,
    pub drop_pending_updates: Option<bool>,
}

/// Where Telegram sends the messages, when it sends them itself.
#[derive(Clone)]
pub struct Hook {
    pub address: String,
    pub secret: Option<String>,
}

/// The place in the list of updates. It stays when the bot asks again after a pause.
#[derive(Debug, Default)]
pub struct Place(AtomicI64);

impl Place {
    /// The number of the update that comes next.
    pub fn next(&self) -> i64 {
        self.0.load(Ordering::SeqCst)
    }

    /// Asks one time for updates.
    async fn ask<W: Wire>(
        &self,
        client: &Client<W>,
        begin: &Begin,
        wait: Duration,
    ) -> Result<Vec<Value>, TelegramError> {
        let form = form(json!({
            "timeout": wait.as_secs(), "offset": self.next(), "allowed_updates": begin.allowed_updates,
        }))?;
        let own = OwnLimits {
            read: Own::Is(Some(client.read_limit().unwrap_or_default() + wait)),
            ..OwnLimits::default()
        };
        match client.call("getUpdates", &form, own).await? {
            Value::Array(updates) => Ok(updates),
            _ => Err(TelegramError::new(
                Kind::Telegram,
                "Invalid server response",
            )),
        }
    }

    /// Asks for updates until `stop`, and gives each one to `take`.
    ///
    /// # Errors
    ///
    /// Only a wrong token ends it before `stop`.
    pub async fn poll<W: Wire, E: Future<Output = ()>>(
        &self,
        client: &Client<W>,
        begin: &Begin,
        stop: &CancellationToken,
        on_error: impl Fn(TelegramError) -> E,
        take: impl Fn(Value),
    ) -> Result<(), TelegramError> {
        let mut pause = Duration::ZERO;
        loop {
            let updates = tokio::select! {
                biased;
                () = stop.cancelled() => break,
                updates = self.ask(client, begin, WAIT) => updates,
            };
            match updates {
                Ok(updates) => {
                    pause = Duration::ZERO;
                    let last = updates.last().and_then(|last| last["update_id"].as_i64());
                    for update in updates {
                        take(update);
                    }
                    if let Some(last) = last {
                        self.0.store(last + 1, Ordering::SeqCst);
                    }
                }
                Err(error) => {
                    if error.kind == Kind::InvalidToken {
                        tracing::error!(
                            "Network Retry Loop (Polling Updates): Invalid token. Aborting retry loop."
                        );
                    }
                    pause = pause_after(&error, pause)?;
                    if !matches!(error.kind, Kind::RetryAfter(_) | Kind::TimedOut) {
                        on_error(error).await;
                    }
                }
            }
            if !pause.is_zero() {
                tokio::select! {
                    () = stop.cancelled() => break,
                    () = tokio::time::sleep(pause) => {}
                }
            }
        }
        Ok(())
    }

    /// Tells Telegram which updates arrived. Otherwise it sends the last ones again.
    pub async fn mark<W: Wire>(&self, client: &Client<W>, begin: &Begin) {
        if let Err(error) = self.ask(client, begin, Duration::ZERO).await {
            tracing::error!(
                "Error while calling `get_updates` one more time to mark all fetched updates. Suppressing error to ensure \
                 graceful shutdown. When polling for updates is restarted, updates may be fetched again. Please adjust \
                 timeouts via `ApplicationBuilder` or the parameter `get_updates_request` of `Bot`. {error}"
            );
        }
    }
}

/// Tells Telegram that the bot asks for its messages itself, or where to send them.
pub async fn begin<W: Wire>(
    client: &Client<W>,
    begin: &Begin,
    hook: Option<&Hook>,
    again: Again,
) -> Result<(), TelegramError> {
    let own = OwnLimits::default();
    if hook.is_none() || begin.drop_pending_updates == Some(true) {
        let form = form(json!({"drop_pending_updates": begin.drop_pending_updates}))?;
        until_it_works(
            "Bootstrap delete Webhook",
            again,
            |_| (),
            async || client.call("deleteWebhook", &form, own).await.map(drop),
        )
        .await?;
    }
    if let Some(hook) = hook {
        let form = form(json!({
            "url": hook.address, "max_connections": 40, "allowed_updates": begin.allowed_updates,
            "drop_pending_updates": begin.drop_pending_updates, "secret_token": hook.secret,
        }))?;
        until_it_works(
            "Bootstrap Set Webhook",
            again,
            |_| (),
            async || client.call("setWebhook", &form, own).await.map(drop),
        )
        .await?;
    }
    Ok(())
}
