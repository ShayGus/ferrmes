//! The screen of a bot: the app shows it, and a person can take the mouse. Only one of them has it at a time.

use serde_json::{Value, json};

use super::{
    super::step::{Step, except, is_a, log_error, new},
    Request,
};
use crate::rules::{
    Rule,
    live::Live,
    macros::inner,
    values::{Tuple, is_true},
};

pub(super) const RULES: &[Rule] = &[
    function!("tui_gateway.methods_display:_.display.thumbnail", |call| {
        picture(&Request::of(&call)?).await
    }),
    function!("tui_gateway.methods_display:_.display.start", |call| {
        start(&Request::of(&call)?).await
    }),
    function!("tui_gateway.methods_display:_.display.stop", |call| {
        stop(&Request::of(&call)?).await
    }),
    inner!(
        "tui_gateway.methods_display:_minted_for_this_connection",
        |call| async { own_viewers(&Live::name(call, TRANSPORT)).await }
    ),
    inner!(
        "tui_gateway.methods_display:_mint_viewer_id",
        |call, requested: Value| async {
            let any = Live::name(call, TRANSPORT);
            let own = any
                .other("tui_gateway.server:_minted_for_this_connection")
                .part_of("", ())
                .await?;
            if own.call("__contains__", [&requested]).await? {
                return Ok(requested);
            }
            let id: Value = any.function("secrets:token_urlsafe", [16]).await?;
            own.call::<()>("add", [&id]).await?;
            Ok(id)
        }
    ),
    inner!(
        "tui_gateway.methods_display:_foreign_viewer_id",
        |call, viewer_id: Value| async {
            let own = Live::name(call, "tui_gateway.server:_minted_for_this_connection");
            if own
                .part_of("", ())
                .await?
                .call("__contains__", [viewer_id])
                .await?
            {
                return Ok(None);
            }
            let why = "viewer_id was not minted for this connection; call display.observe first";
            let error = json!({"code": ERROR, "message": why, "data": {"code": OTHER_VIEWER}});
            Ok(Some(
                json!({"jsonrpc": "2.0", "id": Live::argument(call, "rid"), "error": error}),
            ))
        }
    ),
    function!("tui_gateway.methods_display:_.display.observe", |call| {
        observe(&Request::of(&call)?).await
    }),
    function!(
        "tui_gateway.methods_display:_.display.switchSandboxImage",
        |call| { switch_image(&Request::of(&call)?).await }
    ),
    function!("tui_gateway.methods_display:_.display.install", |call| {
        install(&Request::of(&call)?).await
    }),
    inner!(ASK, |call| async {
        let any = Live::argument(call, "profile_key");
        let named = json!({"timeout": 300, "transport": Live::argument(call, "caller")});
        let ask = any.other("tui_gateway.server:_ask");
        let payload = json!({"profile_key": any});
        ask.call_named::<Value>("", ("display.install.sudo", "", payload), named)
            .await
    }),
    inner!(LINE, |call, text: String| async {
        tell_line(&Live::argument(call, "profile_key"), &text).await
    }),
    inner!(RUN, |call| async {
        run(
            &Live::argument(call, "profile_key"),
            &Live::argument(call, "ask"),
            &Live::argument(call, "line"),
        )
        .await
    }),
    function!(
        "tui_gateway.methods_display:_.display.lease.acquire",
        |call| { take(&Request::of(&call)?).await }
    ),
    function!(
        "tui_gateway.methods_display:_.display.lease.release",
        |call| { give_back(&Request::of(&call)?).await }
    ),
    inner!(
        "tui_gateway.methods_display_watch:_ensure_lease_watcher",
        |call| async { watch(&Live::name(call, STARTED)).await }
    ),
    inner!(SEEN, |call, profile_key: Value| async {
        let lease = Live::argument(call, "lease");
        let is_told = lease.other("tui_gateway.server:_lease_listener_installed");
        if is_told.call("is_set", ()).await? {
            let epoch: Value = lease.field("epoch").await?;
            lease
                .other("tui_gateway.server:_lease_epochs")
                .put("", profile_key, epoch)
                .await?;
        }
        Ok(())
    }),
    inner!(LOOP, |call| async {
        poll(&Live::name(call, STARTED)).await
    }),
];

const TRANSPORT: &str = "tui_gateway.server:current_transport";
const STARTED: &str = "tui_gateway.server:_lease_watcher_started";
const ASK: &str = "tui_gateway.methods_display:_.<locals>._ask_password";
const LINE: &str = "tui_gateway.methods_display:_.<locals>._line";
const RUN: &str = "tui_gateway.methods_display:_.<locals>._run";
const SEEN: &str = "tui_gateway.methods_display_watch:_ensure_lease_watcher.<locals>._seen_locally";
const LOOP: &str = "tui_gateway.methods_display_watch:_ensure_lease_watcher.<locals>._loop";

