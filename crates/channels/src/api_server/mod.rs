//! The API listener and health endpoints of Hermes v1.0.8.
//! Source texts and wire formats are covered by test-kit/HERMES-LICENSE.

mod http;
mod metrics;
mod readiness;
mod settings;
#[cfg(test)]
mod tests;

use std::{
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde_json::Value;
use tokio::{sync::Mutex as AsyncMutex, task::JoinHandle, time::sleep};
use tokio_util::sync::{CancellationToken, DropGuard};
use tracing::{error, info, warn};

use crate::{
    Channel, ChatInfo, ChatKind, ConnectError, Connected, Gateway, Platform, Recipient, SendError,
    SendResult, listener::Listener, web_client::names,
};

use metrics::Metrics;
pub use settings::ApiServerSettings;

const LOG: &str = "gateway.platforms.api_server";
const HEARTBEAT: Duration = Duration::from_secs(30);

/// A snapshot of work owned by the gateway. Structured runs include queued,
/// running, waiting-for-approval and stopping runs. Stored runs include finished runs.
#[derive(Clone, Copy, Default)]
pub struct ApiWork {
    pub structured_runs: usize,
    pub inflight_runs: usize,
    /// Requests already admitted but not yet in the agent bookkeeping.
    pub pending_requests: usize,
    /// Executable run tasks, including queued tasks without an agent.
    /// Skip completed tasks even if the registry still contains them.
    pub live_run_tasks: usize,
    pub stored_runs: usize,
    pub process_completions: usize,
    pub active_delegations: usize,
}

impl ApiWork {
    /// Work counted both for admission and when draining the gateway.
    #[must_use]
    pub fn active_agent_work_count(&self) -> usize {
        self.pending_requests
            .saturating_add(self.inflight_runs)
            .saturating_add(self.live_run_tasks)
    }
}

/// Whether this request already owns a slot in `ApiWork::pending_requests`.
#[derive(Clone, Copy)]
pub enum ApiReservation {
    None,
    Active,
}

/// A served profile's current inputs. The launch profile uses the key in the
/// listener settings. Other profiles must supply their own usable key.
pub struct ApiProfile {
    pub home: PathBuf,
    pub model: String,
    pub key: Option<String>,
    pub config_unavailable: bool,
}

/// Current state owned by the gateway. Implementations return snapshots
/// without blocking the executor. The listener does its file I/O off-thread.
pub trait ApiRuntime: Gateway {
    /// Resolve a canonical profile name against the profiles currently served.
    /// A missing entry is a 404, including on the public health routes.
    ///
    /// # Errors
    /// The selected configuration backend could not enter this profile.
    /// Return the same public diagnostic as the gateway's configuration guard.
    fn served_profile(&self, name: &str) -> Result<Option<ApiProfile>, String>;

    /// Whether an existing profile occupies `hermes`, even when another
    /// process serves it. The default alias is available only when it is free.
    fn hermes_profile_exists(&self) -> bool;

    /// The process-wide runtime file, even during a secondary profile request.
    fn gateway_state_file(&self) -> PathBuf;

    fn work(&self) -> ApiWork;
    fn publish_api_metrics(&self, metrics: Value);

    fn local_terminal(&self) -> bool {
        true
    }
}

struct State {
    settings: ApiServerSettings,
    runtime: Arc<dyn ApiRuntime>,
    metrics: Mutex<Metrics>,
    now: fn() -> DateTime<Utc>,
    pid: u32,
    disk: readiness::Usage,
}

impl State {
    fn metrics(&self, work: ApiWork, now: DateTime<Utc>) -> Value {
        self.metrics
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .status(&self.settings, work, now)
    }

    fn publish(&self) {
        self.runtime
            .publish_api_metrics(self.metrics(self.runtime.work(), (self.now)()));
    }
}

struct Running {
    listener: Listener,
    stop: DropGuard,
    heartbeat: JoinHandle<()>,
}

/// Authenticated HTTP API. Health checks do not create agent turns.
pub struct ApiServer {
    state: Arc<State>,
    running: AsyncMutex<Option<Running>>,
}

impl ApiServer {
    #[must_use]
    pub fn new(settings: ApiServerSettings, runtime: Arc<dyn ApiRuntime>) -> Self {
        Self {
            state: Arc::new(State {
                settings,
                runtime,
                metrics: Mutex::default(),
                now: Utc::now,
                pid: std::process::id(),
                disk: readiness::usage,
            }),
            running: AsyncMutex::default(),
        }
    }

    /// Check the agent concurrency cap after authentication. Health requests
    /// never reserve a slot or consume this limit.
    #[must_use]
    pub fn concurrency_limited_response(
        &self,
        reservation: ApiReservation,
    ) -> Option<axum::response::Response> {
        let cap = self.state.settings.max_concurrent_runs;
        if cap == 0 {
            return None;
        }
        let count = self.state.runtime.work().active_agent_work_count();
        let others = match reservation {
            ApiReservation::None => count,
            ApiReservation::Active => count.saturating_sub(1),
        };
        (others >= cap).then(|| http::limit_exceeded(cap))
    }

    /// Publish the usage of a completed agent request. Health checks and
    /// unsuccessful authentication do not increment these counters.
    pub fn record_run(&self, total_tokens: u64, latency: Duration) {
        self.state
            .metrics
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .record((self.state.now)(), total_tokens, latency);
        self.state.publish();
    }

    async fn listen(&self) -> Result<Listener, ConnectError> {
        let settings = &self.state.settings;
        let host = &settings.host;
        let port = settings.port;
        let app = http::router(self.state.clone());
        let mut attempt = 1;
        loop {
            match Listener::site(app.clone(), host, &port.to_string(), "Api_Server").await {
                Ok(listener) => return Ok(listener),
                Err(e) if e.in_use() && attempt < 5 => {
                    sleep(Duration::from_millis(200 * attempt)).await;
                    attempt += 1;
                }
                Err(e) => {
                    error!(target: LOG, "[Api_Server] Could not bind {host}:{port}: {e}. Set a different port in config.yaml: platforms.api_server.port");
                    return Err(if e.in_use() {
                        ConnectError::Fatal {
                            code: "api_server_port_in_use",
                            text: format!(
                                "Port {port} already in use. Set platforms.api_server.port in config.yaml to a different value, then `/platforms resume api_server`."
                            ),
                            is_retryable: false,
                        }
                    } else {
                        e.into()
                    });
                }
            }
        }
    }
}

async fn network_accessible(
    host: &str,
    answers: impl Future<Output = std::io::Result<Vec<std::net::SocketAddr>>>,
) -> bool {
    if let Ok(addr) = host.parse::<std::net::IpAddr>() {
        return !addr.to_canonical().is_loopback();
    }
    match answers.await {
        Ok(addresses) => addresses.iter().any(|addr| !addr.ip().is_loopback()),
        Err(_) => true,
    }
}

#[async_trait]
impl Channel for ApiServer {
    fn platform(&self) -> Platform {
        Platform::ApiServer
    }

    fn gateway(&self) -> &dyn Gateway {
        self.state.runtime.as_ref()
    }

    async fn connect(&self, _is_reconnect: bool) -> Result<Connected, ConnectError> {
        let mut running = self.running.lock().await;
        if let Some(existing) = running.as_ref() {
            return Ok(Connected {
                listener_url: Some(existing.listener.base_url().to_owned()),
            });
        }
        let settings = &self.state.settings;
        settings.check()?;
        let host = &settings.host;
        if network_accessible(host, names::look_up(host)).await
            && self.state.runtime.local_terminal()
        {
            warn!(target:LOG, "[Api_Server] API server is network-accessible ({host}) AND the terminal backend is 'local' (unsandboxed). Agent work dispatched through this endpoint runs as the host user with full terminal/file access. Strongly consider a sandboxed backend (terminal.backend: docker) and firewalling this port to trusted networks only.");
        }
        let listener = self.listen().await?;
        let listener_url = Some(listener.base_url().to_owned());
        self.state.publish();
        let token = CancellationToken::new();
        let stop = token.clone().drop_guard();
        let state = self.state.clone();
        let heartbeat = tokio::spawn(async move {
            while !token.is_cancelled() {
                state.publish();
                if token.run_until_cancelled(sleep(HEARTBEAT)).await.is_none() {
                    break;
                }
            }
        });
        *running = Some(Running {
            listener,
            stop,
            heartbeat,
        });
        info!(target: LOG, "[Api_Server] API server listening on http://{host}:{} (model: {})", settings.port, settings.model);
        Ok(Connected { listener_url })
    }

    async fn disconnect(&self) {
        let mut running = self.running.lock().await;
        if let Some(connection) = running.take() {
            drop(connection.stop);
            if let Err(e) = connection.heartbeat.await {
                error!(target: LOG, "[Api_Server] API server heartbeat failed: {e}");
            }
            connection.listener.close().await;
            info!(target: LOG, "[Api_Server] API server stopped");
        }
    }

    async fn send(&self, _to: &Recipient, _text: &str) -> SendResult {
        Err(SendError::new(
            "API server uses HTTP request/response, not send()",
        ))
    }

    async fn chat_info(&self, _chat_id: &str) -> ChatInfo {
        let mut info = ChatInfo::new("API Server", ChatKind::Api);
        info.host = Some(self.state.settings.host.clone());
        info.port = Some(self.state.settings.port);
        info
    }
}
