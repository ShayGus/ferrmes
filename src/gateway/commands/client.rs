//! The connection of one client, such as the terminal or the desktop app. It checks each request, gives it to the part
//! of the gateway that does the work, and answers it.

mod close;
mod open;
mod refusals;
mod turns;

use serde::Deserialize;
use serde_json::{Map, Value, json};
use uuid::Uuid;

pub(super) use {open::start, turns::not_open};

use self::refusals::{failed, no_storage, refused};
use super::{
    loose::to_text,
    step::{Explain, Step, except, reason, refusal},
};
use crate::gateway::rules::{
    HermesError, Rule,
    live::Live,
    values::{Set, Tuple, is_true},
};

pub(super) const OF_OPEN: &[Rule] = open::RULES;
pub(super) const OF_TURNS: &[Rule] = turns::RULES;
pub(super) const OF_CLOSE: &[Rule] = close::RULES;
pub(super) const OF_REFUSALS: &[Rule] = refusals::RULES;

/// A method of the connection that only gives the request to another part of the gateway.
macro_rules! forward {
    ($name:literal, $to:literal, |$client:ident| $args:expr) => {
        forward!($name, $to, |$client| $args, json!({}))
    };
    ($name:literal, $to:literal, |$client:ident| $args:expr, $named:expr) => {
        function!($name, |call| {
            let $client = Live::argument(&call, "self");
            let args = $args;
            let done = $client.other($to).make_named("", args, $named).await;
            done.map(|done| json!(done))
        })
        .in_step()
    };
}

