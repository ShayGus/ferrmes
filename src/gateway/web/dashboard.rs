//! The dashboard loads when somebody asks for it for the first time.
//!
//! `GatewayDashboardMount.__call__` stays in Python, because it works as long as a connection is open.

use serde_json::{Value, json};

use super::KEPT;
use crate::gateway::{
    access::ask::{Done, except, is_a, variable},
    busy::made,
    python::strip,
    rules::{HermesError, Rule, live::Live, macros::flow, values::Object},
    turn::tools::{inside, set_all, tell},
};

macro_rules! mount {
    ($name:literal) => {
        concat!("gateway.run_api:GatewayDashboardMount.", $name)
    };
}

const WARM_UP: &str = "gateway.run_api:warm_gateway_dashboard.<locals>._warm";
const MODULE: &str = "hermes_cli.web_server";
const TOKEN: &str = "_SESSION_TOKEN";
const PROVISIONED: &str = "provisioned_session_token";
/// What only the web app sets.
const OF_WEBAPP: [&str; 4] = ["ui_surface", "web_dist", "webapp_home", PROVISIONED];

pub(super) const RULES: &[Rule] = &[
    flow!(mount!("loaded"), |call| async {
        let web = Live::argument(call, "self").child("web").await?;
        Ok(web.is_some())
    })
    .keeps(KEPT),
    flow!(mount!("state"), |call| async {
        let mount = Live::argument(call, "self");
        match mount.child("web").await? {
            Some(web) => web.child("app.state").await,
            None => mount.child("_state").await,
        }
    })
    .keeps(KEPT),
    flow!(mount!("_bind_state"), |call| async {
        let web = Live::argument(call, "web");
        bind(&Live::argument(call, "self"), &web).await
    })
    .keeps(KEPT),
    flow!(mount!("_unbind_state"), |call| async {
        unbind(&Live::argument(call, "self")).await
    })
    .keeps(KEPT),
    flow!(mount!("ensure"), |call| async {
        let mount = Live::argument(call, "self");
        if let Some(web) = mount.child("web").await? {
            return Ok(web);
        }
        let lock = if let Some(lock) = mount.child("_lock").await? {
            lock
        } else {
            let lock = mount.other("asyncio:Lock").part_of("", ()).await?;
            mount.set("_lock", &lock).await?;
            lock
        };
        lock.hold("", load(&mount)).await
    })
    .keeps(KEPT),
    flow!(mount!("close"), |call| async {
        let mount = Live::argument(call, "self");
        mount.set("_closed", true).await?;
        let lifespan = mount.child("_lifespan").await?;
        mount.set("_lifespan", Value::Null).await?;
        let ended = match lifespan {
            Some(lifespan) => end(&lifespan).await,
            None => Ok(()),
        };
        tell(&mount, "_unbind_state", ()).await?;
        ended
    })
    .keeps(KEPT),
    flow!("gateway.run_api:warm_gateway_dashboard", |call| async {
        let run = Live::argument(call, "runner");
        let Some(mount) = run.child("session_api.app").await? else {
            return Ok(());
        };
        let class = "gateway.run_api:GatewayDashboardMount";
        if !mount.is_one_of(&[class]).await? || mount.is_on("loaded").await? {
            return Ok(());
        }
        let warm = run.callback(WARM_UP, json!({"mount": mount}), &[]).await?;
        let warm = made("operator:call", &[warm]);
        let start = run.other("asyncio:get_running_loop");
        let start = start.part_of("", ()).await?;
        let named = json!({"name": "gateway-dashboard-warmup"});
        let task = start.later_named("create_task", [warm], named).await?;
        run.set("_gateway_dashboard_warmup", task).await
    })
    .keeps(KEPT),
    flow!(WARM_UP, |call| async {
        let mount = Live::argument(call, "mount");
        let loaded = except(mount.make("ensure", ()).await)?;
        if let Err(error) = loaded
            && !mount.is_on("_closed").await?
        {
            tracing::warn!(
                "Gateway dashboard API warm-up failed; it loads on first request: {error}"
            );
        }
        Ok(())
    })
    .keeps(&["mount"]),
];

async fn has(object: &Live<'_>, name: &str) -> Done<bool> {
    object.function("builtins:hasattr", (object, name)).await
}

/// Takes the field away. A listener that starts later must find the app as it was.
async fn remove(object: &Live<'_>, name: &str) -> Done<()> {
    if has(object, name).await? {
        object
            .function::<()>("builtins:delattr", (object, name))
            .await?;
    }
    Ok(())
}

