//! What starts the timed jobs: the clock of this program, or a service that calls the gateway.

use ferrmes_access::access::ask::{Done, ask, except, make, must};
use ferrmes_base::{
    python,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner, plain},
        values::{AnyPath, HermesPath, Plain, Truth, Tuple},
    },
};
use serde_json::{Value, json};

use super::{dispatch_hold, get, is_os, ownership, record, tick::is_full, timing::ONESHOT_GRACE};

const LONGEST_BACKOFF: f64 = 15.0 * 60.0;
const MISFIRE_GRACE_MINUTES: f64 = 10.0;
const YIELDED: &str = "cron.scheduler:CronTickYielded";
const BUILT_IN: &str = "cron.scheduler_provider:InProcessCronScheduler";

const OWN: &str = "cron.scheduler_provider:profile_delivery_adapters.<locals>.own";
const OWNED: &str = "cron.scheduler_provider:profile_delivery_adapters.<locals>.owned";

/// `_backoff_wait_seconds(interval, failures)`.
fn wait_after(interval: f64, failures: i32) -> f64 {
    if failures <= 0 {
        interval
    } else {
        (interval * 2f64.powi(failures - 1)).min(LONGEST_BACKOFF)
    }
}

/// Every error, also a cancel: the clock must not stop.
fn any<T>(done: Done<T>) -> Done<T> {
    done
}

fn described(error: &HermesError) -> String {
    format!("{}: {}", error.class_name(), error.text())
}

/// `_note_tick_failure(error, failures)`.
async fn count_failure(near: &Live<'_>, error: &HermesError, failures: i32) -> Done<i32> {
    if !is_full(error) {
        return Ok(0);
    }
    ask::<Value>(near, "cron.scheduler:_reclaim_fds_best_effort", json!([])).await?;
    Ok(failures + 1)
}

/// `_guarded_store_write(action, description, …)` for the marks of the clock in `cron.jobs`.
async fn write(near: &Live<'_>, name: &str, what: &str, args: Value, named: Value) {
    let action = near.other(&format!("cron.jobs:{name}"));
    if let Err(error) = action.call_named::<Value>("", args, named).await {
        let error = error.text();
        tracing::warn!("Cron {what} write failed: {error}");
    }
}

async fn beat(near: &Live<'_>, is_good: bool) {
    let named = json!({"success": is_good});
    write(
        near,
        "record_ticker_heartbeat",
        "heartbeat",
        json!([]),
        named,
    )
    .await;
}

async fn note_error(near: &Live<'_>, what: &str, error: &str) {
    write(near, "record_ticker_error", what, json!([error]), json!({})).await;
}

async fn clear_error(near: &Live<'_>) {
    write(
        near,
        "clear_ticker_error",
        "error clear",
        json!([]),
        json!({}),
    )
    .await;
}

/// The profiles that the clock serves.
#[derive(Clone, Debug)]
struct Profile {
    name: Option<String>,
    home: HermesPath,
}

/// `_profile_entry(entry)`: a pair of a name and a home, or only the home.
fn profile_of(entry: Value) -> Done<Profile> {
    let of = |home: Value| {
        serde_json::from_value::<AnyPath>(home)
            .map_err(|error| super::value_error(error.to_string()))
    };
    let (name, home) = match entry
        .get("$tuple")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
    {
        Some([name, home]) => (name.as_str().map(str::to_owned), of(home.clone())?),
        _ => (None, of(entry)?),
    };
    Ok(Profile {
        name,
        home: HermesPath { path: home.0 },
    })
}

/// `_existing_profile_homes(homes)`. `homes` is a list, or a function that gives it anew in each cycle.
async fn profiles(near: &Live<'_>, homes: &Live<'_>) -> Done<Vec<Profile>> {
    let Truth(is_function) = ask(near, "builtins:callable", json!([homes])).await?;
    let entries: Vec<Value> = if is_function {
        let listed = async {
            let list = homes.part_of("", ()).await?;
            ask(near, "builtins:list", json!([list])).await
        };
        match except(listed.await)? {
            Ok(entries) => entries,
            Err(error) => {
                let error = error.text();
                tracing::warn!("cron profile enumeration failed; skipping this cycle: {error}");
                return Ok(Vec::new());
            }
        }
    } else {
        ask(near, "builtins:list", json!([homes])).await?
    };
    let mut found = entries
        .into_iter()
        .map(profile_of)
        .collect::<Done<Vec<_>>>()?;
    found.retain(|profile| profile.home.path.is_dir());
    Ok(found)
}

