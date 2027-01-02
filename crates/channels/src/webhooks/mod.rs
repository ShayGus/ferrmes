//! Webhooks from Hermes Agent v1.0.8 (gateway/platforms/webhook*.py).
//! See test-kit/HERMES-LICENSE for the upstream MIT notice.
//!
//! HTTP acknowledgement follows the gateway's admission, except on routes
//! that take effect before admission. Those record a restart-safe receipt.

pub(super) mod delivery;
mod filters;
mod http;
mod mcp;
mod moved;
mod prompt;
mod queue;
mod receipts;
mod routes;
mod runtime;
mod script;
pub(super) mod settings;
mod signature;
mod silence;
mod store;
mod subscriptions;
#[cfg(test)]
mod tests;
mod value;

use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{SystemTime, UNIX_EPOCH},
};

use async_trait::async_trait;
use indexmap::IndexMap;
use serde_json::Value;
use tokio::sync::Mutex as AsyncMutex;
use tokio_util::task::TaskTracker;
use tracing::{error, info};

use crate::{
    Admission, Channel, ChatInfo, ChatKind, ConnectError, Connected, Gateway, MessageEvent,
    MessageKind, Platform, RawMessage, Recipient, SendResult, SessionSource,
    credential_fingerprint, listener::Listener,
};

use queue::Queues;
pub use runtime::{WebhookDelivery, WebhookProfile, WebhookRuntime};
pub use settings::WebhookSettings;
use signature::Identity;
pub(crate) use signature::digest as hmac_sha256;
pub use subscriptions::{
    WebhookSubscription, WebhookSubscriptions, default_channel_home, is_live_profile,
    is_profile_name, live_profiles, normalize_profile, profile_layout, select_profile,
};

const LOG: &str = "gateway.platforms.webhook";

#[expect(
    clippy::expect_used,
    reason = "static expressions exercised by the webhook captures"
)]
fn pattern(source: &str) -> regex::Regex {
    regex::Regex::new(source).expect("static webhook pattern")
}

struct Route {
    name: String,
    config: Value,
    profile: Option<String>,
    home: PathBuf,
}

impl Route {
    fn source(&self, id: &str, bots: &[String]) -> SessionSource {
        let mut source = SessionSource::new(Platform::Webhook, self.chat_id(id));
        source.chat_name = Some(format!("webhook/{}", self.name));
        source.chat_kind = ChatKind::Webhook;
        source.user_id = Some(format!("webhook:{}", self.name));
        source.mark_bot(bots);
        source.user_name = Some(self.name.clone());
        source
    }
}

struct Incoming {
    route: Arc<Route>,
    id: Identity,
    event: Value,
    payload: Value,
    prompt: String,
}

#[derive(Default)]
struct Memory {
    rate: HashMap<String, VecDeque<f64>>,
    warned: HashSet<String>,
    destinations: IndexMap<String, (f64, Value)>,
    queues: Queues,
}

struct Adapter {
    settings: WebhookSettings,
    runtime: Arc<dyn WebhookRuntime>,
    routes: AsyncMutex<routes::Routes>,
    memory: Mutex<Memory>,
    receipts: AsyncMutex<receipts::Receipts>,
    github: PathBuf,
    work: TaskTracker,
    clock: Box<dyn Fn() -> f64 + Send + Sync>,
}

impl Adapter {
    fn now(&self) -> f64 {
        (self.clock)()
    }

    fn memory(&self) -> MutexGuard<'_, Memory> {
        self.memory.lock().unwrap_or_else(PoisonError::into_inner)
    }

    async fn route(&self, name: &str) -> Option<Value> {
        let mut routes = self.routes.lock().await;
        routes.reload(&self.settings, self.runtime.as_ref()).await;
        routes.get(&self.settings, name).cloned()
    }

    fn rate_allowed(&self, name: &str) -> bool {
        let now = self.now();
        let mut state = self.memory();
        let hits = state.rate.entry(name.to_owned()).or_default();
        while hits.front().is_some_and(|t| *t < now - 60.0) {
            hits.pop_front();
        }
        if hits.len() >= self.settings.rate_limit {
            return false;
        }
        hits.push_back(now);
        true
    }

    async fn release(&self, route: &Route, ids: &[String]) {
        self.receipts.lock().await.release(route, ids).await;
    }

    async fn admit(&self, incoming: Incoming) -> Admission {
        let destination = incoming.destination();
        let source = incoming.route.source(&incoming.id.id, &self.settings.bots);
        {
            let now = self.now();
            let mut state = self.memory();
            state.destinations.shift_remove(&source.chat_id);
            state
                .destinations
                .insert(source.chat_id.clone(), (now, destination.clone()));
            let count = state
                .destinations
                .values()
                .take_while(|(t, _)| *t < now - receipts::TTL)
                .count();
            state.destinations.drain(..count);
        }
        let targets = delivery::targets(&destination["deliver"]);
        // The settings can change while several requests wait to become one.
        let route = self.route(&incoming.route.name).await;
        let mut event = MessageEvent::new(
            source,
            incoming.prompt,
            MessageKind::Text,
            RawMessage::Json(incoming.payload),
        );
        event.message_id = incoming.id.id.clone();
        event.allow_gateway_control = false;
        let previous = incoming
            .id
            .previous
            .map(|id| (incoming.route.chat_id(&id), id));
        let input = WebhookDelivery {
            event,
            previous,
            targets,
            profile: incoming.route.profile.clone(),
            toolsets: routes::toolsets(&incoming.route.config),
            route_digest: route.as_ref().map(routes::digest).ok_or("not_found"),
            destination: delivery::validate(self.runtime.as_ref(), &destination),
            timestamp: 0.0,
        };
        match self.runtime.admit_webhook(input).await {
            Ok(outcome) => outcome,
            Err(reason) => {
                let (id, name) = (incoming.id.id, &incoming.route.name);
                match reason.split_once(": ") {
                    Some(("storage_unavailable", problem)) => {
                        error!(target:LOG,"[webhook] Durable admission failed for {id}: {problem}");
                    }
                    Some((code, detail)) => {
                        error!(target:LOG,"[webhook] Delivery {id} on route {name} refused ({code}): {detail}");
                    }
                    None => {
                        error!(target:LOG,"[webhook] Delivery {id} on route {name} refused ({reason})");
                    }
                }
                Admission::Retry
            }
        }
    }
}

