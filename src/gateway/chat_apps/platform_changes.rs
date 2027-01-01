//! What a running gateway does when the settings of a chat app change: it starts, stops or connects the bot again.
//!
//! The steps, the texts and the answers are from `gateway/run_platform_reconcile.py` of Hermes Agent v1.0.8 (MIT, see
//! test-kit/HERMES-LICENSE). ferrmes serves one profile, and one chat app in it.

use std::{
    collections::BTreeMap,
    fs,
    path::Path,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use ferrmes_settings::literal_env_values;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use tokio::{
    task::JoinError,
    time::{sleep, timeout},
};
use tracing::{info, warn};

use super::{
    app::App,
    config::{AppProfile, ProfileError},
    live::{LiveProfile, Newer, Version, reading},
    runner::Bot,
};
use crate::gateway::Gateway;

const LOG: &str = "gateway.run_platform_reconcile";
const BETWEEN_LOOKS: Duration = Duration::from_secs(30);
/// A client waits so long for the end of the work. Then it reads what is under way.
const LONGEST_WAIT: Duration = Duration::from_secs(10);
/// What the gateway knows about the files of the settings.
pub(super) struct Changes {
    /// Whoever holds it starts and stops the bot.
    seen: tokio::sync::Mutex<Seen>,
    under_way: Mutex<Plan>,
    ledger: Mutex<Ledger>,
}

struct Seen {
    /// The files that the bot runs with.
    applied: Signature,
    /// The files with the last mistake, so the log has each mistake once.
    unreadable: Option<Signature>,
    /// The values of `.env` that count now.
    env: BTreeMap<String, String>,
    /// What the last try to connect read. `None`: nobody asked for the chat app.
    built: Option<BuildPrint>,
}

impl Seen {
    /// Reads the files and says what the bot must do now. `env` are the values of `.env`. After a mistake, nothing
    /// changes.
    fn look(
        &mut self,
        live: &LiveProfile,
        env: BTreeMap<String, String>,
        is_live: bool,
    ) -> Result<(Plan, Newer), ProfileError> {
        let newer = live.reload(&self.env, &env)?;
        self.env = env;
        let profile = &newer.profile;
        let wanted = profile
            .enabled
            .then(|| BuildPrint::of(live.app, profile, &self.env));
        let plan = Plan::of(wanted.as_ref(), self.built.as_ref(), is_live);
        if plan != Plan::Stay {
            self.built = wanted;
        }
        Ok((plan, newer))
    }
}

/// `config.yaml` and `.env` (`profile_serve_signature`).
#[derive(PartialEq)]
struct Signature([Option<(Version, [u8; 32])>; 2]);

impl Signature {
    fn of(home: &Path) -> Self {
        Self(["config.yaml", ".env"].map(|name| {
            let path = home.join(name);
            let version = Version::of(&path)?;
            Some((version, Sha256::digest(fs::read(path).ok()?).into()))
        }))
    }
}

/// What a connection reads once, at its start. It holds the token, so it must not get into a log.
#[derive(PartialEq)]
struct BuildPrint {
    settings: Value,
    env: BTreeMap<String, String>,
}

impl BuildPrint {
    fn of(app: &dyn App, profile: &AppProfile, env: &BTreeMap<String, String>) -> Self {
        let env = env.iter().filter(|(name, _)| is_read_once(app, name));
        Self {
            settings: profile.build(),
            env: env
                .map(|(name, value)| (name.clone(), value.clone()))
                .collect(),
        }
    }
}

/// Whether a new value of this variable counts only after a new start of the bot. The gateway reads the others for each
/// message.
fn is_read_once(app: &dyn App, name: &str) -> bool {
    if !name.starts_with(&app.variable("")) {
        return false;
    }
    let groups = app.has_group_lists().then_some("GROUP_ALLOWED_CHATS");
    let bots = app.can_allow_bots().then_some("ALLOW_BOTS");
    let lists = ["ALLOWED_USERS", "ALLOW_ALL_USERS"];
    let lists = lists.into_iter().chain(groups).chain(bots);
    let for_each_message = lists
        .map(|rest| app.variable(rest))
        .chain([app.home_variable().to_owned()]);
    !for_each_message.into_iter().any(|known| {
        let rest = name.strip_prefix(&*known);
        rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('_'))
    })
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Plan {
    #[default]
    Stay,
    Start,
    Restart,
    Stop,
    /// Nobody asks for the bot any more, and it has no connection to end.
    Forget,
}

impl Plan {
    /// `plan_platform_changes`. `is_live`: the bot has a connection or waits for its next try.
    fn of(wanted: Option<&BuildPrint>, built: Option<&BuildPrint>, is_live: bool) -> Self {
        match (wanted, built) {
            (None, None) => Self::Stay,
            (None, Some(_)) if is_live => Self::Stop,
            (None, Some(_)) => Self::Forget,
            (Some(wanted), Some(built)) if wanted == built => Self::Stay,
            (Some(_), Some(_)) if is_live => Self::Restart,
            (Some(_), _) => Self::Start,
        }
    }
}

/// The lists of an answer. Each one can only have the one chat app.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Changed {
    started: bool,
    restarted: bool,
    stopped: bool,
}

