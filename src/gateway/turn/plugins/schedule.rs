//! A plugin asks from any thread for a turn. The gateway says at once if it takes the message, and the turn runs in
//! the loop of the gateway.

use serde_json::{Value, json};

use super::{
    super::tools::{CANCELLED, attributes, tell},
    may::has_many_profiles,
    wait::{accepts, no_loop},
};
use crate::gateway::{
    access::{
        ask::{Done, except, is_a, must},
        steps::member,
    },
    busy::{NONE, made},
    python::str_of,
    rules::{
        Rule,
        live::Live,
        values::{Object, is_true},
    },
};

const CONTEXT: &str = "_plugin_injection_context";
const LOG: &str = "gateway.run_plugin_injection:\
                   GatewayPluginInjectionMixin._schedule_plugin_message_injection.<locals>._log_result";
const FAILED: &str = "Plugin message injection scheduling failed";
/// `logging.WARNING`.
const WARNING: i64 = 30;

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    turn!(
        "gateway.run_plugin_injection:GatewayPluginInjectionMixin._install_plugin_message_injector",
        |call| async {
            let run = Live::argument(call, "self");
            let context = made("contextvars:copy_context", &NONE);
            run.set(CONTEXT, context).await?;
            let publish = "hermes_cli.plugins:publish_gateway_message_host";
            let schedule = Object::argument("self._schedule_plugin_message_injection");
            run.function::<()>(publish, (&run, schedule)).await
        }
    ),
    turn!(
        "gateway.run_plugin_injection:GatewayPluginInjectionMixin._clear_plugin_message_injector",
        |call| async {
            let run = Live::argument(call, "self");
            let clear = "hermes_cli.plugins:clear_published_gateway_message_host";
            run.function::<()>(clear, [&run]).await
        }
    ),
    turn!(
        "gateway.run_plugin_injection:GatewayPluginInjectionMixin._schedule_plugin_message_injection",
        |call| async { Box::pin(schedule(&Live::argument(call, "self"))).await }
    ),
    inner!(LOG, |call, plugin_id: Value, target: String| async {
        let done = Live::argument(call, "completed");
        let plugin = str_of(&plugin_id);
        match done.call::<Value>("result", ()).await {
            Ok(took) if is_true(&took) => {}
            Ok(_) => {
                tracing::warn!("Plugin message injection was not routed: plugin={plugin} {target}");
            }
            Err(error) => {
                let cancelled = [CANCELLED, "concurrent.futures._base:CancelledError"];
                if !is_a(&done, &error, &cancelled).await? {
                    // The plugin already got its answer, so an error only gives a line of the log.
                    tracing::warn!("Plugin message injection failed: plugin={plugin} {target}");
                }
            }
        }
        Ok(())
    }),
    turn!(
        "gateway.run_plugin_injection:GatewayPluginInjectionMixin._plugin_injection_accepting",
        |call| async { accepts(&Live::argument(call, "self")).await }
    ),
    turn!(
        "gateway.run_plugin_injection:GatewayPluginInjectionMixin._plugin_injection_scope",
        |call, home: Value| async {
            let run = Live::argument(call, "self");
            if !has_many_profiles(&run).await? {
                return run.made_by("contextlib:nullcontext", ()).await;
            }
            let home = if is_true(&home) {
                home
            } else {
                let source = [Object::argument("source")];
                run.call("_resolve_profile_home_for_source", source).await?
            };
            run.made_by("gateway.run:_async_profile_runtime_scope", [home])
                .await
        }
    ),
];

