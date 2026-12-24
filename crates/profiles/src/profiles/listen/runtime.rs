//! The door of the listener. It lets a request in when the gateway is ready. A session socket comes in with a ticket
//! that works once. The rules here decide who can control the agent, so each case that is not clear is refused.

use serde_json::{Value, json};

use crate::{
    access::ask::{Done, except, is_a, must},
    busy::made,
    python::is_true,
    rules::{Call, HermesError, Rule, live::Live, macros::flow, values::Object},
    turn::tools::{fields, given, inside, run_in, set_all, start_as},
};

macro_rules! api {
    ($name:literal) => {
        concat!("gateway.run_api:", $name)
    };
}

macro_rules! door {
    ($name:literal) => {
        concat!("gateway.run_api:GatewayRuntimeAPI.", $name)
    };
}

const SEND: &str = door!("_serve_session_socket.<locals>.send_watched");
const RECEIVE: &str = door!("_serve.<locals>.receive_admitted");
const ITEM: &str = "operator:getitem";
const SOCKET: &str = "websocket";
const SESSIONS: &str = "/api/ws";
const WAITS: &str = "gateway.drain_control:restart_wait_open";
/// The answer code for "try again later", and the one for "you may not".
const LATER: u16 = 1013;
const FORBIDDEN: u16 = 4403;

const KEPT: &[&str] = &["self", "scope", "receive", "send", "message", "state"];

pub(in crate::profiles) const RULES: &[Rule] = &[
    flow!(api!("ListenerAddressError.__init__"), |call| async {
        let (this, cause) = (Live::argument(call, "self"), Live::argument(call, "cause"));
        let text: Value = cause.field("strerror").await?;
        let text = if is_true(&text) {
            text
        } else {
            made("builtins:str", &[&cause])
        };
        start_as(
            &this,
            "builtins:OSError",
            vec![inside(&cause, "errno"), text],
        )
        .await?;
        this.set("address", given("address")).await
    })
    .keeps(&["self", "cause"]),
    Rule::plain(api!("GatewayDashboardMount.__init__"), &[], |_| {
        fields(&[
            ("runner", given("runner")),
            ("_state", given("state")),
            ("web", Value::Null),
            ("_lock", Value::Null),
            ("_lifespan", Value::Null),
            ("_closed", false.into()),
            ("_replaced_session_token", Value::Null),
            ("_undo_own_sign_in", Value::Null),
            ("_web_import_error", Value::Null),
        ])
    })
    .keeps(&["self", "runner", "state"]),
    flow!(api!("GatewayDashboardMount.__call__"), |call| dashboard(
        call
    ))
    .keeps(KEPT),
    Rule::plain(door!("__init__"), &[], |_| {
        fields(&["app", "runner", "web_app"].map(|name| (name, given(name))))
    })
    .keeps(&["self", "app", "runner", "web_app"]),
    flow!(door!("__call__"), |call| async {
        let (this, scope) = (Live::argument(call, "self"), Live::argument(call, "scope"));
        let args = ["scope", "receive", "send"].map(given);
        if scope.call::<Value>("__getitem__", ["type"]).await? != SOCKET {
            return this.make("_serve", args).await;
        }
        // Each socket counts from its first moment until its end. A restart for new libraries never comes in between.
        let runner = this.part("runner").await?;
        let count = async |change: i64| {
            let now: Option<i64> = runner.known_field("_live_websockets").await?;
            let now = now.unwrap_or_default() + change;
            runner.set("_live_websockets", now).await
        };
        count(1).await?;
        let path: Value = scope.call("get", ["path"]).await?;
        let done = if path == SESSIONS {
            this.make("_serve_session_socket", args).await
        } else {
            this.make("_serve", args).await
        };
        count(-1).await?;
        done
    })
    .keeps(KEPT),
    flow!(door!("_serve_session_socket"), |call| watched(call)).keeps(KEPT),
    flow!(SEND, |call| async {
        let state = Live::argument(call, "state");
        if !state.field("accepted").await? {
            let message = state.given("message");
            let kind: Value = message.call("get", ["type"]).await?;
            let is_accept = (kind == "websocket.accept").into();
            set_all(&state, &[("started", true.into()), ("accepted", is_accept)]).await?;
        }
        let send = state.given("send");
        send.make("", [given("message")]).await.map(drop)
    })
    .keeps(KEPT),
    flow!(door!("_serve"), |call| serve(call)).keeps(KEPT),
    flow!(RECEIVE, |call| async {
        let state = Live::argument(call, "state");
        let message = state.given("receive").make("", ()).await?;
        if is_refused(&state).await? {
            let end = json!({"type": "websocket.disconnect", "code": LATER});
            return Ok(end);
        }
        Ok::<_, HermesError>(json!(message))
    })
    .keeps(KEPT),
];

