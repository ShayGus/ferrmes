//! The tool servers (MCP) of a profile: a client shows them, adds one, takes one away, tries one and signs in to one.
//! Their settings stay in Python as far as possible, because they can have keys.

use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value, json};

use super::{
    super::{
        loose::{dict, text, to_text},
        step::{Step, except, is_a, new},
    },
    Request,
};
use crate::gateway::{
    python::str_of,
    rules::{
        HermesError, Rule,
        live::Live,
        values::{HermesPath, Plain, Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!("tui_gateway.methods_tools:_mcp_server_rows", |call| {
        let any = Live::name(&call, HELPERS);
        let own = new("hermes_cli.mcp_config:_get_mcp_servers", (), json!({}));
        any.call::<Value>("", [own]).await
    }),
    function!("tui_gateway.methods_tools:_mcp_named_server", |call| {
        let request = Request::of(&call)?;
        let servers = Servers::of(&request).await;
        servers.map(|servers| servers.named())
    }),
    function!(
        "tui_gateway.methods_tools:_mcp_plugin_write_error",
        |call| {
            let any = Live::argument(&call, "plugins");
            let (name, id): (String, Value) = (call.get("name")?, call.get("rid")?);
            let request = Request {
                any: any.clone(),
                id,
                params: Map::new(),
            };
            match any.call::<Value>("get", [&name]).await {
                Ok(plugin) => refusal(&request, &name, &plugin).await,
                Err(error) => Err(error),
            }
        }
    ),
    function!(
        "tui_gateway.methods_tools:_mcp_config_server_or_error",
        |call| {
            let request = Request::of(&call)?;
            async {
                let servers = Servers::of(&request).await?;
                match servers.no_change().await? {
                    Some(error) if servers.is_known => {
                        let items = (&servers.name, &servers.all, error);
                        Ok(json!(Tuple { items }))
                    }
                    _ => Ok(servers.named()),
                }
            }
            .await
        }
    ),
    function!(
        "tui_gateway.mcp_rpc_helpers:server_configs_with_sources",
        |call| {
            let any = Live::name(&call, "hermes_cli.mcp_config:server_configs_with_sources");
            let own = Live::argument(&call, "config_servers");
            any.make("", [own]).await.map(|all| json!(all))
        }
    ),
    function!(
        "tui_gateway.mcp_rpc_helpers:plugin_server_descriptions",
        |call| { of_plugins(&Live::name(&call, HELPERS)).await }
    ),
    function!("tui_gateway.mcp_rpc_helpers:summarize_server", |call| {
        let one = Live::argument(&call, "cfg");
        let more = (call.get("plugin")?, call.get("description")?);
        shown(&one, &call.get("name")?, more).await
    }),
    function!("tui_gateway.mcp_rpc_helpers:test_mcp_server_rpc", |call| {
        let one = Live::argument(&call, "cfg");
        try_out(&one, &call.get("name")?, call.get("refresh")?).await
    }),
    function!("tui_gateway.mcp_rpc_helpers:start_mcp_oauth_rpc", |call| {
        let (all, plugins) = (
            Live::argument(&call, "servers"),
            Live::argument(&call, "plugins"),
        );
        let (name, back): (String, Value) = (call.get("name")?, call.get("client_redirect_uri")?);
        let begun = sign_in(&all, &plugins, &name, back).await;
        begun.map(|begun| {
            let items = match begun {
                Ok(begun) => (begun, Value::Null),
                Err((code, why)) => (Value::Null, json!(Tuple { items: (code, why) })),
            };
            json!(Tuple { items })
        })
    }),
    function!("tui_gateway.mcp_rpc_helpers:record_mcp_add", |call| {
        let one = Live::argument(&call, "server_config");
        count(&one, call.get("saved")?).await
    }),
    function!("tui_gateway.methods_tools:_.mcp.catalog", |call| {
        // The list of the ready servers is gone, and older clients still ask for it.
        Step::Ok(Request::of(&call)?.ok(json!({"servers": []})))
    }),
    function!("tui_gateway.methods_tools:_.mcp.servers.list", |call| {
        list(&Request::of(&call)?).await
    }),
    function!("tui_gateway.methods_tools:_.mcp.servers.status", |call| {
        states(&Request::of(&call)?).await
    }),
    function!("tui_gateway.methods_tools:_.mcp.servers.add", |call| {
        add(&Request::of(&call)?).await
    }),
    function!(
        "tui_gateway.methods_tools:_.mcp.servers.set_api_key",
        |call| { set_key(&Request::of(&call)?).await }
    ),
    function!("tui_gateway.methods_tools:_.mcp.servers.test", |call| {
        test(&Request::of(&call)?).await
    }),
    function!("tui_gateway.methods_tools:_.mcp.servers.remove", |call| {
        remove(&Request::of(&call)?).await
    }),
    function!(
        "tui_gateway.methods_tools:_.mcp.servers.oauth.start",
        |call| { begin(&Request::of(&call)?).await }
    ),
    function!(
        "tui_gateway.methods_tools:_.mcp.servers.oauth.poll",
        |call| { look(&Request::of(&call)?).await }
    ),
    function!(
        "tui_gateway.methods_tools:_.mcp.servers.oauth.cancel",
        |call| { cancel(&Request::of(&call)?).await }
    ),
    function!(
        "tui_gateway.methods_tools:_.mcp.servers.oauth.callback",
        |call| { pass_on(&Request::of(&call)?).await }
    ),
];

const HELPERS: &str = "tui_gateway.mcp_rpc_helpers:server_configs_with_sources";

/// A function of the command line for the settings of the servers.
fn cli<'a>(any: &Live<'a>, name: &str) -> Live<'a> {
    any.other(&format!("hermes_cli.mcp_config:{name}"))
}