pub(super) const RULES: &[Rule] = &[
    function!(
        "gateway.session_controls:AuthorityConnection.__init__",
        |call| {
            let client = Live::argument(&call, "self");
            let operator = call.get::<Value>("operator")? == true;
            let made = connect(&client, call.get("identity")?, operator).await;
            made.map(|()| Value::Null)
        }
    ),
    function!(
        "gateway.session_controls:AuthorityConnection.host_scoped",
        |call| { is_for_all_profiles(&Live::argument(&call, "self")).await }
    ),
    function!(
        "gateway.session_controls:AuthorityConnection.client",
        |call| { label(&Live::argument(&call, "self")).await }
    ),
    function!(
        "gateway.session_controls:AuthorityConnection.explicit_attachments_client",
        |call| { names_its_files(&Live::argument(&call, "self")).await }
    ),
    function!(
        "gateway.session_controls:AuthorityConnection._sibling_for",
        |call| {
            let client = Live::argument(&call, "self");
            let other = of_profile(&client, call.get("profile")?).await;
            other.map(|other| json!(other))
        }
    ),
    function!(
        "gateway.session_controls:AuthorityConnection.serving_connection",
        |call| {
            let client = Live::argument(&call, "self");
            let profile = profile_in(&call.get("params")?);
            let serving = serving(&client, profile).await;
            serving.map(|serving| json!(serving))
        }
    ),
    function!(
        "gateway.session_controls:AuthorityConnection.awaits_profile_start",
        |call| {
            let client = Live::argument(&call, "self");
            let request: Value = call.get("request")?;
            let profile = profile_in(request.get("params").unwrap_or(&Value::Null));
            starting(&client, profile).await
        }
    ),
    function!(
        "gateway.session_controls:AuthorityConnection.handlers",
        |call| { handlers(&Live::argument(&call, "self")).await }
    ),
    function!(
        "gateway.session_controls:AuthorityConnection.dispatch",
        |call| {
            let client = Live::argument(&call, "self");
            dispatch(&client, call.get("request")?).await
        }
    )
    .in_step(),
    function!("gateway.session_controls:display_projection", |call| {
        let any = Live::argument(&call, "history");
        let named = json!({
            "profile_home": any.given("profile_home"), "image_urls": any.given("image_urls"),
        });
        lines(&any, call.get("history")?, named).await
    }),
    forward!(
        "gateway.session_controls:AuthorityConnection.a2a_forward",
        "gateway.session_a2a:forward",
        |client| (&client, client.given("params"))
    ),
    forward!(
        "gateway.session_controls:AuthorityConnection.kanban_run",
        "gateway.session_kanban:run_task",
        |client| (&client, client.given("params"))
    ),
    forward!(
        "gateway.session_controls:AuthorityConnection.cron_recover",
        "gateway.session_cron:rpc",
        |client| (&client, "recover", client.given("params"))
    ),
    forward!(
        "gateway.session_controls:AuthorityConnection.cron_submit",
        "gateway.session_cron:rpc",
        |client| (&client, "submit", client.given("params"))
    ),
    forward!(
        "gateway.session_controls:AuthorityConnection.cron_status",
        "gateway.session_cron:rpc",
        |client| (&client, "status", client.given("params"))
    ),
    forward!(
        "gateway.session_controls:AuthorityConnection.cron_cancel",
        "gateway.session_cron:rpc",
        |client| (&client, "cancel", client.given("params"))
    ),
    forward!(
        "gateway.session_controls:AuthorityConnection.bot_roster",
        "gateway.session_bot:relay_operation",
        |client| (&client, "roster", client.given("params"))
    ),
    forward!(
        "gateway.session_controls:AuthorityConnection.bot_outbox",
        "gateway.session_bot:relay_operation",
        |client| (&client, "outbox", client.given("params"))
    ),
    forward!(
        "gateway.session_controls:AuthorityConnection.bot_reply",
        "gateway.session_bot:relay_operation",
        |client| (&client, "reply", client.given("params"))
    ),
    forward!(
        "gateway.session_controls:AuthorityConnection.bot_deliver",
        "gateway.session_bot:deliver",
        |client| (&client, client.given("params"))
    ),
    forward!(
        "gateway.session_controls:AuthorityConnection.bot_settle",
        "gateway.session_bot:settle",
        |client| (&client, client.given("params"))
    ),
    forward!(
        "gateway.session_controls:AuthorityConnection.bot_cancel",
        "gateway.session_bot_cancel:cancel",
        |client| (&client, client.given("params"))
    ),
    forward!(
        "gateway.session_controls:AuthorityConnection.worker_register",
        "gateway.session_worker:worker_request",
        |client| (&client, client.given("ref"), client.given("params")),
        json!({"operation": "register"})
    ),
    forward!(
        "gateway.session_controls:AuthorityConnection.worker_adopt",
        "gateway.session_worker:worker_request",
        |client| (&client, client.given("ref"), client.given("params")),
        json!({"operation": "adopt"})
    ),
    forward!(
        "gateway.session_controls:AuthorityConnection.worker_persist",
        "gateway.session_worker:worker_request",
        |client| (&client, client.given("ref"), client.given("params")),
        json!({"operation": "persist"})
    ),
    forward!(
        "gateway.session_controls:AuthorityConnection.slash_exec",
        "gateway.session_commands:execute_command",
        |client| (&client, client.given("ref"), client.given("params"))
    ),
    forward!(
        "gateway.session_controls:AuthorityConnection.command_dispatch",
        "gateway.session_commands:execute_command",
        |client| (&client, client.given("ref"), client.given("params")),
        json!({"dispatch": true})
    ),
    forward!(
        "gateway.session_controls:AuthorityConnection.command_observe",
        "gateway.session_commands:observe_command",
        |client| (&client, client.given("ref"), client.given("params"))
    ),
    forward!(
        "gateway.session_controls:AuthorityConnection.command_catalog",
        "gateway.session_discovery:discover_commands",
        |client| (
            client.given("self.authority"),
            client.given("self.actor"),
            client.given("params")
        )
    ),
    forward!(
        "gateway.session_controls:AuthorityConnection.plugins_list",
        "gateway.session_discovery:list_plugins",
        |client| (
            client.given("self.authority"),
            client.given("self.actor"),
            client.given("params")
        )
    ),
    forward!(
        "gateway.session_controls:AuthorityConnection.slash_completions",
        "gateway.session_discovery:discover_commands",
        |client| (
            client.given("self.authority"),
            client.given("self.actor"),
            client.given("params")
        ),
        json!({"completion": true})
    ),
    forward!(
        "gateway.session_controls:AuthorityConnection.setup_status",
        "gateway.session_readiness:readiness",
        |client| (
            client.given("self.authority"),
            client.given("self.actor"),
            client.given("params")
        ),
        json!({"runtime": false})
    ),
    forward!(
        "gateway.session_controls:AuthorityConnection.setup_runtime_check",
        "gateway.session_readiness:readiness",
        |client| (
            client.given("self.authority"),
            client.given("self.actor"),
            client.given("params")
        ),
        json!({"runtime": true})
    ),
];

/// The requests that never had a profile. The gateway knows which profile it is.
const WITHOUT_PROFILE: [&str; 20] = [
    "session.create",
    "session.list",
    "session.info",
    "session.resume",
    "session.detach",
    "prompt.submit",
    "prompt.receipt",
    "prompt.cancel",
    "prompt.resolve_unknown",
    "prompt.recheck_detached_hold",
    "prompt.steer_queued",
    "prompt.replace_queued",
    "prompt.resume_queue",
    "session.interrupt",
    "session.events.since",
    "session.mutate",
    "session.stats",
    "session.account_usage",
    "approval.respond",
    "clarify.respond",
];

