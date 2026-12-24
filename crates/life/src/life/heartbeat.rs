//! The sign of life of the gateway: a small file that it writes each half minute. It is a part of
//! `gateway/shutdown_watchdog.py` of Hermes, with `gateway/run_startup_liveness.py`.
//!
//! The threads that end a gateway that hangs are in `watchdog.rs`.

use std::{fs, io::Write, path::Path};

use rustix::process::{Pid, test_kill_process};
use serde::de::IgnoredAny;
use serde_json::{Map, Value, json};

use super::{
    homes::{AnyPath, as_path},
    objects::things,
};
use crate::{
    access::settings::{as_float, float},
    commands::step::{Step, except, log_error},
    files::{make_folder, replace_file},
    python::{is_true, json_dumps, whole_number},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Bytes, HermesPath, Tuple},
    },
    time::now,
};

const MODULE: &str = "gateway.shutdown_watchdog";
const PATH: &str = "gateway.shutdown_watchdog:get_loop_heartbeat_path";
const PLACE: &str = "gateway.shutdown_watchdog:get_loop_tick_socket_path";
const WRITE: &str = "gateway.shutdown_watchdog:write_loop_heartbeat";
const PID: &str = "gateway.shutdown_watchdog:os.getpid";
const ANSWER: &str = "gateway.shutdown_watchdog:_tick_socket_handler";
const USUAL_GRACE: &str = "gateway.shutdown_watchdog:DEFAULT_SHUTDOWN_WATCHDOG_GRACE_S";
/// The module of the guards.
const GUARDS: &str = "gateway.run_startup_liveness";

pub(super) const RULES: &[Rule] = &[
    // Another program asks for one letter. Only an event loop that goes on can send it.
    flow!(
        "gateway.shutdown_watchdog:_tick_socket_handler",
        |call| async {
            let writer = Live::argument(call, "writer");
            let answer = async {
                writer
                    .call::<IgnoredAny>("write", [Bytes(b"1".to_vec())])
                    .await?;
                writer.call::<IgnoredAny>("drain", ()).await
            };
            let answer = except(answer.await);
            except(writer.call::<IgnoredAny>("close", ()).await)?.ok();
            answer.map(drop)
        }
    ),
    plain!(
        "gateway.shutdown_watchdog:_coerce_float",
        &[],
        |call, value: Value, default: Value, floor: f64| at_least(&value, &default, floor)
    ),
    flow!(PLACE, |call, home: Option<AnyPath>, pid: Value| async {
        let near = Live::name(call, PID);
        let home = if let Some(AnyPath(home)) = home {
            home
        } else {
            let home = "gateway.shutdown_watchdog:_process_hermes_home";
            near.function::<HermesPath>(home, ()).await?.path
        };
        let pid = match whole_number(&pid) {
            Some(pid) => pid,
            None => near.call("", ()).await?,
        };
        let name = format!("state/gateway.loop-tick.{pid}.sock");
        Ok::<_, HermesError>(as_path(home.join(name)))
    }),
    flow!(WRITE, |call,
                  pid: Value,
                  start_time: Value,
                  extra: Value| async {
        let near = Live::name(call, PID);
        let path = near.other(PATH).make("", [near.given("home")]).await?;
        let Some(path) = path else {
            return Ok(None);
        };
        let file: HermesPath = path.field("").await?;
        let pid = match whole_number(&pid) {
            Some(pid) => pid,
            None => near.call("", ()).await?,
        };
        let clock: Value = near
            .function("gateway.shutdown_watchdog:time.monotonic", ())
            .await?;
        let mut beat = json!({"pid": pid, "updated_at": now(), "monotonic": clock});
        if let Some(start) = as_float(&start_time) {
            beat["start_time"] = float(start);
        }
        // After a death without an end, this is the last thing that anybody knows about the memory.
        for (name, read) in [("mem", "sample_memory"), ("oom", "sample_oom_kills")] {
            let read = format!("{MODULE}:{read}");
            let read = near.function::<Value>(&read, ()).await;
            if let Some(found) = except(read)?.ok().filter(is_true) {
                beat[name] = found;
            }
        }
        if let (Some(beat), Value::Object(mut extra)) = (beat.as_object_mut(), extra) {
            beat.append(&mut extra);
        }
        let written = write(&file.path, &beat);
        if let Err(error) = written {
            let text = "Failed to write gateway loop heartbeat";
            log_error(&near, MODULE, "debug", text, &error).await?;
        }
        Ok::<_, HermesError>(Some(path))
    }),
    plain!(
        "gateway.shutdown_watchdog:resolve_shutdown_watchdog_delay",
        &[USUAL_GRACE],
        |call, drain_timeout: Value, grace_s: Value| {
            let grace = at_least(&grace_s, &call.need(USUAL_GRACE)?, 0.0);
            let drain = at_least(&drain_timeout, &0.0.into(), 0.0);
            float(as_float(&drain)? + as_float(&grace)?)
        }
    ),
    plain!(
        "gateway.shutdown_watchdog:_sweep_stale_tick_sockets",
        &[],
        |call, own_path: HermesPath| sweep(&own_path.path)
    )
    .alone(),
    flow!(
        "gateway.shutdown_watchdog:loop_heartbeat_forever",
        |call, interval_s: Value| async {
            let near = Live::name(call, MODULE);
            let usual: Value = near
                .other("gateway.shutdown_watchdog:DEFAULT_HEARTBEAT_INTERVAL_S")
                .field("")
                .await?;
            beat_forever(&near, at_least(&interval_s, &usual, 1.0)).await
        }
    ),
    flow!(
        "gateway.run_startup_liveness:start_loop_liveness_guards",
        |call| async {
            let runner = Live::argument(call, "self");
            guard(&runner, &runner.given("loop")).await
        }
    ),
];