/// Does the work in the scope of a profile: `with _profile_cron_scope(home):`.
async fn in_profile<T>(
    near: &Live<'_>,
    home: &HermesPath,
    work: impl Future<Output = Done<T>>,
) -> Done<T> {
    let scope = near.other("cron.scheduler_provider:_profile_cron_scope");
    scope.within("", [home], work).await
}

/// What the gateway gives to the clock.
struct Clock<'a> {
    near: Live<'a>,
    this: Live<'a>,
    stop: Live<'a>,
    adapters: Live<'a>,
    on: Live<'a>,
    can_dispatch: Option<Live<'a>>,
    interval: f64,
}

/// The time of the next check. A check that is late does not make the later ones come faster.
struct Pace {
    next: f64,
    failures: i32,
}

impl<'a> Clock<'a> {
    async fn is_stopped(&self) -> Done<bool> {
        self.stop.call("is_set", ()).await
    }

    async fn now(&self) -> Done<f64> {
        ask(&self.near, "time:monotonic", json!([])).await
    }

    async fn pace(&self) -> Done<Pace> {
        Ok(Pace {
            next: self.now().await?,
            failures: 0,
        })
    }

    async fn rest(&self, pace: &mut Pace) -> Done<()> {
        let wait = wait_after(self.interval, pace.failures);
        pace.next += wait;
        let now = self.now().await?;
        if pace.next < now {
            pace.next = now + wait;
        }
        let left = (pace.next - now).max(0.0);
        self.stop.call::<Value>("wait", [left]).await.map(drop)
    }

    async fn is_held(&self) -> Done<bool> {
        match &self.can_dispatch {
            Some(can_dispatch) => Ok(!can_dispatch.call::<Truth>("", ()).await?.0),
            None => Ok(false),
        }
    }

    async fn tick(&self, adapters: Value) -> Done<()> {
        let how = json!({
            "verbose": false, "adapters": adapters, "loop": self.on, "sync": false,
            "can_dispatch": self.can_dispatch,
        });
        let tick = self.near.other("cron.scheduler:tick");
        tick.call_named::<Value>("", (), how).await.map(drop)
    }

    async fn recover(&self) -> Done<i64> {
        let count: Option<i64> = self.this.call("recover_interrupted", ()).await?;
        Ok(count.unwrap_or(0))
    }

    async fn beat_first(&self) -> Done<()> {
        ask::<Value>(&self.near, "cron.jobs:record_ticker_heartbeat", json!([]))
            .await
            .map(drop)
    }

    /// The clock of one profile.
    async fn run(&self) -> Done<()> {
        let near = &self.near;
        let AnyPath(path) =
            ask(near, "hermes_constants:get_process_hermes_home", json!([])).await?;
        ownership::register(near, &[HermesPath { path }]).await?;
        let recovered = async {
            let count = self.recover().await?;
            if count > 0 {
                tracing::warn!(
                    "Marked {count} interrupted cron execution(s) unknown after restart"
                );
            }
            self.beat_first().await
        };
        if let Err(error) = any(recovered.await) {
            let error = described(&error);
            tracing::error!("Cron startup recovery error: {error}");
            note_error(near, "startup error", &error).await;
        }
        let mut pace = self.pace().await?;
        while !self.is_stopped().await? {
            let checked = async {
                if self.is_held().await? {
                    tracing::debug!("Cron dispatch paused while gateway drains existing work");
                    return dispatch_hold::note(near).await;
                }
                dispatch_hold::end(near).await?;
                self.tick(json!(self.adapters)).await
            };
            let checked = any(checked.await);
            if let Err(error) = &checked {
                let text = error.text();
                if error.is(YIELDED) {
                    tracing::info!("Cron tick yielded: {text}");
                } else {
                    tracing::error!("Cron tick error: {text}");
                }
                note_error(near, "tick error", &described(error)).await;
                pace.failures = count_failure(near, error, pace.failures).await?;
            }
            beat(near, checked.is_ok()).await;
            if checked.is_ok() {
                clear_error(near).await;
                pace.failures = 0;
            }
            self.rest(&mut pace).await?;
        }
        Ok(())
    }
}

/// The clock of all profiles.
struct Multiplex<'a> {
    clock: Clock<'a>,
    homes: Live<'a>,
    gate: Option<Live<'a>>,
    of_profiles: Value,
}