/// Where a request goes.
#[derive(Clone, Copy)]
enum Route {
    /// To a method of the connection.
    Own(&'static str),
    /// To this function.
    To(&'static str),
    /// To a function that this module gives.
    Of(&'static str),
}

const ROUTES: &[(&str, Route)] = &[
    ("session.create", Route::Own("create")),
    ("ping", Route::Own("ping")),
    ("runtime.describe", Route::Own("describe")),
    ("commands.catalog", Route::Own("command_catalog")),
    ("complete.slash", Route::Own("slash_completions")),
    ("plugins.list", Route::Own("plugins_list")),
    ("command.observe", Route::Own("command_observe")),
    ("slash.exec", Route::Own("slash_exec")),
    ("command.dispatch", Route::Own("command_dispatch")),
    ("session.list", Route::Own("list_sessions")),
    ("session.info", Route::Own("info")),
    ("session.mutate", Route::Own("mutate")),
    ("bot_relay.deliver", Route::Own("bot_deliver")),
    ("bot_relay.settle", Route::Own("bot_settle")),
    ("bot_relay.cancel", Route::Own("bot_cancel")),
    ("bot_relay.roster.sync", Route::Own("bot_roster")),
    ("bot_relay.outbox.drain", Route::Own("bot_outbox")),
    ("bot_relay.reply", Route::Own("bot_reply")),
    ("a2a.forward", Route::Own("a2a_forward")),
    ("kanban.run", Route::Own("kanban_run")),
    ("cron.submit", Route::Own("cron_submit")),
    ("cron.status", Route::Own("cron_status")),
    ("cron.cancel", Route::Own("cron_cancel")),
    ("cron.recover", Route::Own("cron_recover")),
    ("worker.register", Route::Own("worker_register")),
    ("worker.adopt", Route::Own("worker_adopt")),
    ("worker.persist", Route::Own("worker_persist")),
    ("setup.status", Route::Own("setup_status")),
    ("setup.runtime_check", Route::Own("setup_runtime_check")),
    ("session.resume", Route::Own("resume")),
    ("session.detach", Route::Own("detach")),
    ("prompt.submit", Route::Own("submit")),
    ("prompt.receipt", Route::Own("receipt")),
    ("prompt.cancel", Route::Own("cancel")),
    ("prompt.resolve_unknown", Route::Own("resolve_unknown")),
    ("session.interrupt", Route::Own("interrupt")),
    ("session.events.since", Route::Own("events_since")),
    ("approval.respond", Route::Own("respond")),
    ("clarify.respond", Route::Own("respond_clarify")),
    (
        "image.attach_bytes",
        Route::To("gateway.session_images:attach_bytes"),
    ),
    (
        "media.attach_bytes",
        Route::To("gateway.session_images:attach_bytes"),
    ),
    (
        "complete.path",
        Route::To("gateway.session_complete_path:complete_path"),
    ),
    ("session.prune", Route::To("gateway.session_prune:prune")),
    ("session.stats", Route::To("gateway.session_usage:stats")),
    (
        "session.account_usage",
        Route::To("gateway.session_usage:account_usage"),
    ),
    (
        "session.active_list",
        Route::To("gateway.session_active_list:active_list"),
    ),
    (
        "session.automation",
        Route::To("gateway.session_viewer_automation:automation"),
    ),
    (
        "message.react",
        Route::To("gateway.session_reactions:react"),
    ),
    (
        "clarify.lock",
        Route::To("gateway.session_clarify_lock:clarify_lock"),
    ),
    (
        "session.control",
        Route::To("gateway.session_control_actions:control"),
    ),
    (
        "session.redirect",
        Route::Of("gateway.session_busy_controls"),
    ),
    ("session.steer", Route::Of("gateway.session_busy_controls")),
    (
        "prompt.recheck_detached_hold",
        Route::Of("gateway.session_queued_controls"),
    ),
    (
        "prompt.replace_queued",
        Route::Of("gateway.session_queued_controls"),
    ),
    (
        "prompt.resume_queue",
        Route::Of("gateway.session_queued_controls"),
    ),
    (
        "prompt.steer_queued",
        Route::Of("gateway.session_queued_controls"),
    ),
    ("config.get", Route::Of("gateway.session_config")),
    ("model.options", Route::Of("gateway.session_config")),
    ("config.set", Route::Of("gateway.session_tui_config")),
    ("approval.pending", Route::Of("gateway.session_ancillary")),
    ("approval.received", Route::Of("gateway.session_ancillary")),
    ("file.attach", Route::Of("gateway.session_ancillary")),
    ("process.kill", Route::Of("gateway.session_ancillary")),
    ("process.list", Route::Of("gateway.session_ancillary")),
    ("process.stop", Route::Of("gateway.session_ancillary")),
    ("reload.mcp", Route::Of("gateway.session_ancillary")),
    (
        "session.control.read",
        Route::Of("gateway.session_ancillary"),
    ),
    ("skills.reload", Route::Of("gateway.session_ancillary")),
    ("subagent.interrupt", Route::Of("gateway.session_ancillary")),
    ("subagent.list", Route::Of("gateway.session_ancillary")),
    ("subagent.steer", Route::Of("gateway.session_ancillary")),
    ("subagent.tail", Route::Of("gateway.session_ancillary")),
    ("tools.show", Route::Of("gateway.session_ancillary")),
    ("shell.exec", Route::Of("gateway.session_shell")),
    ("delegation.pause", Route::Of("gateway.session_tui_ops")),
    ("reload.env", Route::Of("gateway.session_tui_ops")),
    ("rollback.diff", Route::Of("gateway.session_tui_ops")),
    ("rollback.list", Route::Of("gateway.session_tui_ops")),
    ("rollback.restore", Route::Of("gateway.session_tui_ops")),
    (
        "rollback.session_diff",
        Route::Of("gateway.session_tui_ops"),
    ),
    (
        "session.context_breakdown",
        Route::Of("gateway.session_tui_ops"),
    ),
    ("session.export", Route::Of("gateway.session_tui_ops")),
    ("session.history", Route::Of("gateway.session_tui_ops")),
    ("session.save", Route::Of("gateway.session_tui_ops")),
    ("preview.restart", Route::Of("gateway.session_tui_side")),
    ("prompt.background", Route::Of("gateway.session_tui_side")),
    ("prompt.btw", Route::Of("gateway.session_tui_side")),
    ("client.activity", Route::Of("gateway.session_hello")),
    ("client.capabilities", Route::Of("gateway.session_hello")),
    ("client.hello", Route::Of("gateway.session_hello")),
    ("llm.oneshot", Route::Of("gateway.session_llm_oneshot")),
    (
        "bot_delivery.list",
        Route::Of("gateway.session_teammate_waits"),
    ),
    (
        "prompt.history.add",
        Route::Of("gateway.session_prompt_history"),
    ),
    (
        "prompt.history.list",
        Route::Of("gateway.session_prompt_history"),
    ),
    (
        "connection.respond",
        Route::Of("gateway.session_connections"),
    ),
    (
        "connectors.connect",
        Route::Of("gateway.session_connections"),
    ),
    (
        "connectors.operation.status",
        Route::Of("gateway.session_connections"),
    ),
    (
        "connectors.operation.wake",
        Route::Of("gateway.session_connections"),
    ),
    ("handoff.fail", Route::Of("gateway.session_handoff")),
    ("handoff.request", Route::Of("gateway.session_handoff")),
    ("handoff.state", Route::Of("gateway.session_handoff")),
    (
        "onboarding.set_run",
        Route::Of("gateway.session_onboarding"),
    ),
    ("onboarding.skip", Route::Of("gateway.session_onboarding")),
    ("onboarding.start", Route::Of("gateway.session_onboarding")),
    ("onboarding.state", Route::Of("gateway.session_onboarding")),
    (
        "session.transcript",
        Route::Of("gateway.session_stored_reads"),
    ),
    ("inbox.list", Route::Of("gateway.session_inbox")),
    ("inbox.read", Route::Of("gateway.session_inbox")),
    ("session.worktrees", Route::Of("gateway.session_worktrees")),
];

fn route(method: &str) -> Option<Route> {
    let found = ROUTES.iter().find(|(name, _)| *name == method);
    found.map(|(_, route)| *route)
}

/// The function that does the work of a request, with the connection in it.
async fn handler<'a>(client: &Live<'a>, method: &str, route: Route) -> Step<Live<'a>> {
    match route {
        Route::Own(name) => client.part(name).await,
        Route::To(name) => {
            let named = if method == "media.attach_bytes" {
                json!({"media": true})
            } else {
                json!({})
            };
            let bind = client.other("functools:partial");
            bind.part_of_named("", (client.other(name), client), named)
                .await
        }
        Route::Of(module) => {
            let all = client.other(&format!("{module}:handlers"));
            let all = all.part_of("", [client]).await?;
            all.part_of("__getitem__", [method]).await
        }
    }
}

/// The function of a subclass, which can answer more requests.
async fn of_subclass<'a>(client: &Live<'a>, method: &str) -> Step<Option<Live<'a>>> {
    let known = client.other("gateway.session_controls:AuthorityConnection.handlers");
    if client
        .part("__class__.handlers")
        .await?
        .same(&known)
        .await?
    {
        return Ok(None);
    }
    client
        .part_of("handlers", ())
        .await?
        .make("get", [method])
        .await
}