/// `max(float(value), floor)`, or the usual number for something that is no number.
pub(super) fn at_least(value: &Value, usual: &Value, floor: f64) -> Value {
    match as_float(value) {
        // `max` of Python keeps its first value if the comparison says no, as with `nan`.
        Some(number) if number < floor => float(floor),
        Some(number) => float(number),
        None => usual.clone(),
    }
}

fn write(path: &Path, beat: &Value) -> Step<()> {
    let text = json_dumps(beat);
    let text = text.map_err(|error| HermesError::new("builtins:TypeError", error.to_string()))?;
    let save = || {
        if let Some(folder) = path.parent() {
            make_folder(folder)?;
        }
        replace_file(path, |file| file.write_all(text.as_bytes()))
    };
    save().map_err(|error| HermesError::os(&error))
}

/// Deletes the sockets of gateways that ended without a clean end.
fn sweep(own: &Path) {
    let Some(files) = own.parent().and_then(|folder| fs::read_dir(folder).ok()) else {
        return;
    };
    for file in files.flatten() {
        let (path, name) = (file.path(), file.file_name());
        let pid = name.to_str().and_then(|name| {
            name.strip_prefix("gateway.loop-tick.")?
                .strip_suffix(".sock")
        });
        let Some(pid) = pid.filter(|_| path != own) else {
            continue;
        };
        let pid = pid.parse().ok().and_then(Pid::from_raw);
        let is_alive = pid.is_some_and(|pid| test_kill_process(pid).is_ok());
        if !is_alive && let Err(error) = fs::remove_file(&path) {
            let error = HermesError::os(&error).text();
            tracing::debug!("stale loop-tick socket sweep failed: {error}");
        }
    }
}

/// A server in the event loop of Python that answers each question with one letter. The file only proves that the
/// program runs; an answer proves that its event loop works.
struct Witness<'a> {
    server: Option<Live<'a>>,
    file: Option<HermesPath>,
    port: Option<i64>,
}

impl<'a> Witness<'a> {
    async fn begin(&mut self, near: &Live<'a>) -> Step<()> {
        let answer = near.other(ANSWER);
        let path: HermesPath = near.function(PLACE, [near.given("home")]).await?;
        let does_fit = "gateway.control_socket:_fits_sun_path";
        if is_true(&near.function(does_fit, [&path]).await?) {
            if let Some(folder) = path.path.parent() {
                fs::create_dir_all(folder).map_err(|error| HermesError::os(&error))?;
            }
            let sweep = "gateway.shutdown_watchdog:_sweep_stale_tick_sockets";
            near.function::<Value>(sweep, [&path]).await?;
            let start = near.other("gateway.shutdown_watchdog:asyncio.start_unix_server");
            let name = path.path.display().to_string();
            self.file = Some(path);
            self.server = start
                .make_named("", [answer], json!({"path": name}))
                .await?;
            return Ok(());
        }
        let start = near.other("gateway.shutdown_watchdog:asyncio.start_server");
        let how = json!({"host": "127.0.0.1", "port": 0});
        let server = start.part_of_named("", [answer], how).await?;
        if let Some(sockets) = server.child("sockets").await? {
            for socket in things(&sockets).await? {
                let name = except(socket.call::<Value>("getsockname", ()).await)?;
                let name = name.ok().and_then(|name| serde_json::from_value(name).ok());
                if let Some(Tuple::<Vec<Value>> { items }) = name
                    && let Some(port) = items.get(1).and_then(whole_number)
                {
                    self.port = Some(port);
                    break;
                }
            }
        }
        self.server = Some(server);
        Ok(())
    }

    async fn end(self) -> Step<()> {
        let Some(server) = self.server else {
            return Ok(());
        };
        server.call::<Value>("close", ()).await?;
        let closed = server.call::<Value>("wait_closed", ()).await;
        if let Some(file) = self.file
            && let Err(error) = fs::remove_file(&file.path)
        {
            // The server of a newer Python deletes its file itself.
            tracing::trace!("{}: {error}", file.path.display());
        }
        except(closed)?.map_or(Ok(()), |_| Ok(()))
    }
}

