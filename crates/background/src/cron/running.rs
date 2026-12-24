//! The timed jobs that run in this program now: the guard of `cron.scheduler` that starts each job only once.
//!
//! `cron.scheduler` keeps the state, because the end of a run and the stop of the gateway use it too.

use std::collections::{BTreeMap, BTreeSet};

use ferrmes_access::access::ask::{Done, ask, except, must, set_name, things};
use ferrmes_base::{
    files, python,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner, plain},
        values::{AnyPath, HermesPath, Plain, Set, Truth, Tuple},
    },
};
use serde_json::{Value, json};

use super::{
    Job, clock, crontab::Crontab, due, get, health, is_os, output::setting, when::seconds_in,
};

const LEAST_ALLOWANCE_MINUTES: f64 = 30.0;
const RELEASES_KEPT: i64 = 20;

/// The home of a profile and the id of a job.
type Key = Tuple<(String, String)>;
type Keys = BTreeSet<(String, String)>;

const fn key(home: String, id: String) -> Key {
    Tuple { items: (home, id) }
}

/// A name of `cron.scheduler` that keeps a part of the state.
fn state<'a>(near: &Live<'a>, name: &str) -> Live<'a> {
    near.other(&format!("cron.scheduler:{name}"))
}

async fn locked<T>(near: &Live<'_>, work: impl Future<Output = Done<T>>) -> Done<T> {
    state(near, "_running_lock").hold("", work).await
}

/// The keys of a set or of a dictionary.
async fn keys_of(near: &Live<'_>, name: &str) -> Done<Keys> {
    let keys: Vec<Key> = ask(near, "builtins:list", json!([state(near, name)])).await?;
    Ok(keys.into_iter().map(|key| key.items).collect())
}

/// All jobs that run: from the clock, and from a start that somebody asked for.
async fn all_keys(near: &Live<'_>) -> Done<Keys> {
    let mut keys = keys_of(near, "_running_job_ids").await?;
    keys.extend(keys_of(near, "_running_fire_owners").await?);
    Ok(keys)
}

async fn entry<'a>(near: &Live<'a>, name: &str, key: &Key) -> Done<Option<Live<'a>>> {
    state(near, name).make("get", [key]).await
}

async fn number(near: &Live<'_>, name: &str, key: &Key) -> Done<Option<f64>> {
    state(near, name).call("get", [key]).await
}

async fn forget(near: &Live<'_>, name: &str, key: &Key) -> Done<()> {
    let known = state(near, name);
    known.call::<Truth>("pop", (key, false)).await.map(drop)
}

async fn has(near: &Live<'_>, name: &str, key: &Key) -> Done<bool> {
    state(near, name).call("__contains__", [key]).await
}

/// The home of the profile whose jobs run now.
pub async fn home(near: &Live<'_>) -> Done<HermesPath> {
    let AnyPath(path) = ask(near, "cron.scheduler:_get_hermes_home", json!([])).await?;
    Ok(HermesPath { path })
}

async fn home_key(near: &Live<'_>, home: &HermesPath) -> Done<String> {
    ask(near, "hermes_constants:hermes_home_key", json!([home])).await
}

pub async fn local_key(near: &Live<'_>) -> Done<String> {
    let home = home(near).await?;
    home_key(near, &home).await
}

/// `_inflight_key(job_id, home)`.
async fn key_of(near: &Live<'_>, id: &str, other: Option<&HermesPath>) -> Done<Key> {
    let home = match other {
        Some(home) => home_key(near, home).await?,
        None => local_key(near).await?,
    };
    Ok(key(home, id.to_owned()))
}

/// `_remember_inflight_home(home)`.
async fn remember_home(near: &Live<'_>) -> Done<(HermesPath, String)> {
    let home = home(near).await?;
    let name = home_key(near, &home).await?;
    let known = state(near, "_inflight_home_paths");
    known.put("", &name, &home).await?;
    Ok((home, name))
}

async fn time(near: &Live<'_>) -> Done<f64> {
    ask(near, "time:time", json!([])).await
}

fn rounded(seconds: f64) -> f64 {
    format!("{seconds:.1}").parse().unwrap_or(seconds)
}

fn names(keys: impl IntoIterator<Item = (String, String)>) -> Set<String> {
    let names: BTreeSet<_> = keys.into_iter().map(|(_, id)| id).collect();
    Set {
        items: names.into_iter().collect(),
        is_frozen: true,
    }
}

/// `get_running_job_details()`.
async fn details(near: &Live<'_>) -> Done<Vec<Value>> {
    let now = time(near).await?;
    locked(near, async {
        let mut all = Vec::new();
        for (home, id) in all_keys(near).await? {
            let key = key(home, id);
            let since = number(near, "_running_since", &key).await?;
            let worker: Value = state(near, "_running_worker_pids").call("get", [&key]).await?;
            all.push(json!({
                "job_id": key.items.1, "elapsed_s": since.map(|since| rounded(now - since)), "worker_pid": worker,
                "restart_safe": has(near, "_scope_isolated_job_ids", &key).await?,
            }));
        }
        Ok(all)
    })
    .await
}