/// A standalone HTTP listener with a snapshot of route settings. Drop
/// closes its ports. Disconnect also flushes pending groups and batches.
pub struct WebhookChannel {
    adapter: Arc<Adapter>,
    listener: AsyncMutex<Option<Listener>>,
}

impl WebhookChannel {
    #[must_use]
    pub fn new(settings: WebhookSettings, runtime: Arc<dyn WebhookRuntime>) -> Self {
        Self {
            adapter: Arc::new(Adapter {
                settings,
                runtime,
                routes: AsyncMutex::default(),
                memory: Mutex::default(),
                receipts: AsyncMutex::default(),
                github: "gh".into(),
                work: TaskTracker::new(),
                clock: Box::new(|| {
                    SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .map_or_else(|e| -e.duration().as_secs_f64(), |d| d.as_secs_f64())
                }),
            }),
            listener: AsyncMutex::default(),
        }
    }
}

#[async_trait]
impl Channel for WebhookChannel {
    fn platform(&self) -> Platform {
        Platform::Webhook
    }

    fn gateway(&self) -> &dyn Gateway {
        self.adapter.runtime.as_ref()
    }

    /// A new subscription does not change it, so the deliveries that wait keep their connection.
    fn token_fingerprint(&self) -> Option<String> {
        credential_fingerprint(&self.adapter.settings.token())
    }

    /// The name of the route comes from the sender that the signature proved, so a request cannot choose the tools of
    /// another route.
    async fn toolsets_for_source(&self, source: &SessionSource) -> Option<Vec<String>> {
        let name = source.user_id.as_deref()?.strip_prefix("webhook:")?;
        let routes = self.adapter.routes.lock().await;
        routes::toolsets(routes.get(&self.adapter.settings, name)?)
    }

    async fn check_delivery(
        &self,
        chat_id: &str,
        digest: Option<&str>,
        destination: &Value,
    ) -> Result<(), &'static str> {
        delivery::validate(self.adapter.runtime.as_ref(), destination)?;
        let name = delivery::route_from_chat(chat_id).ok_or("not_found")?;
        let route = self.adapter.route(&name).await.ok_or("not_found")?;
        if digest == Some(routes::digest(&route).as_str()) {
            Ok(())
        } else {
            Err("admission_conflict")
        }
    }

    async fn connect(&self, _is_reconnect: bool) -> Result<Connected, ConnectError> {
        let mut listener = self.listener.lock().await;
        let adapter = &self.adapter;
        let settings = &adapter.settings;
        let names = {
            let mut routes = adapter.routes.lock().await;
            routes.reload(settings, adapter.runtime.as_ref()).await;
            let mut names = Vec::new();
            for (name, route) in routes.dynamic.iter().chain(&settings.routes) {
                let checked = settings.validate(name, route);
                checked.map_err(ConnectError::Connection)?;
                names.push(name.as_str());
            }
            names.join(", ")
        };
        let host = &settings.host;
        let port = settings.port;
        let server=Listener::site(adapter.router(),host,&port.to_string(),"webhook").await.map_err(|e|{
            error!(target:LOG,"[webhook] Could not bind {}:{port}: {e}. Set a different host or port in config.yaml under platforms.webhook.extra.",if host.is_empty(){"all IPv4+IPv6 interfaces"}else{host.as_str()});
            ConnectError::Logged
        })?;
        info!(target:LOG,"[webhook] Listening on {}:{port} — routes: {}",if host.is_empty(){"* (all interfaces, IPv4+IPv6)"}else{host.as_str()},if names.is_empty(){"(none configured)"}else{&names});
        let url = server.base_url().to_owned();
        *listener = Some(server);
        Ok(Connected {
            listener_url: Some(url),
        })
    }

    async fn disconnect(&self) {
        let mut listener = self.listener.lock().await;
        if let Some(server) = listener.take() {
            server.close().await;
        }
        self.adapter.flush().await;
        info!(target:LOG,"[webhook] Disconnected");
    }

    async fn send(&self, to: &Recipient, text: &str) -> SendResult {
        self.adapter.reply(&to.chat_id, text).await
    }

    async fn chat_info(&self, chat_id: &str) -> ChatInfo {
        ChatInfo::new(chat_id, ChatKind::Webhook)
    }
}