/// The servers of a profile: those in its settings, and those of its plugins.
struct Servers<'a, 'b> {
    request: &'b Request<'a>,
    /// The settings of each server.
    all: Live<'a>,
    /// The plugin that has the server, or `None` for one of the settings.
    plugins: Map<String, Value>,
    /// The server that the request names.
    name: String,
    is_known: bool,
}

impl<'a, 'b> Servers<'a, 'b> {
    async fn of(request: &'b Request<'a>) -> Step<Self> {
        let both = request.server("_mcp_server_rows").part_of("", ()).await?;
        let missing = || HermesError::new("builtins:TypeError", "there are no servers");
        let all = both.item(0).await?.ok_or_else(missing)?;
        let name = request.text("name");
        let is_known = all.call("__contains__", [&name]).await?;
        Ok(Self {
            request,
            all,
            plugins: both.value(1).await?,
            name,
            is_known,
        })
    }

    fn unknown(&self) -> Value {
        let error = format!("server '{}' not found", self.name);
        self.request.no(4064, error)
    }

    /// The name, all servers and the error for an unknown one.
    fn named(&self) -> Value {
        let error = (!self.is_known).then(|| self.unknown());
        let items = (&self.name, &self.all, error);
        json!(Tuple { items })
    }

    /// The answer when a client cannot change the server.
    async fn no_change(&self) -> Step<Option<Value>> {
        let plugin = self.plugins.get(&self.name).unwrap_or(&Value::Null);
        let error = refusal(self.request, &self.name, plugin).await?;
        Ok(Some(error).filter(|error| !error.is_null()))
    }

    async fn one(&self) -> Step<Live<'a>> {
        self.all.part_of("__getitem__", [&self.name]).await
    }
}

/// Why nobody can change this server here: a plugin has it, or the settings are not in use. `None` is no error.
async fn refusal(request: &Request<'_>, name: &str, plugin: &Value) -> Step<Value> {
    if !plugin.is_null() {
        let plugin = str_of(plugin);
        let error =
            format!("server '{name}' is provided by plugin '{plugin}' and cannot be modified");
        return Ok(request.no(4090, error));
    }
    Ok(match settings_are_off(&request.any).await? {
        Some(why) => request.no(4001, why),
        None => Value::Null,
    })
}

/// The text for a program that started without the settings of the person.
async fn settings_are_off(any: &Live<'_>) -> Step<Option<String>> {
    let is_off = "hermes_cli.config_backend:user_config_ignored";
    if !is_true(&any.function(is_off, ()).await?) {
        return Ok(None);
    }
    let error = new(
        "hermes_cli.config_backend:ConfigIgnoredError",
        (),
        json!({}),
    );
    any.function("builtins:str", [error]).await.map(Some)
}