/// `_wedged_inflight_keys()`: the jobs that run much longer than they should.
async fn wedged(near: &Live<'_>) -> Done<Keys> {
    let now = time(near).await?;
    let (ages, mut allowances) = locked(near, async {
        let mut ages = BTreeMap::new();
        let mut allowances = BTreeMap::new();
        for (home, id) in keys_of(near, "_running_job_ids").await? {
            let key = key(home, id);
            if let Some(since) = number(near, "_running_since", &key).await? {
                if let Some(allowance) = number(near, "_running_allowance_s", &key).await? {
                    allowances.insert(key.items.clone(), allowance);
                }
                ages.insert(key.items, now - since);
            }
        }
        Ok((ages, allowances))
    })
    .await?;
    if ages.is_empty() {
        return Ok(Keys::new());
    }
    let least = least_allowance(near).await? * 60.0;
    let unknown: Vec<_> = ages
        .keys()
        .filter(|key| !allowances.contains_key(*key))
        .cloned()
        .collect();
    if !unknown.is_empty() {
        let jobs = except(all_jobs(near).await)?.unwrap_or_default();
        let local = local_key(near).await?;
        let mut found = Vec::new();
        for (home, id) in unknown {
            let job = jobs
                .iter()
                .find(|job| home == local && get(job, "id") == id.as_str());
            let interval = match job {
                Some(job) => interval_minutes(near, job).await?,
                None => None,
            };
            found.push(((home, id), allowance(least, interval)));
        }
        locked(near, async {
            for ((home, id), allowance) in found {
                let key = key(home, id);
                if has(near, "_running_job_ids", &key).await? {
                    let all = state(near, "_running_allowance_s");
                    all.put("", &key, allowance).await?;
                }
                allowances.insert(key.items, allowance);
            }
            Ok(())
        })
        .await?;
    }
    let is_over = |(key, age): &(&(String, String), &f64)| {
        **age >= allowances.get(*key).copied().unwrap_or(least).max(least)
    };
    let over = ages.iter().filter(is_over);
    Ok(over.map(|(key, _)| key.clone()).collect())
}

fn allowance(least: f64, interval: Option<f64>) -> f64 {
    interval.map_or(least, |minutes| least.max(2.0 * minutes * 60.0))
}

async fn all_jobs(near: &Live<'_>) -> Done<Vec<Job>> {
    due::jobs_of(near, "cron.jobs:load_jobs").await
}

/// `get_restart_wait_cron_counts()`.
async fn restart_counts(near: &Live<'_>) -> Done<Value> {
    let wedged = wedged(near).await?;
    let (running, isolated) = locked(near, async {
        let isolated = keys_of(near, "_scope_isolated_job_ids").await?;
        Ok((all_keys(near).await?, isolated))
    })
    .await?;
    let safe: Keys = running
        .iter()
        .filter(|key| isolated.contains(*key) && !wedged.contains(*key))
        .cloned()
        .collect();
    let stuck = running.intersection(&wedged).count();
    Ok(json!({
        "awaitable": running.len() - stuck - safe.len(), "wedged": stuck, "restart_safe": safe.len(),
    }))
}

/// `is_job_running(job_id, home)`.
async fn is_running(near: &Live<'_>, id: &str, home: Option<&HermesPath>) -> Done<bool> {
    let key = key_of(near, id, home).await?;
    locked(near, async {
        Ok(has(near, "_running_job_ids", &key).await?
            || has(near, "_running_fire_owners", &key).await?)
    })
    .await
}

/// `try_register_running_job(job_id, owner=…, future=…)`.
pub async fn register(
    near: &Live<'_>,
    id: &str,
    owner: Value,
    future: Option<&Live<'_>>,
) -> Done<bool> {
    let (_, home) = remember_home(near).await?;
    let key = key(home, id.to_owned());
    let pending = state(near, "_FUTURE_PENDING");
    let future = future.unwrap_or(&pending);
    let fence = near.other("hermes_cli.backend_retirement:retirement");
    let work = fence.open("work", (), json!({})).await?;
    let is_open = match work.object() {
        Ok(is_open) => is_open.is_true().await,
        Err(_) => Ok(false),
    };
    let done = async {
        if !is_open? {
            return Ok(false);
        }
        locked(near, async {
            if has(near, "_running_job_ids", &key).await? {
                return Ok(false);
            }
            state(near, "_running_job_ids")
                .call::<Value>("add", [&key])
                .await?;
            state(near, "_running_since")
                .put("", &key, time(near).await?)
                .await?;
            state(near, "_running_futures")
                .put("", &key, future)
                .await?;
            state(near, "_running_registration_owners")
                .put("", &key, owner)
                .await?;
            Ok(true)
        })
        .await
    };
    let done = done.await;
    work.leave(done).await
}

/// `release_running_job(job_id, home, owner=…)`.
pub async fn release(
    near: &Live<'_>,
    id: &str,
    home: Option<&HermesPath>,
    owner: Option<&Live<'_>>,
) -> Done<()> {
    let key = key_of(near, id, home).await?;
    locked(near, async {
        if let Some(owner) = owner {
            match entry(near, "_running_registration_owners", &key).await? {
                Some(now) if now.same(owner).await? => {}
                _ => return Ok(()),
            }
        }
        forget_run(near, &key).await?;
        forget(near, "_running_worker_pids", &key).await?;
        state(near, "_scope_isolated_job_ids")
            .call::<Value>("discard", [&key])
            .await
            .map(drop)
    })
    .await
}

/// A run that has the claim of its job, in the table of these runs.
pub struct Owned<'a, 'b> {
    key: Key,
    token: &'b Live<'a>,
}

impl<'a, 'b> Owned<'a, 'b> {
    pub async fn enter(near: &Live<'a>, id: &str, owner: &str, token: &'b Live<'a>) -> Done<Self> {
        let home = home(near).await?;
        let home = HermesPath {
            path: files::resolve(&home.path),
        };
        let key = key_of(near, id, None).await?;
        let owner = (!owner.is_empty()).then_some(owner);
        locked(near, async {
            let runs = state(near, "_running_fire_owners")
                .part_of("setdefault", (&key, json!({})))
                .await?;
            let items = (owner, home);
            runs.put("", token, Tuple { items }).await
        })
        .await?;
        Ok(Self { key, token })
    }

    pub async fn leave(self, near: &Live<'a>) -> Done<()> {
        locked(near, async {
            let Some(runs) = entry(near, "_running_fire_owners", &self.key).await? else {
                return Ok(());
            };
            runs.make("pop", (self.token, Value::Null)).await?;
            if runs.length().await? == 0 {
                forget(near, "_running_fire_owners", &self.key).await?;
            }
            Ok(())
        })
        .await
    }
}