/// All requests that a client can send, each with its function.
async fn handlers(client: &Live<'_>) -> Step<Value> {
    let mut all = Map::new();
    for (method, route) in ROUTES {
        let handler = handler(client, method, *route).await?;
        all.insert((*method).to_owned(), json!(handler));
    }
    Ok(all.into())
}

/// `is_operator` comes from the check of the connection, and never from what the client says.
async fn connect(client: &Live<'_>, identity: Map<String, Value>, is_operator: bool) -> Step<()> {
    let authority = client.given("authority");
    let of_gateway: Value = authority.field("instance_id").await?;
    let of_profile: Value = authority.field("profile_id").await?;
    let mut capabilities: Vec<String> = match identity.get("capabilities") {
        Some(given) => {
            let list = "builtins:list";
            client.function(list, [given]).await?
        }
        None => ["read", "submit", "control", "approve", "respond", "create"]
            .iter()
            .filter(|name| **name != "create" || !identity.is_empty())
            .map(|name| format!("session:{name}"))
            .collect(),
    };
    capabilities.retain(|name| name != "session:operator");
    if is_operator {
        capabilities.push("session:operator".to_owned());
    }
    let is_here = identity
        .get("instance_id")
        .is_none_or(|id| *id == of_gateway);
    if !identity.get("user_id").is_some_and(is_true) || !is_here {
        capabilities.clear();
    }
    let subject = "gateway.owner_identity:principal_subject";
    let who = client.given("identity");
    let subject: Value = client.function(subject, [&who]).await?;
    let id = Uuid::new_v4().simple().to_string();
    let capabilities = Set {
        items: capabilities,
        is_frozen: true,
    };
    let actor = client.other("gateway.session_contract:SessionActor");
    let profile = identity.get("profile_id").unwrap_or(&of_profile);
    let known = (subject, profile, capabilities, &id);
    let actor = actor.part_of("", known).await?;
    let bind = "gateway.session_local_migration:bind_native_transport";
    client
        .function::<Value>(bind, (&authority, &actor, &who))
        .await?;
    let transport = client.given("transport");
    let is_native = identity
        .get("native_bootstrap")
        .is_some_and(|native| *native == true);
    let empty = Set::<Value> {
        items: Vec::new(),
        is_frozen: false,
    };
    let fields = json!({
        "authority": authority, "transport": transport, "actor": actor,
        "native_owner": is_native, "subscriptions": {},
        "_canonical_attachments": false,
        // The files that a client gave before its message, for each chat.
        "staged_images": {},
        // The files that went with a message. The same message can come again.
        "_admitted_staged": {},
        // The last event that a client saw, for each chat.
        "replay_cursors": {},
        // The chats that the client had before its connection broke.
        "reconnects": empty,
        // The chats that the client left open in the background.
        "handed_back": empty,
        "_identity": who, "_operator": client.given("operator"), "_siblings": {},
    });
    client
        .call_named::<Value>("__dict__.update", (), fields)
        .await?;
    let events = authority.part("events").await?;
    events.call::<Value>("__setitem__", (id, transport)).await?;
    Ok(())
}

