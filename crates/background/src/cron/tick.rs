//! The check of each minute: which timed jobs are due, and their start.

use std::path::Path;

use ferrmes_access::access::ask::{Done, ask, except, make, must};
use ferrmes_base::rules::{
    HermesError, Rule,
    live::Live,
    macros::{flow, inner},
    values::{AnyPath, HermesPath, Plain, Truth, Tuple},
};
use rustix::io::Errno;
use serde_json::{Value, json};

use super::{Job, due, get, health, is_os, log_to, record, running, store::Paths};

const YIELD_LOG_SECONDS: f64 = 3600.0;
const REAP_SECONDS: f64 = 300.0;
/// `hermes update` can leave this program with old code.
const YIELDED: &str = "cron.scheduler:CronTickYielded";

const LOG: &str = "cron.scheduler";

async fn monotonic(near: &Live<'_>) -> Done<f64> {
    ask(near, "time:monotonic", json!([])).await
}

/// Calls a function of `cron.scheduler` that gives nothing.
async fn run(near: &Live<'_>, name: &str) -> Done<()> {
    let name = format!("cron.scheduler:{name}");
    ask::<Truth>(near, &name, json!([])).await.map(drop)
}

/// `_log_tick_yield_once(reason)`.
async fn tell_yield(near: &Live<'_>, reason: &str) -> Done<()> {
    const NAME: &str = "cron.scheduler_tick:_last_yield_log";
    let now = monotonic(near).await?;
    let last: Value = near.other(NAME).field("").await?;
    let last_at = last["at"].as_f64().unwrap_or(0.0);
    if last["reason"] != reason || now - last_at >= YIELD_LOG_SECONDS {
        let text = format!(
            "Cron tick yielded: this process is running stale code ({reason}) and a fresher gateway owns the runtime \
             lock — jobs will fire from that process. Restart this one to reclaim its ticks."
        );
        log_to(near, LOG, "error", &text).await?;
    }
    let names = near.other("cron.scheduler_tick:__dict__");
    let value = json!({"reason": reason, "at": now});
    names.put("", "_last_yield_log", value).await
}

/// `tick(…)`.
async fn tick(near: &Live<'_>, given: Value) -> Done<Value> {
    let home: Value = ask(near, "hermes_constants:get_hermes_home", json!([])).await?;
    let elsewhere = "hermes_cli.profiles_run_elsewhere:run_elsewhere_for_home";
    if make(near, elsewhere, json!([home])).await?.is_some() {
        return Ok(json!(0));
    }
    let fence = near.other("hermes_cli.backend_retirement:retirement");
    let work = fence.open("work", (), json!({})).await?;
    let done = async {
        let is_open = work.object()?.is_true().await?;
        if !is_open {
            return Ok(json!(0));
        }
        let admitted = near.other("cron.scheduler_tick:_tick_admitted");
        admitted.call_named("", (), given).await
    };
    let done = done.await;
    work.leave(done).await
}

/// `_acquire_tick_lock_or_degrade(scheduler)`.
async fn lock_or_degrade<'a>(near: &Live<'a>) -> Done<Option<Live<'a>>> {
    let Tuple {
        items: (folder, file),
    }: Tuple<(AnyPath, AnyPath)> = ask(near, "cron.scheduler:_get_lock_paths", json!([])).await?;
    let (folder, file) = (HermesPath { path: folder.0 }, HermesPath { path: file.0 });
    ask::<Value>(near, "cron.scheduler:_ensure_cron_dir", json!([folder])).await?;
    let lock = make(near, "cron.scheduler:_acquire_tick_lock", json!([file])).await;
    match lock {
        Err(error) if health::is_unwritable(&error) => {
            health::note_unwritable(
                near,
                &error,
                "tick lock unavailable",
                "lock",
                &[],
                Some(&folder.path),
            )
            .await?;
            run(near, "_sweep_mcp_orphans").await?;
            Ok(None)
        }
        lock => lock,
    }
}

/// `_advance_or_drop_recurring(scheduler, jobs)`.
async fn advance(near: &Live<'_>, mut jobs: Vec<Job>) -> Done<Vec<Job>> {
    let ids: Vec<_> = jobs.iter().map(|job| get(job, "id")).collect();
    let advanced = ask::<Value>(near, "cron.scheduler:advance_next_runs", json!([ids])).await;
    let error = match advanced {
        Ok(_) => return Ok(jobs),
        Err(error) if is_os(&error) => error,
        Err(error) => return Err(error),
    };
    let skipped: Vec<_> = jobs
        .extract_if(.., |job| record::is_recurring(job))
        .collect();
    let what = format!("skipped {} recurring job(s)", skipped.len());
    health::note_unwritable(near, &error, &what, "advance", &skipped, None).await?;
    Ok(jobs)
}