async fn forget_run(near: &Live<'_>, key: &Key) -> Done<()> {
    forget(near, "_running_registration_owners", key).await?;
    state(near, "_running_job_ids")
        .call::<Value>("discard", [key])
        .await?;
    for name in ["_running_since", "_running_allowance_s", "_running_futures"] {
        forget(near, name, key).await?;
    }
    Ok(())
}

/// A job in a program of its own is over. `was_adopted`: the program said that it has the job.
pub async fn forget_worker(near: &Live<'_>, id: &str, was_adopted: bool) -> Done<()> {
    let key = key_of(near, id, None).await?;
    locked(near, async {
        let mut names = vec!["_restart_safe_waiter_job_ids"];
        if was_adopted {
            names.push("_scope_isolated_job_ids");
        }
        for name in names {
            state(near, name).call::<Value>("discard", [&key]).await?;
        }
        Ok(())
    })
    .await
}

/// Keeps the future of a run that `owner` registered.
pub async fn set_future(
    near: &Live<'_>,
    id: &str,
    home: &HermesPath,
    owner: &Live<'_>,
    future: &Live<'_>,
) -> Done<()> {
    let key = key_of(near, id, Some(home)).await?;
    locked(near, async {
        if let Some(now) = entry(near, "_running_registration_owners", &key).await?
            && now.same(owner).await?
        {
            state(near, "_running_futures")
                .put("", &key, future)
                .await?;
        }
        Ok(())
    })
    .await
}

/// `_inflight_min_allowance_minutes()`.
async fn least_allowance(near: &Live<'_>) -> Done<f64> {
    if let Ok(Some(set)) = except(setting(near, "inflight_max_minutes").await)?
        && let Some(minutes) = python::number(&set)
        && minutes > 0.0
    {
        return Ok(minutes);
    }
    let set = clock::setting(near, "HERMES_CRON_INFLIGHT_MAX_MINUTES", "").await?;
    let set = python::strip(&set);
    if set.is_empty() {
        return Ok(LEAST_ALLOWANCE_MINUTES);
    }
    match python::number(&set.into()) {
        Some(minutes) if minutes > 0.0 => return Ok(minutes),
        Some(_) => {}
        None => {
            let set = python::quoted(set);
            tracing::warn!("Invalid HERMES_CRON_INFLIGHT_MAX_MINUTES={set}; using default 30.0");
        }
    }
    Ok(LEAST_ALLOWANCE_MINUTES)
}

/// `_job_interval_minutes(job)`: how often a job runs, or `None` when nobody can say it.
async fn interval_minutes(near: &Live<'_>, job: &Job) -> Done<Option<f64>> {
    let mut schedule = get(job, "schedule").clone();
    if let Value::String(text) = &schedule
        && !python::strip(text).is_empty()
    {
        let parsed = ask::<Plain>(near, "cron.jobs:parse_schedule", json!([text])).await;
        match except(parsed)? {
            Ok(Plain(parsed)) => schedule = parsed,
            Err(_) => return Ok(None),
        }
    }
    match schedule.get("kind").and_then(Value::as_str) {
        Some("interval") => Ok(schedule
            .get("minutes")
            .filter(|minutes| python::is_true(minutes))
            .and_then(python::number)),
        Some("cron") => {
            let expression = schedule.get("expr").filter(|expr| python::is_true(expr));
            let expression = expression.map(python::str_of).unwrap_or_default();
            let gap = ask(
                near,
                "cron.scheduler:_cron_interval_minutes",
                json!([expression]),
            );
            Ok(except(gap.await)?.unwrap_or(None))
        }
        _ => Ok(None),
    }
}

/// `_cron_interval_minutes(expression)`: the time between the next two runs.
fn cron_interval(expression: &str) -> Option<f64> {
    let table = Crontab::read(expression).ok()?;
    let first = table.next_on_clock(chrono::Local::now().naive_local())?;
    let second = table.next_on_clock(first)?;
    let minutes = seconds_in(second - first) / 60.0;
    (minutes > 0.0).then_some(minutes)
}

/// `get_inflight_guard_stats()`.
async fn stats(near: &Live<'_>) -> Done<Value> {
    let now = time(near).await?;
    locked(near, async {
        let running: Vec<_> = keys_of(near, "_running_job_ids")
            .await?
            .into_iter()
            .map(|(_, id)| id)
            .collect();
        let mut ages = serde_json::Map::new();
        for (home, id) in keys_of(near, "_running_since").await? {
            let key = key(home, id);
            let since = number(near, "_running_since", &key).await?;
            let age = since.map(|since| rounded(now - since));
            ages.insert(key.items.1, json!(age));
        }
        let count: i64 = state(near, "_forced_release_count").field("").await?;
        let releases: Vec<Value> = state(near, "_forced_releases").field("").await?;
        let mut running = running;
        running.sort();
        Ok(json!({
            "running": running, "running_ages_seconds": ages, "forced_releases": count,
            "recent_forced_releases": releases,
        }))
    })
    .await
}

/// A claim that nobody will give back.
struct Stale {
    id: String,
    age: f64,
    allowance: f64,
    future: &'static str,
    is_over: bool,
}

