//! `/skills` and `/tools` of a terminal.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use super::{
    super::step::{Step, new},
    Request, whole,
};
use crate::gateway::{
    python,
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Items, Plain, Set, Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!("tui_gateway.methods_tools:_.skills.manage", |call| {
        skills(&Request::of(&call)?).await
    }),
    function!("tui_gateway.methods_tools:_.tools.configure", |call| {
        tools(&Request::of(&call)?).await
    }),
    function!(PRINT, |call| {
        let lines = Live::argument(&call, "lines");
        print(
            &lines,
            call.others(&["lines", "style", "end", "justify", "highlight"]),
        )
        .await
    }),
];

const PRINT: &str = "tui_gateway.methods_tools:_skills_install.<locals>._Capture.print";

/// It is `tui_gateway.methods_tools:_run_action` of Hermes: the work that the request names.
pub(super) fn action(request: &Request<'_>) -> Value {
    request
        .params
        .get("action")
        .cloned()
        .unwrap_or_else(|| "list".into())
}

pub(super) fn unknown(request: &Request<'_>, what: &str) -> Value {
    let action = python::str_of(&action(request));
    request.no(4017, format!("unknown {what} action: {action}"))
}

async fn skills(request: &Request<'_>) -> Step<Value> {
    let any = &request.any;
    let query = request
        .params
        .get("query")
        .cloned()
        .unwrap_or_else(|| "".into());
    let hub = |name: &str| any.other(&format!("hermes_cli.skills_hub:{name}"));
    match action(request).as_str() {
        Some("list") => {
            let all = any
                .other("hermes_cli.banner:get_available_skills")
                .make("", ())
                .await?;
            Ok(request.ok(json!({"skills": all})))
        }
        Some("search") => search(request, &query).await,
        Some("install") => install(request, &query).await,
        Some("browse") => browse(request, &query).await,
        Some("inspect") => {
            let skill: Value = hub("inspect_skill").call("", [query]).await?;
            Ok(request.ok(json!({"info": if is_true(&skill) { skill } else { json!({}) }})))
        }
        _ => Ok(unknown(request, "skills")),
    }
}

/// It is `tui_gateway.methods_tools:_skills_search` of Hermes: asks all places that have skills.
async fn search(request: &Request<'_>, query: &Value) -> Step<Value> {
    let any = &request.any;
    let login = new("tools.skills_hub_github:GitHubAuth", (), json!({}));
    let places = new(
        "tools.skills_hub_search:create_source_router",
        [login],
        json!({}),
    );
    let search = any.other("tools.skills_hub_search:unified_search");
    let limits = json!({"source_filter": "all", "limit": 20});
    let Some(found) = search.make_named("", (query, places), limits).await? else {
        return Ok(request.ok(json!({"results": []})));
    };
    let name = new("operator:attrgetter", ["name"], json!({}));
    let text = new("operator:methodcaller", ["describe"], json!({}));
    let names = new("builtins:map", (name, &found), json!({}));
    let texts = new("builtins:map", (text, &found), json!({}));
    let rows = new("builtins:zip", (names, texts), json!({}));
    let rows: Vec<Tuple<(Value, Value)>> = any.function("builtins:list", [rows]).await?;
    let rows = rows.into_iter().map(
        |Tuple {
             items: (name, text),
         }| { json!({"name": name, "description": text}) },
    );
    Ok(request.ok(json!({"results": rows.collect::<Vec<_>>()})))
}

