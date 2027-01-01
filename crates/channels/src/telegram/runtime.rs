//! Lifecycle of one Telegram connection. The poller is stopped before the
//! update queue is drained, and the lease remains live through HTTP shutdown.

mod drain;
mod heartbeat;
mod recovery;
mod webhook;

use drain::Polling;

use heartbeat::{Failure, Progress};
use recovery::{Outage, Phase, Recovery, fetch};

use std::{
    sync::{Arc, Mutex, atomic::Ordering},
    time::Duration,
};

use serde_json::Value;
use tokio::{
    sync::{mpsc, watch},
    task::JoinSet,
    time::{Instant, sleep, timeout},
};
use tokio_util::sync::CancellationToken;
use tracing::{error, info, warn};

use super::{
    Core, TelegramChannel,
    api::{Api, Error, Form, Kind},
    entities::Bot,
    inbox::Fetched,
};
use crate::{ConnectError, Connected, Platform, listener::Listener, platform_lock::Lease};

pub(super) const LOG: &str = "plugins.platforms.telegram.adapter";
const INITIAL: Duration = Duration::from_secs(60);
const STALE: Duration = Duration::from_secs(150);
const STOP: Duration = Duration::from_secs(15);
pub(super) const IDENTITY_TTL: Duration = Duration::from_secs(300);
pub(super) const IDENTITY_TIMEOUT: Duration = Duration::from_secs(15);

// Hermes Agent v1.0.8 diagnostic strings, copyright 2025 Nous Research, MIT
// (test-kit/HERMES-LICENSE).
const NO_PROGRESS: &str = "Telegram getUpdates made no progress within 60s during initial connect — failing startup so the gateway retries with a fresh adapter (#67498)";

// The log line of python-telegram-bot (`_get_updates_cleanup`).
const UNREAD: &str = "Error while calling `get_updates` one more time to mark all fetched updates. Suppressing error to ensure graceful shutdown. When polling for updates is restarted, updates may be fetched again. Please adjust timeouts via `ApplicationBuilder` or the parameter `get_updates_request` of `Bot`.";

#[derive(Clone, Default)]
pub(super) enum Link {
    #[default]
    Offline,
    Live(Arc<Api>),
    Permanent,
}

pub(super) struct Running {
    api: Arc<Api>,
    lease: Lease,
    description: Arc<super::status::Description>,
    listener: Option<Listener>,
    polling: Option<Polling>,
    stop: CancellationToken,
    jobs: JoinSet<()>,
}

fn fatal(code: &'static str, text: &str, is_retryable: bool) -> ConnectError {
    ConnectError::Fatal {
        code,
        text: text.to_owned(),
        is_retryable,
    }
}

pub(super) fn startup_delay(attempt: usize) -> Option<Duration> {
    (attempt < 7).then(|| Duration::from_secs((1 << attempt).min(15)))
}

async fn initialize(core: &Core) -> Result<(Arc<Api>, Bot), Error> {
    let settings = &core.settings;
    let proxies = core.gateway.settings().proxies;
    let budget = settings.network.init_timeout;
    let seconds = budget.as_secs_f64();
    let total = budget
        .saturating_mul(8)
        .saturating_add(Duration::from_secs(120));
    let timed_out =
        format!("Telegram initialization timed out after 8 attempts ({seconds:.0}s each)");
    let watchdog = async {
        for attempt in 0.. {
            let n = attempt + 1;
            let api = Api::new(settings, proxies.as_ref()).await?;
            warn!(target:LOG,"[Telegram] Connecting to Telegram (attempt {n}/8)…");
            let Ok(answer) = timeout(budget, api.identify()).await else {
                api.close().await;
                let Some(wait) = startup_delay(attempt) else {
                    return Err(Error::local(format!(
                        "{timed_out}. Check network connectivity to api.telegram.org or set HERMES_TELEGRAM_HTTP_CONNECT_TIMEOUT to a lower value."
                    )));
                };
                warn!(target:LOG,"[Telegram] Connect attempt {n}/8 timed out after {seconds:.0}s — retrying in {}s",wait.as_secs());
                sleep(wait).await;
                continue;
            };
            match answer {
                Ok(bot) => return Ok((Arc::new(api), bot)),
                Err(error) => {
                    api.close().await;
                    let Some(wait) = startup_delay(attempt).filter(|_| {
                        matches!(error.kind, Kind::Unsent | Kind::Uncertain | Kind::Server)
                    }) else {
                        return Err(error);
                    };
                    warn!(target:LOG,"[Telegram] Connect attempt {n}/8 failed: {} — retrying in {}s",super::api::sanitized(&error.text,&settings.token),wait.as_secs());
                    sleep(wait).await;
                }
            }
        }
        Err(Error::local("Telegram initialization failed"))
    };
    timeout(total,watchdog).await.unwrap_or_else(|_|Err(Error::local(format!("{timed_out} — total connect watchdog deadline ({:.0}s) exceeded. Check network connectivity to api.telegram.org or set HERMES_TELEGRAM_HTTP_CONNECT_TIMEOUT / HERMES_TELEGRAM_INIT_TIMEOUT to a lower value.",total.as_secs_f64()))))
}

