//! The moments at which Hermes reads `config.yaml`.
//!
//! Almost every part of Hermes reads the file for itself. Nobody sees that while the file or its newest copy is good. When
//! both are damaged, each of these reads writes a warning. So the gateway reads the file at the same moments, also for a
//! part that it does not have yet: each reader in the tables is a function of Hermes. A part that comes to read the file for
//! itself takes the place of its reader here.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use ferrmes_yaml::Yaml;
use tokio::time::{Instant, Interval, MissedTickBehavior, interval_at};
use tokio_util::sync::CancellationToken;

use super::{
    config::{Environment, is_yes},
    live_settings::{Version, version},
    plugins,
};
use Way::{Anew, ForSkills};

/// The name of the function, how it reads, and whether it does in this gateway.
type Reader = (&'static str, Way, fn(&SettingsReads) -> bool);

/// The two ways of [`super::live_settings::LiveSettings`] for the parts that are no plugins.
#[derive(Clone, Copy)]
enum Way {
    Anew,
    ForSkills,
}

const ALWAYS: fn(&SettingsReads) -> bool = |_| true;

const VARIABLES: &[Reader] = &[
    ("_reapply_terminal_config_bridge", Anew, ALWAYS),
    ("_load_bridge_config", Anew, ALWAYS),
];

const LOG: &[Reader] = &[
    ("get_external_skills_dirs", ForSkills, ALWAYS),
    ("_read_logging_config", Anew, ALWAYS),
];

/// `_init_runtime_settings` in `gateway/run_runtime_init.py`.
const RUNTIME: &[Reader] = &[
    ("_load_prefill_messages", Anew, |reads| {
        let file = reads.env.value("HERMES_PREFILL_MESSAGES_FILE");
        file.is_none_or(|file| file.is_empty())
    }),
    ("_load_reasoning_config", Anew, ALWAYS),
    ("_load_service_tier", Anew, ALWAYS),
    ("_load_show_reasoning", Anew, ALWAYS),
    ("_load_busy_input_mode", Anew, |reads| {
        reads.is_unset("HERMES_GATEWAY_BUSY_INPUT_MODE")
    }),
    ("_load_busy_text_mode", Anew, |reads| {
        reads.is_unset("HERMES_GATEWAY_BUSY_TEXT_MODE")
    }),
    // `_load_busy_text_mode` asks for it when it has no answer of its own.
    ("_load_busy_input_mode", Anew, |reads| {
        let text_mode = reads.env.get("HERMES_GATEWAY_BUSY_TEXT_MODE");
        let is_known = |mode: String| ["interrupt", "queue"].contains(&&*mode.to_lowercase());
        reads.is_unset("HERMES_GATEWAY_BUSY_INPUT_MODE") && !text_mode.is_some_and(is_known)
    }),
    ("_busy_text_timing_from_config", Anew, ALWAYS),
    ("_human_delay_from_config", Anew, ALWAYS),
    ("_load_restart_drain_timeout", Anew, |reads| {
        reads.is_unset("HERMES_RESTART_DRAIN_TIMEOUT")
    }),
    ("_load_restart_after_turn_timeout", Anew, |reads| {
        reads.is_unset("HERMES_RESTART_AFTER_TURN_TIMEOUT")
    }),
    ("_load_cron_drain_timeout", Anew, |reads| {
        reads.is_unset("HERMES_CRON_DRAIN_TIMEOUT")
    }),
    ("_load_signal_interrupt_grace_timeout", Anew, ALWAYS),
    ("_load_provider_routing", Anew, ALWAYS),
    ("_load_fallback_model", Anew, ALWAYS),
];

const LISTENING: &[Reader] = &[
    ("_get_session_inactivity_timeout", Anew, ALWAYS),
    ("_load_mcp_config", Anew, SettingsReads::has_tool_servers),
];

const STARTING: &[Reader] = &[
    ("start_loop_liveness_guards", Anew, ALWAYS),
    // Three parts ask for the address of the relay.
    ("relay_url", Anew, SettingsReads::has_no_relay),
    ("relay_url", Anew, SettingsReads::has_no_relay),
    ("relay_url", Anew, SettingsReads::has_no_relay),
    ("_discussion_limits", Anew, ALWAYS),
    ("orphan_close_grace", Anew, ALWAYS),
    ("relay_wake_url", Anew, |reads| {
        reads.is_unset("GATEWAY_RELAY_WAKE_URL")
    }),
    ("preload_session_socket", Anew, |reads| reads.has_idle_exit),
    // From here on `_warm_turn_machinery_sync`, which prepares the first turn.
    ("load_hermes_dotenv", Anew, SettingsReads::warms_up),
    // Two tools have this check.
    ("_browser_cdp_check", Anew, |reads| {
        reads.warms_up() && reads.is_unset("BROWSER_CDP_URL")
    }),
    ("_browser_cdp_check", Anew, |reads| {
        reads.warms_up() && reads.is_unset("BROWSER_CDP_URL")
    }),
    ("get_browser_engine", Anew, SettingsReads::warms_up),
    ("use_real_profile", Anew, SettingsReads::warms_up),
    ("get_skill_desc_limit", ForSkills, SettingsReads::warms_up),
    ("_resolve_gateway_model", Anew, SettingsReads::warms_up),
    ("_read_config", Anew, SettingsReads::warms_up),
    (
        "_resolve_runtime_agent_kwargs",
        Anew,
        SettingsReads::warms_up,
    ),
];

const READY: &[Reader] = &[
    ("_resolve_timezone_name", Anew, |reads| {
        !reads.is_only_for_chats && reads.is_unset("HERMES_TIMEZONE")
    }),
    ("idle_exit_seconds", Anew, |reads| reads.window.is_some()),
];

/// The first look for work of `_delegation_auto_resume_watcher`, and the time between two.
const FIRST_RESUME: Duration = Duration::from_secs(5);
const RESUME: Duration = Duration::from_secs(15);
/// `_sync_hooks_on_consent_change`
const CONSENT: Duration = Duration::from_secs(30);
/// `_agent_cache_bounds`
const CACHE: Duration = Duration::from_secs(60);
const LONGEST_IDLE_CHECK: Duration = Duration::from_secs(30);
const SHORTEST_IDLE_CHECK: Duration = Duration::from_millis(500);

#[derive(Clone, Copy)]
pub(super) enum Moment {
    /// The gateway takes variables from the settings, before anything can end its start.
    Variables,
    /// The gateway starts, and no other one is in its way.
    Log,
    Runtime,
    /// The control socket is open.
    Listening,
    /// Before the hooks get their first event.
    Starting,
    Ready,
    /// Each minute, but not in the first one.
    Minute,
    Consent,
    Cache,
    IdleCheck,
    Reload,
    NewChat,
    Stop,
}

impl Moment {
    fn readers(self) -> &'static [Reader] {
        match self {
            Self::Variables => VARIABLES,
            Self::Log => LOG,
            Self::Runtime => RUNTIME,
            Self::Listening => LISTENING,
            Self::Starting => STARTING,
            Self::Ready => READY,
            Self::Minute | Self::Reload => {
                &[("_load_mcp_config", Anew, SettingsReads::has_tool_servers)]
            }
            Self::Consent => &[("_resync_changed_hook_consent", Anew, ALWAYS)],
            Self::Cache => &[("_agent_cache_bounds", Anew, ALWAYS)],
            Self::IdleCheck => &[("idle_exit_seconds", Anew, ALWAYS)],
            Self::NewChat => &[("load_profile_config", Anew, ALWAYS)],
            Self::Stop => &[("_restart_loop_guard_config", Anew, ALWAYS)],
        }
    }
}