/// Whether the client may speak for each profile of this gateway, as the desktop app does.
async fn is_for_all_profiles(client: &Live<'_>) -> Step<bool> {
    let scope = client
        .call::<Value>("_identity.get", ["profile_scope"])
        .await?;
    Ok(scope == "host")
}

/// The name that the client gave itself, if it is a good one.
async fn label(client: &Live<'_>) -> Step<Value> {
    let label = client.part("transport").await?;
    let label: Option<Value> = label.known_field("client_identity").await?;
    let Some(label) = label else {
        return Ok(Value::Null);
    };
    let check = "gateway.session_client:client_problem";
    let problem: Value = client.function(check, [&label]).await?;
    Ok(if problem.is_null() {
        label
    } else {
        Value::Null
    })
}

/// Whether the client says with each message which files go with it.
async fn names_its_files(client: &Live<'_>) -> Step<bool> {
    let own: Option<Value> = client.known_field("_canonical_attachments").await?;
    if own.is_some_and(|own| is_true(&own)) {
        return Ok(true);
    }
    let transport = client.part("transport").await?;
    let given: Option<Value> = transport.known_field("canonical_attachments").await?;
    if given.is_some_and(|given| is_true(&given)) {
        return Ok(true);
    }
    let label: Value = client.field("client").await?;
    let kind = label.get("kind").and_then(Value::as_str);
    Ok(kind.is_some_and(|kind| ["desktop", "webapp", "tui"].contains(&kind)))
}

/// The profile that a request names. An empty one counts as none.
fn profile_in(params: &Value) -> Option<String> {
    let profile = params.get("profile")?.as_str()?;
    (!profile.is_empty()).then(|| profile.to_owned())
}

async fn is_home(any: &Live<'_>, profile: &str, home: &Value) -> Step<bool> {
    let home = any.made_by("pathlib:Path", [home]).await?;
    let check = "hermes_cli.profiles:profile_matches_home";
    Ok(is_true(&any.function(check, (profile, home)).await?))
}

/// The profiles that this gateway serves.
async fn served<'a>(client: &Live<'a>) -> Step<Option<Live<'a>>> {
    match client.child("authority.runner").await? {
        Some(runner) => runner.child("session_authorities").await,
        None => Ok(None),
    }
}

