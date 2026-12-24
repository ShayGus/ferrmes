//! The logins to tool servers that a person does in a browser. The login waits in its own thread of Python, and a
//! client asks for its state.

use serde_json::{Map, Value, json};

use super::super::{
    loose::text,
    step::{Step, except, is_a, new},
};
use crate::gateway::rules::{
    Call, HermesError, Rule,
    live::Live,
    values::{Tuple, is_true},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "tui_gateway.mcp_oauth_sessions:_shutdown_listener",
        |call| { stop(&Live::argument(&call, "rec")).await }
    ),
    function!("tui_gateway.mcp_oauth_sessions:register_flow", |call| {
        let any = Live::argument(&call, "flow");
        let page = Live::optional(&call, "httpd");
        Logins { any: any.clone() }
            .keep(&any, page.as_ref())
            .await
            .map(|login| json!(login))
    }),
    function!("tui_gateway.mcp_oauth_sessions:finish_flow", |call| {
        let logins = Logins::of(&call);
        let id: Value = call.get("session_id")?;
        match logins.get(&id).await {
            Ok(Some(login)) => stop(&login).await,
            Ok(None) => Ok(Value::Null),
            Err(error) => Err(error),
        }
    }),
    function!("tui_gateway.mcp_oauth_sessions:start_flow", |call| {
        let wish = Wish {
            home: call.get("hermes_home")?,
            server: call.get("server_name")?,
            settings: Live::argument(&call, "cfg"),
            is_live: call.get("reconnect_live")?,
            is_kept: call.get("persist_config")?,
            seconds: call.get("url_timeout")?,
            back: call.get("client_redirect_uri")?,
        };
        Logins::of(&call).begin(wish).await
    }),
    function!("tui_gateway.mcp_oauth_sessions:_lookup", |call| {
        let (id, name) = (call.get("session_id")?, call.get("server_name")?);
        let home = call.get("hermes_home")?;
        let found = Logins::of(&call).find(&id, &name, home).await;
        found.map(|found| {
            let items = match found {
                Ok(login) => (json!(login), Value::Null),
                Err(why) => (Value::Null, why.into()),
            };
            json!(Tuple { items })
        })
    }),
    function!("tui_gateway.mcp_oauth_sessions:poll_flow", |call| {
        let (id, name) = (call.get("session_id")?, call.get("server_name")?);
        Logins::of(&call).look(&id, &name).await
    }),
    function!("tui_gateway.mcp_oauth_sessions:cancel_flow", |call| {
        let (id, name) = (call.get("session_id")?, call.get("server_name")?);
        let home = call.get("hermes_home")?;
        Logins::of(&call).cancel(&id, &name, home).await
    }),
    function!(
        "tui_gateway.mcp_oauth_sessions:deliver_callback_flow",
        |call| {
            let (id, name) = (call.get("session_id")?, call.get("server_name")?);
            let answer = json!({
                "code": call.get::<Value>("code")?, "state": call.get::<Value>("state")?,
                "error": call.get::<Value>("error")?, "iss": call.get::<Value>("iss")?,
            });
            Logins::of(&call).pass_on(&id, &name, answer).await
        }
    ),
];

/// Stops the small web page that waits for the answer of the login.
async fn stop(login: &Live<'_>) -> Step<Value> {
    let Some(page) = login.make("get", ["httpd"]).await? else {
        return Ok(Value::Null);
    };
    for end in ["shutdown", "server_close"] {
        // The page can be gone already.
        except(page.call::<Value>(end, ()).await)?.ok();
    }
    login.put("", "httpd", Value::Null).await?;
    Ok(Value::Null)
}

struct Wish<'a> {
    home: String,
    server: String,
    settings: Live<'a>,
    is_live: Value,
    is_kept: Value,
    /// How long the caller waits for the address of the login page.
    seconds: f64,
    back: Value,
}

/// The table `_sessions` of Hermes with the logins of the last 15 minutes.
struct Logins<'a> {
    any: Live<'a>,
}

impl<'a> Logins<'a> {
    fn of(call: &'a Call) -> Self {
        let any = Live::name(call, "tui_gateway.mcp_oauth_sessions:_sessions");
        Self { any }
    }

