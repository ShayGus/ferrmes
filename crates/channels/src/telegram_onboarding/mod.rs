//! Managed Telegram bot pairing from Hermes v1.0.8,
//! `hermes_cli/telegram_managed_bot.py`. Text under test-kit/HERMES-LICENSE.
//! The setup caller owns the profile and decides where to save the result.

mod qr;
#[cfg(test)]
mod tests;

use std::time::Duration;

use reqwest::{
    Method,
    header::{AUTHORIZATION, HeaderMap, HeaderValue},
};
use serde_json::{Value, json};
use tokio::time::{Instant, sleep};
use unicode_general_category::{GeneralCategory, get_general_category};

use crate::{
    Proxies,
    httpx::{Body, ClientOptions, HttpClient, Timeouts},
    python, wire_json,
};

const DEFAULT_URL: &str = "https://setup.hermes-agent.nousresearch.com";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
const INTERVAL: Duration = Duration::from_secs(2);
const SPINNER: [char; 10] = ['⠋', '⠙', '⠹', '⠸', '⠼', '⠴', '⠦', '⠧', '⠇', '⠏'];

/// A bot created by the owner. Do not log or display the returned token.
pub struct TelegramBot {
    pub token: String,
    pub bot_username: Option<String>,
    pub owner_user_id: Option<u64>,
}

/// Onboarding API scoped to the caller's environment. Polling credentials
/// stay inside the operation that created the pairing.
pub struct TelegramOnboarding {
    url: String,
    proxies: Proxies,
}

struct Pairing {
    id: String,
    poll_token: String,
    link: String,
    qr: String,
}

fn decimal(text: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|c| get_general_category(c) == GeneralCategory::DecimalNumber)
}

fn valid_token(token: &str) -> bool {
    // The Python regular expression ends in $, which also matches just
    // before one final newline. Keep the token itself exactly as returned.
    let token = token.strip_suffix('\n').unwrap_or(token);
    token.split_once(':').is_some_and(|(number, key)| {
        decimal(number)
            && key.len() >= 30
            && key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    })
}

fn owner(value: &Value) -> Option<u64> {
    match value {
        Value::String(s) if decimal(s) => python::parse_int(s).ok()?.parse().ok(),
        other => other.as_u64(),
    }
    .filter(|&v| v != 0)
}

fn field(value: &Value, key: &str) -> Option<String> {
    value[key]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

impl TelegramOnboarding {
    /// Use the explicit service URL first, then `TELEGRAM_ONBOARDING_URL`
    /// from this profile, then Hermes's default service.
    #[must_use]
    pub fn new(
        url: Option<&str>,
        variable: impl Fn(&str) -> Option<String>,
        proxies: Proxies,
    ) -> Self {
        let setting = variable("TELEGRAM_ONBOARDING_URL");
        let url = url
            .filter(|v| !v.is_empty())
            .or_else(|| setting.as_deref().filter(|v| !v.is_empty()))
            .unwrap_or(DEFAULT_URL)
            .trim_end_matches('/')
            .to_owned();
        Self { url, proxies }
    }

    async fn request(&self, pairing: Option<&Pairing>) -> Option<Value> {
        let mut url = format!("{}/v1/telegram/pairings", self.url);
        let mut headers = HeaderMap::new();
        let (method, body) = if let Some(pairing) = pairing {
            url.push('/');
            url.push_str(&pairing.id);
            let mut auth = HeaderValue::from_str(&format!("Bearer {}", pairing.poll_token)).ok()?;
            auth.set_sensitive(true);
            headers.insert(AUTHORIZATION, auth);
            (Method::GET, Body::Empty)
        } else {
            let body = wire_json::utf8(&json!({"bot_name":"Hermes Agent"}), true);
            (Method::POST, Body::Json(body.into_bytes()))
        };
        // Hermes uses httpx.post/get. Each has its own cookie jar and pool.
        let client = HttpClient::new(ClientOptions {
            timeouts: Timeouts::all(REQUEST_TIMEOUT),
            proxies: Some(self.proxies.clone()),
            ..ClientOptions::default()
        })
        .ok()?;
        let response = client
            .request_limited(method, &url, headers, body, None, None)
            .await;
        client.close().await;
        let response = response.ok()?;
        if response.status != 200 && !(pairing.is_none() && response.status == 201) {
            return None;
        }
        response.json().ok()
    }

    async fn create(&self) -> Option<Pairing> {
        let data = self.request(None).await?;
        field(&data, "suggested_username")?;
        let link = field(&data, "deep_link")?;
        let qr = if python::truth(&data["qr_payload"]) {
            field(&data, "qr_payload")?
        } else {
            link.clone()
        };
        Some(Pairing {
            id: field(&data, "pairing_id")?,
            poll_token: field(&data, "poll_token")?,
            link,
            qr,
        })
    }

    async fn poll(&self, pairing: &Pairing) -> Option<TelegramBot> {
        let data = self.request(Some(pairing)).await?;
        let token = field(&data, "token")?;
        if data["status"] != "ready" || !valid_token(&token) {
            return None;
        }
        Some(TelegramBot {
            token,
            bot_username: field(&data, "bot_username"),
            owner_user_id: owner(&data["owner_user_id"]),
        })
    }

    /// Show the pairing link and progress, then return the new bot to the
    /// caller. The normal polling window is three minutes. A failed creation
    /// or timeout returns `None` so setup can offer manual configuration.
    pub async fn setup(
        &self,
        poll_timeout: Duration,
        mut output: impl FnMut(&str),
    ) -> Option<TelegramBot> {
        output(&format!(
            "\n  Contacting Hermes Telegram onboarding service: {}\n",
            self.url
        ));
        let Some(pairing) = self.create().await else {
            output(
                "  ✗ Could not reach the Hermes Telegram onboarding service.\n    Try the manual setup instead, or check your network.\n",
            );
            return None;
        };
        output(
            "  ✓ Pairing created\n  Rendering QR code...\n\n  Scan this QR code with your phone, or open the link below:\n\n",
        );
        if let Some(qr) = qr::render(&pairing.qr) {
            output(&qr);
        }
        output(&format!(
            "\n\n  Link: {}\n  When Telegram opens, tap 'Create Bot' to confirm.\n  (You can edit the bot display name before confirming)\n\n",
            pairing.link
        ));
        let start = Instant::now();
        let mut tick = 0;
        while start.elapsed() < poll_timeout {
            let remaining = poll_timeout
                .as_secs()
                .saturating_sub(start.elapsed().as_secs());
            output(&format!(
                "\r  {} Waiting for bot creation... ({remaining}s remaining) ",
                SPINNER[tick]
            ));
            tick = (tick + 1) % SPINNER.len();
            if let Some(bot) = self.poll(&pairing).await {
                output("\r  ✓ Bot created successfully!                              \n");
                return Some(bot);
            }
            sleep(INTERVAL).await;
        }
        output(
            "\r  ✗ Timed out waiting for bot creation.                    \n    The bot may still be created — check Telegram.\n    You can paste the token manually below, or re-run setup.\n",
        );
        None
    }
}