/// The connection of this client to another profile. `None` is the own profile. A client that may speak only for its
/// own profile never gets another one.
async fn of_profile<'a>(client: &Live<'a>, profile: String) -> Step<Option<Live<'a>>> {
    let authority = client.part("authority").await?;
    let own: Value = authority.field("profile_id").await?;
    if is_home(client, &profile, &own).await? {
        return Ok(None);
    }
    if !is_true(&client.field("host_scoped").await?) {
        return Err(refusal("profile_mismatch"));
    }
    let Some(all) = served(client).await? else {
        return Err(refusal("profile_mismatch"));
    };
    let list = client.other("builtins:list").part_of("", [&all]).await?;
    for index in 0..list.length().await? {
        let other = list.part_of("__getitem__", [index]).await?;
        if other.same(&authority).await? {
            continue;
        }
        let id: Value = other.field("profile_id").await?;
        if is_home(client, &profile, &id).await? {
            return connection_to(client, &other, id).await.map(Some);
        }
    }
    if !all.call::<Value>("starting", [&profile]).await?.is_null() {
        let why = "the profile is still starting";
        return Err(refusal("runtime_draining").at("profile").explain(why));
    }
    Err(refusal("profile_mismatch"))
}

/// The connection to this profile. A profile that started again gets a new one, because the old one refuses all.
async fn connection_to<'a>(client: &Live<'a>, other: &Live<'a>, id: Value) -> Step<Live<'a>> {
    let known = client.part("_siblings").await?;
    let old = known.make("get", [&id]).await?;
    if let Some(old) = &old
        && old.part("authority").await?.same(other).await?
    {
        return Ok(old.clone());
    }
    let who = client.child("_identity").await?;
    let named =
        json!({"profile_id": id, "instance_id": other.field::<Value>("instance_id").await?});
    let copy = client.other("builtins:dict");
    let who = copy.part_of_named("", [who], named).await?;
    let args = (other, client.child("transport").await?, who);
    let named = json!({"operator": client.child("_operator").await?});
    let make = client.other("gateway.session_controls:AuthorityConnection");
    let new = make.part_of_named("", args, named).await?;
    known.call::<Value>("__setitem__", (id, &new)).await?;
    if let Some(old) = old {
        let retire = "gateway.session_controls:_retire_sibling";
        client.function::<Value>(retire, [old]).await?;
    }
    Ok(new)
}

/// The connection that answers a request for this profile. `None` means that the gateway refuses it.
async fn serving<'a>(client: &Live<'a>, profile: Option<String>) -> Step<Option<Live<'a>>> {
    let Some(profile) = profile else {
        return Ok(Some(client.clone()));
    };
    match client.make("_sibling_for", [profile]).await {
        Ok(other) => Ok(other.or_else(|| Some(client.clone()))),
        Err(error) if reason(&error).is_some() => Ok(None),
        Err(error) => Err(error),
    }
}

/// Whether the request must wait for a profile that starts now. `held` has the profiles for which other requests wait
/// already.
async fn starting(client: &Live<'_>, profile: Option<String>) -> Step<Value> {
    if !is_true(&client.field("host_scoped").await?) {
        return Ok(Value::Null);
    }
    let (Some(profile), Some(all)) = (profile, served(client).await?) else {
        return Ok(Value::Null);
    };
    let held = client
        .made_by("builtins:list", [client.given("held")])
        .await?;
    let held: Vec<Value> = match held {
        Some(held) => held.field("").await?,
        None => Vec::new(),
    };
    for key in held {
        if is_home(client, &profile, &key).await? {
            let items = (key, Value::Null);
            return Ok(json!(Tuple { items }));
        }
    }
    Ok(json!(all.make("starting", [profile]).await?))
}

/// The messages in the form for a person.
async fn lines(any: &Live<'_>, mut history: Vec<Value>, named: Value) -> Step<Value> {
    for row in &mut history {
        if let Some(id) = row.get("row_id").cloned() {
            row["_row_id"] = id;
        }
    }
    let show = any.other("tui_gateway.server:_history_to_messages");
    show.call_named("", [history], named).await
}

/// A request of the client.
#[derive(Deserialize)]
struct Request {
    #[serde(default)]
    id: Value,
    #[serde(default)]
    method: Value,
    #[serde(default)]
    params: Value,
}

async fn dispatch(client: &Live<'_>, request: Request) -> Step<Value> {
    let given = client.given("request");
    let is_answer = "gateway.session_server_requests:is_response_frame";
    if is_true(&client.function(is_answer, [&given]).await?) {
        // The client answers a question of the gateway, and such an answer gets no reply.
        client.call::<Value>("_resolve_response", [given]).await?;
        return Ok(Value::Null);
    }
    let params = if is_true(&request.params) {
        request.params
    } else {
        json!({})
    };
    let Value::Object(params) = params else {
        let data = json!({"reason": "invalid_params"});
        return Ok(failed(&request.id, 4001, "invalid_params", data));
    };
    let runner = client.child("authority.runner").await.or_else(|error| {
        // The object of a test does not always have a runner.
        if error.is("builtins:AttributeError") {
            Ok(None)
        } else {
            Err(error)
        }
    })?;
    let stops = match &runner {
        Some(runner) => runner.known_field::<Value>("_draining").await?,
        None => None,
    };
    let stops = stops.is_some_and(|stops| is_true(&stops));
    let work = Dispatch {
        client,
        runner,
        id: request.id,
        method: request.method,
        profile: client
            .known_field("actor.profile_id")
            .await?
            .unwrap_or_default(),
        params,
    };
    let scope = client.other("tui_gateway.connection_capabilities:owner_draining");
    scope.within("", [stops], work.checked()).await
}