/// `_pre_dispatch_housekeeping(scheduler, headless)`.
async fn prepare(near: &Live<'_>, is_headless: bool) -> Done<()> {
    let reconcile = near.other("cron.scheduler_authority:reconcile_pending");
    let how = if is_headless {
        json!({"allow_connect": false})
    } else {
        json!({})
    };
    reconcile.call_named::<Value>("", (), how).await?;
    let drained = ask::<Value>(near, "cron.bot_chat_legacy:drain_legacy_pending", json!([])).await;
    if let Err(error) = except(drained)? {
        let text = format!("Legacy Bot Chat pending drain failed: {}", error.text());
        log_to(near, LOG, "warning", &text).await?;
    }
    run(near, "_maybe_reap_dead_owners").await
}

/// What the caller of a tick gives.
struct How<'a> {
    adapters: Live<'a>,
    on: Live<'a>,
    can_dispatch: Option<Live<'a>>,
    is_verbose: bool,
    is_sync: bool,
    is_headless: bool,
}

/// `_tick_admitted(…)`: the number of the jobs that started.
async fn tick_admitted(near: &Live<'_>, how: &How<'_>) -> Done<i64> {
    let skew: Option<Tuple<(String, String)>> = ask(
        near,
        "cron.scheduler:_should_yield_tick_to_fresh_gateway",
        json!([]),
    )
    .await?;
    if let Some(Tuple {
        items: (boot, disk),
    }) = skew
    {
        tell_yield(near, &format!("boot={boot} disk={disk}")).await?;
        return Err(yielded(&boot, &disk));
    }
    let Some(lock) = lock_or_degrade(near).await? else {
        return Ok(0);
    };
    let done = tick_locked(near, how).await;
    let released = ask::<Value>(near, "cron.scheduler:_release_tick_lock", json!([lock])).await;
    let done = done?;
    released?;
    Ok(done)
}

fn yielded(boot: &str, disk: &str) -> HermesError {
    let text = format!(
        "Cron tick yielded to a fresh gateway process (stale code: booted on {boot}, disk is at {disk})"
    );
    HermesError::new(YIELDED, text)
        .with("boot_rev", boot)
        .with("disk_rev", disk)
}

async fn tick_locked(near: &Live<'_>, how: &How<'_>) -> Done<i64> {
    let logger = near.other("cron.scheduler:logger");
    if ask::<Truth>(near, "agent.estop:check_paused", json!(["cron", logger]))
        .await?
        .0
    {
        return Ok(0);
    }
    if let Some(can_dispatch) = &how.can_dispatch
        && !can_dispatch.call::<Truth>("", ()).await?.0
    {
        let text = "Cron dispatch paused while gateway drains existing work";
        log_to(near, LOG, "debug", text).await?;
        return Ok(0);
    }
    prepare(near, how.is_headless).await?;
    if let Err(error) = except(run(near, "_maybe_run_worktree_maintenance").await)? {
        let text = format!("Worktree maintenance dispatch failed: {}", error.text());
        log_to(near, LOG, "debug", &text).await?;
    }
    let mut jobs = due::jobs_of(near, "cron.scheduler:get_due_jobs").await?;
    let sweep = near.other("cron.scheduler:_sweep_stale_inflight_for_tick");
    sweep
        .call::<Value>("", [due::as_values(jobs.clone())])
        .await?;
    if how.is_headless {
        let refuse = near.other("cron.scheduler_gateway_gate:refuse_agent_jobs_without_gateway");
        let left: Vec<Plain> = refuse.call("", [due::as_values(jobs)]).await?;
        jobs = running::to_jobs(Some(left));
    }
    let clock = async || -> Done<String> {
        let now = super::clock::now_of(near, "cron.scheduler:_hermes_now").await?;
        Ok(now.clock().format("%H:%M:%S").to_string())
    };
    if jobs.is_empty() {
        if how.is_verbose {
            let text = format!("{} - No jobs due", clock().await?);
            log_to(near, LOG, "info", &text).await?;
        }
        health::recheck_idle(near).await?;
        run(near, "_sweep_mcp_orphans").await?;
        return Ok(0);
    }
    let folder = Paths::now(near).await?.folder;
    if health::blocks(near, &folder, &jobs).await? {
        run(near, "_sweep_mcp_orphans").await?;
        return Ok(0);
    }
    if how.is_verbose {
        let text = format!("{} - {} job(s) due", clock().await?, jobs.len());
        log_to(near, LOG, "info", &text).await?;
    }
    let jobs = advance(near, jobs).await?;
    if jobs.is_empty() {
        run(near, "_sweep_mcp_orphans").await?;
        return Ok(0);
    }
    start(near, how, jobs).await
}

