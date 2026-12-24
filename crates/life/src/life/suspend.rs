//! A gateway that sleeps when nobody needs it. It is `gateway/scale_to_zero.py` of Hermes.
//!
//! This is for a gateway on a rented machine: the machine stops, and a message through the relay starts it again. Each
//! check that fails counts as work, because a machine that sleeps in the middle of an answer loses it.

use std::{
    collections::HashMap,
    fs::{self, OpenOptions},
    io,
    path::PathBuf,
    time::{Duration, SystemTime},
};

use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::UnixStream,
    time::timeout,
};

use super::{
    homes::{AnyPath, as_path},
    objects::{is_on, module, things},
};
use crate::{
    access::settings::{as_float, float},
    commands::step::{Step, except, is_a, log_error},
    python::{is_true, strip},
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::{answer, flow, plain},
        values::{HermesPath, Items, Object, Truth, Tuple, to_text},
    },
    time::changed_at,
};

const MODULE: &str = "gateway.scale_to_zero";
const NOW: &str = "gateway.scale_to_zero:time.time";
const PROCESS_HOME: &str = "hermes_constants:get_process_hermes_home";
const BEAT_FILE: &str = "state/dashboard_clients.heartbeat";
const SWITCH: &str = "HERMES_SCALE_TO_ZERO";
/// The names of this machine at Fly, a company that rents machines.
const APP: &str = "FLY_APP_NAME";
const MACHINE: &str = "FLY_MACHINE_ID";
const SOCKET: &str = ":FLY_API_SOCKET";
/// The address that stops the machine when the machine itself cannot.
const SLEEP_URL: &str = "GATEWAY_RELAY_SLEEP_URL";
const BAD_URL: &str = "_malformed_sleep_url_logged";
const BAD_STORES: &str = "gateway.scale_to_zero:_unopenable_store_warned";
const WARN: &str = "gateway.scale_to_zero:_warn_unopenable_once";
const DURABLE: &str = "gateway.scale_to_zero:has_durable_work";
const REFUSED: &str = "gateway.scale_to_zero:REFUSED";
const BAD_SETTINGS: &str = "hermes_cli.config_backend:ConfigBackendUnavailable";

/// The seconds before the next try, and those after the first, second, third and each later refusal.
const RETRY: f64 = 60.0;
const AFTER_REFUSAL: [f64; 4] = [60.0, 120.0, 240.0, 300.0];
const JITTER: f64 = 0.1;