async fn beat_forever(near: &Live<'_>, interval: Value) -> Step<()> {
    let mut witness = Witness {
        server: None,
        file: None,
        port: None,
    };
    if let Err(error) = except(witness.begin(near).await)? {
        (witness.server, witness.port) = (None, None);
        let text = "Loop tick socket unavailable — liveness probes will have no loop-scheduling witness and will not \
                    escalate on a stale heartbeat";
        log_error(near, MODULE, "warning", text, &error).await?;
    }
    let extra =
        json!({"loop_tick_socket": witness.server.is_some(), "loop_tick_tcp_port": witness.port});
    let aside = near.other("gateway.shutdown_watchdog:asyncio.to_thread");
    let goes_on = near.given("should_continue").child("").await?;
    let goes_on = async || match &goes_on {
        Some(goes_on) => Ok::<_, HermesError>(is_true(&goes_on.call("", ()).await?)),
        None => Ok(true),
    };
    let how =
        json!({"start_time": near.given("start_time"), "home": near.given("home"), "extra": extra});
    let work = async {
        loop {
            // The disk can hang for minutes. The next one waits for this one, so an event loop that hangs lets the
            // file get old.
            let save = aside.call_named::<Value>("", [near.other(WRITE)], how.clone());
            if let Err(error) = except(save.await)? {
                let text = "Loop heartbeat write failed off-loop";
                log_error(near, MODULE, "debug", text, &error).await?;
            }
            if !goes_on().await? {
                return Ok(());
            }
            let sleep = "gateway.shutdown_watchdog:asyncio.sleep";
            near.function::<Value>(sleep, [&interval]).await?;
            if !goes_on().await? {
                return Ok(());
            }
        }
    };
    let done = work.await;
    witness.end().await?;
    done
}

/// Starts the thread that ends a gateway whose event loop hangs, and the timer that keeps the event loop awake.
async fn guard(runner: &Live<'_>, events: &Live<'_>) -> Step<()> {
    let settings: Value = runner
        .function("gateway.run:_load_gateway_config", ())
        .await?;
    runner
        .function::<Value>("hermes_state_loop_guard:install_from_config", [settings])
        .await?;
    let settings = runner.child("config").await?;
    let mut known = Map::new();
    if let Some(settings) = &settings {
        for name in [
            "loop_watchdog",
            "loop_watchdog_probe_interval_s",
            "loop_watchdog_probe_timeout_s",
            "loop_watchdog_max_strikes",
        ] {
            if let Some(value) = settings.known_field(name).await? {
                known.insert(name.to_owned(), value);
            }
        }
    }
    if known
        .get("loop_watchdog")
        .is_some_and(|is_on| !is_true(is_on))
    {
        return Ok(());
    }
    if runner.child("_loop_floor_timer_handle").await?.is_none() {
        let timer = "gateway.shutdown_watchdog:_arm_loop_floor_timer";
        match except(runner.made_by(timer, [events]).await)? {
            Ok(timer) => runner.set("_loop_floor_timer_handle", timer).await?,
            Err(error) => {
                let text = "Failed to arm gateway loop floor timer";
                log_error(runner, GUARDS, "debug", text, &error).await?;
            }
        }
    }
    if let Some(guard) = runner.child("_loop_liveness_watchdog").await?
        && is_true(&guard.call("is_alive", ()).await?)
    {
        return Ok(());
    }
    let start = async {
        let mut how = json!({});
        for (name, field, usual, kind) in [
            (
                "probe_interval",
                "loop_watchdog_probe_interval_s",
                "DEFAULT_LOOP_WATCHDOG_INTERVAL_S",
                "builtins:float",
            ),
            (
                "probe_timeout",
                "loop_watchdog_probe_timeout_s",
                "DEFAULT_LOOP_WATCHDOG_TIMEOUT_S",
                "builtins:float",
            ),
            (
                "max_strikes",
                "loop_watchdog_max_strikes",
                "DEFAULT_LOOP_WATCHDOG_MAX_STRIKES",
                "builtins:int",
            ),
        ] {
            let value = match known.get(field) {
                Some(value) => value.clone(),
                None => runner.other(&format!("{GUARDS}:{usual}")).field("").await?,
            };
            how[name] = runner.function(kind, [value]).await?;
        }
        let guard = runner.other("gateway.shutdown_watchdog:start_loop_liveness_watchdog");
        let guard = guard.make_named("", [events], how).await?;
        runner.set("_loop_liveness_watchdog", guard).await
    };
    if let Err(error) = except(start.await)? {
        let text = "Failed to start gateway loop liveness watchdog";
        log_error(runner, GUARDS, "debug", text, &error).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_broken_number_gives_the_usual_one() {
        let at_least = |value: Value| at_least(&value, &json!(30.0), 1.0);
        assert_eq!(at_least(json!("x")), json!(30.0));
        assert_eq!(at_least(json!(null)), json!(30.0));
        assert_eq!(at_least(json!(0.2)), json!(1.0));
        assert_eq!(at_least(json!("5")), json!(5.0));
    }
}