/// Starts the jobs on the pool, and waits for their end when the caller wants it.
async fn start(near: &Live<'_>, how: &How<'_>, jobs: Vec<Job>) -> Done<i64> {
    let most: Option<i64> = ask(
        near,
        "cron.scheduler:_resolve_max_parallel_workers",
        json!([]),
    )
    .await?;
    if how.is_verbose {
        let count = jobs.len();
        let most = most.map_or_else(|| "unbounded".to_owned(), |most| most.to_string());
        let text = format!("Running {count} job(s) in parallel (max_workers={most})");
        log_to(near, LOG, "info", &text).await?;
    }
    let known = json!({"adapters": how.adapters, "loop": how.on, "verbose": how.is_verbose});
    let process = must(near.callback(PROCESS_JOB, known, &["job"]).await?)?;
    let pool = must(make(near, "cron.scheduler:_get_parallel_pool", json!([most])).await?)?;
    let submit = near.other("cron.scheduler:_submit_with_guard");
    let mut futures = Vec::new();
    for job in jobs {
        let job = Plain(Value::Object(job));
        futures.extend(submit.make("", (job, &pool, &process)).await?);
    }
    if !how.is_sync {
        let count = i64::try_from(futures.len()).unwrap_or(i64::MAX);
        let sweep = near.other("cron.scheduler:_sweep_mcp_orphans_when_all_done");
        sweep.call::<Value>("", [&futures]).await?;
        return Ok(count);
    }
    let mut count = 0;
    for future in &futures {
        match except(future.call::<Truth>("result", ()).await)? {
            Ok(Truth(is_done)) => count += i64::from(is_done),
            Err(error) => {
                let text = format!("Cron job future failed: {}", error.text());
                log_to(near, LOG, "error", &text).await?;
            }
        }
    }
    run(near, "_sweep_mcp_orphans").await?;
    Ok(count)
}

const PROCESS_JOB: &str = "cron.scheduler_tick:_tick_admitted.<locals>._process_job";
const ON_DONE: &str = "cron.scheduler:_sweep_mcp_orphans_when_all_done.<locals>._on_done";

/// `_should_yield_tick_to_fresh_gateway()`.
async fn should_yield(near: &Live<'_>) -> Done<Value> {
    let skew: Value = ask(near, "cron.scheduler:_detect_gateway_code_skew", json!([])).await?;
    if skew.is_null() {
        return Ok(Value::Null);
    }
    let disk: Value = ask(near, "cron.scheduler:_current_gateway_code_sha", json!([])).await?;
    if disk.is_null() {
        return Ok(Value::Null);
    }
    let judged = async {
        let home = running::home(near).await?;
        let owns = "cron.scheduler_ownership:owns_cron_tick_for";
        if ask::<Truth>(near, owns, json!([home])).await?.0 {
            return Ok(false);
        }
        let live = "cron.scheduler_ownership:live_gateway_ticking";
        let owner: Option<Plain> = ask(near, live, json!([home])).await?;
        let Some(Plain(owner)) = owner else {
            return Ok(false);
        };
        Ok(owner.get("code_sha") == Some(&disk))
    };
    let is_other = except(judged.await)?.unwrap_or(false);
    Ok(if is_other { skew } else { Value::Null })
}