async fn bind(mount: &Live<'_>, web: &Live<'_>) -> Done<()> {
    let known = mount.part("_state").await?;
    let webapp = known.child("webapp").await?;
    // First the key of the browser. When the folder cannot store it, nothing is set, and the gateway goes on without
    // the web app.
    let token = match &webapp {
        Some(webapp) => {
            let token = "gateway.webapp_listener:browser_session_token";
            mount.made_by(token, [inside(webapp, "home")]).await?
        }
        None => None,
    };
    let state = web.part("app.state").await?;
    // Each user of the computer can read the first page, so the key is not in it.
    state.set("withhold_session_token", true).await?;
    let own = mount.other("gateway.run_api:_listener_public_url");
    let own: Option<String> = own.call("", [&webapp]).await?;
    match own {
        Some(own) => state.set("listener_public_url", own).await?,
        None => remove(&state, "listener_public_url").await?,
    }
    if let Some(webapp) = &webapp {
        // The gate looks for a way to sign in, so this comes before it.
        let undo = mount.made_by("gateway.webapp_listener:use_own_sign_in", [webapp]);
        mount.set("_undo_own_sign_in", undo.await?).await?;
    }
    let host = inside(&known, "bound_host");
    let gate = (&host, false, Value::Null, Value::Null);
    tell(web, "_configure_auth_gate", gate).await?;
    let runner = mount.part("runner").await?;
    let or_none =
        |of: &Live<'_>, name: &str| made("builtins:getattr", &json!([of, name, Value::Null]));
    let rows = [
        ("gateway_runner", json!(runner)),
        ("session_authority", or_none(&runner, "session_authority")),
        ("bound_host", host),
        ("bound_port", inside(&known, "bound_port")),
        ("loopback_companion", or_none(&known, "loopback_companion")),
    ];
    set_all(&state, &rows).await?;
    let Some(webapp) = webapp else {
        return Ok(());
    };
    let rows = [
        ("ui_surface", json!("webapp")),
        ("web_dist", inside(&webapp, "dist")),
        ("webapp_home", inside(&webapp, "home")),
    ];
    set_all(&state, &rows).await?;
    let replaced = web.child(TOKEN).await?;
    mount.set("_replaced_session_token", replaced).await?;
    let given = variable(mount, "HERMES_DASHBOARD_SESSION_TOKEN").await?;
    if strip(&given.unwrap_or_default()).is_empty() {
        remove(&state, PROVISIONED).await?;
    } else {
        // A key that the person gave goes on to work. The sign-out of a browser does not change it.
        let read = "hermes_cli.web_server_session_token:resolve_session_token";
        state
            .set(PROVISIONED, mount.made_by(read, ()).await?)
            .await?;
    }
    web.set(TOKEN, token).await
}

async fn unbind(mount: &Live<'_>) -> Done<()> {
    let undo = mount.child("_undo_own_sign_in").await?;
    mount.set("_undo_own_sign_in", Value::Null).await?;
    if let Some(undo) = undo {
        tell(&undo, "", ()).await?;
    }
    let Some(web) = mount.child("web").await? else {
        return Ok(());
    };
    let state = web.part("app.state").await?;
    let rows = [
        ("gateway_runner", Value::Null),
        ("session_authority", Value::Null),
        ("withhold_session_token", false.into()),
        ("loopback_companion", Value::Null),
    ];
    set_all(&state, &rows).await?;
    remove(&state, "listener_public_url").await?;
    if let Some(replaced) = mount.child("_replaced_session_token").await? {
        for name in OF_WEBAPP {
            remove(&state, name).await?;
        }
        web.set(TOKEN, replaced).await?;
        mount.set("_replaced_session_token", Value::Null).await?;
    }
    Ok(())
}

fn failed(text: impl Into<String>) -> HermesError {
    HermesError::new("builtins:RuntimeError", text.into())
}

/// `lifespan.__aexit__(None, None, None)`.
async fn end(lifespan: &Live<'_>) -> Done<()> {
    let nothing = [Value::Null, Value::Null, Value::Null];
    tell(lifespan, "__aexit__", nothing).await
}

async fn load<'a>(mount: &Live<'a>) -> Done<Live<'a>> {
    if let Some(web) = mount.child("web").await? {
        return Ok(web);
    }
    let unavailable = |reason: &str| failed(format!("dashboard web module unavailable: {reason}"));
    let stopped = || failed("gateway API stopped");
    if mount.is_on("_closed").await? {
        return Err(stopped());
    }
    if let Some(reason) = mount.field::<Option<String>>("_web_import_error").await? {
        return Err(unavailable(&reason));
    }
    // The gateway is never the program without a window that `hermes serve` starts, so it does not take this variable
    // from there. Without it, the web app has its pages.
    let names: Vec<String> = mount
        .function("builtins:list", [Object::name("os:environ")])
        .await?;
    for name in names {
        if name.to_uppercase() == "HERMES_SERVE_HEADLESS" {
            let environment = mount.other("os:environ");
            tell(&environment, "pop", (name, Value::Null)).await?;
        }
    }
    let import = Object::name("importlib:import_module");
    let web = mount.other("asyncio:to_thread");
    let web = match web.part_of("", (import, MODULE)).await {
        Ok(web) => web,
        Err(error)
            if is_a(
                mount,
                &error,
                &["builtins:SystemExit", "builtins:ImportError"],
            )
            .await? =>
        {
            // Nobody needs the dashboard for the chat apps, so they go on. The next request does not try it again.
            let text: String = mount.function("builtins:str", [&error]).await?;
            let reason = match strip(&text) {
                "" => mount.function("builtins:repr", [&error]).await?,
                text => text.to_owned(),
            };
            mount.set("_web_import_error", &reason).await?;
            tracing::error!(
                "Dashboard web module failed to import; gateway keeps running without it: {reason}"
            );
            return Err(unavailable(&reason).because(&error));
        }
        Err(error) => return Err(error),
    };
    if mount.is_on("_closed").await? {
        return Err(stopped());
    }
    if let Some(other) = web.child("app.state.gateway_runner").await?
        && !other.same(&mount.part("runner").await?).await?
    {
        return Err(failed("gateway API already started"));
    }
    let start = async {
        tell(mount, "_bind_state", [&web]).await?;
        let app = web.part("app").await?;
        let lifespan = app.part_of("router.lifespan_context", [&app]).await?;
        tell(&lifespan, "__aenter__", ()).await?;
        if mount.is_on("_closed").await? {
            end(&lifespan).await?;
            return Err(stopped());
        }
        Ok(lifespan)
    };
    let lifespan = match start.await {
        Ok(lifespan) => lifespan,
        Err(error) => {
            mount.set("web", &web).await?;
            tell(mount, "_unbind_state", ()).await?;
            mount.set("web", Value::Null).await?;
            return Err(error);
        }
    };
    let rows = [("web", json!(web)), ("_lifespan", json!(lifespan))];
    set_all(mount, &rows).await?;
    Ok(web)
}