/// The web app, which starts at its first request.
async fn dashboard(call: &Call) -> Done<()> {
    let (this, scope) = (Live::argument(call, "self"), Live::argument(call, "scope"));
    let kind: Value = scope.call("__getitem__", ["type"]).await?;
    if kind != "http" && kind != SOCKET {
        return Ok(());
    }
    let args = ["scope", "receive", "send"].map(given);
    let web = match except(this.part_of("ensure", ()).await)? {
        Ok(web) => web,
        Err(error) => {
            tracing::error!("Gateway dashboard API failed to load: {}", error.text());
            if kind == SOCKET {
                return close_before(&scope, 1011).await;
            }
            let content = json!({"error": "dashboard_unavailable"});
            return answer(&scope, content, 500, &given("receive")).await;
        }
    };
    let app: Live<'_> = web.part("app").await?;
    app.make("", args).await.map(drop)
}

/// Ends a socket that is not open yet.
async fn close_before(near: &Live<'_>, code: u16) -> Done<()> {
    let end = json!({"type": "websocket.close", "code": code});
    near.given("send").make("", [end]).await.map(drop)
}

async fn answer(near: &Live<'_>, content: Value, status: u16, receive: &Value) -> Done<()> {
    let answer = near.other("starlette.responses:JSONResponse");
    let answer = answer.part_of_named("", [content], json!({"status_code": status}));
    let args = (given("scope"), receive, given("send"));
    answer.await?.make("", args).await.map(drop)
}

/// The server answers a socket that failed before its start with an error and no reason. The reason goes into the log of
/// the gateway.
async fn watched(call: &Call) -> Done<Option<Live<'_>>> {
    let (this, scope) = (Live::argument(call, "self"), Live::argument(call, "scope"));
    let state = this.other("types:SimpleNamespace");
    let state = state
        .part_of_named("", (), json!({"started": false, "accepted": false}))
        .await?;
    let known = json!({"state": state, "send": given("send")});
    let send = this.callback(SEND, known, &["message"]).await?;
    let done = this
        .make("_serve", (given("scope"), given("receive"), send))
        .await;
    let error = match except(done)? {
        Ok(done) => return Ok(done),
        Err(error) => error,
    };
    if !state.field("accepted").await? {
        let mut peer: Value = scope.call("get", ["hermes.gateway_socket_peer"]).await?;
        if !is_true(&peer) {
            peer = scope.call("get", ["client"]).await?;
        }
        let peer: String = scope.function("builtins:str", [peer]).await?;
        let how = if state.field("started").await? {
            "after its handler had refused it"
        } else {
            "with HTTP 500"
        };
        tracing::error!(
            "Gateway refused a session WebSocket upgrade from {peer} {how}: {}: {}",
            error.class_name(),
            error.text()
        );
    }
    Err(error)
}

/// Whether a socket must end now, because the gateway stops or starts again.
async fn is_refused(state: &Live<'_>) -> Done<bool> {
    let runner = state.part("runner").await?;
    let now: Value = state.call("descriptor.__getitem__", ["state"]).await?;
    if now == "ready" && !is_ending(&runner).await? {
        return Ok(false);
    }
    if state.field("allow_draining").await? {
        return Ok(false);
    }
    // Only a socket that came in during the wait for the restart, to answer a question, stays until the end of it.
    if !state.field("admitted_in_wait").await? {
        return Ok(true);
    }
    Ok(!state.function::<bool>(WAITS, [runner]).await?)
}

async fn is_ending(runner: &Live<'_>) -> Done<bool> {
    let is_ending: Value = runner.field("_draining").await?;
    Ok(is_true(&is_ending))
}