/// `sweep_stale_inflight(due_jobs)`.
async fn sweep(near: &Live<'_>, jobs: &[Job]) -> Done<Vec<String>> {
    let least = least_allowance(near).await? * 60.0;
    let now = time(near).await?;
    let latest = latest_runs(near).await?;
    let local = local_key(near).await?;
    let mut intervals = BTreeMap::new();
    for job in jobs {
        if let Value::String(id) = get(job, "id") {
            intervals.insert(id.clone(), interval_minutes(near, job).await?);
        }
    }
    let ended: Vec<String> = {
        let Tuple::<Vec<String>> { items } = near
            .other("cron.executions:_TERMINAL_STATES")
            .field("")
            .await?;
        items
    };
    let pending = state(near, "_FUTURE_PENDING");
    let stale = locked(near, async {
        let mut stale = Vec::new();
        for (home, id) in keys_of(near, "_running_job_ids").await? {
            if home != local {
                continue;
            }
            let key = key(home, id);
            let id = &key.items.1;
            let Some(started) = number(near, "_running_since", &key).await? else {
                state(near, "_running_since").put("", &key, now).await?;
                continue;
            };
            let age = now - started;
            let allowance = allowance(least, intervals.get(id).copied().flatten());
            let future = match entry(near, "_running_futures", &key).await? {
                None => "missing",
                Some(future) if future.same(&pending).await? => "pending",
                Some(future) if future.call::<bool>("done", ()).await? => "finished",
                Some(_) => continue,
            };
            let run = latest.get(id.as_str());
            let has_ended = run
                .and_then(|run| run.get("status"))
                .and_then(Value::as_str);
            let has_ended = has_ended.is_some_and(|status| ended.iter().any(|end| end == status));
            let is_over = !(has_ended && belongs(near, run, started).await?);
            if is_over && age < allowance {
                continue;
            }
            forget_run(near, &key).await?;
            stale.push(Stale {
                id: key.items.1,
                age,
                allowance,
                future,
                is_over,
            });
        }
        if !stale.is_empty() {
            let count: usize = state(near, "_forced_release_count").field("").await?;
            let count = json!(count + stale.len());
            set_name(near, "cron.scheduler:_forced_release_count", &count).await?;
        }
        Ok(stale)
    })
    .await?;
    let empty = Job::new();
    for claim in &stale {
        let job = jobs.iter().find(|job| get(job, "id") == claim.id.as_str());
        record_stale(near, job.unwrap_or(&empty), claim).await?;
    }
    Ok(stale.into_iter().map(|claim| claim.id).collect())
}

/// `_row_belongs_to_claim(row, started)`.
async fn belongs(near: &Live<'_>, run: Option<&Value>, started: f64) -> Done<bool> {
    let Some(claimed) = run
        .and_then(|run| run.get("claimed_at"))
        .filter(|at| python::is_true(at))
    else {
        return Ok(false);
    };
    let zone = clock::now(near).await?;
    let at = clock::parse_aware(near, claimed, zone.zone()).await?;
    Ok(at.is_some_and(|at| at.timestamp() >= started))
}

/// `_latest_executions_for_releasable_claims()`.
async fn latest_runs(near: &Live<'_>) -> Done<Value> {
    let local = local_key(near).await?;
    let pending = state(near, "_FUTURE_PENDING");
    let claims = locked(near, async {
        let mut claims = Vec::new();
        for (home, id) in keys_of(near, "_running_job_ids").await? {
            if home == local {
                let key = key(home, id);
                let future = entry(near, "_running_futures", &key).await?;
                claims.push((key.items.1, future));
            }
        }
        Ok(claims)
    })
    .await?;
    let mut free = Vec::new();
    for (id, future) in claims {
        let is_free = match future {
            None => true,
            Some(future) => future.same(&pending).await? || future.call("done", ()).await?,
        };
        if is_free {
            free.push(id);
        }
    }
    if free.is_empty() {
        return Ok(json!({}));
    }
    let runs = ask::<Plain>(near, "cron.executions:latest_executions", json!([free])).await;
    Ok(except(runs)?.map_or_else(|_| json!({}), |Plain(runs)| runs))
}

/// `_record_stale_release(…)`.
async fn record_stale(near: &Live<'_>, job: &Job, claim: &Stale) -> Done<()> {
    let Stale {
        id,
        age,
        allowance,
        future,
        is_over,
    } = claim;
    let name = match get(job, "name") {
        name if python::is_true(name) => python::str_of(name),
        _ => id.clone(),
    };
    let reason = if *is_over { "age" } else { "ledger-terminal" };
    tracing::warn!(
        "cron.inflight.forced_release event=forced_release reason={reason} job='{name}' id={id} age={age:.0}s \
         allowance={allowance:.0}s future={future} — stale in-flight claim released; the job was skipping every fire \
         with 'already running'"
    );
    let at = clock::now_of(near, "cron.scheduler:_hermes_now")
        .await?
        .iso();
    let entry = json!({
        "job_id": id, "name": name, "age_seconds": rounded(*age), "allowance_seconds": rounded(*allowance), "at": at,
    });
    locked(near, async {
        let releases = state(near, "_forced_releases");
        releases
            .call::<Value>("append", [Plain(entry.clone())])
            .await?;
        let extra = releases.length().await?;
        for _ in 0..i64::try_from(extra).unwrap_or(0) - RELEASES_KEPT {
            releases.call::<Truth>("pop", [0]).await?;
        }
        Ok(())
    })
    .await?;
    let file = home(near)
        .await?
        .path
        .join("cron/inflight_forced_releases.jsonl");
    let line = python::json_dumps(&entry).unwrap_or_default();
    if let Err(error) = due::append(&file, &line) {
        let error = error.text();
        tracing::debug!("Could not append forced-release record: {error}");
    }
    if !is_over {
        return Ok(());
    }
    let repeat = get(job, "repeat");
    if repeat.get("times").is_some_and(|times| !times.is_null()) {
        tracing::warn!(
            "cron.inflight.forced_release.job_untouched job='{name}' id={id} — finite-repeat job released without \
             mark_job_run (repeat budget preserved); row left in place so it re-fires normally"
        );
        return Ok(());
    }
    let error = format!(
        "Stale in-flight claim force-released after {:.1}m (allowance {:.1}m); previous run never released the \
         scheduler in-flight guard",
        age / 60.0,
        allowance / 60.0
    );
    let marked = ask::<Truth>(
        near,
        "cron.scheduler:mark_job_run",
        json!([id, false, error]),
    )
    .await;
    if let Err(error) = except(marked)? {
        let error = error.text();
        tracing::warn!("Could not record forced release for job {id}: {error}");
    }
    Ok(())
}

