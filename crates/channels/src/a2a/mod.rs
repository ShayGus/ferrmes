//! Hermes v1.0.8's inbound Agent-to-Agent connection. The server accepts
//! both the v1 JSON-RPC methods and the legacy spellings in the Python plugin.
//! Wire messages and protocol text are covered by test-kit/HERMES-LICENSE.
mod conversation;
mod metrics;
#[cfg(target_os = "linux")]
mod peer;
mod protocol;
mod push;
mod rpc;
mod security;
mod server;
mod settings;
mod store;
#[cfg(feature = "test-kit")]
pub mod test_kit;
#[cfg(test)]
mod tests;

use self::{
    conversation::Conversations,
    metrics::Metrics,
    protocol::{Outcome, State, Wire},
    server::Running,
    store::Store,
};
use crate::{
    Channel, ChatInfo, ChatKind, ConnectError, Connected, Gateway, MessageEvent, Platform,
    ProcessingOutcome, Recipient, SendResult, Sent, UrlPolicy, python,
};
use async_trait::async_trait;
pub use settings::A2aSettings;
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};
use tokio::sync::Mutex as AsyncMutex;
use tracing::{error, info, warn};

const LOG: &str = "hermes_plugins.platforms__a2a.adapter";

/// A routed turn for the process that owns the named profile. `input_id` is
/// stable across retries with the same message ID.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct A2aForward {
    pub profile: String,
    pub agent: String,
    pub tenant: String,
    pub peer: String,
    pub context_id: String,
    pub input_id: String,
    pub text: String,
    pub timeout: i64,
}

/// A timeout leaves the profile owner's accepted work intact.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum A2aReceipt {
    Completed(String),
    Failed(String),
    Unavailable,
    TimedOut,
    Unverified(String),
}

/// Gateway operations required by the A2A transport. The gateway supplies
/// its own profile's runtime, egress policy and tool registry.
#[async_trait]
pub trait A2aRuntime: Gateway {
    fn ready(&self) -> bool;
    fn toolsets(&self) -> BTreeMap<String, Vec<String>>;
    fn redact_for_egress(&self, reply: &str) -> String;
    fn url_policy(&self) -> UrlPolicy;
    async fn forward_to_owner(&self, request: A2aForward) -> A2aReceipt;
}

struct Core {
    settings: A2aSettings,
    runtime: Arc<dyn A2aRuntime>,
    wire: Wire,
    records: Mutex<Store>,
    metrics: Arc<Mutex<Metrics>>,
    files: Arc<Conversations>,
}
impl Core {
    fn store(&self) -> MutexGuard<'_, Store> {
        self.records.lock().unwrap_or_else(PoisonError::into_inner)
    }
    fn metrics(&self) -> MutexGuard<'_, Metrics> {
        self.metrics.lock().unwrap_or_else(PoisonError::into_inner)
    }
    fn expire(&self) {
        let limit = self.settings.timeout().as_secs_f64().clamp(300.0, 86400.0);
        let failed = self.store().expire(self.wire.time(), limit);
        for id in failed {
            warn!(target:LOG,"A2A: orphaned task {id} marked failed (timeout {limit}s)");
            self.metrics().tasks_failed += 1;
        }
    }
    fn redact(&self, text: &str) -> String {
        if text.is_empty() {
            String::new()
        } else {
            security::redact_emails(&self.runtime.redact_for_egress(text))
        }
    }
}

/// The HTTP listener and task store of one A2A profile.
pub struct A2aChannel {
    core: Arc<Core>,
    running: AsyncMutex<Option<Running>>,
}

impl A2aChannel {
    #[must_use]
    pub fn new(settings: A2aSettings, runtime: Arc<dyn A2aRuntime>) -> Self {
        Self::with_wire(settings, runtime, Wire::default())
    }
    fn with_wire(settings: A2aSettings, runtime: Arc<dyn A2aRuntime>, wire: Wire) -> Self {
        let files = Arc::new(Conversations::new(settings.home.clone()));
        Self {
            core: Arc::new(Core {
                files,
                settings,
                runtime,
                metrics: Metrics::shared(&wire),
                wire,
                records: Mutex::default(),
            }),
            running: AsyncMutex::default(),
        }
    }
}