/// Lets a request in, or refuses it.
async fn serve(call: &Call) -> Done<Option<Live<'_>>> {
    let (this, scope) = (Live::argument(call, "self"), Live::argument(call, "scope"));
    let (runner, send) = (this.part("runner").await?, given("send"));
    let mut receive = given("receive");
    let descriptor = runner.child("session_runtime_descriptor").await?;
    let kind: Value = scope.call("__getitem__", ["type"]).await?;
    let descriptor = descriptor.filter(|_| kind == "http" || kind == SOCKET);
    let Some(descriptor) = descriptor else {
        return this.make("app", (&scope, receive, send)).await;
    };
    let state: Value = descriptor.call("__getitem__", ["state"]).await?;
    let path: Value = scope.call("__getitem__", ["path"]).await?;
    let is_session = kind == SOCKET && path == SESSIONS;
    let is_late =
        is_session && (state == "draining" || (state == "ready" && is_ending(&runner).await?));
    if !is_late && !scope.function(api!("runtime_ready"), [&runner]).await? {
        let read = made(api!("_restart_wait_read"), &(&runner, &scope));
        let mut is_let_in: bool = scope.function("builtins:bool", [read]).await?;
        if !is_let_in {
            let ticket = scope.other(api!("_restart_wait_socket_ticket"));
            let ticket = ticket.part_of("", (&runner, &scope, &receive)).await?;
            is_let_in = is_true(&ticket.value(0).await?);
            receive = made(ITEM, &(ticket, 1));
        }
        if !is_let_in {
            if kind == SOCKET {
                close_before(&scope, LATER).await?;
            } else {
                let content = json!({"error": "gateway_not_ready", "state": state});
                answer(&scope, content, 503, &receive).await?;
            }
            return Ok(None);
        }
    }
    if kind == "http" && path == "/api/pool/claim" {
        // A gateway of the pool has no person yet. Only this path takes the secret of its start.
        let claim = scope.other("gateway.pool_claim.http:claim_pool_instance");
        let done = claim.part_of("", (&runner, &scope, &receive)).await?;
        return done.make("", (&scope, receive, send)).await;
    }
    // The server can change the address of the client later, so the real one is saved now.
    scope
        .put(
            "",
            "hermes.gateway_socket_peer",
            run_in(&scope, "get", vec!["client".into()]),
        )
        .await?;
    if !is_session {
        let note = "gateway.run_idle_exit:note_client_activity";
        scope.made_by(note, [&runner]).await?;
        return this.make("app", (&scope, receive, send)).await;
    }
    let state = json!({
        "runner": runner, "descriptor": descriptor, "allow_draining": false, "admitted_in_wait": false,
    });
    let state = scope
        .other("types:SimpleNamespace")
        .part_of_named("", (), state);
    let visit = Visit {
        this,
        scope,
        runner,
        state: state.await?,
        is_late,
    };
    visit.serve(&receive).await
}

/// One session socket at the door.
struct Visit<'a> {
    this: Live<'a>,
    scope: Live<'a>,
    runner: Live<'a>,
    /// What the messages of the client look at: whether the socket may stay while the gateway stops.
    state: Live<'a>,
    /// Whether the gateway stops already.
    is_late: bool,
}