/// `_sweep_stale_inflight_for_tick(due_jobs)`.
pub async fn sweep_for_tick(near: &Live<'_>, due_jobs: &[Job]) -> Done<()> {
    let local = local_key(near).await?;
    let running: BTreeSet<_> = keys_of(near, "_running_job_ids")
        .await?
        .into_iter()
        .filter(|(home, _)| *home == local)
        .map(|(_, id)| id)
        .collect();
    if running.is_empty() {
        return Ok(());
    }
    let is_due = |id: &String| due_jobs.iter().any(|job| get(job, "id") == id.as_str());
    let jobs = if running.iter().all(is_due) {
        None
    } else {
        except(all_jobs(near).await)?.ok()
    };
    let jobs = jobs.unwrap_or_else(|| due_jobs.to_vec());
    let sweep = near.other("cron.scheduler:sweep_stale_inflight");
    let swept = sweep.call::<Value>("", [due::as_values(jobs)]).await;
    if let Err(error) = except(swept)? {
        let error = error.text();
        tracing::warn!("Stale in-flight sweep failed: {error}");
    }
    Ok(())
}

/// A run that the stop of the gateway ends.
struct Fire<'a> {
    token: Option<Live<'a>>,
    key: Key,
    owner: Option<String>,
    home: HermesPath,
}

/// The runs that somebody asked for and that have an owner, but not those that go on after a restart.
async fn fires<'a>(near: &Live<'a>, waiting: &Keys) -> Done<Vec<Fire<'a>>> {
    let mut fires = Vec::new();
    for (home, id) in keys_of(near, "_running_fire_owners").await? {
        if waiting.contains(&(home.clone(), id.clone())) {
            continue;
        }
        let key = key(home, id);
        let Some(runs) = entry(near, "_running_fire_owners", &key).await? else {
            continue;
        };
        let items = runs.part_of("items", ()).await?;
        for item in things(near, json!(items)).await? {
            let (token, of) = (item.item(0).await?, must(item.item(1).await?)?);
            let AnyPath(path) = of.value(1).await?;
            fires.push(Fire {
                token,
                key: key.clone(),
                owner: of.value(0).await?,
                home: HermesPath { path },
            });
        }
    }
    Ok(fires)
}

/// `mark_running_jobs_interrupted(reason, only_owners=…)`.
async fn interrupt(
    near: &Live<'_>,
    reason: &str,
    only: Option<Vec<Tuple<(String, Option<String>)>>>,
) -> Done<Vec<String>> {
    let fires = locked(near, async {
        let waiting = keys_of(near, "_restart_safe_waiter_job_ids").await?;
        let mut fires = fires(near, &waiting).await?;
        if let Some(only) = &only {
            fires.retain(|fire| {
                only.iter().any(|Tuple { items: (id, owner) }| {
                    *id == fire.key.items.1 && *owner == fire.owner
                })
            });
        } else {
            for (home, id) in keys_of(near, "_running_job_ids").await? {
                let key = key(home, id);
                if waiting.contains(&key.items) || fires.iter().any(|fire| fire.key == key) {
                    continue;
                }
                let paths = state(near, "_inflight_home_paths");
                let path: Option<AnyPath> = paths.call("get", [&key.items.0]).await?;
                let path = path.map_or_else(|| key.items.0.clone().into(), |AnyPath(path)| path);
                fires.push(Fire {
                    token: None,
                    key,
                    owner: None,
                    home: HermesPath { path },
                });
            }
        }
        let interrupted = state(near, "_interrupted_job_ids");
        for fire in &fires {
            match &fire.token {
                Some(token) => interrupted.call::<Value>("add", [token]).await?,
                None => interrupted.call::<Value>("add", [&fire.key]).await?,
            };
        }
        Ok(fires)
    })
    .await?;
    let mut marked = Vec::new();
    for fire in fires {
        let id = fire.key.items.1;
        let Some(owner) = fire.owner.filter(|owner| !owner.is_empty()) else {
            tracing::warn!(
                "Job '{id}' interrupted before its durable fire owner was registered; leaving persisted state \
                 untouched"
            );
            marked.push(id);
            continue;
        };
        let module = near.other("cron.scheduler:use_cron_store");
        let mark = near.other("cron.scheduler:mark_job_run");
        let done = module.within("", [&fire.home], async {
            let how = json!({"expected_fire_owner": owner});
            mark.call_named::<Truth>("", json!([id, false, reason]), how)
                .await
        });
        match except(done.await)? {
            Ok(Truth(true)) => marked.push(id),
            Ok(Truth(false)) => {}
            Err(error) => {
                let error = error.text();
                tracing::warn!("Failed to mark job {id} interrupted: {error}");
            }
        }
    }
    Ok(marked)
}

/// Whether the stop of the gateway ended this run. `takes` removes the mark.
async fn is_interrupted(
    near: &Live<'_>,
    id: &str,
    token: Option<Live<'_>>,
    takes: bool,
) -> Done<bool> {
    let key = key_of(near, id, None).await?;
    let marks = state(near, "_interrupted_job_ids");
    locked(near, async {
        let mut is_hit = false;
        if let Some(token) = &token
            && marks.call("__contains__", [token]).await?
        {
            is_hit = true;
            if takes {
                marks.call::<Value>("discard", [token]).await?;
            }
        }
        if marks.call("__contains__", [&key]).await? {
            is_hit = true;
            if takes {
                marks.call::<Value>("discard", [&key]).await?;
            }
        }
        Ok(is_hit)
    })
    .await
}

/// `_record_external_cron_worker(…)`.
async fn record_worker(near: &Live<'_>, id: &str, pid: &Value, is_isolated: bool) -> Done<()> {
    let key = key_of(near, id, None).await?;
    locked(near, async {
        if let Some(pid) = python::whole_number(pid) {
            state(near, "_running_worker_pids")
                .put("", &key, pid)
                .await?;
        }
        if is_isolated {
            state(near, "_scope_isolated_job_ids")
                .call::<Value>("add", [&key])
                .await?;
        }
        Ok(())
    })
    .await
}