/// What the plugins say about their servers. A plugin with a fault does not stop the list.
async fn of_plugins(any: &Live<'_>) -> Step<Value> {
    let read = async {
        any.function::<Value>("hermes_cli.plugins:discover_plugins", ())
            .await?;
        let all = any.other("hermes_cli.plugins:get_plugin_manager");
        let all = all.part_of("", ()).await?;
        let read = "get_portable_mcp_server_descriptions";
        match all.child(read).await? {
            Some(read) if any.function("builtins:callable", [&read]).await? => {
                read.call::<Value>("", ()).await
            }
            _ => Ok(json!({})),
        }
    };
    Ok(except(read.await)?.unwrap_or_else(|error| {
        let why = error.text();
        tracing::debug!("Failed to load portable MCP server descriptions: {why}");
        json!({})
    }))
}

/// A server as a client shows it. The client gets the names of the variables, and not their values.
async fn shown(one: &Live<'_>, name: &Value, more: (Value, Value)) -> Step<Value> {
    let (plugin, about) = more;
    let one = if one.is_one_of(&["builtins:dict"]).await? {
        one.clone()
    } else {
        one.other("builtins:dict").part_of("", ()).await?
    };
    let field = async |name: &str| one.call::<Value>("get", [name]).await;
    let names = async |name: &str| {
        let part = one.make("get", [name]).await?;
        match part {
            Some(part) if part.is_true().await? => {
                one.function::<Vec<Value>>("builtins:list", [part]).await
            }
            _ => Ok(Vec::new()),
        }
    };
    let (address, command) = (field("url").await?, field("command").await?);
    let kind = if is_true(&address) {
        "http"
    } else if is_true(&command) {
        "stdio"
    } else {
        "unknown"
    };
    let mut login = field("auth").await?;
    if !is_true(&login) {
        let headers = one.make("get", ["headers"]).await?;
        if let Some(headers) = headers
            && headers.is_one_of(&["builtins:dict"]).await?
        {
            let headers: Vec<Value> = one.function("builtins:list", [headers]).await?;
            let mut headers = headers.iter().map(|name| to_text(name).to_lowercase());
            if headers.any(|name| name == "authorization") {
                login = "header".into();
            }
        }
    }
    let has_login: Value = if login == "oauth" {
        cli(&one, "_oauth_tokens_present").call("", [name]).await?
    } else {
        Value::Null
    };
    let mut variables: Vec<_> = names("env").await?.iter().map(to_text).collect();
    variables.sort();
    let is_on: Value = one
        .function("tools.mcp.models:mcp_server_enabled", [&one])
        .await?;
    let mut shown = json!({
        "name": name, "transport": kind, "url": address, "command": command, "args": names("args").await?,
        "env": variables, "auth": login, "oauth_tokens_present": has_login, "enabled": is_on,
        "tools": field("tools").await?, "source": if plugin.is_null() { "config" } else { "plugin" },
        "plugin": plugin,
    });
    if is_true(&about) {
        shown["description"] = about;
    }
    Ok(shown)
}

/// Asks the server for its tools. A server that is connected already answers from what it said before.
async fn try_out(one: &Live<'_>, name: &Value, again: Value) -> Step<Value> {
    let needs_login = one.call::<Value>("get", ["auth"]).await? == "oauth";
    let named = json!({"refresh": again});
    let ask = cli(one, "probe_or_live_mcp_server");
    match except(ask.make_named("", (name, one), named).await)? {
        Ok(answer) => Ok(json!(answer)),
        Err(error) => {
            let why = error.text();
            let shown = to_text(name);
            tracing::debug!("mcp.servers.test probe failed for '{shown}': {why}");
            let has_login: Value = if needs_login {
                cli(one, "_oauth_tokens_present").call("", [name]).await?
            } else {
                Value::Null
            };
            Ok(json!({
                "ok": false, "error": why, "tools": [], "oauth_needed": needs_login, "oauth_tokens_present": has_login,
            }))
        }
    }
}

/// What a client gets: the answer, or the number and the text of an error.
type Begun = Result<Value, (i64, String)>;