impl<'a> Visit<'a> {
    async fn serve(&self, receive: &Value) -> Done<Option<Live<'a>>> {
        let known = json!({"state": self.state, "receive": receive});
        let receive = must(self.state.callback(RECEIVE, known, &[]).await?)?;
        let app = async || {
            let args = (&self.scope, &receive, given("send"));
            self.this.make("app", args).await
        };
        let web = inside(&self.this, "web_app");
        self.scope.put("", "app", &web).await?;
        let settings = self.this.child("web_app.state").await?;
        let socket = self.scope.other("starlette.websockets:WebSocket");
        let socket = socket
            .part_of("", (&self.scope, &receive, given("send")))
            .await?;
        let ticket = "hermes_cli.web_server_boundary:_gateway_ws_ticket_from_subprotocol";
        let ticket = self.scope.other(ticket).part_of("", [&socket]).await?;
        let reason: Value = ticket.value(1).await?;
        let client = socket.child("client").await?;
        let host: Value = match &client {
            Some(client) if client.is_true().await? => client.field("host").await?,
            _ => Value::Null,
        };
        // A ticket of a program on this computer comes from this computer. One from another place is of the web app.
        let is_near = host == "127.0.0.1" || host == "::1";
        let origin: Value = socket.call("headers.get", ["origin"]).await?;
        let is_browser = is_true(&origin);
        if reason == "none" || is_browser || (reason == "ok" && !is_near) {
            if self.is_late
                && !self
                    .browser_may_wait(&socket, &reason, settings.as_ref())
                    .await?
            {
                return close(&socket, LATER).await;
            }
            return app().await;
        }
        if reason != "ok" || !is_near || !self.is_allowed(&socket, settings.as_ref()).await? {
            return close(&socket, FORBIDDEN).await;
        }
        let ticket = made(ITEM, &(&ticket, 0));
        let (grant, is_operator) = match self.redeem(&ticket, "interactive").await? {
            Some(grant) => (grant, true),
            None => match self.redeem(&ticket, "worker-adoption").await? {
                Some(grant) => (grant, false),
                // Another place makes the tickets of a browser, and the web app checks them.
                None if self.is_late => return close(&socket, LATER).await,
                None => return app().await,
            },
        };
        // The door decides this now, and not when the ticket was made. A program that only looks again and again must not
        // hold the turn that the restart waits for.
        let stays = run_in(&grant, "get", vec!["refuse_restart_wait".into()]);
        let waits: Value = self.scope.function(WAITS, [&self.runner]).await?;
        let waits = is_true(&waits) && !self.scope.function("builtins:bool", [stays]).await?;
        let rows = [
            ("allow_draining", (!is_operator).into()),
            ("admitted_in_wait", waits.into()),
        ];
        set_all(&self.state, &rows).await?;
        if is_refused(&self.state).await? {
            return close(&socket, LATER).await;
        }
        let owner = self
            .scope
            .other("gateway.session_authorities:authority_for_profile_id");
        let profile = made(ITEM, &(&grant, "profile_id"));
        let Some(owner) = owner.make("", (&self.runner, profile)).await? else {
            return close(&socket, FORBIDDEN).await;
        };
        // The ticket names the profile, and this connection belongs to the owner of it.
        self.scope
            .put("", "hermes.session_authority", &owner)
            .await?;
        // The ticket is used now. So the client counts from here on, or a gateway without clients could stop.
        let count = self.scope.other("gateway.run_idle_exit:attached_client");
        let work = self.talk(&socket, &grant, &owner, is_operator);
        count.within("", [&self.runner], work).await?;
        Ok(None)
    }

    /// Whether the tab of a browser can come in while the gateway waits for its restart. Its ticket is checked later.
    async fn browser_may_wait(
        &self,
        socket: &Live<'_>,
        reason: &Value,
        settings: Option<&Live<'_>>,
    ) -> Done<bool> {
        if reason != "ok"
            || socket
                .call("query_params.__contains__", ["internal"])
                .await?
        {
            return Ok(false);
        }
        let policy = self.scope.other("hermes_cli.web_server_surface:policy");
        let has_tickets: Value = policy
            .part_of("", [settings])
            .await?
            .field("gateway_ticket")
            .await?;
        if !is_true(&has_tickets) {
            return Ok(false);
        }
        let waits: Value = self.scope.function(WAITS, [&self.runner]).await?;
        self.state.set("admitted_in_wait", is_true(&waits)).await?;
        Ok(is_true(&waits))
    }

    async fn is_allowed(&self, socket: &Live<'_>, settings: Option<&Live<'_>>) -> Done<bool> {
        let is_on: Value = self
            .scope
            .function(api!("_embedded_chat_enabled"), ())
            .await?;
        if !is_true(&is_on) {
            return Ok(false);
        }
        for check in [
            "hermes_cli.web_server_boundary:ws_host_origin_reason",
            "hermes_cli.web_server_boundary:ws_client_reason",
        ] {
            let reason = self.scope.made_by(check, (socket, settings)).await?;
            if reason.is_some() {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Takes a ticket. `None` means that the ticket is not good for this.
    async fn redeem(&self, ticket: &Value, purpose: &str) -> Done<Option<Live<'a>>> {
        let named = json!({"profile_id": null, "purpose": purpose});
        let take = "session_ticket_store.redeem";
        let grant = self.runner.part_of_named(take, [ticket], named).await;
        match grant {
            Ok(grant) => Ok(Some(grant)),
            Err(error) if is_a(&self.runner, &error, &["builtins:PermissionError"]).await? => {
                Ok(None)
            }
            Err(error) => Err(error),
        }
    }

    async fn talk(
        &self,
        socket: &Live<'_>,
        grant: &Live<'_>,
        owner: &Live<'_>,
        is_operator: bool,
    ) -> Done<()> {
        let handle = self.scope.other(api!("session_socket_handler"));
        let handle = handle.part_of("", ()).await?;
        // The gateway can start to stop while the code of the handler loads.
        if is_refused(&self.state).await? {
            return close(socket, LATER).await.map(drop);
        }
        let part = |name: &str| made(ITEM, &(grant, name));
        let mut who = json!({
            "user_id": part("subject"), "provider": "local", "profile_id": part("profile_id"),
            "instance_id": part("instance_id"), "capabilities": part("capabilities"),
            "native_bootstrap": true,
            "profile_scope": run_in(grant, "get", vec!["scope".into(), "profile".into()]),
        });
        // The web app gives the socket on for a client that signed in there.
        let login: Value = grant
            .other("gateway.runtime_bootstrap:DASHBOARD_LOGIN")
            .field("")
            .await?;
        if grant.call::<Value>("get", ["via"]).await? == login {
            who["relayed_login"] = true.into();
        }
        let protocol = "gateway.session_contract:CANONICAL_GATEWAY_PROTOCOL";
        let named = json!({
            "auth_identity": who, "subprotocol": Object::name(protocol), "operator": is_operator,
        });
        let scope = self.scope.other("gateway.session_authorities:owner_scope");
        let work = async { handle.make_named("", [socket], named).await.map(drop) };
        scope.within("", [owner], work).await
    }
}

async fn close<'a>(socket: &Live<'_>, code: u16) -> Done<Option<Live<'a>>> {
    let code = json!({"code": code});
    socket.make_named("close", (), code).await?;
    Ok(None)
}
