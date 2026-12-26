//! One terminal status POST per registered task. Redirects and the response
//! body are ignored. Only no-token mode may call a loopback address.
use reqwest::header::{HeaderMap, HeaderValue};
use std::time::Duration;
use tracing::warn;

use super::{
    Core, LOG,
    protocol::{Identity, Outcome},
    security::is_local,
};
use crate::{
    httpx::{ClientOptions, HttpClient, Timeouts},
    text::first_characters,
    url::SplitUrl,
    wire_json,
};

impl Core {
    pub(super) async fn push(&self, id: &Identity, outcome: &Outcome) {
        let Some(url) = self.store().take_url(&id.task) else {
            return;
        };
        let task = &id.task;
        let failure = match self.deliver(id, outcome, &url).await {
            Ok(200..300) => {
                self.metrics().push_sent += 1;
                tracing::debug!(target:LOG,"A2A: push notification sent for task {task}");
                return;
            }
            Ok(status) => format!("got HTTP {status}"),
            Err(error) => error,
        };
        self.metrics().push_failed += 1;
        warn!(target:LOG,"A2A: push notification for task {task} {failure}");
    }

    async fn deliver(&self, id: &Identity, outcome: &Outcome, url: &str) -> Result<u16, String> {
        let security = &self.settings.security;
        let destination = SplitUrl::new(url)
            .ok()
            .filter(|parsed| matches!(parsed.scheme.as_str(), "http" | "https"))
            .and_then(|parsed| parsed.host());
        let blocked = || format!("blocked — unsafe callback URL: {url}");
        let host = destination.ok_or_else(blocked)?;
        let (proxies, policy) = if is_local(&host) {
            if !security.localhost_only() {
                return Err(blocked());
            }
            (None, None)
        } else {
            let proxies = self.runtime.settings().proxies;
            let policy = self.runtime.url_policy();
            if !policy.permits(url, proxies.as_ref()).await {
                return Err(blocked());
            }
            (proxies, Some(policy))
        };
        let payload = self
            .wire
            .update(id, outcome.state, first_characters(&outcome.reply, 2000));
        let mut headers = HeaderMap::new();
        if let Some(signature) = security
            .signature(&payload)
            .map_err(|e| format!("failed: {e}"))?
        {
            headers.insert(
                "x-a2a-signature",
                HeaderValue::from_str(&signature).map_err(|e| format!("failed: {e}"))?,
            );
        }
        let client = HttpClient::new(ClientOptions {
            proxies,
            url_policy: policy,
            timeouts: Timeouts::all(Duration::from_secs(10)),
            ..ClientOptions::default()
        })
        .map_err(|e| format!("failed: {e}"))?;
        let status = client
            .post_callback(url, headers, wire_json::ascii(&payload).into_bytes())
            .await;
        client.close().await;
        status.map_err(|e| format!("failed: {e}"))
    }
}