pub(super) const RULES: &[Rule] = &[
    // The other side said no. It counts as false, as an answer that nobody can use.
    plain!("gateway.scale_to_zero:_Refused.__bool__", &[], || false),
    plain!("gateway.scale_to_zero:_Refused.__repr__", &[], || "REFUSED"),
    flow!(
        "gateway.scale_to_zero:_env_str",
        |call, key: String| async { Variables::of(call).get(&key).await }
    ),
    flow!(
        "gateway.scale_to_zero:scale_to_zero_enabled",
        |call| async {
            let switch = Variables::of(call).get(SWITCH).await?.to_lowercase();
            Ok::<_, HermesError>(["1", "true", "yes", "on"].contains(&switch.as_str()))
        }
    ),
    plain!(
        "gateway.scale_to_zero:parse_idle_timeout_seconds",
        &[],
        |call, cfg_value: Value, default_minutes: f64| {
            let seconds = as_float(&cfg_value).unwrap_or_default() * 60.0;
            if seconds > 0.0 && seconds.is_finite() {
                seconds
            } else {
                default_minutes * 60.0
            }
        }
    ),
    plain!(
        "gateway.scale_to_zero:messaging_is_relay_only_or_absent",
        &[],
        |call, platforms: Items<Value>| {
            let names = platforms.0.iter().map(name);
            let names = names.collect::<Option<Vec<_>>>()?;
            names.iter().all(|name| name == "relay")
        }
    ),
    plain!(
        "gateway.scale_to_zero:should_arm",
        &[],
        |call, enabled: Truth, relay_only_or_absent: Truth, wake_url: Truth| {
            enabled.0 && relay_only_or_absent.0 && wake_url.0
        }
    ),
    plain!(
        "gateway.scale_to_zero:is_idle",
        &[],
        |call,
         active_work_count: f64,
         seconds_since_last_inbound: Value,
         idle_timeout_seconds: Value,
         has_live_background_work: Truth| {
            active_work_count <= 0.0
                && !has_live_background_work.0
                && as_float(&seconds_since_last_inbound)? >= as_float(&idle_timeout_seconds)?
        }
    ),
    flow!(
        "gateway.scale_to_zero:_delegation_owner_may_be_live",
        |call, pid: Value, started: Value| async {
            can_live(
                &Live::name(call, "gateway.status:_pid_exists"),
                &pid,
                &started,
            )
            .await
        }
    ),
    flow!(
        "gateway.scale_to_zero:profile_has_durable_work",
        |call, home: HermesPath, now: Value| async {
            has_work(&Live::name(call, WARN), home, &now).await
        }
    ),
    flow!(WARN, |call, home: HermesPath, detail: String| async {
        let warned = Live::name(call, BAD_STORES);
        let home = home.path.display().to_string();
        if !warned.call("__contains__", [&home]).await? {
            warned.call::<Value>("add", [&home]).await?;
            tracing::warn!(
                "scale-to-zero: the config of profile {home} keeps its store from opening ({detail}). The gateway \
                 stays awake until it opens."
            );
        }
        Ok::<_, HermesError>(())
    }),
    flow!(DURABLE, |call| async {
        // The machine sleeps with all its programs, also those of a profile that this gateway does not serve.
        let serve = Live::name(call, "hermes_cli.profiles:profiles_to_serve");
        let all = json!({"include_standalone": true, "include_parked": true});
        let profiles = serve.part_of_named("", [true], all).await?;
        let mut homes: Vec<HermesPath> = Vec::new();
        for profile in things(&profiles).await? {
            homes.push(profile.value(1).await?);
        }
        homes.push(serve.function(PROCESS_HOME, ()).await?);
        let now: f64 = serve.function(NOW, ()).await?;
        for (index, home) in homes.iter().enumerate() {
            if homes[..index].contains(home) {
                continue;
            }
            let has_work: Value = serve
                .other("gateway.scale_to_zero:profile_has_durable_work")
                .call_named("", [home], json!({"now": now}))
                .await?;
            if is_true(&has_work) {
                return Ok(true);
            }
        }
        Ok::<_, HermesError>(false)
    }),
    flow!("gateway.scale_to_zero:gateway_is_idle", |call| async {
        is_idle(&Live::argument(call, "runner")).await
    }),
    flow!(
        "gateway.scale_to_zero:dashboard_client_heartbeat_path",
        |call, hermes_home: Option<AnyPath>| async {
            let home = if let Some(AnyPath(home)) = hermes_home {
                home
            } else {
                let home = Live::name(call, PROCESS_HOME);
                home.call::<HermesPath>("", ()).await?.path
            };
            Ok::<_, HermesError>(as_path(home.join(BEAT_FILE)))
        }
    ),
    flow!(
        "gateway.scale_to_zero:touch_dashboard_client_heartbeat",
        |call, path: Option<AnyPath>| async {
            let near = Live::name(call, NOW);
            let done = async {
                let path = beat_file(&near, path).await?;
                touch(&path).map_err(|error| HermesError::os(&error))
            };
            if let Err(error) = except(done.await)? {
                let text = "scale-to-zero: dashboard heartbeat touch failed";
                log_error(&near, MODULE, "debug", text, &error).await?;
                return Ok(false);
            }
            Ok::<_, HermesError>(true)
        }
    )
    .alone(),
    flow!(
        "gateway.scale_to_zero:dashboard_client_last_seen",
        |call, path: Option<AnyPath>, now: Option<f64>| async {
            let near = Live::name(call, NOW);
            let now = match now {
                Some(now) => now,
                None => near.call("", ()).await?,
            };
            let path = beat_file(&near, path).await?;
            Ok::<_, HermesError>(match fs::metadata(path) {
                Ok(file) => Some(changed_at(&file).min(now)),
                Err(error) if error.kind() == io::ErrorKind::NotFound => None,
                Err(_) => Some(now),
            })
        }
    )
    .alone(),
    flow!(
        "gateway.scale_to_zero:self_suspend_available",
        &[SOCKET],
        |call| async { can_sleep(call).await }
    )
    .alone(),
    flow!("gateway.scale_to_zero:brokered_sleep_url", |call| async {
        let url = Variables::of(call).get(SLEEP_URL).await?;
        if url.is_empty() {
            return Ok(None);
        }
        if is_secure(&url) {
            return Ok(Some(url));
        }
        // The gateway asks at each look, and one line in the log is enough.
        let module = module(&Live::name(call, "sys:modules"), MODULE).await?;
        if !is_on(&module, BAD_URL).await? {
            module.set(BAD_URL, true).await?;
            tracing::warn!(
                "scale-to-zero: ignoring malformed {SLEEP_URL} (want an absolute https URL)"
            );
        }
        Ok::<_, HermesError>(None)
    }),
    flow!(
        "gateway.scale_to_zero:suspend_available",
        |call, environ: Value| async {
            let near = Live::name(call, "gateway.scale_to_zero:self_suspend_available");
            if is_true(&near.call("", [&environ]).await?) {
                return Ok(true);
            }
            let url: Option<String> = near
                .function("gateway.scale_to_zero:brokered_sleep_url", [environ])
                .await?;
            Ok::<_, HermesError>(url.is_some())
        }
    ),
    plain!(
        "gateway.scale_to_zero:suspend_answer",
        &[],
        |call, status: i64| reply(status)
    ),
    flow!(
        "gateway.scale_to_zero:next_suspend_wait",
        |call, refusals: i64, answer: Value| async {
            let items = if answer.is_object() {
                let refusals = refusals + 1;
                let index = usize::try_from(refusals - 1).unwrap_or_default();
                let wait = AFTER_REFUSAL.get(index).copied();
                let wait = wait.unwrap_or(AFTER_REFUSAL[AFTER_REFUSAL.len() - 1]);
                // The gateway looks at fixed times. A wait that can only be longer would always end at the next one.
                let random = Live::name(call, "gateway.scale_to_zero:random.uniform");
                let wait: f64 = random
                    .call("", (wait * (1.0 - JITTER), wait * (1.0 + JITTER)))
                    .await?;
                (refusals, wait)
            } else if is_true(&answer) {
                (0, 0.0)
            } else {
                (refusals, RETRY)
            };
            Ok::<_, HermesError>(Tuple { items })
        }
    ),
    flow!(
        "gateway.scale_to_zero:request_brokered_suspend",
        |call, url: String, timeout: Value| async {
            ask_for_sleep(&Live::argument(call, "opener"), &url, &timeout).await
        }
    ),
    Rule::flow("gateway.scale_to_zero:suspend_self", &[], |call| {
        Box::pin(async move { answer(sleep(&call).await) })
    })
    .alone(),
];