impl From<Plan> for Changed {
    fn from(plan: Plan) -> Self {
        Self {
            started: plan == Plan::Start,
            restarted: plan == Plan::Restart,
            stopped: plan == Plan::Stop,
        }
    }
}

/// What one look at the files found.
struct Receipt {
    /// `None`: the gateway has no settings for the chat app.
    state: Option<&'static str>,
    /// Why nobody can read `config.yaml`.
    mistake: Option<String>,
    changed: Changed,
}

/// The changes that no client read yet (`PlatformChangeLedger`). Each one goes into one answer.
#[derive(Default)]
struct Ledger {
    changed: Changed,
    latest: Option<Receipt>,
}

impl Ledger {
    fn record(&mut self, receipt: Receipt) {
        self.changed.started |= receipt.changed.started;
        self.changed.restarted |= receipt.changed.restarted;
        self.changed.stopped |= receipt.changed.stopped;
        self.latest = Some(receipt);
    }

    /// `app` is the name of the chat app.
    fn take(&mut self, app: &str, profile: &str) -> Value {
        let latest = self.latest.as_ref();
        let Changed {
            started,
            restarted,
            stopped,
        } = std::mem::take(&mut self.changed);
        let mistake = latest.and_then(|latest| latest.mistake.as_deref());
        let states = latest.and_then(|latest| latest.state);
        let states = states.map(|state| (app.to_owned(), state.into()));
        let mut answer = json!({
            "applied": mistake.is_none(),
            "profile": profile,
            "changed": started || restarted || stopped,
            "platforms": states.into_iter().collect::<Map<_, _>>(),
            "reasons": {},
        });
        if let Some(mistake) = mistake {
            answer["reason"] = "config_unreadable".into();
            answer["error"] = format!(
                "config.yaml cannot be read; the running gateway kept its current platforms ({mistake})"
            )
            .into();
        }
        answer["started"] = names(app, started);
        answer["restarted"] = names(app, restarted);
        answer["stopped"] = names(app, stopped);
        answer["installed"] = json!([]);
        answer
    }
}

fn names(app: &str, has_it: bool) -> Value {
    if has_it { json!([app]) } else { json!([]) }
}

/// A list of names as Python shows it.
fn shown(app: &str, has_it: bool) -> String {
    if has_it {
        format!("['{app}']")
    } else {
        "[]".to_owned()
    }
}

impl Changes {
    /// The files before the gateway reads them, so a change during its start counts as a change
    /// (`boot_platform_baseline`).
    pub(super) fn since(home: &Path) -> Self {
        Self {
            seen: tokio::sync::Mutex::new(Seen {
                env: literal_env_values(home),
                applied: Signature::of(home),
                unreadable: None,
                built: None,
            }),
            under_way: Mutex::default(),
            ledger: Mutex::default(),
        }
    }

    /// The gateway tries to connect with these settings at its start.
    pub(super) async fn note_start(&self, app: &dyn App, profile: &AppProfile) {
        let mut seen = self.seen.lock().await;
        seen.built = Some(BuildPrint::of(app, profile, &seen.env));
    }