/// `_get_parallel_pool(max_workers)`.
pub async fn pool<'a>(near: &Live<'a>, most: Option<i64>) -> Done<Live<'a>> {
    let (_, home) = remember_home(near).await?;
    let pools = state(near, "_parallel_pools");
    let limits = state(near, "_parallel_pool_max_workers");
    let known = pools.make("get", [&home]).await?;
    if let Some(known) = known {
        if limits.call::<Option<i64>>("get", [&home]).await? == most {
            return Ok(known);
        }
        let how = json!({"wait": false, "cancel_futures": false});
        known.call_named::<Value>("shutdown", (), how).await?;
    }
    let how = json!({"max_workers": most, "thread_name_prefix": "cron-parallel"});
    let new = near
        .other("concurrent.futures:ThreadPoolExecutor")
        .part_of_named("", (), how)
        .await?;
    pools.put("", &home, &new).await?;
    limits.put("", &home, most).await?;
    Ok(new)
}

/// `discard_parallel_pools(homes)`.
pub async fn discard_pools(near: &Live<'_>, homes: &[String]) -> Done<()> {
    for home in homes {
        let pool = state(near, "_parallel_pools")
            .make("pop", json!([home, null]))
            .await?;
        state(near, "_parallel_pool_max_workers")
            .call::<Value>("pop", json!([home, null]))
            .await?;
        if let Some(pool) = pool {
            let how = json!({"wait": false, "cancel_futures": false});
            pool.call_named::<Value>("shutdown", (), how).await?;
        }
    }
    Ok(())
}

/// `_shutdown_parallel_pool()`.
async fn shut_down(near: &Live<'_>) -> Done<()> {
    let pools = state(near, "_parallel_pools");
    let all = pools.part_of("values", ()).await?;
    for pool in things(near, json!(all)).await? {
        let how = json!({"wait": true, "cancel_futures": false});
        pool.call_named::<Value>("shutdown", (), how).await?;
    }
    pools.call::<Value>("clear", ()).await?;
    state(near, "_parallel_pool_max_workers")
        .call::<Value>("clear", ())
        .await
        .map(drop)
}

/// `_resolve_max_parallel_workers()`.
pub async fn most_workers(near: &Live<'_>) -> Done<Option<i64>> {
    let set = clock::setting(near, "HERMES_CRON_MAX_PARALLEL", "").await?;
    let set = python::strip(&set);
    if !set.is_empty() {
        match python::integer(set) {
            Some(count) => return Ok((count != 0).then_some(count)),
            None => {
                tracing::warn!("Invalid HERMES_CRON_MAX_PARALLEL value; defaulting to unbounded")
            }
        }
    }
    let set = except(setting(near, "max_parallel_jobs").await)?
        .ok()
        .flatten()
        .unwrap_or(Value::Null);
    let count = match &set {
        Value::String(text) => python::integer(text),
        set => python::whole_number(set),
    };
    Ok(count.filter(|count| *count != 0))
}

/// Starts a job on the pool, or says in the log why not: `_submit_with_guard(job, pool, process_job)`.
pub async fn submit<'a>(
    near: &Live<'a>,
    job: &Job,
    pool: &Live<'a>,
    process: &Live<'a>,
) -> Done<Option<Live<'a>>> {
    let id = python::str_of(get(job, "id"));
    let label = python::str_of(job.get("name").unwrap_or(get(job, "id")));
    if is_shutting_down(near, None).await? {
        tracing::warn!("Job '{label}' not dispatched — interpreter is shutting down");
        clear_claim(near, job, &id, &label).await?;
        return Ok(None);
    }
    let owner = near.other("builtins:object").part_of("", ()).await?;
    let register = near.other("cron.scheduler:try_register_running_job");
    let Truth(is_new) = register
        .call_named("", [&id], json!({"owner": owner}))
        .await?;
    if !is_new {
        tracing::info!("Job '{label}' already running — skipping");
        return Ok(None);
    }
    let home = home(near).await?;
    let mut run = Value::Null;
    let prepared = prepare(near, job, &id, &mut run).await;
    let dispatched = match except(prepared)? {
        Ok(dispatched) => dispatched,
        Err(error) => {
            release(near, &id, Some(&home), Some(&owner)).await?;
            clear_claim(near, job, &id, &label).await?;
            let text = error.text();
            let what = if run.is_null() {
                "execution creation"
            } else {
                let reason = format!(
                    "Dispatch preparation failed: {}: {text}",
                    error.class_name()
                );
                let settle = json!([run, id, reason]);
                ask::<Value>(near, "cron.scheduler:settle_unstarted_execution", settle).await?;
                "dispatch preparation"
            };
            tracing::error!("Job '{label}' not dispatched: {what} failed: {text}");
            return Ok(None);
        }
    };
    let context = near
        .other("contextvars:copy_context")
        .part_of("", ())
        .await?;
    let known = json!({
        "process_job": process, "j": Plain(Value::Object(dispatched)), "ctx": context, "home": home,
        "registration_owner": owner,
    });
    let work = must(near.callback(RUN_AND_RELEASE, known, &[]).await?)?;
    let future = match except(pool.part_of("submit", [work]).await)? {
        Ok(future) => future,
        Err(error) => {
            release(near, &id, Some(&home), Some(&owner)).await?;
            clear_claim(near, job, &id, &label).await?;
            let text = error.text();
            let how =
                json!({"success": false, "error": format!("Executor dispatch failed: {text}")});
            let finish = near.other("cron.scheduler:finish_execution");
            finish.call_named::<Value>("", [run], how).await?;
            if error.is("builtins:RuntimeError") && is_shutting_down(near, Some(&error)).await? {
                tracing::warn!("Job '{label}' not dispatched — interpreter is shutting down");
            } else {
                tracing::error!("Job '{label}' not dispatched: {text}");
            }
            return Ok(None);
        }
    };
    set_future(near, &id, &home, &owner, &future).await?;
    Ok(Some(future))
}