/// The variables of the environment, or the ones that the caller gives.
struct Variables<'a> {
    call: &'a Call,
    given: Option<HashMap<String, Value>>,
}

impl<'a> Variables<'a> {
    fn of(call: &'a Call) -> Self {
        let given = ["environ", "env"]
            .iter()
            .find_map(|name| call.get::<Option<_>>(name).flatten());
        Self { call, given }
    }

    /// The text of a variable without the spaces around it.
    async fn get(&self, name: &str) -> Step<String> {
        let value = if let Some(given) = &self.given {
            given.get(name).and_then(to_text)
        } else {
            let environment = Live::name(self.call, "gateway.scale_to_zero:os.environ.get");
            environment.call::<Option<String>>("", [name]).await?
        };
        Ok(strip(&value.unwrap_or_default()).to_owned())
    }
}

/// The name of an app in small letters. `None` is an object that only Python can read.
fn name(app: &Value) -> Option<String> {
    let app = app
        .get("v")
        .filter(|_| app.get("$enum").is_some())
        .unwrap_or(app);
    Some(strip(&to_text(app)?).to_lowercase())
}

fn is_secure(url: &str) -> bool {
    let Some((scheme, rest)) = url.split_once("://") else {
        return false;
    };
    scheme.eq_ignore_ascii_case("https") && !rest.is_empty() && !rest.starts_with(['/', '?', '#'])
}