async fn clear(api: &Api, drop_pending: bool) -> Result<(), Error> {
    let mut form = Form::new();
    form.set("drop_pending_updates", drop_pending.to_string());
    api.call("deleteWebhook", &form).await.map(|_| ())
}

/// Whether Telegram drops the messages of the time without a connection. The log says it at the start of the program,
/// because nothing else tells of a command that never ran.
fn drops_pending(settings: &super::TelegramSettings, reconnect: bool) -> bool {
    let drops = settings.drop_pending(reconnect);
    if !reconnect {
        info!(target:LOG,"[Telegram] Cold boot: {} Telegram updates queued while offline (platforms.telegram.extra.drop_pending_on_cold_boot: {drops})",if drops{"dropping"}else{"preserving"});
    }
    drops
}

/// Starts polling. A connection that comes back goes on without Telegram, and the poller then deals with the outage.
async fn bootstrap(
    api: &Api,
    settings: &super::TelegramSettings,
    reconnect: bool,
    recovery: &mut Recovery,
) -> Result<(Vec<Value>, Option<Outage>), Error> {
    if let Err(error) = clear(api, false).await {
        if !error.is_network() {
            return Err(error);
        }
        if !reconnect {
            let text = "Telegram deleteWebhook did not complete during initial connect";
            return Err(Error::new(Kind::Uncertain, text));
        }
        warn!(target:LOG,"[Telegram] deleteWebhook failed with a recoverable network error; continuing to polling so getUpdates/retry can recover: {error}");
    }
    let drop_pending = drops_pending(settings, reconnect);
    recovery.begin_generation();
    let started = clear(api, drop_pending).await;
    if reconnect {
        let outage = started.err().map(Recovery::bootstrap).transpose()?;
        return Ok((Vec::new(), outage));
    }
    started?;
    let mut pause = 0.0;
    let updates = timeout(INITIAL, fetch(|| api.poll(0, 10), Phase::Start, &mut pause)).await
        .map_err(|_|Error::new(Kind::Uncertain,NO_PROGRESS))?
        .map_err(|err|Error::new(Kind::Uncertain,format!("Telegram polling errored before first getUpdates success during initial connect: {err}")))?;
    recovery.progress(Instant::now());
    Ok((updates, None))
}

fn enqueue(updates: Vec<Value>, offset: &mut i64, queue: &mpsc::UnboundedSender<Fetched>) -> bool {
    for update in updates {
        let id = update["update_id"].as_i64();
        if queue.send(Fetched::Update(update)).is_err() {
            return false;
        }
        if let Some(id) = id {
            *offset = id.saturating_add(1);
        }
    }
    true
}

struct Poller {
    api: Arc<Api>,
    core: Arc<Core>,
    queue: mpsc::UnboundedSender<Fetched>,
    stop: CancellationToken,
    live: watch::Sender<Link>,
    bot: Arc<Mutex<Bot>>,
    shutdown: CancellationToken,
    received: u64,
    offset: i64,
    recovery: Recovery,
    /// The seconds before the next request for messages.
    pause: f64,
    /// What the start of the connection left to recover from.
    outage: Option<Outage>,
    acknowledge: bool,
}

