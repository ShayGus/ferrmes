//! The end of the program after the gateway has stopped. A thread that waits for a dead connection can keep the program
//! alive for a long time, and then no new gateway can start. So the program ends after a short time in any case.

use serde::de::IgnoredAny;
use serde_json::{Value, json};

use super::objects::pairs;
use crate::{
    commands::step::{Step, except, is_a},
    python::is_true,
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::{flow, inner},
    },
};

const FIRE: &str = "gateway.run_exit_backstop:arm_post_teardown_exit.<locals>._fire";
const CLEAN: &str =
    "gateway.run_exit_backstop:arm_post_teardown_exit.<locals>._fire.<locals>._cleanup_and_exit";

pub(super) const RULES: &[Rule] = &[
    flow!("gateway.run_exit_backstop:_graceful_exit", |call| async {
        let code = Live::argument(call, "code");
        let exit = code.other("gateway.run:_exit_after_graceful_shutdown");
        exit.call::<IgnoredAny>("", [&code]).await.map(drop)
    }),
    flow!("gateway.run_exit_backstop:_warn_lingering", |call| async {
        except(warn(&Live::argument(call, "code")).await)?.ok();
        Ok::<_, HermesError>(())
    }),
    flow!(
        "gateway.run_exit_backstop:arm_post_teardown_exit",
        |call| async { arm(&Live::argument(call, "code")).await }
    ),
    inner!(FIRE, |call, grace: Value, most: Value| async {
        fire(&Live::argument(call, "now"), &grace, &most).await
    }),
    inner!(CLEAN, |call, is_early: bool| async {
        let code = Live::argument(call, "code");
        if !is_early {
            own(&code, "_warn_lingering")
                .call::<IgnoredAny>("", (code.given("grace"), &code))
                .await?;
        }
        own(&code, "_graceful_exit")
            .call::<IgnoredAny>("", [&code])
            .await
            .map(drop)
    }),
    flow!(
        "gateway.run_exit_backstop:exit_after_teardown",
        |call| async { exit_after(call).await }
    ),
];

/// A name of the module.
fn own<'a>(near: &Live<'a>, name: &str) -> Live<'a> {
    near.other(&format!("gateway.run_exit_backstop:{name}"))
}

/// Says which threads keep the program alive.
async fn warn(code: &Live<'_>) -> Step<()> {
    let main = own(code, "threading.main_thread").part_of("", ()).await?;
    let mut names = Vec::new();
    for thread in own(code, "threading.enumerate")
        .part_of("", ())
        .await?
        .items()
        .await?
    {
        if !is_true(&thread.field("daemon").await?) && !thread.same(&main).await? {
            names.push(thread.field::<String>("name").await?);
        }
    }
    names.sort();
    let names = if names.is_empty() {
        json!("none")
    } else {
        json!(names)
    };
    let text = "Gateway teardown finished %.0fs ago but the process has not exited (non-daemon threads: %s) — forcing \
                exit %s";
    let args = (text, code.given("grace"), names, code);
    own(code, "logger")
        .call::<IgnoredAny>("warning", args)
        .await
        .map(drop)
}