/// What an answer of HTTP means: the machine will sleep, a refusal, or no clear answer.
fn reply(status: i64) -> Value {
    match status {
        200..300 => true.into(),
        408 | 429 | 503 => false.into(),
        300..500 => json!(Object::name(REFUSED)),
        _ => false.into(),
    }
}

async fn beat_file(near: &Live<'_>, path: Option<AnyPath>) -> Step<PathBuf> {
    if let Some(AnyPath(path)) = path {
        return Ok(path);
    }
    let path = "gateway.scale_to_zero:dashboard_client_heartbeat_path";
    Ok(near.function::<HermesPath>(path, ()).await?.path)
}

fn touch(path: &std::path::Path) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let file = OpenOptions::new().append(true).create(true).open(path)?;
    file.set_modified(SystemTime::now())
}

/// Whether the owner of a helper can still run. A record without a number of a program counts as alive.
async fn can_live(near: &Live<'_>, pid: &Value, started: &Value) -> Step<bool> {
    if !is_true(pid) {
        return Ok(true);
    }
    let pid: i64 = near.function("builtins:int", [pid]).await?;
    if !is_true(&near.function("gateway.status:_pid_exists", [pid]).await?) {
        return Ok(false);
    }
    let now: Value = near
        .function("gateway.status:get_process_start_time", [pid])
        .await?;
    if started.is_null() || now.is_null() {
        return Ok(true);
    }
    let agree = "gateway.status:start_time_fingerprints_match";
    let agree: Value = near.function(agree, (started, now)).await?;
    Ok(is_true(&agree))
}

/// Whether the store of a profile has an open answer or a helper that works. Another program can own them.
async fn has_work(near: &Live<'_>, home: HermesPath, now: &Value) -> Step<bool> {
    let path = home.path.join("state.db");
    match path.metadata() {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => {
            let error = HermesError::os(&error);
            return Err(error.with("filename", path.display().to_string()));
        }
        Ok(_) => {}
    }
    match has_work_in(near, &home, path, now).await {
        Err(error) if is_a(near, &error, &[BAD_SETTINGS]).await? => {
            let detail = format!("its config cannot be read: {}", error.text());
            near.call::<Value>("", (&home, detail)).await?;
            // The first error would end the gateway.
            let home = home.path.display();
            let text = format!("config backend cannot serve profile {home}");
            Err(HermesError::new("builtins:RuntimeError", text).because(&error))
        }
        done => done,
    }
}

async fn has_work_in(near: &Live<'_>, home: &HermesPath, path: PathBuf, now: &Value) -> Step<bool> {
    let open = near.other("persistence_assembly:open_persistence_reader");
    let how = json!({"patience_s": 0.05, "record_init_error": false});
    let scope = open.open("", [as_path(path)], how).await?;
    let work = async {
        let store = scope.object()?;
        if let Err(error) = store.call::<Value>("ready", ()).await {
            if is_a(near, &error, &["builtins:ValueError"]).await? {
                let error = error.text();
                let detail = format!("{error}; check persistence.provider in its config.yaml");
                near.call::<Value>("", (home, detail)).await?;
            }
            return Err(error);
        }
        let home = home.path.display().to_string();
        near.other(BAD_STORES)
            .call::<Value>("discard", [home])
            .await?;
        let store = store.part("coordination").await?;
        let holders = store
            .make_named("list_unexpired_turn_lease_holders", (), json!({"now": now}))
            .await?;
        if let Some(holders) = holders {
            for holder in things(&holders).await? {
                let is_dead = "process_identity:holder_process_is_dead";
                if !is_true(&near.function(is_dead, [holder]).await?) {
                    return Ok(true);
                }
            }
        }
        let owners = store.make("list_active_delegation_owners", ()).await?;
        let Some(owners) = owners else {
            return Ok(false);
        };
        for owner in things(&owners).await? {
            let can_live = "gateway.scale_to_zero:_delegation_owner_may_be_live";
            let about: (Value, Value) =
                (owner.field("pid").await?, owner.field("started_at").await?);
            if is_true(&near.function(can_live, about).await?) {
                return Ok(true);
            }
        }
        Ok(false)
    };
    let done = work.await;
    scope.leave(done).await
}