const RUN_AND_RELEASE: &str = "cron.scheduler:_submit_with_guard.<locals>._run_and_release";

/// Writes the run into the list of the runs, and gives the job with its id.
async fn prepare(near: &Live<'_>, job: &Job, id: &str, run: &mut Value) -> Done<Job> {
    let how = json!({"source": "builtin", "scheduled_instant": get(job, "_scheduled_instant")});
    let create = near.other("cron.scheduler:create_execution");
    let Plain(made) = create.call_named("", [id], how).await?;
    run.clone_from(&made["id"]);
    let mut dispatched = job.clone();
    dispatched.insert("execution_id".to_owned(), run.clone());
    let noted = Plain(Value::Object(dispatched.clone()));
    let note = near.other("cron.scheduler:note_cron_execution");
    note.call::<Value>("", [noted]).await?;
    Ok(dispatched)
}

async fn is_shutting_down(near: &Live<'_>, error: Option<&HermesError>) -> Done<bool> {
    let ask = near.other("cron.scheduler:_interpreter_shutting_down");
    let Truth(is_down) = match error {
        Some(error) => ask.call("", [error]).await?,
        None => ask.call("", ()).await?,
    };
    Ok(is_down)
}

/// A job that runs once and did not start must not wait until its claim is too old.
async fn clear_claim(near: &Live<'_>, job: &Job, id: &str, label: &str) -> Done<()> {
    if get(job, "schedule").get("kind").and_then(Value::as_str) != Some("once") {
        return Ok(());
    }
    let cleared = ask::<Truth>(near, "cron.scheduler:clear_run_claim", json!([id])).await;
    if let Err(error) = except(cleared)? {
        let error = error.text();
        tracing::warn!(
            "Could not clear run_claim for job '{label}' after dispatch failure: {error} (claim will expire at TTL)"
        );
    }
    Ok(())
}

/// `_process_due_job(job, adapters, loop, verbose)`.
async fn process(near: &Live<'_>, job: &Job, given: [&Live<'_>; 3]) -> Done<bool> {
    let id = python::str_of(get(job, "id"));
    let run = get(job, "execution_id");
    let claim = near.other("cron.scheduler:claim_job_for_fire");
    let claimed = claim
        .call_named::<Plain>("", [&id], json!({"return_job": true}))
        .await;
    let claimed = match claimed {
        Ok(Plain(claimed)) => claimed,
        Err(error) if is_os(&error) => {
            let name = get(job, "name");
            let name = if python::is_true(name) {
                python::str_of(name)
            } else {
                id.clone()
            };
            let what = format!("skipped job '{name}'");
            health::note_unwritable(
                near,
                &error,
                &what,
                "claim",
                std::slice::from_ref(job),
                None,
            )
            .await?;
            let why = format!("Cron store unwritable; not started: {}", error.text());
            ask::<Value>(
                near,
                "cron.scheduler:settle_unstarted_execution",
                json!([run, id, why]),
            )
            .await?;
            return Ok(false);
        }
        Err(error) => {
            let why = format!(
                "Fire claim failed: {}: {}",
                error.class_name(),
                error.text()
            );
            ask::<Value>(
                near,
                "cron.scheduler:settle_unstarted_execution",
                json!([run, id, why]),
            )
            .await?;
            return Err(error);
        }
    };
    if !python::is_true(&claimed) {
        let how = json!({"success": false, "error": "Fire claim lost; execution was not started."});
        near.other("cron.scheduler:finish_execution")
            .call_named::<Value>("", [run], how)
            .await?;
        return Ok(true);
    }
    let mut claimed = match claimed {
        Value::Object(claimed) => claimed,
        _ => job.clone(),
    };
    claimed.insert("execution_id".to_owned(), run.clone());
    let instant = get(job, "_scheduled_instant").clone();
    claimed.insert("_scheduled_instant".to_owned(), instant);
    let [adapters, on, verbose] = given;
    let how = json!({"adapters": adapters, "loop": on, "verbose": verbose});
    let start = near.other("cron.scheduler:run_one_job");
    let Truth(is_done) = start
        .call_named("", [Plain(Value::Object(claimed))], how)
        .await?;
    Ok(is_done)
}

/// `_worktree` and MCP: the programs of tools that lost their agent.
pub async fn sweep_mcp(near: &Live<'_>) -> Done<()> {
    let swept = ask::<Value>(
        near,
        "tools.mcp.runtime:_kill_orphaned_mcp_children",
        json!([]),
    );
    if let Err(error) = except(swept.await)? {
        let error = error.text();
        tracing::debug!("Post-tick MCP orphan cleanup failed: {error}");
    }
    Ok(())
}

fn to_job(Plain(job): Plain) -> Job {
    match job {
        Value::Object(job) => job,
        _ => Job::new(),
    }
}

/// A job of a list, or nothing for something else.
pub fn to_jobs(jobs: Option<Vec<Plain>>) -> Vec<Job> {
    let jobs = jobs.unwrap_or_default().into_iter();
    jobs.filter_map(|Plain(job)| match job {
        Value::Object(job) => Some(job),
        _ => None,
    })
    .collect()
}

fn home_of(home: Option<AnyPath>) -> Option<HermesPath> {
    home.map(|AnyPath(path)| HermesPath { path })
}

macro_rules! near {
    ($call:expr) => {
        Live::name($call, "cron.scheduler:_running_lock")
    };
}