#[async_trait]
impl Channel for A2aChannel {
    fn platform(&self) -> Platform {
        Platform::A2A
    }
    fn gateway(&self) -> &dyn Gateway {
        self.core.runtime.as_ref()
    }
    fn authorization_is_upstream(&self) -> bool {
        true
    }

    async fn connect(&self, _is_reconnect: bool) -> Result<Connected, ConnectError> {
        let mut running = self.running.lock().await;
        if let Some(listener) = running.as_ref() {
            return Ok(listener.connected());
        }
        let settings = &self.core.settings;
        let security = &settings.security;
        let host = &security.host;
        let port = settings.port;
        let listener = Running::start(Arc::clone(&self.core)).await.map_err(|e| {
            let reason = e
                .raw_os_error()
                .map_or_else(|| e.to_string(), python::os_error);
            error!(target:LOG,"A2A: could not bind {host}:{port} — {reason}");
            ConnectError::Fatal {
                code: "bind_failed",
                text: format!("A2A bind failed: {reason}"),
                is_retryable: true,
            }
        })?;
        let connected = listener.connected();
        *running = Some(listener);
        let mode = if security.localhost_only() {
            "localhost-only"
        } else {
            "REMOTE (bearer auth)"
        };
        info!(target:LOG,"A2A: serving Agent Card + JSON-RPC on http://{host}:{port} ({mode}) as {}; {} routed agent(s)",python::str_repr(&settings.root.name),settings.agents.len()+1);
        if security.unusable {
            let explanation = if security.has_bearer() {
                "only the shared A2A_BEARER_TOKEN is accepted."
            } else {
                "every request is refused (401) until it is fixed."
            };
            error!(target:LOG,"A2A: A2A_PEER_TOKENS is set but has no name:token pair (expected \"alice:tok1,bob:tok2\"); {explanation}");
        }
        if security.denies_all() {
            error!(target:LOG,"A2A: exposed on non-loopback bind {host} with no A2A_TRUSTED_PEERS; every dispatch will be refused (403). Set A2A_TRUSTED_PEERS, or A2A_ALLOW_ALL_USERS=true for a trusted network.");
        }
        Ok(connected)
    }

    async fn disconnect(&self) {
        let mut running = self.running.lock().await;
        if let Some(listener) = running.as_mut() {
            listener.stop().await;
        }
        *running = None;
        self.core.store().shutdown();
    }
    async fn send(&self, to: &Recipient, text: &str) -> SendResult {
        if to.notify != Some(true) {
            tracing::debug!(target:LOG,"A2A: ignoring non-final send for context {}",to.chat_id);
        } else if !self.core.store().oldest(&to.chat_id, text) {
            tracing::debug!(target:LOG,"A2A: send() for context {} had no pending waiter",to.chat_id);
        }
        Ok(Sent::new(format!(
            "{:.0}",
            (self.core.wire.time() * 1000.0).trunc()
        )))
    }
    async fn chat_info(&self, chat_id: &str) -> ChatInfo {
        ChatInfo::new(format!("a2a:{chat_id}"), ChatKind::Direct)
    }
    async fn on_processing_complete(
        &self,
        event: &MessageEvent,
        outcome: ProcessingOutcome,
        streamed: Option<&str>,
    ) {
        if !event.message_id.is_empty() {
            let result = match outcome {
                ProcessingOutcome::Success => {
                    Outcome::new(State::Completed, streamed.unwrap_or_default())
                }
                ProcessingOutcome::Failure => Outcome::failed("[agent processing failed]"),
                ProcessingOutcome::Cancelled => Outcome::new(State::Canceled, ""),
            };
            self.core.store().reply(&event.message_id, result);
        }
    }
}
