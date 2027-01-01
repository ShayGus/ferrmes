//! What a running gateway does when the settings of a chat app change: it starts, stops or connects the bot again.
//!
//! The steps, the texts and the answers are from `gateway/run_platform_reconcile.py` of Hermes Agent v1.0.8 (MIT, see
//! test-kit/HERMES-LICENSE). ferrmes serves one profile.

use std::{
    collections::{BTreeMap, HashMap},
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
    bots::Bots,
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
    /// Whoever holds it starts and stops the bots.
    seen: tokio::sync::Mutex<Seen>,
    under_way: Mutex<Changed>,
    ledger: Mutex<Ledger>,
}

struct Seen {
    /// The files that the bots run with.
    applied: Signature,
    /// The files with the last mistake, so the log has each mistake once.
    unreadable: Option<Signature>,
    /// The values of `.env` that count now.
    env: BTreeMap<String, String>,
    /// What the last try to connect read, for each chat app that somebody asked for.
    built: HashMap<&'static str, BuildPrint>,
}

impl Seen {
    /// Reads the files and says what each bot must do now. `env` are the values of `.env`, and the flag of a bot says
    /// whether it has a connection or waits for its next try. `others` are the chat apps that only the relay serves.
    /// After a mistake, nothing changes.
    fn look(
        &mut self,
        bots: &[(&LiveProfile, bool)],
        others: &[Arc<LiveProfile>],
        env: BTreeMap<String, String>,
    ) -> Result<Vec<(Plan, Newer)>, ProfileError> {
        let newer = bots
            .iter()
            .map(|(live, _)| live.reload(&self.env, &env))
            .collect::<Result<Vec<_>, _>>()?;
        for live in others {
            live.reload(&self.env, &env)?;
        }
        self.env = env;
        let plans = bots.iter().zip(newer).map(|((live, is_live), newer)| {
            let name = live.app.name();
            let profile = &newer.profile;
            let wanted = profile
                .enabled
                .then(|| BuildPrint::of(live.app, profile, &self.env));
            let plan = Plan::of(wanted.as_ref(), self.built.get(name), *is_live);
            match wanted {
                _ if plan == Plan::Stay => {}
                Some(wanted) => {
                    self.built.insert(name, wanted);
                }
                None => {
                    self.built.remove(name);
                }
            }
            (plan, newer)
        });
        Ok(plans.collect())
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
    let is_other = |start| name.starts_with(start);
    if app.other_variables().is_some_and(is_other) {
        return true;
    }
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

/// The lists of an answer, with the names of the chat apps.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Changed {
    started: Vec<&'static str>,
    restarted: Vec<&'static str>,
    stopped: Vec<&'static str>,
}

impl Changed {
    fn of(plans: impl IntoIterator<Item = (&'static str, Plan)>) -> Self {
        let mut changed = Self::default();
        for (app, plan) in plans {
            match plan {
                Plan::Stay | Plan::Forget => continue,
                Plan::Start => &mut changed.started,
                Plan::Restart => &mut changed.restarted,
                Plan::Stop => &mut changed.stopped,
            }
            .push(app);
        }
        changed
    }

    fn is_empty(&self) -> bool {
        self.lists().iter().all(|list| list.is_empty())
    }

    const fn lists(&self) -> [&Vec<&'static str>; 3] {
        [&self.started, &self.restarted, &self.stopped]
    }

    /// Each name is in a list once.
    fn extend(&mut self, newer: &Self) {
        let Self {
            started,
            restarted,
            stopped,
        } = self;
        for (list, newer) in [started, restarted, stopped].into_iter().zip(newer.lists()) {
            for app in newer {
                if !list.contains(app) {
                    list.push(app);
                }
            }
        }
    }
}

/// What one look at the files found.
struct Receipt {
    /// The state of each chat app that the settings speak of.
    states: Vec<(&'static str, &'static str)>,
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
        self.changed.extend(&receipt.changed);
        self.latest = Some(receipt);
    }