/// The errors of one cycle: of the cycle itself, and of single profiles.
#[derive(Default)]
struct Cycle {
    error: Option<String>,
    of_profiles: Vec<(HermesPath, String)>,
}

impl Multiplex<'_> {
    async fn run(&self) -> Done<()> {
        let near = &self.clock.near;
        let first = profiles(near, &self.homes).await?;
        let homes: Vec<_> = first.iter().map(|profile| profile.home.clone()).collect();
        ownership::register(near, &homes).await?;
        let shown = first.iter().map(|profile| match &profile.name {
            Some(name) => python::quoted(name),
            None => format!(
                "PosixPath({})",
                python::quoted(&profile.home.path.to_string_lossy())
            ),
        });
        let shown = shown.collect::<Vec<_>>().join(", ");
        let Truth(is_function) = ask(near, "builtins:callable", json!([self.homes])).await?;
        let count = first.len();
        let more = if is_function {
            " (re-enumerated every cycle)"
        } else {
            ""
        };
        tracing::info!("Multiplex cron scheduler started for {count} profile(s): [{shown}]{more}");
        for profile in &first {
            self.recover(&profile.home).await?;
        }
        let mut pace = self.clock.pace().await?;
        while !self.clock.is_stopped().await? {
            let mut cycle = Cycle::default();
            let current = match any(self.enumerate().await) {
                Ok(current) => current,
                Err(error) => {
                    let text = error.text();
                    tracing::error!("Cron profile enumeration error: {text}");
                    cycle.error = Some(described(&error));
                    pace.failures = count_failure(near, &error, pace.failures).await?;
                    Vec::new()
                }
            };
            let is_good = match any(self.check(&current, &mut cycle, &mut pace).await) {
                Ok(is_good) => is_good,
                Err(error) => {
                    let text = error.text();
                    tracing::error!("Cron tick error: {text}");
                    cycle.error = Some(described(&error));
                    pace.failures = count_failure(near, &error, pace.failures).await?;
                    false
                }
            };
            for Profile { home, .. } in &current {
                self.mark(home, &cycle).await?;
            }
            if is_good {
                pace.failures = 0;
            }
            self.clock.rest(&mut pace).await?;
        }
        Ok(())
    }

    async fn recover(&self, home: &HermesPath) -> Done<()> {
        let shown = home.path.display();
        let recovered = in_profile(&self.clock.near, home, async {
            let count = self.clock.recover().await?;
            if count > 0 {
                tracing::warn!(
                    "Marked {count} interrupted cron execution(s) for profile at {shown}"
                );
            }
            self.clock.beat_first().await
        });
        if let Err(error) = any(recovered.await) {
            let error = error.text();
            tracing::error!("Cron startup recovery error for profile at {shown}: {error}");
        }
        Ok(())
    }

    /// The profiles of this cycle.
    async fn enumerate(&self) -> Done<Vec<Profile>> {
        let near = &self.clock.near;
        let mut found = Vec::new();
        for profile in profiles(near, &self.homes).await? {
            let is_open = match &self.gate {
                Some(gate) => {
                    gate.call::<Truth>("", (&profile.name, &profile.home))
                        .await?
                        .0
                }
                None => true,
            };
            if is_open {
                found.push(profile);
            }
        }
        let homes: Vec<_> = found.iter().map(|profile| profile.home.clone()).collect();
        ownership::register(near, &homes).await?;
        Ok(found)
    }

    /// Checks all profiles. `true` means that none has an error, and a pause does not count as a good check.
    async fn check(&self, profiles: &[Profile], cycle: &mut Cycle, pace: &mut Pace) -> Done<bool> {
        let near = &self.clock.near;
        if self.clock.is_held().await? {
            tracing::debug!("Cron dispatch paused while gateway drains existing work");
            for profile in profiles {
                in_profile(near, &profile.home, dispatch_hold::note(near)).await?;
            }
            return Ok(false);
        }
        let pass = near.other("cron.scheduler_preflight:primary_routes_pass");
        let error = pass
            .within("", (), async {
                let mut worst: Option<HermesError> = None;
                for profile in profiles {
                    let checked = in_profile(near, &profile.home, async {
                        dispatch_hold::end(near).await?;
                        let adapters = self.adapters_for(profile.name.as_deref()).await?;
                        self.clock.tick(json!(adapters)).await
                    });
                    let Err(error) = any(checked.await) else {
                        continue;
                    };
                    let (home, text) = (profile.home.path.display(), error.text());
                    cycle
                        .of_profiles
                        .push((profile.home.clone(), described(&error)));
                    if error.is(YIELDED) {
                        tracing::info!("Cron tick yielded for profile at {home}: {text}");
                        continue;
                    }
                    tracing::error!("Cron tick error for profile at {home}: {text}");
                    if worst.is_none() || is_full(&error) {
                        worst = Some(error);
                    }
                }
                Ok(worst)
            })
            .await?;
        if let Some(error) = error {
            pace.failures = count_failure(near, &error, pace.failures).await?;
        }
        Ok(cycle.of_profiles.is_empty())
    }

    async fn adapters_for(&self, profile: Option<&str>) -> Done<Option<Live<'_>>> {
        let adapters = self
            .clock
            .near
            .other("cron.scheduler_provider:profile_delivery_adapters");
        adapters
            .make_named("", [profile], self.of_profiles.clone())
            .await
    }

    /// Writes what the user sees with `hermes cron status`.
    async fn mark(&self, home: &HermesPath, cycle: &Cycle) -> Done<()> {
        let near = &self.clock.near;
        let own = cycle
            .of_profiles
            .iter()
            .find(|(of, _)| of == home)
            .map(|(_, error)| error);
        in_profile(near, home, async {
            let error = own.or(cycle.error.as_ref());
            beat(near, error.is_none()).await;
            match error {
                None => clear_error(near).await,
                Some(error) => note_error(near, "tick error", error).await,
            }
            Ok(())
        })
        .await
    }
}