impl Core {
    /// Telegram answered a request for messages, so answers can go out again.
    fn confirm_send_path(&self) {
        if self.degraded.swap(false, Ordering::AcqRel) {
            self.gateway.set_degraded(Platform::Telegram, None);
        }
    }
}

impl Poller {
    async fn run(mut self) -> Self {
        let failure = Box::pin(self.poll()).await;
        if let Err(error) = failure {
            self.core.inbox.set_offline(true);
            self.shutdown.cancel();
            self.live.send_replace(Link::Offline);
            self.core.gateway.notify_fatal_error(error);
        } else if self.acknowledge && !self.mark_read().await {
            warn!(target:LOG,"[Telegram] updater.stop() timed out after {:.1}s during disconnect; continuing teardown",STOP.as_secs_f64());
        }
        self
    }

    /// Tells Telegram which messages arrived, as python-telegram-bot does at the end of polling. False: no answer in
    /// time.
    async fn mark_read(&self) -> bool {
        let answer = timeout(STOP, self.api.poll(self.offset, 0)).await;
        if let Ok(Err(_)) = answer {
            error!(target:"telegram.ext.Updater","{UNREAD}");
        }
        answer.is_ok()
    }

    fn begin_generation(&mut self) {
        self.recovery.begin_generation();
        self.pause = 0.0;
        self.received = 0;
        self.core.degraded.store(true, Ordering::Release);
        self.core.inbox.dispatched.store(0, Ordering::Release);
    }

    async fn stream(&mut self) -> Failure {
        self.acknowledge = true;
        let progress = Progress::new(self.received);
        let mut watch = Box::pin(progress.watch(
            &self.api,
            &self.bot,
            &self.core.inbox.dispatched,
            self.recovery.generation(),
        ));
        loop {
            let verify = self.core.degraded.load(Ordering::Acquire);
            let updates = tokio::select! {
                problem=&mut watch=>return problem,
                result=heartbeat::updates(&self.api,self.offset,verify,&mut self.pause)=>match result{
                    Ok(updates)=>updates,
                    Err(error)=>return error,
                }
            };
            let now = Instant::now();
            progress.record(updates.len(), now);
            self.recovery.progress(now);
            self.core.confirm_send_path();
            if !enqueue(updates, &mut self.offset, &self.queue) {
                return Failure::Stall("update queue", "Telegram update queue closed".to_owned());
            }
        }
    }

    /// The library of Hermes goes on with the requests for messages until the restart, and Hermes ignores a failure of
    /// them while a restart is due. So messages arrive and answers go out before it.
    async fn stream_until_restart(&mut self) {
        loop {
            let ask = || self.api.poll(self.offset, 10);
            let Ok(updates) = fetch(ask, Phase::Outage, &mut self.pause).await else {
                continue;
            };
            self.recovery.progress(Instant::now());
            self.core.confirm_send_path();
            enqueue(updates, &mut self.offset, &self.queue);
        }
    }