    fn take(&mut self, profile: &str) -> Value {
        let latest = self.latest.as_ref();
        let changed = std::mem::take(&mut self.changed);
        let mistake = latest.and_then(|latest| latest.mistake.as_deref());
        let states = latest.into_iter().flat_map(|latest| &latest.states);
        let states = states.map(|(app, state)| ((*app).to_owned(), (*state).into()));
        let mut answer = json!({
            "applied": mistake.is_none(),
            "profile": profile,
            "changed": !changed.is_empty(),
            "platforms": states.collect::<Map<_, _>>(),
            "reasons": {},
        });
        if let Some(mistake) = mistake {
            answer["reason"] = "config_unreadable".into();
            answer["error"] = format!(
                "config.yaml cannot be read; the running gateway kept its current platforms ({mistake})"
            )
            .into();
        }
        answer["started"] = json!(changed.started);
        answer["restarted"] = json!(changed.restarted);
        answer["stopped"] = json!(changed.stopped);
        answer["installed"] = json!([]);
        answer
    }
}

/// A list of names as Python shows it.
fn shown(apps: &[&str]) -> String {
    let apps: Vec<_> = apps.iter().map(|app| format!("'{app}'")).collect();
    format!("[{}]", apps.join(", "))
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
                built: HashMap::new(),
            }),
            under_way: Mutex::default(),
            ledger: Mutex::default(),
        }
    }

    /// The gateway tries to connect with these settings at its start.
    pub(super) async fn note_start(&self, bots: &[Arc<Bot>]) {
        let mut seen = self.seen.lock().await;
        for bot in bots {
            let app = bot.live.app;
            let print = BuildPrint::of(app, &bot.live.profile(), &seen.env);
            seen.built.insert(app.name(), print);
        }
    }

    fn under_way(&self) -> MutexGuard<'_, Changed> {
        self.under_way
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn ledger(&self) -> MutexGuard<'_, Ledger> {
        self.ledger.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Bots {
    /// Looks at the files of the settings from the end of the start on.
    pub(in crate::gateway) async fn watch_settings(&self, gateway: &Arc<Gateway>) {
        let Some(first) = self.all().first() else {
            return;
        };
        if gateway.is_only_for_chats {
            return;
        }
        let mut reason = "startup";
        while !gateway.drain.is_cancelled() {
            if self.has_new_files(first.live.home()).await {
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

    async fn has_new_files(&self, home: &Path) -> bool {
        let signature = reading(|| Signature::of(home));
        let seen = self.changes.seen.lock().await;
        seen.applied != signature && seen.unreadable.as_ref() != Some(&signature)
    }

    /// The answer to a client that changed the settings (`reconcile_platforms_verb`).
    pub(in crate::gateway) async fn answer_to_changes(
        &self,
        gateway: &Arc<Gateway>,
    ) -> Result<Value, JoinError> {
        let its_gateway = Arc::clone(gateway);
        let work = tokio::spawn(async move {
            let bots = &its_gateway.bots;
            Box::pin(bots.reconcile(&its_gateway, "control-socket")).await
        });
        let Ok(done) = timeout(LONGEST_WAIT, work).await else {
            let changed = self.changes.under_way().clone();
            return Ok(json!({
                "applied": true,
                "pending": true,
                "starting": changed.started,
                "restarting": changed.restarted,
                "stopping": changed.stopped,
                "installing": false,
            }));
        };
        Ok(match done? {
            Ok(()) => self.changes.ledger().take(&gateway.identity.profile_name),
            Err(refusal) => refusal,
        })
    }

    /// The state of each chat app that the settings speak of (`_primary_platform_states`).
    fn states(&self) -> Vec<(&'static str, &'static str)> {
        let states = self.all().iter();
        states
            .filter_map(|bot| Some((bot.name(), bot.state()?)))
            .collect()
    }

    /// Reads the files and starts, stops or connects the bots again that they ask for. `Err` has the answer of a gateway
    /// that cannot do it now.
    async fn reconcile(&self, gateway: &Arc<Gateway>, reason: &str) -> Result<(), Value> {
        // The stop waits for this, so no connection is left half closed.
        let _work = self.tokens();
        if !gateway.runtime_ready.initialized() || gateway.drain.is_cancelled() {
            return Err(
                json!({"applied": false, "pending": true, "error": "gateway is not running yet"}),
            );
        }
        if gateway.is_only_for_chats {
            let error = "this gateway serves sessions only (started on demand for the dashboard or a one-shot chat); to run messaging platforms and scheduled jobs, start the full gateway: `ferrmes gateway run`";
            return Err(json!({"applied": false, "error": error}));
        }
        let mut seen = self.changes.seen.lock().await;
        let home = gateway.home.path();
        // The signature comes first, so a change during the read counts as a new one.
        let (signature, env) = reading(|| (Signature::of(home), literal_env_values(home)));
        let bots = self.all().iter();
        let bots: Vec<_> = bots.map(|bot| (&*bot.live, bot.is_live())).collect();
        let found = match seen.look(&bots, &self.without_a_bot(), env) {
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
                    states: self.states(),
                    mistake: Some(mistake),
                    changed: Changed::default(),
                });
                return Ok(());
            }
        };
        let plans = self.all().iter().zip(&found);
        let changed = Changed::of(plans.map(|(bot, (plan, _))| (bot.name(), *plan)));
        if !changed.is_empty() {
            self.changes.under_way().clone_from(&changed);
            info!(
                target: LOG,
                "Platform reconcile ({reason}): start={} restart={} stop={}",
                shown(&changed.started),
                shown(&changed.restarted),
                shown(&changed.stopped)
            );
            self.apply(gateway, found).await;
            *self.changes.under_way() = Changed::default();
        }
        seen.applied = signature;
        seen.unreadable = None;
        self.changes.ledger().record(Receipt {
            states: self.states(),
            mistake: None,
            changed,
        });
        Ok(())
    }

    /// Ends one bot after the other, and then starts at the same time (`_apply_primary_platform_plan`). Nothing that an
    /// older connection left behind goes on here, and no other gateway ends for it.
    async fn apply(&self, gateway: &Arc<Gateway>, found: Vec<(Plan, Newer)>) {
        let mut plans: [Vec<_>; 3] = Default::default();
        let [stops, restarts, starts] = &mut plans;
        for (bot, (plan, newer)) in self.all().iter().zip(found) {
            match plan {
                Plan::Stay | Plan::Forget => continue,
                Plan::Stop => &mut *stops,
                Plan::Restart => &mut *restarts,
                Plan::Start => &mut *starts,
            }
            .push((bot, newer));
        }
        let [stops, restarts, starts] = plans;
        for (bot, newer) in stops {
            bot.retire(gateway).await;
            bot.live.use_newer(newer);
        }
        for (bot, _) in &restarts {
            bot.retire(gateway).await;
        }
        let mut bots = Vec::new();
        for (bot, newer) in restarts.into_iter().chain(starts) {
            bot.live.use_newer(newer);
            bots.push(Arc::clone(bot));
        }
        self.connect(gateway, &bots, false).await;
    }
}