/// `InProcessCronScheduler.start(stop_event, …)`.
async fn start(clock: Clock<'_>, homes: Option<Live<'_>>, given: Value) -> Done<()> {
    let interval = clock.interval;
    tracing::info!("In-process cron scheduler started (interval={interval}s)");
    if let Some(homes) = homes {
        let near = &clock.near;
        let Truth(is_function) = ask(near, "builtins:callable", json!([homes])).await?;
        if is_function || homes.is_true().await? {
            let start = clock
                .this
                .call_named::<Value>("_start_multiplex", [&clock.stop], given);
            return start.await.map(drop);
        }
    }
    clock.run().await
}

/// `resolve_cron_scheduler()`.
async fn resolve<'a>(near: &Live<'a>) -> Done<Option<Live<'a>>> {
    let built_in = near.other(BUILT_IN);
    let settings = ask::<Plain>(near, "hermes_cli.config:load_config", json!([])).await;
    let name = except(settings)?.map_or(Value::Null, |Plain(settings)| {
        settings["cron"]["provider"].clone()
    });
    let name = if python::is_true(&name) {
        python::str_of(&name)
    } else {
        String::new()
    };
    let name = python::strip(&name);
    if matches!(name, "" | "builtin" | "in-process" | "inprocess") {
        return built_in.make("", ()).await;
    }
    let found = async {
        let provider = make(
            near,
            "plugins.cron_providers:load_cron_scheduler",
            json!([name]),
        )
        .await?;
        let Some(provider) = provider else {
            tracing::warn!("cron.provider '{name}' not found; using built-in ticker");
            return Ok(None);
        };
        if !provider.call::<Truth>("is_available", ()).await?.0 {
            tracing::warn!("cron.provider '{name}' not available; using built-in ticker");
            return Ok(None);
        }
        let shown: String = provider.field("name").await?;
        tracing::info!("Using cron scheduler provider: {shown}");
        Ok(Some(provider))
    };
    match except(found.await)? {
        Ok(Some(provider)) => return Ok(Some(provider)),
        Ok(None) => {}
        Err(error) => {
            let error = error.text();
            tracing::warn!(
                "Failed to load cron.provider '{name}' ({error}); using built-in ticker"
            );
        }
    }
    built_in.make("", ()).await
}

/// `cron_registry_profile_count(ticked)`.
async fn count_profiles(near: &Live<'_>, ticked: Vec<Value>) -> Done<usize> {
    let how = json!({
        "multiplex": true, "include_standalone": true, "include_parked": true, "include_run_elsewhere": true,
    });
    let serve = near.other("hermes_cli.profiles:profiles_to_serve");
    let listed: Vec<Value> = match serve.call_named("", (), how).await {
        Err(error) if is_os(&error) => Vec::new(),
        listed => listed?,
    };
    let active: Option<String> = ask(
        near,
        "hermes_cli.profiles:get_active_profile_name",
        json!([]),
    )
    .await?;
    let active = active.filter(|name| !name.is_empty());
    let mut names = vec![json!(active.as_deref().unwrap_or("default"))];
    for entry in ticked.into_iter().chain(listed) {
        let name = entry["$tuple"][0].clone();
        if !names.contains(&name) {
            names.push(name);
        }
    }
    Ok(names.len())
}