/// What decides which parts of Hermes read the settings.
pub(super) struct SettingsReads {
    pub(super) home: PathBuf,
    pub(super) env: Arc<Environment>,
    pub(super) is_only_for_chats: bool,
    /// A client started the gateway with `--idle-exit`.
    pub(super) has_idle_exit: bool,
    /// The time after which it ends without a client. Nothing if it never does.
    pub(super) window: Option<Duration>,
}

impl SettingsReads {
    pub(super) async fn at(self: &Arc<Self>, moment: Moment) {
        let reads = Arc::clone(self);
        in_background(move || reads.now(moment)).await;
    }

    /// Blocks the thread while it reads.
    pub(super) fn now(&self, moment: Moment) {
        let settings = plugins::live_settings();
        for (_, way, reads) in moment.readers() {
            if !reads(self) {
                continue;
            }
            match way {
                ForSkills => settings.read_for_skills(&self.home),
                // The others would find the same settings, and say nothing.
                Anew if !settings.read_anew(&self.home) => return,
                Anew => {}
            }
        }
    }

    /// The reads of a gateway that is ready, until `stop`.
    pub(super) async fn go_on(self: Arc<Self>, stop: CancellationToken) {
        self.at(Moment::Ready).await;
        let mut resume = every(FIRST_RESUME, RESUME);
        let mut consent = every(CONSENT, CONSENT);
        let mut seen = None;
        tokio::pin! {
            let cache = tokio::time::sleep(CACHE);
        }
        let mut is_cache_checked = false;
        let pause = self.window.unwrap_or_default() / 4;
        let pause = pause.clamp(SHORTEST_IDLE_CHECK, LONGEST_IDLE_CHECK);
        let mut idle = every(pause, pause);
        loop {
            tokio::select! {
                () = stop.cancelled() => return,
                _ = resume.tick() => {
                    let reads = Arc::clone(&self);
                    in_background(move || _ = plugins::live_settings().read(&reads.home)).await;
                }
                _ = consent.tick() => {
                    // Before the read: a file that changes in between has one more read, and not none.
                    let files = Some(files_of_consent(&self.home));
                    if files != seen {
                        self.at(Moment::Consent).await;
                        seen = files;
                    }
                }
                () = &mut cache, if !is_cache_checked => {
                    is_cache_checked = true;
                    self.at(Moment::Cache).await;
                }
                _ = idle.tick(), if self.window.is_some() => self.at(Moment::IdleCheck).await,
            }
        }
    }

