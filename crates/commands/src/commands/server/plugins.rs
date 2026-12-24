//! `/plugins` of a terminal: the list of the plugins, a switch for each, and the update of all.

use std::collections::{BTreeSet, HashMap};

use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::{
    super::{
        loose::to_text,
        step::{Step, new, read, read_each},
    },
    Request, install, manage,
};
use crate::{
    python,
    rules::{
        Rule,
        live::Live,
        macros,
        values::{HermesPath, Items, Plain, Set, Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!("tui_gateway.methods_tools:_.plugins.manage", |call| {
        let request = Request::of(&call)?;
        let action = manage::action(&request);
        if let Some(done) = install::work(&request, action.as_str().unwrap_or_default()).await {
            return macros::answer(done);
        }
        work(&request, &action).await
    }),
    function!("tui_gateway.methods_tools:_plugin_rows", |call| {
        rows(&Live::name(&call, PLUGINS)).await
    }),
    function!("tui_gateway.methods_tools:_with_activation", |call| {
        let any = Live::name(&call, "tui_gateway.server:_plugin_activations");
        with_loaded(
            &any,
            Live::argument(&call, "result"),
            &call.get::<Value>("name")?,
        )
        .await
        .map(|result| json!(result))
    }),
    function!(
        "tui_gateway.methods_tools_plugin_servers:_plugin_server_rows",
        |call| {
            let folder: Option<HermesPath> = call.get("plugin_dir")?;
            let (key, is_portable): (String, bool) = (call.get("key")?, call.get("portable")?);
            let titles = Live::argument(&call, "catalog_titles");
            servers(&titles, folder.filter(|_| is_portable), &key).await
        }
    ),
    function!(
        "tui_gateway.methods_tools_plugin_servers:_server_identity",
        |call| {
            let any = Live::name(&call, "tools.mcp.transport:_interpolate_env_vars");
            identity(&any, Live::optional(&call, "cfg"))
                .await
                .map(|items| json!(Tuple { items }))
        }
    ),
    function!(
        "tui_gateway.methods_plugin_catalog:_.plugins.catalog.lookup",
        |call| { in_catalog(&Request::of(&call)?).await }
    ),
    function!("tui_gateway.methods_tools:_portable_server_names", |call| {
        let any = Live::name(&call, PLUGINS);
        install::servers_of(&any, &call.get("plugin_dir")?, &call.get("key")?).await
    }),
    function!(
        "tui_gateway.methods_tools_plugin_servers:_plugin_tool_ownership",
        |call| {
            owners(&Live::name(&call, PLUGINS))
                .await
                .map(|all| json!(Plain(all.into())))
        }
    ),
];

const PLUGINS: &str = "hermes_cli.plugins:discover_plugins";
async fn work(request: &Request<'_>, action: &Value) -> Step<Value> {
    match action.as_str() {
        Some("list") => list(request).await,
        Some("toggle") => switch(request).await,
        // It is `tui_gateway.methods_tools:_plugins_update_all` of Hermes.
        Some("update_all") => {
            request
                .server("_ensure_plugin_activation_listener")
                .make("", ())
                .await?;
            let update = "hermes_cli.plugins_auto_update:update_all_unattended";
            Ok(request.ok(request.any.other(update).make("", ()).await?))
        }
        _ => Ok(manage::unknown(request, "plugins")),
    }
}

async fn all_rows(request: &Request<'_>) -> Step<Vec<Value>> {
    request.server("_plugin_rows").call("", ()).await
}

/// It is `tui_gateway.methods_tools:_plugins_list` of Hermes.
async fn list(request: &Request<'_>) -> Step<Value> {
    let rows = all_rows(request).await?;
    let own = rows.iter().filter(|row| row["source"] != "bundled").count();
    let others = rows.len() - own;
    Ok(request.ok(json!({"plugins": rows, "user_count": own, "bundled_count": others})))
}

/// It is `tui_gateway.methods_tools:_plugins_toggle` of Hermes: switches a plugin on or off.
async fn switch(request: &Request<'_>) -> Step<Value> {
    let name = if request.is_set("key") {
        request.text("key")
    } else {
        request.text("name")
    };
    if name.is_empty() {
        return Ok(request.no(4019, "plugins.toggle requires a 'key' or 'name'"));
    }
    request
        .server("_ensure_plugin_activation_listener")
        .make("", ())
        .await?;
    let switch = "hermes_cli.plugins_cmd:dashboard_set_agent_plugin_enabled";
    let named = json!({"enabled": request.is_set("enable")});
    let result: Value = request
        .any
        .other(switch)
        .call_named("", [&name], named)
        .await?;
    let get = |name: &str| result.get(name).filter(|value| is_true(value));
    if get("ok").is_none() {
        let error = get("error")
            .cloned()
            .unwrap_or_else(|| "toggle failed".into());
        return Ok(request.no(5026, error));
    }
    // Two plugins can have the same name, and the result has the full one.
    let key = get("name").cloned().unwrap_or_else(|| name.into());
    let mut rows = all_rows(request).await?.into_iter();
    let row = rows.find(|row| row["key"] == key || row["name"] == key);
    let answer = json!({
        "ok": true, "unchanged": get("unchanged").is_some(), "restart_required": get("restart_required").is_some(),
        "gateway_reloaded": get("gateway_reloaded").is_some(), "activation": result.get("activation"), "name": key,
        "plugin": row,
    });
    let answer = request
        .server("_with_activation")
        .make("", (answer, key))
        .await?;
    Ok(request.ok(answer))
}

/// Adds what the start of the plugin gave, if the result does not have it.
async fn with_loaded<'a>(loaded: &Live<'a>, result: Live<'a>, name: &Value) -> Step<Live<'a>> {
    let known: Value = result.call("get", ["activation"]).await?;
    if is_true(&known) {
        return Ok(result);
    }
    for key in ["", "plugin_name", "name"] {
        let key = if key.is_empty() {
            name.clone()
        } else {
            result.call("get", [key]).await?
        };
        if is_true(&key)
            && let Some(start) = loaded.make("get", [&key]).await?
        {
            result.put("", "activation", start).await?;
            break;
        }
    }
    Ok(result)
}

/// A plugin on the computer, as Hermes finds it: name, version, text, source, folder and key.
type Found = Tuple<(String, Value, Value, Value, Value, String)>;

/// What all rows share.
struct Shared<'a> {
    on: Live<'a>,
    off: Live<'a>,
    active: Live<'a>,
    keys: Live<'a>,
    /// The version of each plugin in the catalog, by its commit and by its number.
    pins: [Option<Live<'a>>; 2],
    installed: Live<'a>,
}

/// The number of the calls for each plugin.
const CALLS: usize = 6;

/// All plugins with their state, as the terminal shows them.
async fn rows(any: &Live<'_>) -> Step<Value> {
    let of = |name: &str| any.other(&format!("hermes_cli.plugins_cmd:{name}"));
    let (on, off) = (
        of("_get_enabled_set").part_of("", ()).await?,
        of("_get_disabled_set").part_of("", ()).await?,
    );
    let catalog = "hermes_cli.plugins_cmd_catalog:catalog_rows_maps";
    let catalog = any.other(catalog).part_of("", ()).await?;
    let installed = of("_read_install_metadata").part_of("", ()).await?;
    let updates = "hermes_cli.plugins_cadence:cached_git_updates";
    let updates: Map<String, Value> = any.function(updates, [&installed]).await?;
    let active = of("_category_active_names").part_of("", ()).await?;
    let tools = "tui_gateway.server:_plugin_tool_ownership";
    let tools: Map<String, Value> = any.function(tools, ()).await?;
    let found = of("_discover_all_plugins").part_of("", ()).await?;
    let found: Vec<Found> = any.function("builtins:sorted", [found]).await?;
    let keys: Vec<_> = found.iter().map(|plugin| &plugin.items.5).collect();
    let keys = any.other("builtins:frozenset").part_of("", [keys]).await?;
    let pins = [catalog.item(0).await?, catalog.item(1).await?];
    let shared = Shared {
        on,
        off,
        active,
        keys,
        pins,
        installed,
    };
    // One message asks for all plugins, because there are about a hundred.
    let calls: Vec<_> = found
        .iter()
        .flat_map(|plugin| calls(plugin, &shared))
        .collect();
    let answers: Vec<Value> = any.function("builtins:list", [calls]).await?;
    let titles = catalog.item(2).await?;
    let normal: Set<Value> = catalog.value(3).await?;
    let mut rows = Vec::with_capacity(found.len());
    for (plugin, answers) in found.iter().zip(answers.chunks(CALLS)) {
        let key = &plugin.items.5;
        let mut servers = json!([]);
        if is_true(&answers[1]) {
            let named = json!({"portable": answers[1], "catalog_titles": titles});
            let ask = any.other("tui_gateway.server:_plugin_server_rows");
            servers = ask.call_named("", (folder(plugin), key), named).await?;
        }
        let mut row = row(plugin, answers, &updates);
        let from = row.get("catalog_name").unwrap_or(&Value::Null);
        let is_normal = normal.items.contains(from);
        row.insert("catalog_default".to_owned(), is_normal.into());
        row.insert("servers".to_owned(), servers);
        row.insert(
            "tools".to_owned(),
            tools.get(key).cloned().unwrap_or_else(|| json!([])),
        );
        rows.push(row);
    }
    Ok(json!(rows))
}

/// The folder of a plugin. A plugin that is a Python package has none.
fn folder(plugin: &Found) -> Option<HermesPath> {
    let folder = &plugin.items.4;
    match folder.as_str() {
        Some("") => None,
        Some(text) => Some(HermesPath { path: text.into() }),
        None => serde_json::from_value(folder.clone()).ok(),
    }
}

/// What Hermes knows about a plugin, as calls that Python does together.
fn calls(plugin: &Found, shared: &Shared<'_>) -> [Value; CALLS] {
    let (name, _, _, source, place, key) = &plugin.items;
    let folder = folder(plugin);
    let named = json!({"key": key, "source": source, "dir_path": place, "active": shared.active, "keys": shared.keys});
    let half = "hermes_cli.desktop_plugin_halves:desktop_source";
    [
        new(
            "hermes_cli.plugins_cmd:_plugin_status",
            (name, &shared.on, &shared.off),
            named,
        ),
        new(
            "hermes_cli.plugins_cmd:_is_portable_plugin_dir",
            [place],
            json!({}),
        ),
        folder
            .as_ref()
            .map_or(Value::Null, |folder| new(half, [folder], json!({}))),
        new(
            "hermes_cli.plugins_settings:plugin_settings_fields",
            (key, &folder),
            json!({}),
        ),
        new(
            "hermes_cli.plugins_cmd_catalog:catalog_row_fields",
            (place, &shared.pins[0], &shared.pins[1]),
            json!({}),
        ),
        new(
            "hermes_cli.plugins_cmd:pinned_revision",
            (name, &shared.installed),
            json!({}),
        ),
    ]
}

fn row(plugin: &Found, answers: &[Value], updates: &Map<String, Value>) -> Map<String, Value> {
    let (name, version, text, source, _, key) = &plugin.items;
    let folder = folder(plugin);
    let version = if is_true(version) {
        python::str_of(version)
    } else {
        String::new()
    };
    let place = folder
        .as_ref()
        .map_or_default(|folder| folder.path.to_string_lossy());
    let fields = [
        ("name", name.clone().into()),
        ("key", key.clone().into()),
        ("version", version.into()),
        (
            "description",
            if is_true(text) {
                text.clone()
            } else {
                "".into()
            },
        ),
        ("source", source.clone()),
        ("status", answers[0].clone()),
        ("portable", answers[1].clone()),
        ("install_dir", place.into()),
        ("has_desktop_half", is_true(&answers[2]).into()),
        ("settings_schema", answers[3].clone()),
    ];
    let mut row: Map<_, _> = fields
        .map(|(name, value)| (name.to_owned(), value))
        .into_iter()
        .collect();
    row.extend(answers[4].as_object().cloned().unwrap_or_default());
    let update = folder.as_ref().and_then(|folder| folder.path.file_name());
    let update = update.and_then(|name| updates.get(&*name.to_string_lossy()));
    if let Some(update) = update.filter(|update| is_true(update)) {
        row.insert("update_available".to_owned(), true.into());
        row.insert("update_target".to_owned(), update.clone());
    }
    if is_true(&answers[5]) {
        row.insert("pinned_sha".to_owned(), answers[5].clone());
    }
    row
}

/// The tool servers of a plugin, each with its state.
async fn servers(titles: &Live<'_>, folder: Option<HermesPath>, key: &str) -> Step<Value> {
    let Some(folder) = folder else {
        return Ok(json!([]));
    };
    let any = titles;
    let package = any.other("hermes_cli.agent_plugins:load_agent_plugin");
    let package = package.part_of("", (&folder, &folder)).await?;
    let Plain(manifest) = package.field("manifest").await?;
    let declared = &manifest["extensions"]["com.nousresearch.hermes"]["servers"];
    let mut names: Vec<_> = match declared {
        Value::Object(servers) => servers.keys().collect(),
        _ => return Ok(json!([])),
    };
    names.sort();
    let mut title = manifest["name"]
        .as_str()
        .filter(|name| !name.is_empty())
        .map(Value::from);
    let from = "hermes_cli.plugins_cmd_catalog:catalog_install_record";
    let Plain(from) = any.function(from, [&folder]).await?;
    if is_true(&from) && titles.is_true().await? {
        let name = from.get("catalog_name").filter(|name| is_true(name));
        let name = name.map_or_else(String::new, python::str_of);
        let shown: Value = titles.call("get", [name]).await?;
        if is_true(&shown) {
            title = Some(shown);
        }
    }
    let store = any
        .other("tools.mcp.models:get_runtime_store")
        .part_of("", ())
        .await?;
    let mut rows = Vec::new();
    for name in names {
        let full: String = any
            .function(
                "hermes_cli.plugins_manifest:portable_mcp_server_name",
                (key, name),
            )
            .await?;
        let place: Value = any
            .function("tools.mcp.models:_resolve_server_key", [&full])
            .await?;
        if let Some(server) = store.make("servers.get", [place]).await?
            && is_connected(&server).await?
        {
            rows.push(json!({"name": name, "state": "connected", "sentence": ""}));
            continue;
        }
        let known = any
            .other("hermes_platform.declaration:lookup")
            .make("", [&full])
            .await?;
        let status = any
            .other("tools.mcp.errors:status")
            .make("", [&full])
            .await?;
        let (Some(known), Some(status)) = (known, status) else {
            rows.push(json!({"name": name, "state": "unknown", "sentence": ""}));
            continue;
        };
        let state: Value = status.field("state").await?;
        let args = (known, status.part("availability").await?, &state, &title);
        let sentence: Value = any.function("tools.mcp.errors:describe", args).await?;
        rows.push(json!({"name": name, "state": state, "sentence": sentence}));
    }
    Ok(rows.into())
}

async fn is_connected(server: &Live<'_>) -> Step<bool> {
    if server.child("session").await?.is_some() {
        return Ok(true);
    }
    let sleeps: Value = server.call("_is_recycled_stdio", ()).await?;
    Ok(is_true(&sleeps))
}

/// The tools that each plugin itself brought. A tool of two plugins belongs to none of them.
async fn owners(any: &Live<'_>) -> Step<Map<String, Value>> {
    any.other(PLUGINS).make("", ()).await?;
    let manager = any
        .other("hermes_cli.plugins:get_plugin_manager")
        .part_of("", ())
        .await?;
    let own = own_tools(any).await?;
    let get = new("operator:attrgetter", ["tools_registered"], json!({}));
    let keys: Vec<String> = any
        .function("builtins:list", [manager.part("_plugins").await?])
        .await?;
    let values = manager.part_of("_plugins.values", ()).await?;
    let tools = new("builtins:map", (get, values), json!({}));
    let tools: Vec<Items<String>> = any.function("builtins:list", [tools]).await?;
    let mut all: Vec<(String, BTreeSet<String>)> = Vec::new();
    for (key, Items(tools)) in keys.into_iter().zip(tools) {
        all.push((
            key,
            tools
                .into_iter()
                .filter(|tool| !own.contains(tool))
                .collect(),
        ));
    }
    for (owner, tools) in of_servers(any, &manager).await? {
        match all.iter_mut().find(|(key, _)| *key == owner) {
            Some((_, known)) => known.extend(tools),
            None => all.push((owner, tools)),
        }
    }
    let mut count: HashMap<String, usize> = HashMap::new();
    for tool in all.iter().flat_map(|(_, tools)| tools) {
        *count.entry(tool.clone()).or_default() += 1;
    }
    let only = |tools: BTreeSet<String>| -> Vec<_> {
        tools
            .into_iter()
            .filter(|tool| count.get(tool) == Some(&1))
            .collect()
    };
    Ok(all
        .into_iter()
        .map(|(key, tools)| (key, only(tools).into()))
        .collect())
}

/// The tools of Hermes itself.
async fn own_tools(any: &Live<'_>) -> Step<BTreeSet<String>> {
    #[derive(Deserialize)]
    struct Group {
        #[serde(default = "nothing")]
        tools: Items<String>,
    }
    fn nothing() -> Items<String> {
        Items(Vec::new())
    }

    let Items(core): Items<String> = any
        .other("tools.toolsets:_HERMES_CORE_TOOLS")
        .field("")
        .await?;
    let groups: HashMap<String, Group> = any.other("tools.toolsets:TOOLSETS").field("").await?;
    let mut all: BTreeSet<_> = core.into_iter().collect();
    all.extend(groups.into_values().flat_map(
        |Group {
             tools: Items(tools),
         }| tools,
    ));
    Ok(all)
}

/// It is `tui_gateway.methods_tools_plugin_servers:_portable_server_tools` of Hermes: the tools of the tool servers of
/// each plugin.
async fn of_servers(any: &Live<'_>, manager: &Live<'_>) -> Step<Vec<(String, BTreeSet<String>)>> {
    let servers: Map<String, Value> = manager.call("get_portable_mcp_server_plugins", ()).await?;
    let mut all: Vec<(String, BTreeSet<String>)> = Vec::new();
    if servers.is_empty() {
        return Ok(all);
    }
    let store = any
        .other("tools.mcp.models:get_runtime_store")
        .part_of("", ())
        .await?;
    let declared = manager.part_of("get_portable_mcp_servers", ()).await?;
    let settings = any
        .other("hermes_cli.config:load_config")
        .part_of("", ())
        .await?;
    let native = settings.make("get", ["mcp_servers"]).await?;
    let native = match native {
        Some(native) if native.is_one_of(&["builtins:dict"]).await? => Some(native),
        _ => None,
    };
    let same = "tui_gateway.server:_server_identity";
    for (server, owner) in servers {
        let owner = python::str_of(&owner);
        let place = all
            .iter()
            .position(|(known, _)| *known == owner)
            .unwrap_or_else(|| {
                all.push((owner, BTreeSet::new()));
                all.len() - 1
            });
        if let Some(native) = &native
            && native.call("__contains__", [&server]).await?
        {
            let ours = declared.make("get", [&server]).await?;
            let theirs = native.make("get", [&server]).await?;
            let (ours, theirs) = (new(same, [ours], json!({})), new(same, [theirs], json!({})));
            // The entry of the person is another server with the same name, and that one runs.
            if any.function("operator:ne", (ours, theirs)).await? {
                continue;
            }
        }
        let key: Value = any
            .function("tools.mcp.models:_resolve_server_key", [&server])
            .await?;
        let live = store.make("servers.get", [&key]).await?;
        let mut names = Vec::new();
        if let Some(live) = live {
            let tools = (live, "_registered_tool_names", ());
            names.push(any.other("builtins:getattr").make("", tools).await?);
        }
        names.push(store.make("lazy_tool_names.get", [&key]).await?);
        for names in names.into_iter().flatten() {
            let names: Vec<String> = any.function("builtins:list", [names]).await?;
            if let Some((_, known)) = all.get_mut(place) {
                known.extend(names);
            }
        }
    }
    Ok(all)
}

/// What a tool server runs: the program, its arguments and the address. Two entries with the same name can be two
/// servers.
async fn identity(
    any: &Live<'_>,
    settings: Option<Live<'_>>,
) -> Step<(String, Tuple<Vec<String>>, String)> {
    let settings = match settings {
        Some(settings) if settings.is_one_of(&["builtins:dict"]).await? => json!(settings),
        _ => json!({}),
    };
    // An entry can have the names of variables, such as `${KEY}`, in the place of their values.
    let settings = any.part_of("", [settings]).await?;
    let get = async |name: &str| settings.call::<Value>("get", [name]).await;
    let text = |value: &Value| {
        if is_true(value) {
            to_text(value)
        } else {
            String::new()
        }
    };
    let (program, args, address) = (get("command").await?, get("args").await?, get("url").await?);
    let items = match args {
        Value::Array(args) if !args.is_empty() => args.iter().map(to_text).collect(),
        // Hermes takes no arguments for one argument, an empty tuple.
        args if !is_true(&args) => vec!["()".to_owned()],
        args => vec![to_text(&args)],
    };
    Ok((text(&program), Tuple { items }, text(&address)))
}

/// Whether the list of plugins has this name, and the entry. A plugin that the makers took off the list does not count.
async fn in_catalog(request: &Request<'_>) -> Step<Value> {
    let status = |status: &str| request.ok(json!({"status": status}));
    let of = |name: &str| request.any.other(&format!("hermes_cli.{name}"));
    let name = request.text("name");
    let is_name = of("plugins_cmd_catalog:looks_like_catalog_name");
    if !is_true(&is_name.call("", [&name]).await?) {
        return Ok(status("invalid_name"));
    }
    let entries = of("plugin_catalog:load_catalog_live");
    let entries = entries.part_of("", ()).await?;
    let names = read_each::<Value>(&entries, &["name"]).await?;
    if names.is_empty() {
        return Ok(status("unavailable"));
    }
    let place = names.iter().position(|known| *known == name);
    let Some(place) = place else {
        return Ok(status("unknown"));
    };
    let entry = entries.part_of("__getitem__", [place]).await?;
    let removed = of("plugin_catalog:resolved_removed_entries");
    let removed = removed.part_of("", ()).await?;
    for part in ["name", "repo"] {
        let part = entry.part(part).await?;
        let find = of("plugin_catalog:match_removed");
        if let Some(found) = find.make("", (part, &removed)).await?
            && found.is_true().await?
        {
            return Ok(status("unknown"));
        }
    }
    let fields = ["name", "repo", "sha", "subdir", "tier"];
    let Tuple { items }: Tuple<Vec<Value>> = read(&entry, &fields).await?;
    let entry: Map<String, Value> = fields.map(str::to_owned).into_iter().zip(items).collect();
    Ok(request.ok(json!({"status": "found", "entry": entry})))
}