#[cfg(test)]
mod tests {
    use super::{super::tests::*, *};

    /// The task asked that changed settings of a running gateway do the same as in Hermes. Each case is one change, and
    /// says if the bot starts, connects again or stops, which home channel counts then, and what the mistake is.
    #[test]
    fn a_change_of_the_settings_does_the_same_as_in_hermes() {
        compare_apps("changes", |app, case| {
            let home = Home::of(case);
            let mut seen = Changes::since(&home.path()).seen.into_inner();
            let live = home.live_of(app, case).unwrap();
            let profile = live.profile();
            if profile.enabled {
                let print = BuildPrint::of(live.app, &profile, &seen.env);
                seen.built.insert(live.app.name(), print);
            }
            let mut is_live = profile.enabled;
            let step = |step: &Value| {
                home.write(&step["files"]);
                is_live &= step["is_live"] != false;
                let mut ledger = Ledger::default();
                let env = literal_env_values(&home.path());
                let (changed, mistake) = match seen.look(&[(&live, is_live)], &[], env) {
                    Ok(found) => {
                        let [(plan, newer)] = found.try_into().ok().unwrap();
                        let changed = Changed::of([(app.name(), plan)]);
                        if !changed.is_empty() {
                            live.use_newer(newer);
                            is_live = changed.stopped.is_empty();
                        }
                        (changed, None)
                    }
                    Err(problem) => (Changed::default(), Some(problem.in_python())),
                };
                ledger.record(Receipt {
                    states: Vec::new(),
                    mistake,
                    changed,
                });
                let answer = ledger.take("default");
                let did = ["started", "restarted", "stopped"];
                let did = did.into_iter().filter(|word| answer[word] != json!([]));
                let channel = live.profile().home_channel.clone();
                if step["turn"] == true {
                    live.read_variables().unwrap();
                }
                let now = live.now();
                let variables = now.variables().all().iter().filter(|(name, _)| {
                    let own = format!("{}_", app.name().to_uppercase());
                    let other = app.other_variables();
                    let mut rest = [&*own, "GATEWAY_"].into_iter().chain(other);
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
        let receipt = |state: Option<_>, plan| Receipt {
            states: state.map(|state| ("telegram", state)).into_iter().collect(),
            mistake: None,
            changed: Changed::of([("telegram", plan)]),
        };
        let mut ledger = Ledger::default();
        let read = |ledger: &mut Ledger| {
            let answer = ledger.take("default");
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

    /// `ReconcileLedger.take` with more than one platform: each list has all names, and a name only once.
    #[test]
    fn a_change_of_two_apps_is_in_one_answer() {
        let receipt = |plans: [Plan; 2]| Receipt {
            states: vec![("telegram", "connected"), ("email", "retrying")],
            mistake: None,
            changed: Changed::of(["telegram", "email"].into_iter().zip(plans)),
        };
        let mut ledger = Ledger::default();
        ledger.record(receipt([Plan::Restart, Plan::Start]));
        ledger.record(receipt([Plan::Restart, Plan::Stop]));
        let answer = ledger.take("default");
        assert_eq!(answer["restarted"], json!(["telegram"]));
        assert_eq!(answer["started"], json!(["email"]));
        assert_eq!(answer["stopped"], json!(["email"]));
        let states = json!({"telegram": "connected", "email": "retrying"});
        assert_eq!(answer["platforms"], states);
    }
}