/// One request on its way.
struct Dispatch<'a> {
    client: &'a Live<'a>,
    runner: Option<Live<'a>>,
    id: Value,
    method: Value,
    /// The profile of the client, for the log.
    profile: Value,
    params: Map<String, Value>,
}

impl<'a> Dispatch<'a> {
    async fn refuse(&self, error: &HermesError) -> Step<Value> {
        refused(self.client, &self.id, &self.method, &self.profile, error).await
    }

    fn reply(&self, result: &Value) -> Value {
        json!({"jsonrpc": "2.0", "id": self.id, "result": result})
    }

    async fn is_retired(&self) -> Step<bool> {
        let authority = self.client.part("authority").await?;
        let retired: Option<Value> = authority.known_field("retired").await?;
        Ok(retired.is_some_and(|retired| is_true(&retired)))
    }

    async fn checked(mut self) -> Step<Value> {
        let client = self.client;
        if client.field::<Value>("_operator").await? == true {
            // While the gateway waits for the last turn, a person can answer it, but not change the gateway.
            let check = "gateway.drain_control:ws_method_refused_while_draining";
            let is_refused = client.function(check, (&self.runner, &self.method));
            if is_true(&is_refused.await?) {
                return self.refuse(&refusal("runtime_draining")).await;
            }
        }
        if let Some(profile) = profile_in(&json!({"profile": self.params.get("profile")})) {
            match client.make("_sibling_for", [profile]).await {
                Ok(Some(other)) => return other.call("dispatch", [client.given("request")]).await,
                Ok(None) => {}
                Err(error) if reason(&error).is_some() => return self.refuse(&error).await,
                Err(error) => return Err(error),
            }
            if self
                .method
                .as_str()
                .is_some_and(|method| WITHOUT_PROFILE.contains(&method))
            {
                self.params.shift_remove("profile");
            }
        }
        if self.is_retired().await? {
            return self.refuse(&refusal("runtime_retired")).await;
        }
        let touch = "gateway.session_presence:touch";
        let touched = client.function::<Value>(touch, (client, &self.method, &self.params));
        if let Err(error) = except(touched.await)? {
            let method = to_text(&self.method);
            tracing::debug!("presence touch failed for {method}: {}", error.text());
        }
        self.of_contract().await
    }

    /// Checks the names and the types of the parameters.
    async fn of_contract(mut self) -> Step<Value> {
        let client = self.client;
        let chat = self.params.get("session_id").cloned();
        let chat = chat.unwrap_or_else(|| "".into());
        let find = async |known: &str| {
            let known = client.other(&format!("tui_gateway.contracts.registry:{known}"));
            known.make("get", [&self.method]).await
        };
        let mut contract = find("CANONICAL_METHODS").await?;
        let fallback = if contract.is_none() {
            find("METHODS").await?
        } else {
            None
        };
        if self.method == "session.create"
            && let Some(source) = self
                .params
                .get("source")
                .filter(|source| source.is_string())
        {
            let names = client.other("gateway.session_policy:CREATE_SOURCE_ALIASES");
            let source: Value = names.call("get", (source, source)).await?;
            self.params.insert("source".to_owned(), source);
        }
        if let Some(contract) = &contract {
            let check = "tui_gateway.contracts.registry:canonical_param_problems";
            let problems: Value = client.function(check, (contract, &self.params)).await?;
            if is_true(&problems) {
                let data = json!({"reason": "invalid_params", "fields": problems});
                return Ok(failed(&self.id, 4001, "invalid_params", data));
            }
        }
        contract = contract.or(fallback);
        let profile: Value = client.field("actor.profile_id").await?;
        self.adopt(&chat, &profile).await?;
        let make = client.other("gateway.session_contract:SessionRef");
        let chat_ref = make.part_of("", (&profile, &chat)).await?;
        // The part that does the work can change its parameters.
        let params = client
            .other("builtins:dict")
            .part_of("", [&self.params])
            .await?;
        let done = self.in_scope(&chat_ref, &params, contract.as_ref()).await;
        let error = match done {
            Ok(reply) => return Ok(reply),
            Err(error) => error,
        };
        if reason(&error).is_some() {
            return self.refuse(&error).await;
        }
        let items = (
            client.other("sqlite3:Error"),
            client.other("persistence.core.errors:STORE_FAILURES"),
        );
        let is_of_storage = (&error, Tuple { items });
        let is_of_storage = client.function("builtins:isinstance", is_of_storage);
        if !is_of_storage.await? {
            return Err(error);
        }
        let chat = self.params.get("session_id").unwrap_or(&Value::Null);
        no_storage(client, &self.id, &self.method, &self.profile, chat, &error).await
    }