const ERROR: i64 = 5300;
const OTHER_VIEWER: &str = "viewer_mismatch";

fn lease<'a>(request: &Request<'a>, name: &str) -> Live<'a> {
    request.any.other(&format!("bots.desktop.lease:{name}"))
}

fn screen<'a>(request: &Request<'a>, name: &str) -> Live<'a> {
    request.any.other(&format!("bots.desktop.runtime:{name}"))
}

fn refused(request: &Request<'_>, why: &str) -> Value {
    let mut answer = request.no(ERROR, why);
    answer["error"]["data"] = json!({"code": OTHER_VIEWER});
    answer
}

/// The answer, or a refusal with the text of the error.
fn answer(request: &Request<'_>, done: Step<Value>) -> Step<Value> {
    Ok(match except(done)? {
        Ok(answer) => answer,
        Err(error) => request.no(ERROR, error.text()),
    })
}

/// The state of the screen with these fields too.
async fn state<'a>(request: &Request<'a>, more: Value, is_first: bool) -> Step<Live<'a>> {
    let state = request.server("_display_snapshot").part_of("", ()).await?;
    let (first, second) = if is_first {
        (json!(more), json!(state))
    } else {
        (json!(state), json!(more))
    };
    let all = request
        .any
        .other("builtins:dict")
        .part_of("", [first])
        .await?;
    all.call::<()>("update", [second]).await?;
    Ok(all)
}

async fn is_human(request: &Request<'_>, lease_now: &Live<'_>) -> Step<bool> {
    let holder: Value = lease_now.field("holder").await?;
    Ok(holder == lease(request, "HUMAN").field::<Value>("").await?)
}

/// One picture of the screen. There is none while a person has the mouse, because it could show what the person writes.
async fn picture(request: &Request<'_>) -> Step<Value> {
    let hidden = || request.ok(json!({"data_url": null, "suppressed": "human_has_control"}));
    let look = async {
        let before = lease(request, "get").part_of("", ()).await?;
        if is_human(request, &before).await? {
            return Ok(hidden());
        }
        let take = request
            .any
            .other("bots.desktop.thumbnail:thumbnail_data_url");
        let picture: Value = take.call("", ()).await?;
        // A person can take the mouse while Hermes takes the picture.
        let after = lease(request, "get").part_of("", ()).await?;
        if after.field::<Value>("epoch").await? != before.field::<Value>("epoch").await? {
            return Ok(hidden());
        }
        Ok(request.ok(json!({"data_url": picture})))
    };
    answer(request, look.await)
}

async fn start(request: &Request<'_>) -> Step<Value> {
    request
        .server("_install_lease_listener")
        .call::<Value>("", ())
        .await?;
    let start = async {
        screen(request, "start").call::<Value>("", ()).await?;
        Ok(request.ok(request.server("_display_snapshot").make("", ()).await?))
    };
    answer(request, start.await)
}

/// The end of the screen takes it from the one who uses it. So a person who has the mouse must say yes with `force`.
async fn stop(request: &Request<'_>) -> Step<Value> {
    // The question and the release are one step. A person could take the mouse between two steps.
    let named = json!({"unless_human": !request.is_set("force")});
    let now = lease(request, "release")
        .part_of_named("", (), named)
        .await?;
    if is_human(request, &now).await? {
        let why = "a human holds this screen; pass force: true to stop it anyway";
        return Ok(refused(request, why));
    }
    let stop = async {
        let stopped: Value = screen(request, "stop").call("", ()).await?;
        Ok(request.ok(state(request, json!({"stopped": stopped}), false).await?))
    };
    answer(request, stop.await)
}

/// The names that this connection got. A client can also have a connection that Python cannot keep in this table.
async fn own_viewers<'a>(transport: &Live<'a>) -> Step<Live<'a>> {
    let all = transport.other("tui_gateway.server:_minted_viewer_ids");
    let empty = new("builtins:set", (), json!({}));
    let own = async {
        let transport = transport.make("", ()).await?;
        all.part_of("setdefault", (transport, empty)).await
    };
    match own.await {
        Err(error) if error.is("builtins:TypeError") => {
            transport
                .other("tui_gateway.server:_unweakable_minted_ids")
                .part("")
                .await
        }
        own => own,
    }
}