    async fn poll(&mut self) -> Result<(), ConnectError> {
        let stop = self.stop.clone();
        let mut unsettled = self.outage.take();
        loop {
            // A restart that failed left no request for messages behind.
            let was_polling = unsettled.is_none();
            let outage = if let Some(outage) = unsettled.take() {
                outage
            } else {
                let stream = Box::pin(self.stream());
                let Some(failure) = stop.run_until_cancelled(stream).await else {
                    return Ok(());
                };
                // In a conflict only the messages stay away, so answers go out until the restart.
                if !failure.is_conflict() {
                    self.core.degraded.store(true, Ordering::Release);
                }
                if failure.is_published() {
                    self.core.gateway.set_degraded(
                        Platform::Telegram,
                        Some(("telegram_network_error", failure.reason())),
                    );
                }
                Recovery::begin(failure)?
            };
            let delay = self.recovery.delay(&outage)?;
            // A transport failure must not issue a final read through the
            // broken polling pool. A conflict can still acknowledge its offset.
            self.acknowledge = was_polling && !outage.is_conflict;
            if outage.is_conflict && was_polling && !self.mark_read().await {
                let text = "Telegram updater.stop() did not finish before the conflict-retry deadline; rebuilding the adapter instead of reusing an Updater whose lifecycle lock may still be held.";
                error!(target:LOG,"[Telegram] {text} (likely CLOSE-WAIT socket)");
                return Err(fatal("telegram_network_error", text, true));
            }
            let error = &outage.error;
            let is_full = error.kind == Kind::Unsent && error.has(&["pool timeout"]);
            let restart = async {
                if self.acknowledge {
                    let _due = timeout(delay, Box::pin(self.stream_until_restart())).await;
                    self.acknowledge = false;
                } else {
                    sleep(delay).await;
                }
                self.api.reset_polling(is_full).await;
            };
            if stop.run_until_cancelled(restart).await.is_none() {
                return Ok(());
            }
            self.begin_generation();
            match Box::pin(stop.run_until_cancelled(clear(&self.api, false))).await {
                None => return Ok(()),
                Some(Ok(())) => self.recovery.restarted(&outage),
                Some(Err(error)) => {
                    unsettled = Some(self.recovery.restart_failed(&outage, error)?);
                }
            }
        }
    }
}

// Polling mode uses the heartbeat for this. With a webhook the bot can
// otherwise keep its pre-rename username indefinitely.
pub(super) async fn refresh_identity(api: &Api, bot: &Mutex<Bot>) {
    if let Ok(Ok(identity)) = timeout(IDENTITY_TIMEOUT, api.identify()).await
        && !identity.username.is_empty()
    {
        *bot.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = identity;
    }
}

impl Running {
    async fn start(
        core: Arc<Core>,
        live: watch::Sender<Link>,
        reconnect: bool,
        lease: Lease,
    ) -> Result<Self, ConnectError> {
        let (api, bot) = initialize(&core).await.map_err(|error| error.fatal())?;
        let bot_id = bot.id;
        let bot = Arc::new(Mutex::new(bot));
        core.inbox.dispatched.store(0, Ordering::Release);
        let (queue, incoming) = mpsc::unbounded_channel();
        let stop = CancellationToken::new();
        let mut jobs = JoinSet::new();
        let (listener, polling) = if let Some(hook) = &core.settings.webhook {
            let listener = webhook::listen(&api, hook, &core.settings, reconnect, queue)
                .await
                .map_err(|error| error.fatal())?;
            core.degraded.store(false, Ordering::Release);
            let identity = Arc::clone(&bot);
            let client = Arc::clone(&api);
            let cancel = stop.clone();
            jobs.spawn(async move {
                let refresh = async {
                    loop {
                        sleep(IDENTITY_TTL).await;
                        refresh_identity(&client, &identity).await;
                    }
                };
                let _completed = cancel.run_until_cancelled(Box::pin(refresh)).await;
            });
            (Some(listener), None)
        } else {
            let mut recovery = Recovery::default();
            let (updates, outage) = bootstrap(&api, &core.settings, reconnect, &mut recovery)
                .await
                .map_err(|err| err.fatal())?;
            let mut offset = 0;
            let received = updates.len() as u64;
            enqueue(updates, &mut offset, &queue);
            core.degraded.store(reconnect, Ordering::Release);
            if reconnect {
                // Only the first answer to a request for messages proves that they come again.
                core.gateway.set_degraded(
                    Platform::Telegram,
                    Some(("telegram_network_error", "no getUpdates progress yet")),
                );
            }
            let poller = Poller {
                api: Arc::clone(&api),
                core: Arc::clone(&core),
                queue,
                stop: stop.child_token(),
                shutdown: stop.clone(),
                recovery,
                pause: 0.0,
                outage,
                acknowledge: true,
                live: live.clone(),
                bot: Arc::clone(&bot),
                received,
                offset,
            };
            (None, Some(Polling::begin(poller)))
        };
        let description = Arc::new(super::status::Description::new(
            core.cache.home(),
            bot_id,
            core.settings.indicator.clone(),
        ));
        let update = Arc::clone(&description);
        let connection = Arc::clone(&api);
        let cancel = stop.clone();
        let startup = Arc::clone(&core);
        jobs.spawn(async move {
            let _completed = cancel
                .run_until_cancelled(Box::pin(async {
                    startup.register_menu(&connection).await;
                    update.update(&connection, true).await;
                    startup.setup_topics(&connection).await;
                }))
                .await;
        });
        core.inbox.set_offline(false);
        let inbound_api = Arc::clone(&api);
        let draining = stop.clone();
        jobs.spawn(async move {
            core.receive(inbound_api, bot, incoming, draining).await;
        });
        live.send_replace(Link::Live(Arc::clone(&api)));
        Ok(Self {
            api,
            lease,
            description,
            listener,
            polling,
            stop,
            jobs,
        })
    }