/// Begins to sign in to a server. The person does the rest in a browser.
async fn sign_in(all: &Live<'_>, plugins: &Live<'_>, name: &str, back: Value) -> Step<Begun> {
    let Some(one) = all.make("get", [name]).await? else {
        return Ok(Err((4064, format!("server '{name}' not found"))));
    };
    let plugin: Value = plugins.call("get", [name]).await?;
    if plugin.is_null()
        && let Some(why) = settings_are_off(all).await?
    {
        return Ok(Err((4001, why)));
    }
    let one = all.other("builtins:dict").part_of("", [one]).await?;
    let is_set = async |name: &str| {
        let part = one.make("get", [name]).await?;
        match part {
            Some(part) => part.is_true().await,
            None => Ok(false),
        }
    };
    if !is_set("url").await? {
        let why = "stdio servers authenticate via env keys, not OAuth";
        return Ok(Err((4001, why.to_owned())));
    }
    if is_set("headers").await? && one.call::<Value>("get", ["auth"]).await? != "oauth" {
        let why = "this server uses header/API-key auth, not OAuth";
        return Ok(Err((4001, why.to_owned())));
    }
    one.put("", "auth", "oauth").await?;
    let named = json!({"persist_config": plugin.is_null(), "client_redirect_uri": back});
    let start = all.other("tui_gateway.mcp_oauth_sessions:start_flow");
    let begun = start.call_named::<Map<String, Value>>("", (home(all).await?, name, one), named);
    match begun.await {
        Ok(begun) => {
            let mut answer = json!({"ok": true});
            for name in ["session_id", "auth_url", "flow"] {
                answer[name] = begun.get(name).cloned().unwrap_or_default();
            }
            Ok(Ok(answer))
        }
        Err(error) => {
            if is_a(all, &error, &["builtins:ValueError"]).await? {
                Ok(Err((4001, error.text())))
            } else {
                Err(error)
            }
        }
    }
}

/// The home of the profile without links.
async fn home(any: &Live<'_>) -> Step<String> {
    let home = any
        .other("hermes_constants:get_hermes_home")
        .part_of("", ())
        .await?;
    let home = home.part_of("expanduser", ()).await?;
    let home: HermesPath = home.call("resolve", ()).await?;
    Ok(home.path.to_string_lossy().into_owned())
}

/// Counts the new server for the makers of Hermes, when the person allows that.
async fn count(one: &Live<'_>, is_saved: bool) -> Step<Value> {
    let kind = match one.make("get", ["url"]).await? {
        Some(address) if address.is_true().await? => "url",
        _ => "local",
    };
    let (end, why) = if is_saved {
        ("success", None)
    } else {
        ("failed", Some("config_rejected"))
    };
    let args = (kind, Value::Null, end);
    cli(one, "record_mcp_install")
        .call_named("", args, json!({"failure_class": why}))
        .await
}

async fn summary(request: &Request<'_>, name: &str, one: &Live<'_>) -> Step<Value> {
    let show = request.server("_mcp_summarize_server");
    show.call("", (name, one)).await
}

/// All servers in the order of their names.
async fn list(request: &Request<'_>) -> Step<Value> {
    let servers = Servers::of(request).await?;
    let about = "tui_gateway.mcp_rpc_helpers:plugin_server_descriptions";
    let about: Map<String, Value> = request.any.function(about, ()).await?;
    let in_order = request.any.other("builtins:sorted");
    let in_order: Vec<String> = in_order.call("", [&servers.all]).await?;
    let show = request.server("_mcp_summarize_server");
    let mut all = Vec::new();
    for name in in_order {
        let one = servers.all.make("get", [&name]).await?;
        let plugin = servers.plugins.get(&name);
        let named = json!({"description": about.get(&name)});
        let shown: Value = show.call_named("", (&name, one, plugin), named).await?;
        all.push(shown);
    }
    Ok(request.ok(json!({"servers": all})))
}