/// A ticket for the pictures of the screen. It is for one use in the next 30 seconds, and it names the profile.
async fn observe(request: &Request<'_>) -> Step<Value> {
    let any = &request.any;
    let make = async {
        let place: Value = screen(request, "rfb_socket_path").call("", ()).await?;
        if place.is_null()
            && !is_true(
                &screen(request, "sandbox_screen_running")
                    .call("", ())
                    .await?,
            )
        {
            let why = "this profile's Bot Desktop is not running; call display.start first";
            return Ok(request.no(ERROR, why));
        }
        let viewer: String = request
            .server("_mint_viewer_id")
            .call("", [request.text("viewer_id")])
            .await?;
        let home = any
            .other("hermes_constants:get_hermes_home")
            .part_of("", ())
            .await?;
        let home = new("builtins:str", [home], json!({}));
        let mut extra = json!({"hermes_home": home, "viewer_id": viewer});
        // A viewer in a browser ends with the login of its window.
        let transport = request.server("current_transport").make("", ()).await?;
        let socket = match transport {
            Some(transport) => transport.child("ws").await?,
            None => None,
        };
        let admission = any.other("hermes_cli.web_session_sockets:admission_of");
        let admission = admission.make("", [socket]).await?;
        if let Some(admission) = admission {
            extra["admitted_with"] = json!(admission);
        }
        let named = json!({"user_id": format!("display:{viewer}"), "provider": "bot-desktop", "extra": extra});
        let ticket = any.other("hermes_cli.dashboard_auth.ws_tickets:mint_ticket");
        let ticket: Value = ticket.call_named("", (), named).await?;
        let first = json!({"ticket": ticket, "path": "/api/display/ws", "viewer_id": viewer});
        Ok(request.ok(state(request, first, true).await?))
    };
    answer(request, make.await)
}

/// The answer of a person to a new picture of the container: take it, or keep the old one.
async fn switch_image(request: &Request<'_>) -> Step<Value> {
    let of = |name: &str| {
        request
            .any
            .other(&format!("hermes_cli.sandbox_image_switch:{name}"))
    };
    let Some(waiting) = of("pending").make("", ()).await? else {
        let why = "no sandbox image switch is pending for this profile";
        return Ok(request.no(ERROR, why));
    };
    let is_yes = request.params.get("approve").is_none_or(is_true);
    let image: Value = of("decide")
        .call_named("", [waiting], json!({"approve": is_yes}))
        .await?;
    Ok(request.ok(state(request, json!({"docker_image": image}), true).await?))
}

/// Installs the programs for a screen in the background. The app follows the lines.
async fn install(request: &Request<'_>) -> Step<Value> {
    let any = &request.any;
    if !is_true(&screen(request, "is_supported_host").call("", ()).await?) {
        return Ok(request.no(ERROR, "Bot Desktop runs on Linux gateway hosts only"));
    }
    if is_true(&screen(request, "in_sandbox").call("", ()).await?) {
        let why = "this profile's screen lives inside the terminal backend's sandbox; give that sandbox an image with \
                   the desktop stack (nousresearch/hermes-sandbox:desktop) instead of installing on the gateway host";
        return Ok(request.no(ERROR, why));
    }
    let command = async || {
        screen(request, "install_command")
            .call::<Value>("", ())
            .await
    };
    if command().await?.is_null() {
        let why = "no supported package manager (apt-get, dnf, pacman) on this host";
        return Ok(request.no(ERROR, why));
    }
    let profile: String = any.function("hermes_constants:hermes_home_key", ()).await?;
    let caller = any
        .other("tui_gateway.transport:current_transport")
        .make("", ())
        .await?;
    // Only the client that wants the install can answer the question for the password.
    let known = json!({"profile_key": profile, "caller": caller});
    let ask = any.callback(ASK, known, &[]).await?;
    let known = json!({"profile_key": profile});
    let line = any.callback(LINE, known, &["text"]).await?;
    // The thread has the profile and the connection of this request.
    let context = any
        .other("contextvars:copy_context")
        .part_of("", ())
        .await?;
    let known = json!({"profile_key": profile, "ask": ask, "line": line});
    let run = any.callback(RUN, known, &[]).await?;
    // Two fast clicks cannot both start an install.
    let claim = any
        .other("bots.desktop.install:claim")
        .call::<Value>("", ())
        .await;
    match claim {
        Err(error) if is_a(any, &error, &["bots.desktop.install:InstallBusy"]).await? => {
            return Ok(request.no(ERROR, error.text()));
        }
        claim => claim.map(drop)?,
    }
    let named = json!({
        "target": context.part("run").await?, "args": Tuple { items: [run] },
        "name": format!("bot-desktop-install:{profile}"), "daemon": true,
    });
    let thread = any
        .other("threading:Thread")
        .part_of_named("", (), named)
        .await?;
    thread.call::<()>("start", ()).await?;
    let answer = json!({"started": true, "command": command().await?, "profile_key": profile});
    Ok(request.ok(answer))
}