pub static RULES: &[Rule] = &[
    flow!("cron.scheduler:get_running_job_ids", |call| async {
        let near = near!(call);
        let keys = locked(&near, async { all_keys(&near).await }).await?;
        Ok(names(keys))
    }),
    flow!("cron.scheduler:get_running_job_details", |call| async {
        details(&near!(call)).await
    }),
    flow!("cron.scheduler:get_wedged_job_ids", |call| async {
        Ok(names(wedged(&near!(call)).await?))
    }),
    flow!("cron.scheduler:_wedged_inflight_keys", |call| async {
        let items = wedged(&near!(call))
            .await?
            .into_iter()
            .map(|items| Tuple { items })
            .collect();
        Ok(Set::<Key> {
            items,
            is_frozen: true,
        })
    }),
    flow!(
        "cron.scheduler:get_restart_wait_cron_counts",
        |call| async { restart_counts(&near!(call)).await }
    ),
    flow!(
        "cron.scheduler:is_job_running",
        |call, job_id: String, home: Option<AnyPath>| async {
            is_running(&near!(call), &job_id, home_of(home).as_ref()).await
        }
    ),
    flow!(
        "cron.scheduler:_note_restart_safe_waiter",
        |call, job_id: String, restart_safe: Truth| async {
            let near = near!(call);
            if restart_safe.0 {
                let key = key_of(&near, &job_id, None).await?;
                let add = async {
                    state(&near, "_restart_safe_waiter_job_ids")
                        .call::<Value>("add", [key])
                        .await
                };
                locked(&near, add).await?;
            }
            Ok(())
        }
    ),
    flow!(
        "cron.scheduler:_record_external_cron_worker",
        |call, job_id: String, pid: Value, scope_isolated: Truth, executes_in_worker: Truth| async {
            record_worker(
                &near!(call),
                &job_id,
                &pid,
                scope_isolated.0 && executes_in_worker.0,
            )
            .await
        }
    ),
    flow!(
        "cron.scheduler:try_register_running_job",
        |call, job_id: String| async {
            let near = near!(call);
            let owner = Live::optional(call, "owner");
            let future = Live::optional(call, "future");
            register(&near, &job_id, json!(owner), future.as_ref()).await
        }
    ),
    flow!("cron.scheduler:release_running_job", |call,
                                                 job_id: String,
                                                 home: Option<
        AnyPath,
    >| async {
        let owner = Live::optional(call, "owner");
        release(
            &near!(call),
            &job_id,
            home_of(home).as_ref(),
            owner.as_ref(),
        )
        .await
    }),
    flow!(
        "cron.scheduler:_inflight_min_allowance_minutes",
        |call| async { least_allowance(&near!(call)).await }
    ),
    flow!(
        "cron.scheduler:_job_interval_minutes",
        |call, job: Plain| async { interval_minutes(&near!(call), &to_job(job)).await }
    ),
    plain!(
        "cron.scheduler:_cron_interval_minutes",
        &[],
        |call, expr: String| cron_interval(&expr)
    ),
    flow!("cron.scheduler:get_inflight_guard_stats", |call| async {
        stats(&near!(call)).await
    }),
    flow!("cron.scheduler:sweep_stale_inflight", |call,
                                                  due_jobs: Option<
        Vec<Plain>,
    >| async {
        sweep(&near!(call), &to_jobs(due_jobs)).await
    }),
    flow!(
        "cron.scheduler:_sweep_stale_inflight_for_tick",
        |call, due_jobs: Vec<Plain>| async {
            sweep_for_tick(&near!(call), &to_jobs(Some(due_jobs))).await
        }
    ),
    flow!(
        "cron.scheduler:mark_running_jobs_interrupted",
        |call, reason: String, only_owners: Option<Set<Tuple<(String, Option<String>)>>>| async {
            interrupt(&near!(call), &reason, only_owners.map(|only| only.items)).await
        }
    ),
    flow!(
        "cron.scheduler:_is_interrupted",
        |call, job_id: String| async {
            is_interrupted(&near!(call), &job_id, Live::optional(call, "token"), false).await
        }
    ),
    flow!(
        "cron.scheduler:_consume_interrupted_flag",
        |call, job_id: String| async {
            is_interrupted(&near!(call), &job_id, Live::optional(call, "token"), true).await
        }
    ),
    flow!(
        "cron.scheduler:_get_parallel_pool",
        |call, max_workers: Option<i64>| async { pool(&near!(call), max_workers).await }
    ),
    flow!("cron.scheduler:discard_parallel_pools", |call| async {
        let near = near!(call);
        let homes: Vec<String> = ask(
            &near,
            "builtins:list",
            json!([Live::argument(call, "home_keys")]),
        )
        .await?;
        discard_pools(&near, &homes).await
    }),
    flow!("cron.scheduler:_shutdown_parallel_pool", |call| async {
        shut_down(&near!(call)).await
    }),
    flow!(
        "cron.scheduler:_resolve_max_parallel_workers",
        |call| async { most_workers(&near!(call)).await }
    ),
    flow!("cron.scheduler:_sweep_mcp_orphans", |call| async {
        sweep_mcp(&near!(call)).await
    }),
    flow!(
        "cron.scheduler:_process_due_job",
        |call, job: Plain| async {
            let given = ["adapters", "loop", "verbose"].map(|name| Live::argument(call, name));
            process(&near!(call), &to_job(job), given.each_ref()).await
        }
    ),
    flow!(
        "cron.scheduler:_submit_with_guard",
        |call, job: Plain| async {
            let [pool, process] = ["pool", "process_job"].map(|name| Live::argument(call, name));
            submit(&near!(call), &to_job(job), &pool, &process).await
        }
    ),
    inner!(
        "cron.scheduler:_submit_with_guard.<locals>._run_and_release",
        |call, home: AnyPath| async {
            let near = near!(call);
            let job = Live::argument(call, "j");
            let id: String = job.call("__getitem__", ["id"]).await?;
            let run = Live::argument(call, "ctx");
            let done = run
                .part_of("run", (Live::argument(call, "process_job"), &job))
                .await;
            let owner = Live::argument(call, "registration_owner");
            release(&near, &id, home_of(Some(home)).as_ref(), Some(&owner)).await?;
            done
        }
    ),
];