/// `_acquire_tick_lock(path)`: `None` when another program checks now.
async fn acquire<'a>(near: &Live<'a>, path: &Path) -> Done<Option<Live<'a>>> {
    let shown = HermesPath {
        path: path.to_owned(),
    };
    let opened = near
        .other("builtins:open")
        .part_of_named("", (shown, "w"), json!({"encoding": "utf-8"}))
        .await;
    let error = match opened {
        Ok(file) => {
            let exclusive = "cron.scheduler:fcntl.LOCK_EX";
            let at_once = "cron.scheduler:fcntl.LOCK_NB";
            let how = near.other(exclusive).field::<i64>("").await?
                | near.other(at_once).field::<i64>("").await?;
            let locked = near
                .other("cron.scheduler:fcntl.flock")
                .call::<Value>("", (&file, how))
                .await;
            match locked {
                Ok(_) => return Ok(Some(file)),
                Err(error) => {
                    let closed = file.call::<Value>("close", ()).await;
                    except(closed)?.ok();
                    if [Errno::WOULDBLOCK, Errno::ACCESS]
                        .iter()
                        .any(|busy| is_number(&error, *busy))
                    {
                        tracing::info!("Tick skipped — another instance holds the lock");
                        return Ok(None);
                    }
                    error
                }
            }
        }
        Err(error) => error,
    };
    if !is_os(&error) {
        return Err(error);
    }
    let text = error.text();
    if is_full(&error) {
        tracing::error!(
            "Cron tick could not acquire tick lock: {text} — scheduler will attempt fd reclamation and retry with \
             backoff"
        );
    } else if !health::is_unwritable(&error) {
        tracing::error!("Cron tick could not acquire tick lock: {text}");
    }
    Err(error)
}

fn is_number(error: &HermesError, number: Errno) -> bool {
    let known = error.field("errno").as_i64();
    known == Some(number.raw_os_error().into())
}

/// `_is_fd_exhaustion(error)`: the program has too many open files.
pub fn is_full(error: &HermesError) -> bool {
    let text = error.text().to_lowercase();
    is_number(error, Errno::MFILE)
        || is_number(error, Errno::NFILE)
        || text.contains("too many open files")
        || text.contains("emfile")
}

/// `_release_tick_lock(file)`.
async fn release(near: &Live<'_>, file: &Live<'_>) -> Done<()> {
    let free: i64 = near.other("cron.scheduler:fcntl.LOCK_UN").field("").await?;
    let freed = near
        .other("cron.scheduler:fcntl.flock")
        .call::<Value>("", (file, free))
        .await;
    match freed {
        Err(error) if !is_os(&error) => return Err(error),
        _ => {}
    }
    file.call::<Value>("close", ()).await.map(drop)
}

/// `_maybe_reap_dead_owners()`.
async fn reap(near: &Live<'_>) -> Done<()> {
    let home = running::local_key(near).await?;
    let now = monotonic(near).await?;
    let last_times = near.other("cron.scheduler:_last_dead_owner_reap_at");
    let last: Option<f64> = last_times.call("get", [&home]).await?;
    if last.is_some_and(|last| now - last < REAP_SECONDS) {
        return Ok(());
    }
    last_times.put("", &home, now).await?;
    let recovered = ask::<i64>(
        near,
        "cron.executions:recover_interrupted_executions",
        json!([]),
    );
    match except(recovered.await)? {
        Ok(0) => {}
        Ok(count) => tracing::warn!(
            "Reclaimed {count} cron execution(s) whose owner process died before reaching a terminal state (marked \
             unknown)"
        ),
        Err(error) => {
            let error = error.text();
            tracing::debug!("Dead-owner execution reclaim failed: {error}");
        }
    }
    Ok(())
}

/// `_sweep_mcp_orphans_when_all_done(futures)`.
async fn sweep_when_done(near: &Live<'_>, futures: &Live<'_>) -> Done<()> {
    let count = futures.length().await?;
    if count == 0 {
        return run(near, "_sweep_mcp_orphans").await;
    }
    let left = near.other("builtins:list").part_of("", [[count]]).await?;
    let known = json!({"_remaining": left});
    let on_done = must(near.callback(ON_DONE, known, &["_f"]).await?)?;
    for index in 0..count {
        let future = must(futures.item(index).await?)?;
        future
            .call::<Value>("add_done_callback", [&on_done])
            .await?;
    }
    Ok(())
}

/// The end of one job that the clock started.
async fn on_done(near: &Live<'_>, left: &Live<'_>, future: &Live<'_>) -> Done<()> {
    let count: i64 = left.value(0).await?;
    left.put("", 0, count - 1).await?;
    if let Ok(Some(error)) = except(future.call::<Option<HermesError>>("exception", ()).await)? {
        let error = error.text();
        tracing::error!("Cron job future failed in async mode: {error}");
    }
    if count <= 1 {
        run(near, "_sweep_mcp_orphans").await?;
    }
    Ok(())
}

macro_rules! near {
    ($call:expr) => {
        Live::name($call, "cron.scheduler:logger")
    };
}