async fn tell(any: &Live<'_>, event: &str, payload: Value) -> Step<()> {
    any.function::<Value>(
        "tui_gateway.server:_broadcast_global_event",
        (event, payload),
    )
    .await
    .map(drop)
}

async fn tell_line(profile: &Live<'_>, line: &str) -> Step<()> {
    tell(
        profile,
        "display.install.log",
        json!({"profile_key": profile, "line": line}),
    )
    .await
}

async fn run(profile: &Live<'_>, ask: &Live<'_>, line: &Live<'_>) -> Step<()> {
    let install = profile.other("bots.desktop.install:install_packages");
    let named = json!({"ask_password": ask, "on_line": line, "claimed": true});
    let code = match except(install.call_named::<Value>("", (), named).await)? {
        Ok(code) => code,
        Err(error) => {
            line.call::<Value>("", [format!("install failed: {}", error.text())])
                .await?;
            1.into()
        }
    };
    let state = profile
        .other("tui_gateway.server:_display_snapshot")
        .make("", ())
        .await?;
    let payload = json!({"profile_key": profile, "code": code, "status": state});
    tell(profile, "display.install.done", payload).await
}

/// Why this name cannot have the mouse: this connection did not get it. Without this, a made-up name could take the
/// mouse from a person.
async fn foreign(request: &Request<'_>, viewer: &str) -> Step<Option<Value>> {
    request
        .server("_foreign_viewer_id")
        .call("", (&request.id, viewer))
        .await
}

async fn shown(request: &Request<'_>, now: &Live<'_>) -> Step<Value> {
    let view = lease(request, "public_view").make("", [now]).await?;
    Ok(request.ok(json!({"lease": view})))
}

async fn take(request: &Request<'_>) -> Step<Value> {
    let viewer = request.text("viewer_id");
    if viewer.is_empty() {
        return Ok(request.no(ERROR, "viewer_id required"));
    }
    if let Some(refused) = foreign(request, &viewer).await? {
        return Ok(refused);
    }
    // The use comes first. A check for a screen without use could else end it for the person who just took it.
    screen(request, "touch_activity")
        .call::<Value>("", ())
        .await?;
    let reason = request.get("reason");
    let reason = if is_true(reason) {
        crate::python::str_of(reason)
    } else {
        String::new()
    };
    let take = lease(request, "acquire");
    let now = take
        .part_of_named("", [viewer], json!({"reason": reason}))
        .await?;
    shown(request, &now).await
}

async fn give_back(request: &Request<'_>) -> Step<Value> {
    let viewer = Some(request.text("viewer_id")).filter(|viewer| !viewer.is_empty());
    let is_forced = request.is_set("force");
    if let Some(viewer) = viewer.as_deref().filter(|_| !is_forced)
        && let Some(refused) = foreign(request, viewer).await?
    {
        return Ok(refused);
    }
    // A client that lost its name must not take the mouse from another one by accident.
    let named = json!({"unless_human": viewer.is_none() && !is_forced});
    let now = lease(request, "release")
        .part_of_named("", [&viewer], named)
        .await?;
    if viewer.is_none() && is_human(request, &now).await? {
        let why = "viewer_id required to release another viewer's lease (or pass force: true)";
        return Ok(refused(request, why));
    }
    shown(request, &now).await
}

/// Another program can also change who has the mouse. A thread looks at the files of all profiles, once for the whole
/// gateway.
async fn watch(started: &Live<'_>) -> Step<()> {
    if started.call("is_set", ()).await? {
        return Ok(());
    }
    started.call::<()>("set", ()).await?;
    let seen = started
        .callback(SEEN, json!({}), &["profile_key", "lease"])
        .await?;
    started
        .function::<Value>("bots.desktop.lease:on_change", [seen])
        .await?;
    let work = started.callback(LOOP, json!({}), &[]).await?;
    let named = json!({"target": work, "name": "hermes-lease-watcher", "daemon": true});
    let thread = started
        .other("threading:Thread")
        .part_of_named("", (), named)
        .await?;
    thread.call("start", ()).await
}

async fn poll(any: &Live<'_>) -> Step<()> {
    let server = |name: &str| any.other(&format!("tui_gateway.server:{name}"));
    loop {
        let look = async {
            for name in [
                "_poll_lease_files",
                "_poll_idle_screens",
                "_poll_runtime_files",
            ] {
                server(name).call::<Value>("", ()).await?;
            }
            Ok(())
        };
        if let Err(error) = except(look.await)? {
            let module = "tui_gateway.methods_display_watch";
            log_error(any, module, "debug", "lease watcher poll failed", &error).await?;
        }
        any.function::<Value>("time:sleep", [server("_LEASE_POLL_S")])
            .await?;
    }
}
