#[cfg(test)]
mod tests;

use std::time::Duration;

use tokio::time::sleep;
use tracing::{error, info, warn};

use crate::{
    Channel, Recipient, SendError, SendErrorKind, SendResult, channel::LOG, text::first_characters,
};

const RETRIES: u32 = 2;
const FIRST_WAIT: Duration = Duration::from_secs(2);
/// Nobody waits longer than this for a chat app that wants no messages.
const LONGEST_WAIT: Duration = Duration::from_mins(1);
/// How many characters of a text go out when the chat app refused it.
const PLAIN_TEXT: usize = 3500;

/// Sends an answer. It tries again when the connection fails, and once more as plain text when the chat app refuses
/// the message.
///
/// # Errors
///
/// Returns the last send error, including its retry information if the plain-text fallback fails.
pub async fn send_with_retry(channel: &dyn Channel, to: &Recipient, text: &str) -> SendResult {
    let name = channel.platform().log_name();
    let mut file_attempted = false;
    let mut error = match channel.send_attempt(to, text, &mut file_attempted).await {
        Err(error) => error,
        sent @ Ok(_) => return sent,
    };
    if error.is_final || (!can_retry(&error) && error.is_timeout()) {
        return Err(error);
    }
    let mut attempt = 1;
    while can_retry(&error) {
        if attempt > RETRIES {
            return Err(give_up(channel, to, error).await);
        }
        let wait = error.retry_after.unwrap_or(FIRST_WAIT * attempt);
        if error.retry_after.is_some() && wait > LONGEST_WAIT {
            error!(
                target: LOG,
                "[{name}] Server asked to retry after {:.0}s (> {:.0}s inline cap); returning typed failure for \
                 redelivery instead of sleeping: {error}",
                wait.as_secs_f64(),
                LONGEST_WAIT.as_secs_f64(),
            );
            return Err(error);
        }
        let wait = wait + Duration::from_secs_f64(rand::random());
        warn!(
            target: LOG,
            "[{name}] Send failed (attempt {attempt}/{RETRIES}, retrying in {:.1}s): {error}",
            wait.as_secs_f64(),
        );
        sleep(wait).await;
        let result = if error.delivered.is_some() {
            let Some(result) = channel.resume_partial_send(to, &error).await else {
                warn!(target: LOG, "[{name}] Split send partly delivered and the remainder cannot be resumed safely; not re-sending the whole payload (would duplicate the visible head): {error}");
                return Err(error);
            };
            result
        } else {
            channel.send_attempt(to, text, &mut file_attempted).await
        };
        error = match result {
            Err(error) if error.is_final => return Err(error),
            Err(error) => error,
            sent @ Ok(_) => {
                info!(target: LOG, "[{name}] Send succeeded on retry {attempt}");
                return sent;
            }
        };
        attempt += 1;
    }
    if error.delivered.is_some() {
        warn!(
            target: LOG,
            "[{name}] Send failed after partial delivery: {error} — not re-sending as plain text",
        );
        return Err(error);
    }
    warn!(target: LOG, "[{name}] Send failed: {error} — trying plain-text fallback");
    let start = first_characters(text, PLAIN_TEXT);
    let settings = channel.gateway().settings();
    let sent = if settings.shows_warnings {
        channel
            .send_attempt(to, &settings.notices.plain_text(start), &mut file_attempted)
            .await
    } else {
        channel.send_attempt(to, start, &mut file_attempted).await
    };
    if let Err(error) = &sent {
        error!(target: LOG, "[{name}] Fallback send also failed: {error}");
    }
    sent
}

fn can_retry(error: &SendError) -> bool {
    error.is_retryable
        || error.retry_after.is_some()
        || error.kind() == SendErrorKind::RateLimited
        || error.is_network_fault()
}

/// Tells the user that the answer is lost, if the chat app takes messages.
async fn give_up(channel: &dyn Channel, to: &Recipient, error: SendError) -> SendError {
    let name = channel.platform().log_name();
    if error.kind() == SendErrorKind::RateLimited || error.retry_after.is_some() {
        error!(
            target: LOG,
            "[{name}] Rate-limited send exhausted retries; returning typed failure for redelivery (no notice sent \
             inside active flood penalty): {error}",
        );
        return error;
    }
    error!(target: LOG, "[{name}] Failed to deliver response after {RETRIES} retries: {error}");
    let notices = channel.gateway().settings().notices;
    channel.send(to, &notices.delivery_failed).await.ok();
    error
}