/// The result of a look at the work, or `busy` when the look fails.
async fn look<T>(
    runner: &Live<'_>,
    what: &str,
    busy: T,
    work: impl Future<Output = Step<T>>,
) -> Step<T> {
    match except(work.await)? {
        Ok(found) => Ok(found),
        Err(error) => {
            let text = format!("scale-to-zero: {what} unreadable. Staying awake");
            log_error(runner, MODULE, "debug", &text, &error).await?;
            Ok(busy)
        }
    }
}

async fn is_idle(runner: &Live<'_>) -> Step<bool> {
    let jobs = runner.call::<i64>("_running_cron_job_count", ());
    let jobs = look(runner, "cron work count", 1, jobs).await?;
    let requests = runner.call::<i64>("_api_server_hook", ["active_agent_work_count"]);
    let requests = look(runner, "api work count", 1, requests).await?;
    let answers = runner.function::<i64>("gateway.run_runtime:managed_turn_count", [runner]);
    let answers = look(runner, "session runtime work count", 1, answers).await?;
    let relay = async {
        let relay = runner.make("_relay_adapter_for_dormancy", ()).await?;
        let tasks = match relay {
            Some(relay) => relay.child("_background_tasks").await?,
            None => None,
        };
        if let Some(tasks) = tasks {
            for task in things(&tasks).await? {
                if !task.call::<bool>("done", ()).await? {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    };
    let relay = look(runner, "relay work", true, relay).await?;
    let durable = async {
        let durable: Value = runner.function(DURABLE, ()).await?;
        Ok(is_true(&durable))
    };
    let durable = look(runner, "cross-process work", true, durable).await?;
    let mut last: f64 = runner.field("_last_inbound_at").await?;
    let now: f64 = runner.function(NOW, ()).await?;
    let seen = "gateway.scale_to_zero:dashboard_client_last_seen";
    let seen = runner.function::<Option<f64>>(seen, ());
    // Somebody with the dashboard open is there, also without a message.
    if let Some(seen) = look(runner, "dashboard heartbeat", Some(now), seen).await? {
        last = last.max(seen);
    }
    let count = runner.call::<i64>("_running_agent_count", ()).await? + answers + jobs + requests;
    let now: f64 = runner.function(NOW, ()).await?;
    let limit: Value = runner
        .call("_scale_to_zero_idle_timeout_seconds", ())
        .await?;
    let is_busy = relay
        || durable
        || runner
            .call("_scale_to_zero_has_live_background_work", ())
            .await?;
    let about = json!({
        "active_work_count": count, "seconds_since_last_inbound": float(now - last), "idle_timeout_seconds": limit,
        "has_live_background_work": is_busy,
    });
    runner
        .other("gateway.scale_to_zero:is_idle")
        .call_named("", (), about)
        .await
}

/// Whether the machine can stop itself.
async fn can_sleep(call: &Call) -> Step<bool> {
    let variables = Variables::of(call);
    if variables.get(APP).await?.is_empty() || variables.get(MACHINE).await?.is_empty() {
        return Ok(false);
    }
    let socket: Option<PathBuf> = call.need(SOCKET);
    Ok(socket.is_some_and(|socket| socket.exists()))
}

/// Asks the owner of the machine to stop it.
async fn ask_for_sleep(opener: &Live<'_>, url: &str, timeout: &Value) -> Step<Value> {
    let request = opener
        .other("urllib.request:Request")
        .part_of_named(
            "",
            [url],
            json!({"data": crate::rules::values::Bytes(Vec::new()), "method": "POST"}),
        )
        .await;
    let ask = async {
        let given = opener.child("").await?;
        let open = given.unwrap_or_else(|| opener.other("urllib.request:urlopen"));
        let scope = open
            .open("", [request?], json!({"timeout": timeout}))
            .await?;
        let status = async {
            let status: Option<Value> = scope.object()?.known_field("status").await?;
            Ok(status.as_ref().and_then(Value::as_i64).unwrap_or_default())
        };
        let status = status.await;
        scope.leave(status).await
    };
    let status = match ask.await {
        Ok(status) => status,
        Err(error) if is_a(opener, &error, &["urllib.error:HTTPError"]).await? => {
            let code = error.field("code").as_i64().unwrap_or_default();
            let why = to_text(error.field("reason")).unwrap_or_default();
            tracing::warn!("scale-to-zero: brokered suspend rejected: {code} {why}");
            return Ok(reply(code));
        }
        Err(error) => {
            if !is_a(opener, &error, &["builtins:OSError", "builtins:ValueError"]).await? {
                return Err(error);
            }
            let error = error.text();
            tracing::warn!("scale-to-zero: brokered suspend request failed: {error}");
            return Ok(false.into());
        }
    };
    let reply = reply(status);
    if reply == true {
        tracing::info!("scale-to-zero: machine suspend accepted by NAS ({status})");
    } else {
        tracing::warn!("scale-to-zero: brokered suspend returned {status}");
    }
    Ok(reply)
}

/// Asks the machine to stop itself, through its own socket.
async fn sleep(call: &Call) -> Step<Value> {
    let variables = Variables::of(call);
    let (app, machine) = (variables.get(APP).await?, variables.get(MACHINE).await?);
    if app.is_empty() || machine.is_empty() {
        tracing::warn!("scale-to-zero: suspend_self called without Fly machine identity");
        return Ok(false.into());
    }
    let socket: PathBuf = call.get("socket_path").unwrap_or_default();
    let limit: Option<Value> = call.get("timeout");
    let limit = limit.as_ref().and_then(as_float).unwrap_or(10.0);
    let limit = Duration::try_from_secs_f64(limit).unwrap_or(Duration::MAX);
    let request = format!(
        "POST /v1/apps/{app}/machines/{machine}/suspend HTTP/1.1\r\nHost: flaps\r\nContent-Length: 0\r\nConnection: \
         close\r\n\r\n"
    );
    let answer = match timeout(limit, exchange(&socket, &request)).await {
        Ok(Ok(answer)) => answer,
        Ok(Err(error)) => {
            let error = HermesError::os(&error).text();
            tracing::warn!("scale-to-zero: flaps suspend request failed: {error}");
            return Ok(false.into());
        }
        Err(_) => {
            tracing::warn!("scale-to-zero: flaps suspend request failed: timed out");
            return Ok(false.into());
        }
    };
    let text = String::from_utf8_lossy(&answer);
    let line = text.split("\r\n").next().unwrap_or_default();
    let status = line.split_whitespace().nth(1);
    let status = status.and_then(|status| status.parse().ok());
    let reply = reply(status.unwrap_or_default());
    if reply == true {
        tracing::info!("scale-to-zero: machine suspend accepted by flaps ({line})");
    } else {
        let body = text
            .rsplit_once("\r\n\r\n")
            .map_or(&*text, |(_, body)| body);
        let body: String = body.chars().take(500).collect();
        let body: String = json!(body).to_string().chars().take(500).collect();
        tracing::warn!("scale-to-zero: flaps suspend rejected: {line} {body}");
    }
    Ok(reply)
}

async fn exchange(socket: &std::path::Path, request: &str) -> io::Result<Vec<u8>> {
    const MOST: u64 = 65536;
    let mut stream = UnixStream::connect(socket).await?;
    stream.write_all(request.as_bytes()).await?;
    let mut answer = Vec::new();
    stream.take(MOST).read_to_end(&mut answer).await?;
    Ok(answer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_clear_no_is_a_refusal() {
        assert_eq!(reply(204), json!(true));
        assert_eq!(reply(0), json!(false));
        assert_eq!(reply(503), json!(false));
        assert_eq!(reply(500), json!(false));
        assert!(reply(404).is_object());
    }

    #[test]
    fn the_address_must_be_a_whole_one() {
        assert!(is_secure("https://sleep.example/x?token=1"));
        assert!(!is_secure("http://sleep.example/x"));
        assert!(!is_secure("https:///x"));
        assert!(!is_secure("sleep.example"));
    }

    #[test]
    fn an_app_has_one_name_in_all_forms() {
        assert_eq!(name(&json!(" Relay ")).as_deref(), Some("relay"));
        let member = json!({"$enum": "gateway.config:Platform", "v": "relay"});
        assert_eq!(name(&member).as_deref(), Some("relay"));
        assert_eq!(name(&json!({"$ref": 7})), None);
    }
}