/// Which servers are connected. This only looks, and connects none.
async fn states(request: &Request<'_>) -> Step<Value> {
    let servers = Servers::of(request).await?;
    let any = &request.any;
    let key = "hermes_constants:hermes_home_key";
    let of_program = new("hermes_constants:get_process_hermes_home", (), json!({}));
    let has_all = "agent.secret_scope:is_multiplex_active";
    let is_own = is_true(&any.function(has_all, ()).await?)
        || any.function::<Value>(key, ()).await?
            == any.function::<Value>(key, [of_program]).await?;
    let ask = any.other("tools.mcp.manager:get_mcp_status");
    let named = json!({"include_runtime": is_own});
    let states: Vec<Map<String, Value>> = ask.call_named("", [&servers.all], named).await?;
    let mut shown = Vec::new();
    for state in states {
        let name = state.get("name").map_or_default(to_text);
        let plugin = servers.plugins.get(&name).cloned();
        let plugin = plugin.ok_or_else(|| HermesError::new("builtins:KeyError", name))?;
        let known = [
            "name",
            "transport",
            "tools",
            "connected",
            "disabled",
            "status",
            "needs_auth",
        ];
        let mut one: Map<_, _> = known
            .iter()
            .filter_map(|name| Some(((*name).to_owned(), state.get(*name)?.clone())))
            .collect();
        let source = if plugin.is_null() { "config" } else { "plugin" };
        one.insert("source".to_owned(), source.into());
        one.insert("plugin".to_owned(), plugin);
        shown.push(one);
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let now = u64::try_from(now.unwrap_or_default().as_millis()).unwrap_or(u64::MAX);
    Ok(request.ok(json!({"servers": shown, "checked_at": now})))
}

/// Adds a server. Its key goes to the file with the secrets of the profile, and not to the settings.
async fn add(request: &Request<'_>) -> Step<Value> {
    let servers = Servers::of(request).await?;
    let (any, name) = (&request.any, &servers.name);
    if let Some(error) = servers.no_change().await? {
        return Ok(error);
    }
    if servers.is_known {
        return Ok(request.no(4090, format!("server '{name}' already exists")));
    }
    let named = dict(request.get("config")).cloned().unwrap_or_default();
    let one = any
        .other("builtins:dict")
        .part_of("", [Plain(named.into())])
        .await?;
    let field = async |name: &str| one.call::<Value>("get", [name]).await;
    let has_way =
        async || Step::Ok(is_true(&field("url").await?) || is_true(&field("command").await?));
    let preset = request.text("preset");
    if !preset.is_empty() && !has_way().await? {
        let args = field("args").await?;
        let args = if is_true(&args) { args } else { json!([]) };
        let args = new("builtins:list", [args], json!({}));
        let named = json!({
            "preset_name": preset, "url": field("url").await?, "command": field("command").await?, "cmd_args": args,
            "server_config": one,
        });
        let apply = cli(any, "_apply_mcp_preset");
        if let Err(error) = apply.call_named::<Value>("", [name], named).await {
            if !is_a(any, &error, &["builtins:ValueError"]).await? {
                return Err(error);
            }
            let why = format!("Unknown MCP preset: {preset}; pass config.url or config.command");
            return Ok(request.no(4063, why));
        }
    }
    if !has_way().await? {
        let why = "config must specify a 'url' (http) or 'command' (stdio), or a valid 'preset'";
        return Ok(request.no(4063, why));
    }
    let key = request.get("bearer_token");
    if is_true(key) {
        let save = cli(any, "_save_bearer_auth_token");
        let headers = save.make("", (name, text(key))).await?;
        one.put("", "headers", headers).await?;
    }
    let save = cli(any, "_save_mcp_server");
    let is_saved: Value = save.call("", (name, &one)).await?;
    let count = "tui_gateway.mcp_rpc_helpers:record_mcp_add";
    any.function::<Value>(count, (&one, &is_saved)).await?;
    if !is_true(&is_saved) {
        let why = format!("server '{name}' rejected: suspicious command/args configuration");
        return Ok(request.no(4001, why));
    }
    let saved = cli(any, "_get_mcp_servers").part_of("", ()).await?;
    let saved = saved.make("get", (name, &one)).await?.unwrap_or(one);
    let shown = summary(request, name, &saved).await?;
    Ok(request.ok(json!({"ok": true, "name": name, "server": shown})))
}

/// Keeps a key for a server in the file with the secrets. The settings get only the name of the variable.
async fn set_key(request: &Request<'_>) -> Step<Value> {
    let servers = Servers::of(request).await?;
    let (any, name) = (&request.any, &servers.name);
    if !servers.is_known {
        return Ok(servers.unknown());
    }
    if let Some(error) = servers.no_change().await? {
        return Ok(error);
    }
    let settings = |name: &str| any.other(&format!("hermes_cli.config:{name}"));
    let usual: String = cli(any, "_env_key_for_server").call("", [name]).await?;
    let variable = request.text("env_var");
    let variable = if variable.is_empty() {
        usual.clone()
    } else {
        variable
    };
    let one = servers.one().await?;
    if !one.is_one_of(&["builtins:dict"]).await? {
        return Ok(request.no(4001, "malformed server config"));
    }
    let key = to_text(request.get("value"));
    let in_file = format!("${{{variable}}}");
    let save = settings("save_env_value");
    if is_true(&one.call("get", ["url"]).await?) {
        let key: String = cli(any, "_strip_bearer_prefix").call("", [key]).await?;
        if key.is_empty() || key.to_lowercase() == "bearer" {
            return Ok(request.no(4063, "value is not a valid credential"));
        }
        save.call::<Value>("", (&variable, key)).await?;
        let headers = if variable == usual {
            let make = cli(any, "_bearer_auth_headers");
            json!(make.make("", [name]).await?)
        } else {
            json!({"Authorization": format!("Bearer {in_file}")})
        };
        one.put("", "headers", headers).await?;
    } else {
        save.call::<Value>("", (&variable, key)).await?;
        let has_any = match one.make("get", ["env"]).await? {
            Some(variables) => variables.is_one_of(&["builtins:dict"]).await?,
            None => false,
        };
        if !has_any {
            one.put("", "env", json!({})).await?;
        }
        let variables = one.part_of("get", ["env"]).await?;
        variables.put("", &variable, in_file).await?;
    }
    let config = settings("load_config").part_of("", ()).await?;
    let all = config
        .part_of("setdefault", ("mcp_servers", json!({})))
        .await?;
    all.put("", name, &one).await?;
    settings("save_config").call::<Value>("", [config]).await?;
    let shown = summary(request, name, &one).await?;
    let answer = json!({"ok": true, "name": name, "env_var": variable, "server": shown});
    Ok(request.ok(answer))
}

async fn test(request: &Request<'_>) -> Step<Value> {
    let servers = Servers::of(request).await?;
    if !servers.is_known {
        return Ok(servers.unknown());
    }
    let ask = "tui_gateway.mcp_rpc_helpers:test_mcp_server_rpc";
    let named = json!({"refresh": request.is_set("refresh")});
    let args = (&servers.name, servers.one().await?);
    let answer = request.any.other(ask).make_named("", args, named).await?;
    Ok(request.ok(json!(answer)))
}

async fn remove(request: &Request<'_>) -> Step<Value> {
    let servers = Servers::of(request).await?;
    if let Some(error) = servers.no_change().await? {
        return Ok(error);
    }
    let remove = cli(&request.any, "_remove_mcp_server");
    if !is_true(&remove.call("", [&servers.name]).await?) {
        return Ok(servers.unknown());
    }
    Ok(request.ok(json!({"ok": true, "removed": true})))
}

async fn begin(request: &Request<'_>) -> Step<Value> {
    let both = request.server("_mcp_server_rows").part_of("", ()).await?;
    let back = Some(request.text("client_redirect_uri")).filter(|back| !back.is_empty());
    let start = "tui_gateway.mcp_rpc_helpers:start_mcp_oauth_rpc";
    let args = (
        request.text("name"),
        both.item(0).await?,
        both.item(1).await?,
    );
    let start = request.any.other(start);
    let named = json!({"client_redirect_uri": back});
    let begun = start.part_of_named("", args, named).await?;
    let error: Option<Tuple<(i64, String)>> = begun.value(1).await?;
    Ok(match error {
        Some(Tuple { items: (code, why) }) => request.no(code, why),
        None => request.ok(begun.value::<Value>(0).await?),
    })
}

fn flow<'a>(request: &Request<'a>, name: &str) -> Live<'a> {
    let name = format!("tui_gateway.mcp_oauth_sessions:{name}");
    request.any.other(&name)
}

/// Whether the person did the login in the browser.
async fn look(request: &Request<'_>) -> Step<Value> {
    let args = (request.text("session_id"), request.text("name"));
    let state: Map<String, Value> = flow(request, "poll_flow").call("", args).await?;
    let mut answer = Map::new();
    answer.insert("ok".to_owned(), true.into());
    answer.extend(state);
    Ok(request.ok(answer))
}

async fn cancel(request: &Request<'_>) -> Step<Value> {
    let home = home(&request.any).await?;
    let args = (request.text("session_id"), request.text("name"), home);
    let answer: Value = flow(request, "cancel_flow").call("", args).await?;
    Ok(request.ok(answer))
}

/// Gives the answer of the login page to the login that waits for it. The client got it on another computer.
async fn pass_on(request: &Request<'_>) -> Step<Value> {
    let get = |name: &str| Some(text(request.get(name))).filter(|value| !value.is_empty());
    let named = json!({"code": get("code"), "state": get("state"), "error": get("error"), "iss": get("iss")});
    let args = (request.text("session_id"), request.text("name"));
    let answer: Value = flow(request, "deliver_callback_flow")
        .call_named("", args, named)
        .await?;
    Ok(request.ok(answer))
}