/// It is `tui_gateway.methods_tools:_skills_install` of Hermes. The installer prints why it says no, and the answer has
/// these lines.
async fn install(request: &Request<'_>, query: &Value) -> Step<Value> {
    let any = &request.any;
    let lines = any.other("builtins:list").part_of("", ()).await?;
    // More arguments than these are lost, and the installer prints one or two. Python wants names, not numbers.
    let places = ["_0", "_1", "_2", "_3", "_4", "_5", "_6", "_7"];
    let print = any
        .callback(PRINT, json!({"lines": lines}), &places)
        .await?;
    let screen = new("types:SimpleNamespace", (), json!({"print": print}));
    let work = any.other("hermes_cli.skills_hub:do_install");
    let named = json!({"skip_confirm": true, "console": screen});
    let result: Value = work.call_named("", [query], named).await?;
    let is_done = result == true
        || result.is_null() && {
            // A skill that is a part of Hermes and works already is no error.
            let own = "tools.skills_sync_bundled_ops:bundled_skill_for_install";
            let own: Value = any.function(own, [query]).await?;
            is_true(&own)
        };
    if is_done {
        return Ok(request.ok(json!({"installed": true, "name": query})));
    }
    let lines: Vec<String> = any.function("builtins:list", [lines]).await?;
    let last = lines[lines.len().saturating_sub(12)..].join("\n");
    let log = python::strip(&last);
    let error = crate::gateway::commands::loose::split_lines(log)
        .last()
        .map_or("skill install failed", |line| line);
    let log = if log.is_empty() {
        Value::Null
    } else {
        log.into()
    };
    let mut answer = request.no(5031, error);
    answer["error"]["data"] = json!({"installed": false, "name": query, "log": log});
    Ok(answer)
}

/// It is `tui_gateway.methods_tools:_skills_install.<locals>._Capture.print` of Hermes.
async fn print(lines: &Live<'_>, words: serde_json::Map<String, Value>) -> Step<Value> {
    let mut texts = Vec::new();
    for (place, word) in words {
        if !place.starts_with('_') {
            continue;
        }
        let text: String = match word {
            Value::String(text) => text,
            word => lines.function("builtins:str", [word]).await?,
        };
        texts.push((place, text));
    }
    texts.sort();
    let texts: Vec<_> = texts.into_iter().map(|(_, text)| text).collect();
    lines.call("append", [texts.join(" ")]).await
}

/// It is `tui_gateway.methods_tools:_skills_browse` of Hermes.
async fn browse(request: &Request<'_>, query: &Value) -> Step<Value> {
    let query = python::str_of(query);
    let page = match request.number("page", 0)? {
        0 if !query.is_empty() && query.bytes().all(|digit| digit.is_ascii_digit()) => {
            whole(&query.into())?
        }
        0 => 1,
        page => page,
    };
    let size = request.params.get("page_size").map_or(Ok(20), whole)?;
    let browse = request.any.other("hermes_cli.skills_hub:browse_skills");
    let named = json!({"page": page, "page_size": size});
    let answer = browse.make_named("", (), named).await?;
    Ok(request.ok(answer))
}

/// Switches tools on or off.
async fn tools(request: &Request<'_>) -> Step<Value> {
    let id = request
        .params
        .get("session_id")
        .cloned()
        .unwrap_or_else(|| "".into());
    let mut chat = None;
    if is_true(&id) {
        // A gateway has its chats in another place, so the answer there is that this server does not know the chat.
        let find = request.server("_sess_nowait");
        let found = find
            .part_of("", (Plain(json!(request.params)), &request.id))
            .await?;
        let error: Value = found.value(1).await?;
        if is_true(&error) {
            return Ok(error);
        }
        chat = found.item(0).await?;
        let busy: Value = request
            .server("_busy_error")
            .call("", (&request.id, &chat, "tools"))
            .await?;
        if is_true(&busy) {
            return Ok(busy);
        }
    }
    let home: Value = match &chat {
        Some(chat) => chat.call("get", ["profile_home"]).await?,
        None => Value::Null,
    };
    let scopes = request
        .server("_bind_build_profile_scopes")
        .make("", [home])
        .await?;
    let result = configure(request, &id, chat.as_ref()).await;
    request
        .server("_release_build_profile_scopes")
        .make("", [scopes])
        .await?;
    result
}