pub static RULES: &[Rule] = &[
    flow!("cron.scheduler_tick:tick", |call| async {
        let names = [
            "verbose",
            "adapters",
            "loop",
            "sync",
            "can_dispatch",
            "headless",
        ];
        let given = names.map(|name| (name.to_owned(), json!(Live::argument(call, name))));
        tick(&near!(call), Value::Object(given.into_iter().collect())).await
    }),
    flow!(
        "cron.scheduler_tick:_tick_admitted",
        |call, verbose: Truth, sync: Truth, headless: Truth| async {
            let how = How {
                adapters: Live::argument(call, "adapters"),
                on: Live::argument(call, "loop"),
                can_dispatch: Live::optional(call, "can_dispatch"),
                is_verbose: verbose.0,
                is_sync: sync.0,
                is_headless: headless.0,
            };
            tick_admitted(&near!(call), &how).await
        }
    ),
    inner!(
        "cron.scheduler_tick:_tick_admitted.<locals>._process_job",
        |call| async {
            let process = Live::name(call, "cron.scheduler:_process_due_job");
            let given =
                ["job", "adapters", "loop", "verbose"].map(|name| Live::argument(call, name));
            process.make("", given).await
        }
    ),
    flow!(
        "cron.scheduler_tick:_log_tick_yield_once",
        |call, reason: String| async { tell_yield(&near!(call), &reason).await }
    ),
    flow!(
        "cron.scheduler_tick:_acquire_tick_lock_or_degrade",
        |call| async { lock_or_degrade(&near!(call)).await }
    ),
    flow!(
        "cron.scheduler_tick:_advance_or_drop_recurring",
        |call, due_jobs: Vec<Plain>| async {
            let jobs = running::to_jobs(Some(due_jobs));
            Ok(due::as_values(advance(&near!(call), jobs).await?))
        }
    ),
    flow!(
        "cron.scheduler_tick:_pre_dispatch_housekeeping",
        |call, headless: Truth| async { prepare(&near!(call), headless.0).await }
    ),
    flow!("cron.scheduler:_detect_gateway_code_skew", |call| async {
        let skew = ask::<Value>(
            &near!(call),
            "gateway.code_skew:detect_code_skew",
            json!([]),
        )
        .await;
        Ok(except(skew)?.unwrap_or(Value::Null))
    }),
    flow!("cron.scheduler:_current_gateway_code_sha", |call| async {
        let code = ask::<Value>(
            &near!(call),
            "gateway.code_skew:current_code_sha",
            json!([]),
        )
        .await;
        Ok(except(code)?.unwrap_or(Value::Null))
    }),
    flow!(
        "cron.scheduler:_should_yield_tick_to_fresh_gateway",
        |call| async { should_yield(&near!(call)).await }
    ),
    flow!("cron.scheduler:_get_hermes_home", |call| async {
        let near = near!(call);
        let chosen: Option<Value> = near.other("cron.scheduler:_hermes_home").field("").await?;
        match chosen {
            Some(home) => Ok(home),
            None => ask(&near, "cron.scheduler:get_hermes_home", json!([])).await,
        }
    }),
    flow!("cron.scheduler:_get_lock_paths", |call| async {
        let folder = running::home(&near!(call)).await?.path.join("cron");
        let file = folder.join(".tick.lock");
        Ok(Tuple {
            items: (HermesPath { path: folder }, HermesPath { path: file }),
        })
    }),
    flow!(
        "cron.scheduler:_acquire_tick_lock",
        |call, lock_file: AnyPath| async { acquire(&near!(call), &lock_file.0).await }
    ),
    flow!("cron.scheduler:_release_tick_lock", |call| async {
        release(&near!(call), &Live::argument(call, "lock_fd")).await
    }),
    flow!(
        "cron.scheduler:_is_fd_exhaustion",
        |call, exc: HermesError| async { Ok(is_full(&exc)) }
    ),
    flow!("cron.scheduler:_reclaim_fds_best_effort", |call| async {
        let near = near!(call);
        let limit = "hermes_cli.resource_limits:apply_nofile_soft_limit";
        super::quiet(ask::<Value>(&near, limit, json!([null])).await)
    }),
    flow!("cron.scheduler:_maybe_reap_dead_owners", |call| async {
        reap(&near!(call)).await
    }),
    flow!(
        "cron.scheduler:_sweep_mcp_orphans_when_all_done",
        |call| async { sweep_when_done(&near!(call), &Live::argument(call, "futures")).await }
    ),
    inner!(
        "cron.scheduler:_sweep_mcp_orphans_when_all_done.<locals>._on_done",
        |call| async {
            on_done(
                &near!(call),
                &Live::argument(call, "_remaining"),
                &Live::argument(call, "_f"),
            )
            .await
        }
    ),
];