/// The work for a message of a plugin, and the name of its chat for the log. `None` means that the plugin may not
/// write there.
async fn work_for<'a>(run: &Live<'a>) -> Done<Option<(Live<'a>, String)>> {
    let arg = |name: &str| Object::argument(name);
    let who = json!({"plugin_home": arg("plugin_home"), "plugin_id": arg("plugin_id")});
    let what = json!({"content": arg("content"), "plugin_id": arg("plugin_id")});
    if run.given("keyless").is_true().await? {
        let find = run.other("gateway.plugin_keyless_inject:resolve");
        let mut who = who;
        who["calling_session_key"] = json!(arg("calling_session_key"));
        let Some(found) = find.make_named("", [run], who).await? else {
            return Ok(None);
        };
        let [owner, live] = [found.item(0).await?, found.item(1).await?];
        let live = must(live)?;
        let route = str_of(&live.field("route").await?);
        let admit = run.other("gateway.plugin_keyless_inject:admit");
        let work = admit.later_named("", (run, owner, live), what).await?;
        return Ok(Some((
            must(work)?,
            format!("session={route} (no key given)"),
        )));
    }
    let Some(origin) = run.given("origin").child("").await? else {
        let key = arg("session_key");
        let may = "_plugin_session_key_admissible";
        if !is_true(&run.call_named(may, [&key], who.clone()).await?) {
            return Ok(None);
        }
        let target = str_of(&run.given("session_key").field("").await?);
        let mut named = what;
        named["session_key"] = json!(key);
        named["plugin_home"] = json!(arg("plugin_home"));
        let work = "_dispatch_plugin_message_injection";
        let work = must(run.later_named(work, (), named).await?)?;
        return Ok(Some((work, format!("session={target}"))));
    };
    let source = "_plugin_origin_source";
    let source = run.make_named(source, [origin], who.clone()).await?;
    let Some(source) = source else {
        return Ok(None);
    };
    let may = "_plugin_origin_admissible";
    if !is_true(&run.call_named(may, [&source], who).await?) {
        return Ok(None);
    }
    let app = member(&source, "platform").await?;
    let chat = str_of(&source.field("chat_id").await?);
    let mut named = what;
    named["source"] = json!(source);
    let work = "_dispatch_plugin_origin_injection";
    let work = must(run.later_named(work, (), named).await?)?;
    Ok(Some((work, format!("origin={app}/{chat}"))))
}

async fn schedule(run: &Live<'_>) -> Done<bool> {
    let [runs] = attributes(run, ["_running"]).await?;
    let Some(home) = run.child("_gateway_loop").await? else {
        return Ok(false);
    };
    if !is_true(&runs) || home.says("is_closed", ()).await? {
        return Ok(false);
    }
    let Some((work, target)) = work_for(run).await? else {
        return Ok(false);
    };
    let here = no_loop(run.made_by("asyncio:get_running_loop", ()).await)?;
    // The turn starts with the settings of the gateway. Those of the caller can belong to another turn.
    let context = match run.child(CONTEXT).await? {
        Some(context) => context.make("copy", ()).await?,
        None => run.made_by("contextvars:Context", ()).await?,
    };
    let context = must(context)?;
    let is_here = match here {
        Some(here) => here.same(&home).await?,
        None => false,
    };
    let future = if is_here {
        let named = json!({"context": context});
        let task = home.later_named("create_task", [&work], named).await;
        let Ok(task) = except(task)? else {
            tell(&work, "close", ()).await?;
            tracing::warn!("{FAILED}");
            return Ok(false);
        };
        let task = must(task)?;
        tell(run, "_background_tasks.add", [&task]).await?;
        let forget = Object::argument("self._background_tasks.discard");
        tell(&task, "add_done_callback", [forget]).await?;
        task
    } else {
        let start = Object::name("gateway.run:safe_schedule_threadsafe");
        let named = json!({
            "logger": Object::name("gateway.run_plugin_injection:logger"),
            "log_message": FAILED,
            "log_level": WARNING,
        });
        let future = context.later_named("run", (start, work, home), named);
        let Some(future) = future.await? else {
            return Ok(false);
        };
        future
    };
    let known = json!({"plugin_id": Object::argument("plugin_id"), "target": target});
    let log = run.callback(LOG, known, &["completed"]).await?;
    tell(&future, "add_done_callback", [log]).await?;
    Ok(true)
}