async fn arm<'a>(code: &Live<'a>) -> Step<Live<'a>> {
    let now = own(code, "threading.Event").part_of("", ()).await?;
    let given_or = |name: &str, usual: &str| {
        let given = code.given(name);
        let usual = own(code, usual);
        async move { Ok::<_, HermesError>(given.child("").await?.unwrap_or(usual)) }
    };
    let grace = given_or("grace_s", "POST_TEARDOWN_EXIT_GRACE_S").await?;
    let events = match own(code, "asyncio.get_running_loop").part_of("", ()).await {
        Ok(events) => Some(events),
        Err(error) if is_a(code, &error, &["builtins:RuntimeError"]).await? => None,
        Err(error) => return Err(error),
    };
    let known = json!({
        "now": now, "grace": grace, "code": code, "loop": events, "hard_exit": code.given("hard_exit"),
        "most": given_or("cleanup_timeout_s", "POST_TEARDOWN_CLEANUP_TIMEOUT_S").await?,
        "force_exit": given_or("force_exit", "os._exit").await?,
    });
    let target = code.callback(FIRE, known, &[]).await?;
    let about = json!({"target": target, "daemon": true, "name": "gateway-post-teardown-exit"});
    let thread = own(code, "threading.Thread")
        .part_of_named("", (), about)
        .await?;
    thread.call::<IgnoredAny>("start", ()).await?;
    if let Some(events) = events {
        for signal in ["signal.SIGTERM", "signal.SIGINT"] {
            let args = (own(code, signal), now.part("set").await?);
            let added = events.call::<IgnoredAny>("add_signal_handler", args).await;
            // Another thread than the main one cannot do this. The time still ends the program there.
            let classes = [
                "builtins:NotImplementedError",
                "builtins:RuntimeError",
                "builtins:ValueError",
            ];
            if let Err(error) = added
                && !is_a(code, &error, &classes).await?
            {
                return Err(error);
            }
        }
    }
    Ok(now)
}

/// Waits for the time or for a signal, and ends the program.
async fn fire(now: &Live<'_>, grace: &Value, most: &Value) -> Step<()> {
    let is_early = is_true(&now.call("wait", [grace]).await?);
    if let Some(events) = now.given("loop").child("").await?
        && is_true(&events.call("is_closed", ()).await?)
    {
        return Ok(());
    }
    let code = now.given("code");
    if let Some(exit) = now.given("hard_exit").child("").await? {
        if !is_early {
            own(now, "_warn_lingering")
                .call::<IgnoredAny>("", (grace, &code))
                .await?;
        }
        return exit.call::<IgnoredAny>("", [code]).await.map(drop);
    }
    let known = json!({"code": code, "grace": grace, "is_early": is_early});
    let target = now.callback(CLEAN, known, &[]).await?;
    let about = json!({"target": target, "daemon": true, "name": "gateway-post-teardown-cleanup"});
    let start = async {
        let thread = own(now, "threading.Thread")
            .part_of_named("", (), about)
            .await?;
        thread.call::<IgnoredAny>("start", ()).await?;
        Ok::<_, HermesError>(thread)
    };
    let does_hang = match start.await {
        Ok(thread) => {
            let most = json!({"timeout": most});
            thread.call_named::<IgnoredAny>("join", (), most).await?;
            is_true(&thread.call("is_alive", ()).await?)
        }
        Err(error) if is_a(now, &error, &["builtins:RuntimeError", "builtins:OSError"]).await? => {
            true
        }
        Err(error) => return Err(error),
    };
    if does_hang {
        let exit = now.given("force_exit");
        exit.call::<IgnoredAny>("", [code]).await?;
    }
    Ok(())
}

/// Runs the gateway. When it ends in any way, the end of the program is sure.
async fn exit_after<'a>(call: &'a Call) -> Step<Option<Live<'a>>> {
    let start = Live::argument(call, "start");
    let mut named = json!({});
    for (name, value) in pairs(&start.given("kwargs")).await? {
        named[name.as_str().unwrap_or_default()] = json!(value);
    }
    let args = start.given("args").items().await?;
    let result = start.make_named("", args, named).await;
    let code = match &result {
        Ok(Some(result)) if result.is_true().await? => json!(0),
        Err(error) if is_a(&start, error, &["builtins:SystemExit"]).await? => {
            match error.field("code") {
                Value::Null => json!(0),
                code if code.is_i64() || code.is_boolean() => code.clone(),
                _ => json!(1),
            }
        }
        Err(error) if is_a(&start, error, &["builtins:KeyboardInterrupt"]).await? => json!(0),
        _ => json!(1),
    };
    let about = json!({"grace_s": start.given("grace_s"), "hard_exit": start.given("hard_exit")});
    let arm = own(&start, "arm_post_teardown_exit");
    arm.call_named::<IgnoredAny>("", [code], about).await?;
    result
}