    fn is_unset(&self, name: &str) -> bool {
        self.env.get(name).is_none()
    }

    fn has_tool_servers(&self) -> bool {
        !self
            .env
            .get("HERMES_SAFE_MODE")
            .is_some_and(|mode| is_yes(&mode))
    }

    fn has_no_relay(&self) -> bool {
        self.is_unset("GATEWAY_RELAY_URL")
    }

    /// Hermes: `_startup_warmup_timeout_secs` in `gateway/run.py`. A time that is no number counts as none.
    fn warms_up(&self) -> bool {
        let time = self.env.get("HERMES_STARTUP_WARMUP_TIMEOUT");
        !time
            .and_then(|time| Yaml::Text(time).to_float())
            .is_some_and(|time| time <= 0.0)
    }
}

fn every(first: Duration, pause: Duration) -> Interval {
    let mut ticks = interval_at(Instant::now() + first, pause);
    ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
    ticks
}

/// The disk can be slow.
async fn in_background(read: impl FnOnce() + Send + 'static) {
    if let Err(error) = tokio::task::spawn_blocking(read).await {
        tracing::error!(target: "gateway.run", "Reading the settings failed: {error}");
    }
}

/// The files that decide which hooks of a shell may run. Hermes reads the settings for them again when one of the two
/// changed.
fn files_of_consent(home: &Path) -> [Version; 2] {
    ["shell-hooks-allowlist.json", "config.yaml"].map(|name| version(&home.join(name)))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use serde_json::{Value, json};

    use super::{super::disk, *};
    use crate::gateway::live_settings::tests::Warnings;

    /// Ticket ferrmes-1ca.2.5: a gateway without work reads the settings as often as the one of Hermes. The seconds here
    /// take no time. The counts come from `in_minutes` in `test-kit/gateway_oracle.py`.
    #[test]
    fn a_gateway_without_work_reads_the_settings_as_often_as_in_hermes() {
        let cases: Value =
            serde_json::from_str(include_str!("../../tests/gateway/hermes/cases.json")).unwrap();
        let answers: Vec<Value> =
            serde_json::from_str(include_str!("../../tests/gateway/hermes/minutes.json")).unwrap();
        let cases = cases["minutes"].as_array().unwrap();
        assert_eq!(cases.len(), answers.len());
        std::thread::scope(|threads| {
            for (case, answer) in cases.iter().zip(&answers) {
                threads.spawn(move || {
                    let warnings = warnings_of(case);
                    assert_eq!(json!(warnings), answer["warnings"], "{}", case["name"]);
                });
            }
        });
    }

    fn warnings_of(case: &Value) -> Vec<usize> {
        let (warnings, subscriber) = Warnings::counter();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .start_paused(true)
            // The reads are on threads of their own.
            .on_thread_start({
                let subscriber = subscriber.clone();
                move || std::mem::forget(tracing::dispatcher::set_default(&subscriber))
            })
            .build()
            .unwrap();
        let folder = tempfile::tempdir().unwrap();
        let home = folder.path().to_owned();
        for (name, text) in case["files"].as_object().unwrap() {
            let path = home.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text.as_str().unwrap()).unwrap();
        }
        let write = |text: &Value| {
            fs::write(home.join("config.yaml"), text.as_str().unwrap()).unwrap();
            // A younger file has one more read, and the clock of the disk does not stand still.
            std::thread::sleep(Duration::from_millis(2100));
        };
        write(&case["config"]);
        plugins::live_settings().read(&home);
        let has_idle_exit = case.get("options").is_some();
        let reads = Arc::new(SettingsReads {
            home: home.clone(),
            env: Arc::default(),
            is_only_for_chats: false,
            has_idle_exit,
            window: has_idle_exit.then_some(Duration::from_secs(600)),
        });
        runtime.block_on(async {
            let stop = CancellationToken::new();
            let begin = Instant::now();
            tokio::spawn(Arc::clone(&reads).go_on(stop.clone()));
            tokio::spawn(disk::keep_reserve(reads, stop));
            let mut counts = Vec::new();
            for second in case["seconds"].as_array().unwrap() {
                tokio::time::sleep_until(begin + Duration::from_secs(second.as_u64().unwrap()))
                    .await;
                counts.push(warnings.count());
                if let Some(text) = case["edits"].get(second.to_string()) {
                    write(text);
                }
            }
            counts
        })
    }
}