/// `profile_delivery_adapters(name, …)`: the chat apps that can carry the output of a job of this profile.
async fn delivery_adapters<'a>(near: &Live<'a>, name: Option<String>) -> Done<Option<Live<'a>>> {
    let adapters = near.given_or_none("adapters");
    let main: Option<String> = match near.given_or_none("default_profile") {
        Some(main) => main.field("").await?,
        None => None,
    };
    let Some(name) = name.filter(|name| Some(name) != main.as_ref()) else {
        return Ok(adapters);
    };
    let own = match near.given_or_none("profile_adapters") {
        Some(of_profiles) => {
            let known = json!({"profile_adapters": of_profiles, "profile_name": name});
            json!(near.callback(OWN, known, &[]).await?)
        }
        None => json!({}),
    };
    let owned = match near.given_or_none("profile_bot_platforms") {
        Some(of_profiles) => {
            let known = json!({"profile_bot_platforms": of_profiles, "profile_name": name});
            near.callback(OWNED, known, &[]).await?
        }
        None => None,
    };
    make(
        near,
        "cron.scheduler_preflight:cron_delivery_adapters",
        json!([own, owned, adapters]),
    )
    .await
}

/// `fire_overdue_jobs(provider, …)`: starts the jobs whose call from the service did not come.
async fn fire_overdue(
    near: &Live<'_>,
    provider: &Live<'_>,
    given: [&Live<'_>; 2],
    now: Option<Live<'_>>,
) -> Done<usize> {
    let logger = near.other("cron.scheduler_provider:logger");
    let is_paused = ask::<Truth>(
        near,
        "agent.estop:check_paused",
        json!(["cron-misfire", logger]),
    );
    if is_paused.await?.0 || provider.is_one_of(&[BUILT_IN]).await? {
        return Ok(0);
    }
    let settings = ask::<Plain>(near, "hermes_cli.config:load_config", json!([])).await;
    let grace = match except(settings)? {
        Ok(Plain(settings)) => {
            let set = settings["cron"]
                .get("misfire_grace_minutes")
                .filter(|set| !set.is_null());
            set.map_or(Some(MISFIRE_GRACE_MINUTES), python::number)
        }
        Err(_) => None,
    };
    let grace = grace.unwrap_or(MISFIRE_GRACE_MINUTES);
    if grace <= 0.0 {
        return Ok(0);
    }
    let now = match now {
        Some(now) => super::clock::when(&now).await?,
        None => super::clock::now(near).await?,
    };
    let mut fired = 0;
    for job in super::due::jobs_of(near, "cron.jobs:load_jobs").await? {
        let planned = get(&job, "next_run_at");
        if !record::is_runnable(&job) || !python::is_true(planned) {
            continue;
        }
        let Some(due) = super::clock::parse_aware(near, planned, now.zone()).await? else {
            continue;
        };
        let overdue = now.since(&due);
        if overdue < grace * 60.0 {
            continue;
        }
        let id = get(&job, "id");
        let id = if python::is_true(id) {
            python::str_of(id)
        } else {
            String::new()
        };
        let name = get(&job, "name");
        let name = if python::is_true(name) {
            python::str_of(name)
        } else {
            "unnamed".to_owned()
        };
        let (planned, minutes) = (python::str_of(planned), overdue / 60.0);
        if record::kind(&job) == "once" && overdue > ONESHOT_GRACE {
            tracing::warn!(
                "Misfire catch-up: one-shot job {id} ({name}) was due {planned} ({minutes:.0} min overdue) — outside \
                 the {ONESHOT_GRACE}s one-shot grace window, not firing."
            );
            continue;
        }
        tracing::warn!(
            "Misfire catch-up: job {id} ({name}) was due {planned} ({minutes:.0} min overdue) and no external fire \
             arrived — firing locally."
        );
        match except(fire(near, provider, &id, given).await)? {
            Ok(true) => fired += 1,
            Ok(false) => {}
            Err(error) => {
                let error = described(&error);
                tracing::warn!("Misfire catch-up failed for job {id}: {error}");
            }
        }
    }
    Ok(fired)
}

async fn fire(near: &Live<'_>, provider: &Live<'_>, id: &str, given: [&Live<'_>; 2]) -> Done<bool> {
    let Some(claimed) = provider.make("claim_fire", [id]).await? else {
        return Ok(false);
    };
    let short: String = id.chars().take(12).collect();
    let how = json!({
        "target": provider.child("fire_claimed").await?, "args": Tuple { items: (claimed,) },
        "kwargs": {"adapters": given[0], "loop": given[1]}, "daemon": true, "name": format!("cron-misfire-{short}"),
    });
    let thread = near.other("cron.scheduler_provider:threading.Thread");
    let thread = thread.part_of_named("", (), how).await?;
    thread.call::<Value>("start", ()).await?;
    Ok(true)
}

/// `disarm_external_schedules(provider, homes)`.
async fn disarm(near: &Live<'_>, provider: &Live<'_>, homes: Vec<Value>) -> Done<()> {
    let mut ids = std::collections::BTreeSet::new();
    for entry in homes {
        let profile = profile_of(entry)?;
        let read = in_profile(
            near,
            &profile.home,
            super::due::jobs_of(near, "cron.jobs:load_jobs"),
        );
        match except(read.await)? {
            Ok(jobs) => {
                let found = jobs
                    .iter()
                    .map(|job| get(job, "id"))
                    .filter(|id| python::is_true(id));
                ids.extend(found.map(python::str_of));
            }
            Err(error) => {
                let (name, error) = (profile.name.unwrap_or_default(), error.text());
                tracing::warn!(
                    "cron: could not read profile {name}'s jobs to disarm them: {error}"
                );
            }
        }
    }
    let mut failed = 0;
    let shown: String = provider.field("name").await?;
    let policy = "tui_gateway.launch_profile_policy";
    let body = near.other(&format!("{policy}:launch_body"));
    let scope = near.other(&format!("{policy}:launch_profile_scope_if_multiplexed"));
    let work = async {
        for id in &ids {
            if let Err(error) = except(provider.call::<Value>("unregister_job", [id]).await)? {
                failed += 1;
                let error = error.text();
                tracing::debug!("cron.provider '{shown}' failed to disarm {id}: {error}");
            }
        }
        Ok(())
    };
    body.within("", (), scope.within("", (), work)).await?;
    let (all, done) = (ids.len(), ids.len() - failed);
    tracing::info!(
        "cron.provider '{shown}': disarmed {done} of {all} job trigger(s); the built-in ticker fires them"
    );
    Ok(())
}

/// `provider.claim_fire(job_id, …)`.
async fn claim_fire(near: &Live<'_>, this: &Live<'_>, id: &str, how: Value) -> Done<Value> {
    let home: Value = ask(near, "hermes_constants:get_hermes_home", json!([])).await?;
    let elsewhere = "hermes_cli.profiles_run_elsewhere:run_elsewhere_for_home";
    if make(near, elsewhere, json!([home])).await?.is_some() {
        return Ok(Value::Null);
    }
    let source = json!({"source": this.child("name").await?});
    let create = near.other("cron.executions:create_execution");
    let Plain(run) = create.call_named("", [id], source).await?;
    let run = run["id"].clone();
    let finish = async |error: String| -> Done<()> {
        let how = json!({"success": false, "error": error});
        let finish = near.other("cron.executions:finish_execution");
        finish.call_named::<Value>("", [&run], how).await.map(drop)
    };
    let claimed = async {
        let claim = near.other("cron.jobs:claim_job_for_fire");
        let Plain(claimed) = claim.call_named("", [id], how).await?;
        if claimed.is_object() {
            let instant = claimed.get("_scheduled_instant").cloned();
            let set = "cron.executions:set_execution_occurrence";
            ask::<Value>(near, set, json!([run, instant])).await?;
        }
        Ok::<_, HermesError>(claimed)
    };
    match claimed.await {
        Err(error) => {
            finish(format!(
                "Fire claim failed before dispatch: {}",
                described(&error)
            ))
            .await?;
            Err(error)
        }
        Ok(Value::Object(mut claimed)) => {
            claimed.insert("execution_id".to_owned(), run);
            Ok(json!(Plain(Value::Object(claimed))))
        }
        Ok(_) => {
            finish("Fire claim was not acquired".to_owned()).await?;
            Ok(Value::Null)
        }
    }
}

macro_rules! near {
    ($call:expr) => {
        Live::name($call, "cron.scheduler_provider:logger")
    };
}

/// The clock from the arguments of a start.
macro_rules! clock {
    ($call:expr, $interval:expr) => {
        Clock {
            near: near!($call),
            this: Live::argument($call, "self"),
            stop: Live::argument($call, "stop_event"),
            adapters: Live::argument($call, "adapters"),
            on: Live::argument($call, "loop"),
            can_dispatch: Live::optional($call, "can_dispatch"),
            interval: $interval,
        }
    };
}

/// A function that gives an entry of a dictionary, as it is at that time.
macro_rules! entry {
    ($name:expr, $of:literal) => {
        inner!($name, |call, profile_name: String| async {
            Live::argument(call, $of).make("get", [profile_name]).await
        })
    };
}

pub static RULES: &[Rule] = &[
    plain!(
        "cron.scheduler_provider:_backoff_wait_seconds",
        &[],
        |call, interval: f64, consecutive_failures: i32| wait_after(interval, consecutive_failures)
    ),
    flow!(
        "cron.scheduler_provider:_note_tick_failure",
        |call, exc: HermesError, consecutive_failures: i32| async {
            count_failure(&near!(call), &exc, consecutive_failures).await
        }
    ),
    flow!(
        "cron.scheduler_provider:_existing_profile_homes",
        |call| async {
            let found = profiles(&near!(call), &Live::argument(call, "profile_homes")).await?;
            let found = found.into_iter().map(|Profile { name, home }| Tuple {
                items: (name, home),
            });
            Ok(found.collect::<Vec<_>>())
        }
    ),
    flow!(
        "cron.scheduler_provider:routed_profile_fire",
        |call, home: Option<Value>| async {
            let near = near!(call);
            let target = match home {
                Some(home) => home,
                None => ask(&near, "hermes_constants:get_hermes_home", json!([])).await?,
            };
            let own: Value = ask(
                &near,
                "hermes_constants:get_routing_process_hermes_home",
                json!([]),
            )
            .await?;
            let key = "hermes_constants:hermes_home_key";
            let target: String = ask(&near, key, json!([target])).await?;
            Ok(target != ask::<String>(&near, key, json!([own])).await?)
        }
    ),
    flow!(
        "cron.scheduler_provider:_profile_cron_scope",
        |call, home: AnyPath| async {
            let near = near!(call);
            let set = near.other("hermes_constants:set_hermes_home_override");
            let token = set.part_of("", [home.0.to_string_lossy()]).await?;
            let store = near.other("cron.jobs:use_cron_store");
            let home = HermesPath { path: home.0 };
            let done = store.within("", [home], async {
                call.give::<serde::de::IgnoredAny>(Value::Null)
                    .await
                    .map(drop)
            });
            let done = done.await;
            ask::<Value>(
                &near,
                "hermes_constants:reset_hermes_home_override",
                json!([token]),
            )
            .await?;
            done
        }
    ),
    flow!(
        "cron.scheduler_provider:CronScheduler.recover_interrupted",
        |call| async {
            ask::<i64>(
                &near!(call),
                "cron.executions:recover_interrupted_executions",
                json!([]),
            )
            .await
        }
    ),
    flow!(
        "cron.scheduler_provider:CronScheduler.fire_due",
        |call, job_id: String, force: Truth, manual: Truth| async {
            let this = Live::argument(call, "self");
            let how = json!({"force": force.0, "manual": manual.0});
            let Some(claimed) = this.make_named("claim_fire", [job_id], how).await? else {
                return Ok(Value::Bool(false));
            };
            let [adapters, on] = ["adapters", "loop"].map(|name| Live::argument(call, name));
            this.call_named(
                "fire_claimed",
                [claimed],
                json!({"adapters": adapters, "loop": on}),
            )
            .await
        }
    ),
    flow!(
        "cron.scheduler_provider:CronScheduler.claim_fire",
        |call, job_id: String, force: Truth, manual: Truth, occurrence: Option<String>| async {
            let mut how = json!({"return_job": true});
            if force.0 {
                how["force"] = true.into();
            }
            if manual.0 {
                how["manual"] = true.into();
            }
            if let Some(occurrence) = occurrence.filter(|occurrence| !occurrence.is_empty()) {
                how["occurrence"] = occurrence.into();
            }
            claim_fire(&near!(call), &Live::argument(call, "self"), &job_id, how).await
        }
    ),
    flow!(
        "cron.scheduler_provider:CronScheduler.fire_claimed",
        |call| async {
            let [job, adapters, on, cancel] = ["claimed_job", "adapters", "loop", "cancel_event"]
                .map(|name| Live::argument(call, name));
            let run = Live::name(call, "cron.scheduler:run_one_job");
            let how = json!({"adapters": adapters, "loop": on, "cancel_event": cancel});
            run.call_named::<Truth>("", [job], how).await?;
            Ok(true)
        }
    ),
    flow!(
        "cron.scheduler_provider:profile_delivery_adapters",
        |call, profile_name: Option<String>| async {
            delivery_adapters(&near!(call), profile_name).await
        }
    ),
    entry!(
        "cron.scheduler_provider:profile_delivery_adapters.<locals>.own",
        "profile_adapters"
    ),
    entry!(
        "cron.scheduler_provider:profile_delivery_adapters.<locals>.owned",
        "profile_bot_platforms"
    ),
    flow!("cron.scheduler_provider:fire_overdue_jobs", |call| async {
        let [provider, adapters, on] =
            ["provider", "adapters", "loop"].map(|name| Live::argument(call, name));
        fire_overdue(
            &near!(call),
            &provider,
            [&adapters, &on],
            Live::optional(call, "now"),
        )
        .await
    }),
    flow!(
        "cron.scheduler_provider:resolve_cron_scheduler",
        |call| async { resolve(&near!(call)).await }
    ),
    flow!(
        "cron.scheduler_provider:scheduler_for_profile_mode",
        |call, multiplex_profiles: Truth| async {
            let provider = Live::argument(call, "provider");
            if !multiplex_profiles.0 || provider.is_one_of(&[BUILT_IN]).await? {
                return Ok(Some(provider));
            }
            provider.other(BUILT_IN).make("", ()).await
        }
    ),
    flow!(
        "cron.scheduler_provider:cron_registry_profile_count",
        |call| async {
            let near = near!(call);
            let ticked = ask(
                &near,
                "builtins:list",
                json!([Live::argument(call, "ticked")]),
            )
            .await?;
            count_profiles(&near, ticked).await
        }
    ),
    flow!(
        "cron.scheduler_provider:effective_cron_scheduler",
        |call| async {
            let near = near!(call);
            let provider = match Live::optional(call, "provider") {
                Some(provider) => provider,
                None => must(
                    make(
                        &near,
                        "cron.scheduler_provider:resolve_cron_scheduler",
                        json!([]),
                    )
                    .await?,
                )?,
            };
            if provider.is_one_of(&[BUILT_IN]).await? {
                return Ok(Some(provider));
            }
            let ticked = ask(
                &near,
                "builtins:list",
                json!([Live::argument(call, "ticked")]),
            )
            .await?;
            if count_profiles(&near, ticked).await? <= 1 {
                return Ok(Some(provider));
            }
            near.other(BUILT_IN).make("", ()).await
        }
    ),
    flow!(
        "cron.scheduler_provider:disarm_external_schedules",
        |call| async {
            let near = near!(call);
            let homes = ask(
                &near,
                "builtins:list",
                json!([Live::argument(call, "homes")]),
            )
            .await?;
            disarm(&near, &Live::argument(call, "provider"), homes).await
        }
    ),
    plain!(
        "cron.scheduler_provider:InProcessCronScheduler.name",
        &[],
        || "builtin"
    ),
    flow!(
        "cron.scheduler_provider:InProcessCronScheduler.start",
        |call, interval: f64| async {
            let names = [
                "profile_homes",
                "adapters",
                "loop",
                "interval",
                "can_dispatch",
                "profile_adapters",
                "default_profile",
                "profile_gate",
                "profile_bot_platforms",
            ];
            let given = names.map(|name| (name.to_owned(), json!(Live::argument(call, name))));
            let given = Value::Object(given.into_iter().collect());
            start(
                clock!(call, interval),
                Live::optional(call, "profile_homes"),
                given,
            )
            .await
        }
    ),
    flow!(
        "cron.scheduler_provider:InProcessCronScheduler._start_multiplex",
        |call, interval: f64| async {
            let names = [
                "adapters",
                "default_profile",
                "profile_adapters",
                "profile_bot_platforms",
            ];
            let given = names.map(|name| (name.to_owned(), json!(Live::argument(call, name))));
            let multiplex = Multiplex {
                clock: clock!(call, interval),
                homes: Live::argument(call, "profile_homes"),
                gate: Live::optional(call, "profile_gate"),
                of_profiles: Value::Object(given.into_iter().collect()),
            };
            multiplex.run().await
        }
    ),
];