    fn own(&self, name: &str) -> Live<'a> {
        self.any
            .other(&format!("tui_gateway.mcp_oauth_sessions:{name}"))
    }

    async fn now(&self) -> Step<f64> {
        self.own("time.time").call("", ()).await
    }

    async fn get(&self, id: &Value) -> Step<Option<Live<'a>>> {
        let all = self.own("_sessions");
        let lock = self.own("_sessions_lock");
        lock.hold("", all.make("get", [id])).await
    }

    async fn keep(&self, flow: &Live<'a>, page: Option<&Live<'a>>) -> Step<Live<'a>> {
        let id: Value = flow.field("flow_id").await?;
        let login = json!({
            "session_id": id, "server_name": flow.field::<Value>("server_name").await?,
            "hermes_home": flow.field::<Value>("hermes_home").await?, "flow": flow, "httpd": page,
            "created_at": self.now().await?,
        });
        let login = self.any.other("builtins:dict").part_of("", [login]).await?;
        let all = self.own("_sessions");
        let lock = self.own("_sessions_lock");
        lock.hold("", all.put("", id, &login)).await?;
        Ok(login)
    }

    async fn all(&self) -> Step<Vec<Live<'a>>> {
        let all = self.own("_sessions").part_of("values", ()).await?;
        let all = self.any.other("builtins:list").part_of("", [all]).await?;
        let mut logins = Vec::new();
        for index in 0..all.length().await? {
            logins.extend(all.item(index).await?);
        }
        Ok(logins)
    }

    async fn drop_old(&self) -> Step<()> {
        let longest: f64 = self.own("_SESSION_TTL_SECONDS").field("").await?;
        let oldest = self.now().await? - longest;
        for login in self.all().await? {
            let begun: f64 = login.call("__getitem__", ["created_at"]).await?;
            if begun < oldest {
                let id: Value = login.call("__getitem__", ["session_id"]).await?;
                self.own("_sessions")
                    .call::<Value>("pop", (id, Value::Null))
                    .await?;
                stop(&login).await?;
            }
        }
        Ok(())
    }

    /// The error when no other login can begin now.
    async fn check_free(&self, wish: &Wish<'a>) -> Step<()> {
        let no = |why: String| Err(HermesError::new("builtins:RuntimeError", why));
        let most: usize = self.own("_MAX_PENDING").field("").await?;
        let (mut count, mut is_same) = (0, false);
        for login in self.all().await? {
            let flow = login.part_of("__getitem__", ["flow"]).await?;
            if is_true(&flow.field("worker_done").await?) {
                continue;
            }
            count += 1;
            let get = async |name: &str| login.call::<Value>("__getitem__", [name]).await;
            is_same |= get("server_name").await? == wish.server.as_str()
                && get("hermes_home").await? == wish.home.as_str();
        }
        if count >= most {
            return no("Too many MCP OAuth flows are already in progress".to_owned());
        }
        if is_same {
            return no(format!(
                "MCP OAuth for '{}' is already in progress",
                wish.server
            ));
        }
        Ok(())
    }

    /// Starts a login, and waits until the server gave the address of its page.
    async fn begin(&self, wish: Wish<'a>) -> Step<Value> {
        let back = if wish.back.is_null() {
            Value::Null
        } else {
            let check = self.own("_validate_client_redirect_uri");
            check.call("", [&wish.back]).await?
        };
        let lock = self.own("_sessions_lock");
        lock.hold("", self.drop_old()).await?;
        lock.hold("", self.check_free(&wish)).await?;
        let id: String = self.own("secrets.token_urlsafe").call("", [24]).await?;
        let make = self.any.other("tools.mcp.auth.flows:DashboardOAuthFlow");
        let named = json!({
            "flow_id": id, "server_name": wish.server, "hermes_home": wish.home, "redirect_uri": "",
            "reconnect_live": wish.is_live, "persist_config": wish.is_kept,
        });
        let flow = make.part_of_named("", (), named).await?;
        let choose = self.own("choose_callback_receiver");
        let page = choose.make("", (&flow, &wish.settings, back)).await?;
        let login = self.own("register_flow");
        let login = login
            .part_of_named("", [&flow], json!({"httpd": page}))
            .await?;
        let copy = new("builtins:dict", [&wish.settings], json!({}));
        let args = (&wish.home, &wish.server, copy, &wish.is_live);
        let end = new(
            "functools:partial",
            (self.own("_shutdown_listener"), &login),
            json!({}),
        );
        let named = json!({
            "target": self.own("run_worker"), "args": Tuple { items: args },
            "kwargs": {"flow": flow, "on_done": end}, "daemon": true, "name": format!("mcp-oauth-{}", wish.server),
        });
        let thread = self.own("threading.Thread");
        let thread = thread.part_of_named("", (), named).await?;
        thread.call::<Value>("start", ()).await?;
        match self.address(&flow, wish.seconds).await {
            Ok(address) => Ok(json!({"session_id": id, "auth_url": address, "flow": "pkce"})),
            Err(error) if error.is_cancel() => Err(error),
            Err(error) => {
                let why = new(
                    "tools.mcp.auth.flows:exception_message",
                    [&error],
                    json!({}),
                );
                flow.call::<Value>("mark_error", [why]).await?;
                stop(&login).await?;
                Err(error)
            }
        }
    }

    async fn address(&self, flow: &Live<'a>, seconds: f64) -> Step<Value> {
        let end = self.now().await? + seconds;
        while self.now().await? < end {
            let state: Map<String, Value> = flow.call("snapshot", ()).await?;
            let get = |name: &str| state.get(name).unwrap_or(&Value::Null);
            let address = get("authorization_url");
            if is_true(address) {
                return Ok(address.clone());
            }
            if get("status") == "error" {
                let why = Some(text(get("error"))).filter(|why| !why.is_empty());
                let why =
                    why.unwrap_or_else(|| "MCP OAuth flow failed before authorization".to_owned());
                return Err(HermesError::new("builtins:RuntimeError", why));
            }
            let wait = self.own("time.sleep");
            wait.call::<Value>("", [0.1]).await?;
        }
        let why = "Timed out waiting for MCP authorization URL";
        Err(HermesError::new("builtins:TimeoutError", why))
    }

    /// The login of this server, or why the caller does not get it. `home` is there when the profile counts too.
    async fn find(
        &self,
        id: &Value,
        server: &Value,
        home: Value,
    ) -> Step<Result<Live<'a>, &'static str>> {
        let Some(login) = self.get(id).await? else {
            return Ok(Err("OAuth session not found or expired"));
        };
        let get = async |name: &str| login.call::<Value>("__getitem__", [name]).await;
        if get("server_name").await? != *server {
            return Ok(Err("server name mismatch for session"));
        }
        let key = async |home: Value| {
            let key = "hermes_constants:hermes_home_key";
            self.any.function::<Value>(key, [home]).await
        };
        if key(get("hermes_home").await?).await? != key(home).await? {
            return Ok(Err("profile mismatch for session"));
        }
        Ok(Ok(login))
    }

    async fn look(&self, id: &Value, server: &Value) -> Step<Value> {
        let login = match self.find(id, server, Value::Null).await? {
            Ok(login) => login,
            Err(why) => return Ok(json!({"status": "error", "error_message": why})),
        };
        let flow = login.part_of("__getitem__", ["flow"]).await?;
        let state: Map<String, Value> = flow.call("snapshot", ()).await?;
        let get = |name: &str| state.get(name).unwrap_or(&Value::Null);
        let word = get("status").as_str();
        let word = word.filter(|word| ["approved", "error"].contains(word));
        let word = word.unwrap_or("pending");
        let mut answer = json!({
            "session_id": id, "status": word, "error_message": get("error"), "auth_url": get("authorization_url"),
        });
        if word == "approved" {
            let tools: Option<Value> = flow.known_field("tools").await?;
            let tools = tools.filter(is_true).unwrap_or_else(|| json!([]));
            answer["tools"] = self.any.function("builtins:list", [tools]).await?;
        }
        Ok(answer)
    }

    async fn cancel(&self, id: &Value, server: &Value, home: Value) -> Step<Value> {
        let login = match self.find(id, server, home).await? {
            Ok(login) => login,
            Err(why) => return Ok(json!({"ok": false, "error_message": why})),
        };
        let flow = login.part_of("__getitem__", ["flow"]).await?;
        let named = json!({"cancelled": true});
        flow.call_named::<Value>("mark_error", ["OAuth cancelled by user"], named)
            .await?;
        stop(&login).await?;
        let state: Map<String, Value> = flow.call("snapshot", ()).await?;
        Ok(json!({"ok": true, "status": state.get("status")}))
    }

    async fn pass_on(&self, id: &Value, server: &Value, answer: Value) -> Step<Value> {
        let login = match self.find(id, server, Value::Null).await? {
            Ok(login) => login,
            Err(why) => return Ok(json!({"ok": false, "error_message": why})),
        };
        let flow = login.part_of("__getitem__", ["flow"]).await?;
        match flow
            .call_named::<Value>("deliver_callback", (), answer)
            .await
        {
            Ok(_) => Ok(json!({"ok": true, "session_id": id})),
            Err(error) if is_a(&self.any, &error, &["builtins:ValueError"]).await? => {
                Ok(json!({"ok": false, "error_message": error.text()}))
            }
            Err(error) => Err(error),
        }
    }
}