/// It is `tui_gateway.methods_tools:_configure_session_tools` of Hermes.
async fn configure(request: &Request<'_>, id: &Value, chat: Option<&Live<'_>>) -> Step<Value> {
    let any = &request.any;
    let action = request.text("action").to_lowercase();
    let names = request.get("names");
    let names = match names {
        Value::Array(names) => names.iter().map(python::str_of).collect(),
        Value::String(text) => text.chars().map(String::from).collect(),
        Value::Object(names) => names.keys().cloned().collect(),
        value if !is_true(value) => Vec::new(),
        value => {
            let class = python::class_name(value);
            let error = format!("'{class}' object is not iterable");
            return Err(HermesError::new("builtins:TypeError", error));
        }
    };
    let names = names.iter().map(|name| python::strip(name).to_owned());
    let names: Vec<_> = names.filter(|name| !name.is_empty()).collect();
    if !matches!(action.as_str(), "disable" | "enable") {
        return Ok(request.no(4017, format!("unknown tools action: {action}")));
    }
    if names.is_empty() {
        return Ok(request.no(4018, "names required"));
    }
    let load = any.other("hermes_cli.config:load_config");
    let settings = load.part_of("", ()).await?;
    let known = known_sets(any).await?;
    let (servers, sets): (Vec<_>, Vec<_>) = names.iter().partition(|name| name.contains(':'));
    let (sets, unknown): (Vec<_>, Vec<_>) =
        sets.into_iter().partition(|name| known.contains(*name));
    if !sets.is_empty() {
        let change = any.other("hermes_cli.tools_config:_apply_toolset_change");
        change.make("", (&settings, "cli", sets, &action)).await?;
    }
    let all = request.server("_mcp_server_rows").part_of("", ()).await?;
    let owners = all.item(1).await?;
    let server = |name: &str| name.split(':').next().unwrap_or_default().to_owned();
    for name in &servers {
        let check = request.server("_mcp_plugin_write_error");
        let error: Value = check.call("", (&request.id, server(name), &owners)).await?;
        if is_true(&error) {
            return Ok(error);
        }
    }
    let mut missing = BTreeSet::new();
    if !servers.is_empty() {
        let change = any.other("hermes_cli.tools_config:_apply_mcp_change");
        let gone: Set<String> = change.call("", (&settings, servers, &action)).await?;
        missing.extend(gone.items);
    }
    any.other("hermes_cli.config:save_config")
        .make("", [settings])
        .await?;
    let info = match chat {
        Some(chat) => {
            request
                .server("_reset_session_agent")
                .make("", (id, chat))
                .await?
        }
        None => None,
    };
    let now = any.other("tools.toolsets:_get_platform_tools");
    let without = json!({"include_default_mcp_servers": false});
    let now: Set<String> = now
        .call_named("", (load.part_of("", ()).await?, "cli"), without)
        .await?;
    let changed = names.iter().filter(|name| {
        let is_there = !name.contains(':') || !missing.contains(&server(name));
        !unknown.contains(name) && is_there
    });
    Ok(request.ok(json!({
        "changed": changed.collect::<Vec<_>>(), "enabled_toolsets": now.items.into_iter().collect::<BTreeSet<_>>(),
        "info": info, "missing_servers": missing, "reset": chat.is_some(), "unknown": unknown,
    })))
}

/// The groups of tools that a person can switch.
async fn known_sets(any: &Live<'_>) -> Step<BTreeSet<String>> {
    let of = |name: &str| any.other(&format!("tools.toolsets:{name}"));
    let Items(all): Items<Tuple<(String, Value, Value)>> =
        of("CONFIGURABLE_TOOLSETS").field("").await?;
    let hidden: Set<String> = of("UNLISTED_TOOLSETS").field("").await?;
    let more: Set<String> = of("_get_plugin_toolset_keys").call("", ()).await?;
    let all = all.into_iter().map(
        |Tuple {
             items: (name, _, _),
         }| name,
    );
    let mut all: BTreeSet<_> = all.filter(|name| !hidden.items.contains(name)).collect();
    all.extend(more.items);
    Ok(all)
}