    /// The first request for a chat that the gateway did not open since its start. The work with the database happens
    /// here in another thread.
    async fn adopt(&self, chat: &Value, profile: &Value) -> Step<()> {
        let authority = self.client.part("authority").await?;
        let field = async |name: &str| authority.known_field::<Value>(name).await;
        let is_text = chat.as_str().is_some_and(|chat| !chat.is_empty());
        if !is_text
            || field("retiring")
                .await?
                .is_some_and(|retiring| is_true(&retiring))
            || field("profile_id").await?.unwrap_or_default() != *profile
        {
            return Ok(());
        }
        let Some(open) = authority.child("sessions").await? else {
            return Ok(());
        };
        if open.call("__contains__", [chat]).await? {
            return Ok(());
        }
        let adopt = "gateway.session_local_adoption:adopt_before_restore";
        let adopted = self.client.function::<Value>(adopt, (&authority, chat));
        adopted.await.map(|_| ())
    }

    /// Does the work with the settings of the profile that owns the chat.
    async fn in_scope(
        &self,
        chat: &Live<'a>,
        params: &Live<'a>,
        contract: Option<&Live<'a>>,
    ) -> Step<Value> {
        let client = self.client;
        let of_connection = ["client.capabilities", "client.activity"];
        let method = self.method.as_str().unwrap_or_default();
        let work = Box::pin(self.answer(chat, params, contract));
        let result = if of_connection.contains(&method) {
            work.await?
        } else {
            let scope = client.other("gateway.session_authorities:async_owner_scope");
            let authority = client.part("authority").await?;
            scope.within("", [authority], work).await?
        };
        let result = match result {
            Answer::Whole(reply) => return Ok(reply),
            Answer::Result(result) => result,
        };
        self.check_accepted(contract).await?;
        let check = "tui_gateway.contracts.registry:check_result";
        client.function::<Value>(check, (contract, &result)).await?;
        Ok(self.reply(&json!(result)))
    }

    async fn check_accepted(&self, contract: Option<&Live<'a>>) -> Step<()> {
        let check = "tui_gateway.contracts.registry:check_params_accepted";
        let checked = self
            .client
            .function::<Value>(check, (contract, &self.params));
        checked.await.map(|_| ())
    }

    async fn answer(
        &self,
        chat: &Live<'a>,
        params: &Live<'a>,
        contract: Option<&Live<'a>>,
    ) -> Step<Answer<'a>> {
        let client = self.client;
        if self.is_retired().await? {
            return Err(refusal("runtime_retired"));
        }
        let groups = client.other("gateway.session_group_controls:GROUP_METHODS");
        let is_of_group = groups.call("__contains__", [&self.method]).await?;
        if is_of_group || self.method == "profiles.list" {
            let run = "gateway.session_group_controls:dispatch_group_control";
            let result = client.made_by(run, (client, &self.method, params)).await?;
            return Ok(Answer::Result(result));
        }
        let method = self.method.as_str().unwrap_or_default();
        let route = route(method);
        if route.is_none() {
            let find = "gateway.session_plugin_rpc:resolve_plugin_rpc";
            if let Some(plugin) = client.made_by(find, (client, &self.method)).await? {
                let run = "gateway.session_plugin_rpc:call_plugin_rpc";
                let args = (client, chat, &self.method, plugin, params);
                let result = client.made_by(run, args).await?;
                return Ok(Answer::Whole(self.reply(&json!(result))));
            }
        }
        let is_foreign = match route {
            Some(Route::Of("gateway.session_connections")) => {
                // A call about an account goes to the older part of the gateway.
                let check = "gateway.session_connections:session_owned";
                !is_true(&client.function(check, [params]).await?)
            }
            _ => false,
        };
        let handler = match route {
            Some(route) if !is_foreign => Some(handler(client, method, route).await?),
            Some(_) => None,
            None => of_subclass(client, method).await?,
        };
        let Some(handler) = handler else {
            let text = "tui_gateway.contracts.registry:unknown_method_message";
            let text: Value = client.function(text, [&self.method]).await?;
            let data = json!({"reason": "unknown_method"});
            let reply = failed(&self.id, -32601, text, data);
            return Ok(Answer::Whole(reply));
        };
        let result = handler.make("", (chat, params)).await?;
        if let Some(later) = &result
            && later
                .is_one_of(&["gateway.session_llm_oneshot:DeferredReply"])
                .await?
        {
            // It answers later, and until then the client can send other requests.
            self.check_accepted(contract).await?;
            let check = client.other("tui_gateway.contracts.registry:check_result");
            let check = client.made_by("functools:partial", (check, contract));
            let started = later.make("start", (client, &self.id, check.await?));
            return Ok(Answer::Whole(json!(started.await?)));
        }
        Ok(Answer::Result(result))
    }
}

enum Answer<'a> {
    /// The complete reply.
    Whole(Value),
    /// The result. It stays in Python.
    Result(Option<Live<'a>>),
}