    async fn stop(mut self) {
        self.stop.cancel();
        if let Some(mut source) = self.polling.take()
            && let Err(error) = source.pause().await
        {
            warn!("Telegram polling shutdown failed: {error}");
        }
        if let Some(listener) = self.listener.take() {
            listener.close().await;
        }
        while let Some(result) = self.jobs.join_next().await {
            if let Err(err) = result {
                warn!("Telegram connection task failed: {err}");
            }
        }
        if timeout(
            Duration::from_secs(10),
            self.description.update(&self.api, false),
        )
        .await
        .is_err()
        {
            warn!("Telegram status indicator update timed out");
        }
        self.api.close().await;
        self.lease.release().await;
    }
}

impl TelegramChannel {
    pub(super) async fn start(&self, reconnect: bool) -> Result<Connected, ConnectError> {
        let mut active = self.running.lock().await;
        if let Some(running) = active.as_ref()
            && !running.stop.is_cancelled()
        {
            return Ok(Connected {
                listener_url: running.listener.as_ref().map(|l| l.base_url().to_owned()),
            });
        }
        if let Some(stale) = active.take() {
            stale.stop().await;
        }
        let core = &self.core;
        let settings = &core.settings;
        if settings.token.is_empty() {
            error!(target:LOG,"[Telegram] No bot token configured");
            core.inbox.permanent("missing_credentials");
            self.live.send_replace(Link::Permanent);
            return Err(fatal(
                "missing_credentials",
                "No bot token configured",
                false,
            ));
        }
        let lease = settings
            .lock
            .acquire(Platform::Telegram, core.cache.home(), &settings.token)
            .await?;
        if let Some(base) = &settings.network.base {
            info!(target:LOG,"[Telegram] Using custom Telegram base_url: {}",super::api::sanitized(&base.api,&settings.token));
        }
        if settings.network.local_mode {
            info!(target:LOG,"[Telegram] Using Telegram local_mode (read files from disk)");
        }
        match Running::start(Arc::clone(core), self.live.clone(), reconnect, lease).await {
            Ok(running) => {
                let listener_url = running.listener.as_ref().map(|l| l.base_url().to_owned());
                warn!(target:LOG,"[Telegram] Connected to Telegram ({} mode)",if listener_url.is_some(){"webhook"}else{"polling"});
                *active = Some(running);
                Ok(Connected { listener_url })
            }
            Err(error) => {
                let reason = super::api::sanitized(&error.to_string(), &settings.token);
                let reason = match super::api::cause(&reason) {
                    webhook::NO_SECRET => webhook::NO_SECRET_IN_THE_LOG,
                    reason => reason,
                };
                error!(target:LOG,"[Telegram] Failed to connect to Telegram: {reason}");
                self.live.send_replace(
                    if let ConnectError::Fatal {
                        code,
                        is_retryable: false,
                        ..
                    } = &error
                    {
                        core.inbox.permanent(code);
                        Link::Permanent
                    } else {
                        Link::Offline
                    },
                );
                Err(error)
            }
        }
    }

    pub(super) async fn stop(&self) {
        let mut active = self.running.lock().await;
        self.core.inbox.set_offline(true);
        self.live.send_replace(Link::Offline);
        if let Some(running) = active.take() {
            running.stop().await;
        }
        info!(target:LOG,"[Telegram] Disconnected from Telegram");
    }
}