    fn under_way(&self) -> MutexGuard<'_, Plan> {
        self.under_way
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn ledger(&self) -> MutexGuard<'_, Ledger> {
        self.ledger.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Bot {
    /// Looks at the files of the settings from the end of the start on.
    pub(in crate::gateway) async fn watch_settings(self: &Arc<Self>, gateway: &Arc<Gateway>) {
        if self.is_only_for_chats() {
            return;
        }
        let mut reason = "startup";
        while !gateway.drain.is_cancelled() {
            if self.has_new_files().await {
                // A gateway that cannot do it now ends soon.
                Box::pin(self.reconcile(gateway, reason)).await.ok();
            }
            reason = "watcher";
            tokio::select! {
                () = gateway.drain.cancelled() => {}
                () = sleep(BETWEEN_LOOKS) => {}
            }
        }
    }

    async fn has_new_files(&self) -> bool {
        let signature = reading(|| Signature::of(self.live.home()));
        let seen = self.changes.seen.lock().await;
        seen.applied != signature && seen.unreadable.as_ref() != Some(&signature)
    }

    /// The answer to a client that changed the settings (`reconcile_platforms_verb`).
    pub(in crate::gateway) async fn answer_to_changes(
        self: &Arc<Self>,
        gateway: &Arc<Gateway>,
    ) -> Result<Value, JoinError> {
        let app = self.name();
        let (bot, its_gateway) = (Arc::clone(self), Arc::clone(gateway));
        let work = self
            .spawn(async move { Box::pin(bot.reconcile(&its_gateway, "control-socket")).await });
        let Ok(done) = timeout(LONGEST_WAIT, work).await else {
            let Changed {
                started,
                restarted,
                stopped,
            } = Changed::from(*self.changes.under_way());
            return Ok(json!({
                "applied": true,
                "pending": true,
                "starting": names(app, started),
                "restarting": names(app, restarted),
                "stopping": names(app, stopped),
                "installing": false,
            }));
        };
        Ok(match done? {
            Ok(()) => self
                .changes
                .ledger()
                .take(app, &gateway.identity.profile_name),
            Err(refusal) => refusal,
        })
    }

    /// Reads the files and starts, stops or connects the bot again if they ask for it. `Err` has the answer of a gateway
    /// that cannot do it now.
    async fn reconcile(
        self: &Arc<Self>,
        gateway: &Arc<Gateway>,
        reason: &str,
    ) -> Result<(), Value> {
        // The stop waits for this, so no connection is left half closed.
        let _work = self.token();
        if !gateway.runtime_ready.initialized() || gateway.drain.is_cancelled() {
            return Err(
                json!({"applied": false, "pending": true, "error": "gateway is not running yet"}),
            );
        }
        if self.is_only_for_chats() {
            let error = "this gateway serves sessions only (started on demand for the dashboard or a one-shot chat); to run messaging platforms and scheduled jobs, start the full gateway: `ferrmes gateway run`";
            return Err(json!({"applied": false, "error": error}));
        }
        let mut seen = self.changes.seen.lock().await;
        let home = self.live.home();
        // The signature comes first, so a change during the read counts as a new one.
        let (signature, env) = reading(|| (Signature::of(home), literal_env_values(home)));
        let (plan, newer) = match seen.look(&self.live, env, self.is_live()) {
            Ok(found) => found,
            Err(problem) => {
                let mistake = problem.in_python();
                if seen.unreadable.as_ref() != Some(&signature) {
                    warn!(
                        target: LOG,
                        "Platform reconcile: profile '{}' config.yaml cannot be read; keeping its current platforms \
                         until it is fixed: {mistake}",
                        gateway.identity.profile_name
                    );
                }
                seen.unreadable = Some(signature);
                self.changes.ledger().record(Receipt {
                    state: self.state(),
                    mistake: Some(mistake),
                    changed: Changed::default(),
                });
                return Ok(());
            }
        };
        let changed = Changed::from(plan);
        if changed != Changed::default() {
            *self.changes.under_way() = plan;
            let app = self.name();
            info!(
                target: LOG,
                "Platform reconcile ({reason}): start={} restart={} stop={}",
                shown(app, changed.started),
                shown(app, changed.restarted),
                shown(app, changed.stopped)
            );
        }
        if matches!(plan, Plan::Stop | Plan::Restart) {
            self.retire(gateway).await;
        }
        if changed != Changed::default() {
            self.live.use_newer(newer);
        }
        if matches!(plan, Plan::Start | Plan::Restart) {
            self.start_again(gateway).await;
        }
        *self.changes.under_way() = Plan::Stay;
        seen.applied = signature;
        seen.unreadable = None;
        self.changes.ledger().record(Receipt {
            state: self.state(),
            mistake: None,
            changed,
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{super::tests::*, *};

    /// The task asked that changed settings of a running gateway do the same as in Hermes. Each case is one change, and
    /// says if the bot starts, connects again or stops, which home channel counts then, and what the mistake is.
    #[test]
    fn a_change_of_the_settings_does_the_same_as_in_hermes() {
        compare("changes", |case| {
            let home = Home::of(case);
            let mut seen = Changes::since(&home.path()).seen.into_inner();
            let live = home.live(case).unwrap();
            let profile = live.profile();
            if profile.enabled {
                seen.built = Some(BuildPrint::of(live.app, &profile, &seen.env));
            }
            let mut is_live = profile.enabled;
            let step = |step: &Value| {
                home.write(&step["files"]);
                is_live &= step["is_live"] != false;
                let mut ledger = Ledger::default();
                let env = literal_env_values(&home.path());
                let (changed, mistake) = match seen.look(&live, env, is_live) {
                    Ok((plan, newer)) => {
                        let changed = Changed::from(plan);
                        if changed != Changed::default() {
                            live.use_newer(newer);
                            is_live = !changed.stopped;
                        }
                        (changed, None)
                    }
                    Err(problem) => (Changed::default(), Some(problem.in_python())),
                };
                ledger.record(Receipt {
                    state: None,
                    mistake,
                    changed,
                });
                let answer = ledger.take("telegram", "default");
                let did = ["started", "restarted", "stopped"];
                let did = did.into_iter().filter(|word| answer[word] != json!([]));
                let channel = live.profile().home_channel.clone();
                if step["turn"] == true {
                    live.read_variables().unwrap();
                }
                let now = live.now();
                let variables = now.variables().all().iter().filter(|(name, _)| {
                    let mut rest = ["TELEGRAM_", "GATEWAY_"].into_iter();
                    let rest = rest.find_map(|start| name.strip_prefix(start));
                    let is_sign = |sign: char| sign.is_ascii_uppercase() || sign == '_';
                    rest.is_some_and(|rest| !rest.is_empty() && rest.chars().all(is_sign))
                });
                json!({
                    "did": did.collect::<Vec<_>>(),
                    "home_channel": channel.map(|home| json!([home.chat_id, home.name, home.thread_id])),
                    "error": answer["error"],
                    "variables": variables.collect::<BTreeMap<_, _>>(),
                })
            };
            case["steps"].as_array().unwrap().iter().map(step).collect()
        });
    }

    /// The task asked that a client reads each change once. The cases are those of
    /// `test_every_applied_change_is_reported_to_exactly_one_ask` and `test_a_drained_change_comes_with_the_state_after_it`
    /// of Hermes.
    #[test]
    fn each_change_is_in_one_answer_with_the_state_of_then() {
        let receipt = |state, plan| Receipt {
            state,
            mistake: None,
            changed: Changed::from(plan),
        };
        let mut ledger = Ledger::default();
        let read = |ledger: &mut Ledger| {
            let answer = ledger.take("telegram", "default");
            ["changed", "started", "restarted", "stopped", "platforms"]
                .map(|name| answer[name].clone())
        };
        let (none, telegram) = (json!([]), json!(["telegram"]));
        let connected = json!({"telegram": "connected"});

        ledger.record(receipt(Some("retrying"), Plan::Start));
        ledger.record(receipt(Some("connected"), Plan::Stay));
        let first = [
            json!(true),
            telegram.clone(),
            none.clone(),
            none.clone(),
            connected.clone(),
        ];
        assert_eq!(read(&mut ledger), first);
        let nothing = [
            json!(false),
            none.clone(),
            none.clone(),
            none.clone(),
            connected.clone(),
        ];
        assert_eq!(read(&mut ledger), nothing);

        ledger.record(receipt(Some("connected"), Plan::Restart));
        ledger.record(receipt(None, Plan::Stop));
        let both = [json!(true), none, telegram.clone(), telegram, json!({})];
        assert_eq!(read(&mut ledger), both);
    }
}
