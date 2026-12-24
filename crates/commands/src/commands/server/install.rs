//! How the app installs a plugin, updates it, changes its settings and removes it.

use serde_json::{Value, json};

use super::{
    super::step::{Step, is_a, new},
    Request,
};
use crate::rules::{
    live::Live,
    values::{HermesPath, Plain, Set, Tuple, is_true},
};

/// The work of a request, or `None` for an unknown one.
pub(super) async fn work(request: &Request<'_>, action: &str) -> Option<Step<Value>> {
    Some(match action {
        "onboarding" => first(request).await,
        "presence" => named(request).await,
        "install" => install(request).await,
        "inspect" => inspect(request).await,
        "install_desktop" => install_in_app(request).await,
        "remove_desktop" => remove_from_app(request).await,
        "update" => update(request).await,
        "remove" => remove(request).await,
        "settings" => settings(request).await,
        "auto_update" => update_alone(request).await,
        "check" => check(request).await,
        _ => return None,
    })
}

/// The first of these fields that has something.
fn first_text(request: &Request<'_>, names: [&str; 2]) -> String {
    let name = names.into_iter().find(|name| request.is_set(name));
    name.map(|name| request.text(name)).unwrap_or_default()
}

/// Where a plugin comes from: the address of its repository, or its name in the catalog.
struct Origin {
    address: String,
    name: Option<String>,
}

impl Origin {
    fn of(request: &Request<'_>) -> Option<Self> {
        let address = first_text(request, ["identifier", "repo"]);
        let name = Some(request.text("catalog_name")).filter(|name| !name.is_empty());
        (!address.is_empty() || name.is_some()).then_some(Self { address, name })
    }
}

fn no_origin(request: &Request<'_>, what: &str) -> Value {
    request.no(
        4019,
        format!("{what} requires 'identifier', 'repo', or 'catalog_name'"),
    )
}

fn is_set(result: &Value, name: &str) -> bool {
    result.get(name).is_some_and(is_true)
}

/// The refusal with the error of the result, or with another text.
fn refused(request: &Request<'_>, code: i64, result: &Value, other: &str) -> Value {
    let why = result.get("error").filter(|why| is_true(why)).cloned();
    request.no(code, why.unwrap_or_else(|| other.into()))
}

/// Why an install was refused, for the app: the source has another commit now, or a plugin with this name is there. The
/// app must not read the message, because it can have text from another server.
///
/// It is `tui_gateway.methods_tools:_refusal_data` of Hermes.
fn install_refused(request: &Request<'_>, result: &Value, other: &str) -> Value {
    let mut answer = refused(request, 5026, result, other);
    let reasons = ["source_moved", "exists"];
    if let Some(reason) = reasons.into_iter().find(|reason| is_set(result, reason)) {
        answer["error"]["data"] = json!({"reason": reason});
    }
    answer
}

async fn call(request: &Request<'_>, name: &str, args: Value, named: Value) -> Step<Value> {
    let Plain(result) = request.any.other(name).call_named("", args, named).await?;
    Ok(result)
}

/// Hermes loads a plugin while it runs. This hears which ones it loaded.
async fn listen(request: &Request<'_>) -> Step<()> {
    request
        .server("_ensure_plugin_activation_listener")
        .make("", ())
        .await
        .map(drop)
}

/// The result with what the running gateway took over from the plugin.
async fn with_active(request: &Request<'_>, result: Value, name: &Value) -> Step<Value> {
    let result = request
        .server("_with_activation")
        .make("", (Plain(result), name))
        .await?;
    Ok(request.ok(result))
}

/// It is `tui_gateway.methods_tools:_plugins_onboarding` of Hermes.
async fn first(request: &Request<'_>) -> Step<Value> {
    let find = "hermes_cli.plugin_catalog_presence:onboarding_entries";
    let all = request.any.other(find).make("", ()).await?;
    Ok(request.ok(json!({"onboarding": all})))
}

/// It is `tui_gateway.methods_tools:_plugins_presence` of Hermes.
async fn named(request: &Request<'_>) -> Step<Value> {
    let names = request.given("names").filter(is_true);
    let find = "hermes_cli.plugin_catalog_presence:presence_for";
    let all = request
        .any
        .other(find)
        .make("", [names.unwrap_or_else(|| json!([]))])
        .await?;
    Ok(request.ok(json!({"presence": all})))
}

/// With only a name of the catalog, Hermes installs the commit that the catalog has.
/// It is `tui_gateway.methods_tools:_plugins_install` of Hermes.
async fn install(request: &Request<'_>) -> Step<Value> {
    let Some(from) = Origin::of(request) else {
        return Ok(no_origin(request, "plugins.install"));
    };
    listen(request).await?;
    let text = |name: &str| Some(request.text(name)).filter(|text| !text.is_empty());
    let named = json!({
        "force": request.is_set("force"), "enable": request.given("enable").unwrap_or(true.into()),
        "catalog_name": from.name, "ref": text("ref"), "capability_consent": request.given("capability_consent"),
        "inspected_sha": text("inspected_sha"),
    });
    let install = "hermes_cli.plugins_cmd:dashboard_install_plugin";
    let result = call(request, install, json!([from.address]), named).await?;
    if !is_set(&result, "ok") {
        return Ok(install_refused(request, &result, "install failed"));
    }
    if !is_set(&result, "enabled") {
        return Ok(request.ok(Plain(result)));
    }
    let name = result
        .get("plugin_name")
        .filter(|name| is_true(name))
        .cloned();
    with_active(request, result, &name.unwrap_or_else(|| "".into())).await
}

/// Looks into a plugin before the install. Nothing of it runs.
/// It is `tui_gateway.methods_tools:_plugins_inspect` of Hermes.
async fn inspect(request: &Request<'_>) -> Step<Value> {
    let Some(from) = Origin::of(request) else {
        return Ok(no_origin(request, "plugins.inspect"));
    };
    let named = json!({"catalog_name": from.name, "ref": request.given("ref")});
    let inspect = request
        .any
        .other("hermes_cli.plugins_cmd_inspect:inspect_plugin_source");
    Ok(request.ok(inspect.make_named("", [from.address], named).await?))
}

/// Installs the part of a plugin that belongs to the app, for an app in a browser, which has no disk.
/// It is `tui_gateway.methods_tools:_plugins_install_desktop` of Hermes.
async fn install_in_app(request: &Request<'_>) -> Step<Value> {
    let Some(from) = Origin::of(request) else {
        return Ok(no_origin(request, "plugins.manage install_desktop"));
    };
    let named = json!({
        "ref": request.given("ref"), "catalog_name": from.name, "force": request.is_set("force"),
    });
    let install = "hermes_cli.desktop_plugin_install:install_desktop_plugin";
    let result = call(request, install, json!([from.address]), named).await?;
    Ok(if is_set(&result, "ok") {
        request.ok(Plain(result))
    } else {
        install_refused(request, &result, "desktop install failed")
    })
}

/// It is `tui_gateway.methods_tools:_plugins_remove_desktop` of Hermes.
async fn remove_from_app(request: &Request<'_>) -> Step<Value> {
    let name = first_text(request, ["name", "key"]);
    if name.is_empty() {
        return Ok(request.no(4019, "plugins.manage remove_desktop requires a 'name'"));
    }
    let named = json!({"force": request.is_set("force")});
    let remove = "hermes_cli.desktop_plugin_install:remove_desktop_plugin";
    let result = call(request, remove, json!([name]), named).await?;
    Ok(if is_set(&result, "ok") {
        request.ok(Plain(result))
    } else {
        refused(request, 5026, &result, "desktop remove failed")
    })
}

/// A plugin of the catalog gets the commit that the catalog has now, and another one the newest. Hermes checks each
/// update. A refused one changes nothing, and the answer has what the person must see before a second try: the new
/// rights of the plugin, or what the check found. It is `tui_gateway.methods_tools:_plugins_update` of Hermes.
async fn update(request: &Request<'_>) -> Step<Value> {
    let name = request.text("name");
    if name.is_empty() {
        return Ok(request.no(4019, "plugins.update requires a 'name'"));
    }
    listen(request).await?;
    let named = json!({
        "accept_capabilities": request.is_set("accept_capabilities"), "force": request.is_set("force"),
    });
    let update = "hermes_cli.plugins_cmd:dashboard_update_user_plugin";
    let result = call(request, update, json!([name]), named).await?;
    let some = |names: &[&str]| {
        let found = names
            .iter()
            .filter_map(|name| Some(((*name).to_owned(), result.get(name)?.clone())));
        found.collect::<serde_json::Map<_, _>>()
    };
    if is_set(&result, "consent_required") || is_set(&result, "scan_blocked") {
        let names = [
            "ok",
            "name",
            "sha",
            "error",
            "consent_required",
            "delta",
            "delta_lines",
            "scan_blocked",
            "scan_verdict",
            "scan_findings",
        ];
        return Ok(request.ok(Plain(some(&names).into())));
    }
    if !is_set(&result, "ok") {
        return Ok(refused(request, 4021, &result, "update failed"));
    }
    let get = |name: &str| result.get(name).filter(|value| is_true(value)).cloned();
    let is_same = is_set(&result, "unchanged");
    let name = get("name").unwrap_or_else(|| name.into());
    let mut payload = json!({
        "ok": true, "unchanged": is_same, "name": name, "warnings": get("warnings").unwrap_or_else(|| json!([])),
    });
    let more = [
        "sha",
        "gateway_reloaded",
        "platforms_restarted",
        "activation",
        "restart_required",
    ];
    for (name, value) in some(&more) {
        payload[name] = value;
    }
    if is_same {
        return Ok(request.ok(Plain(payload)));
    }
    with_active(request, payload, &name).await
}

/// It is `tui_gateway.methods_tools:_plugins_remove` of Hermes.
async fn remove(request: &Request<'_>) -> Step<Value> {
    let name = request.text("name");
    if name.is_empty() {
        return Ok(request.no(4019, "plugins.remove requires a 'name'"));
    }
    let remove = "hermes_cli.plugins_cmd:dashboard_remove_user_plugin";
    let result = call(request, remove, json!([name]), json!({})).await?;
    Ok(if is_set(&result, "ok") {
        request.ok(Plain(result))
    } else {
        refused(request, 5026, &result, "remove failed")
    })
}

/// Writes the settings that the plugin asks for. A secret does not go this way.
/// It is `tui_gateway.methods_tools:_plugins_settings` of Hermes.
async fn settings(request: &Request<'_>) -> Step<Value> {
    let any = &request.any;
    let key = first_text(request, ["key", "name"]);
    let values = request
        .given("values")
        .filter(|_| request.get("values").is_object());
    let (false, Some(values)) = (key.is_empty(), values) else {
        return Ok(request.no(
            4019,
            "plugins.settings requires a 'key' and a 'values' mapping",
        ));
    };
    let of = |name: &str| any.other(&format!("hermes_cli.plugins_cmd:{name}"));
    let found: Option<Tuple<Vec<Value>>> = of("_find_plugin_entry").call("", [&key]).await?;
    let Some(Tuple { items }) = found else {
        return Ok(request.no(4020, format!("plugin '{key}' not found")));
    };
    let [_, _, _, _, folder, name] = items.as_slice() else {
        return Ok(request.no(4020, format!("plugin '{key}' not found")));
    };
    let path = is_true(folder).then(|| {
        new(
            "pathlib:Path",
            [new("builtins:str", [folder], json!({}))],
            json!({}),
        )
    });
    let save = any.other("hermes_cli.plugins_settings:save_plugin_settings");
    let written = match save.make("", (name, &path, values)).await {
        Err(error)
            if is_a(
                any,
                &error,
                &["builtins:ValueError", "builtins:PermissionError"],
            )
            .await? =>
        {
            return Ok(request.no(4021, error.text()));
        }
        written => written?,
    };
    let rows: Vec<Value> = request.server("_plugin_rows").call("", ()).await?;
    let row = rows.into_iter().find(|row| row["key"] == *name);
    // The part in the app uses its new settings at once. A name with a folder in it has no event.
    let events = |name: &str| any.other(&format!("hermes_cli.plugin_events:{name}"));
    if events("_PLUGIN_ID_RE")
        .make("match", [name])
        .await?
        .is_some()
    {
        let written = json!({"written": written});
        let tell = events("broadcast_plugin_event");
        tell.call::<Value>("", (name, "settings.changed", written))
            .await?;
    }
    if let Some(path) = path
        && is_true(&of("_is_portable_plugin_dir").call("", [folder]).await?)
    {
        restart_servers(any, &path, name).await?;
    }
    let answer = json!({"ok": true, "name": name, "written": written, "plugin": row});
    Ok(request.ok(answer))
}

/// A new secret can be in the settings of an MCP server of the plugin. A thread starts only those servers again that
/// have other settings now, because a start needs some seconds.
async fn restart_servers(any: &Live<'_>, folder: &Value, name: &Value) -> Step<()> {
    let find = "tui_gateway.server:_portable_server_names";
    let servers = any.other(find).part_of("", (folder, name)).await?;
    if servers.length().await? == 0 {
        return Ok(());
    }
    let restart = any.other("tools.mcp.manager:restart_mcp_servers_with_new_inputs");
    let named = json!({
        "args": Tuple { items: [servers] }, "name": format!("plugin-settings-mcp-{}", name.as_str().unwrap_or_default()),
    });
    // The thread has the profile of this request.
    let thread = any.other("agent.memory_provider:spawn_context_thread");
    thread
        .part_of_named("", [restart], named)
        .await?
        .call("start", ())
        .await
}

/// The names of the MCP servers of a plugin, as Hermes knows them.
pub(super) async fn servers_of(
    any: &Live<'_>,
    folder: &HermesPath,
    key: &Value,
) -> Step<Set<Value>> {
    let load = any.other("hermes_cli.agent_plugins:load_agent_plugin");
    let package = load.part_of("", (folder, folder)).await?;
    let servers: Vec<Value> = any
        .function("builtins:list", [package.child("mcp_servers").await?])
        .await?;
    let name = "hermes_cli.plugins_manifest:portable_mcp_server_name";
    let names = servers
        .into_iter()
        .map(|server| new(name, (key, server), json!({})));
    let items = names.collect::<Vec<_>>();
    any.function("builtins:set", [items]).await
}

/// Says whether plugins update alone in this profile, or changes it.
/// It is `tui_gateway.methods_tools:_plugins_auto_update` of Hermes.
async fn update_alone(request: &Request<'_>) -> Step<Value> {
    let any = &request.any;
    let of = |name: &str| any.other(&format!("hermes_cli.plugins_auto_update:{name}"));
    if request.get("enable").is_null() {
        return Ok(request.ok(of("auto_update_state").make("", ()).await?));
    }
    match of("set_auto_update")
        .make("", [request.is_set("enable")])
        .await
    {
        Err(error)
            if is_a(
                any,
                &error,
                &["hermes_cli.plugins_cmd:PluginOperationError"],
            )
            .await? =>
        {
            Ok(request.no(4021, error.text()))
        }
        state => Ok(request.ok(state?)),
    }
}

/// Looks for updates and keeps the result. It changes no plugin.
/// It is `tui_gateway.methods_tools:_plugins_check` of Hermes.
async fn check(request: &Request<'_>) -> Step<Value> {
    let any = &request.any;
    let folder = any
        .other("hermes_cli.plugins_cmd:_plugins_dir")
        .make("", ())
        .await?;
    let rhythm = |name: &str| any.other(&format!("hermes_cli.plugins_cadence:{name}"));
    let installed = rhythm("snapshot_installs").make("", [&folder]).await?;
    let look = async {
        let named = json!({"include_pip": false});
        any.other("hermes_cli.plugins_updates:run_checks")
            .part_of_named("", [&folder], named)
            .await
    };
    let once = any.other("hermes_cli.plugin_catalog:refresh_catalog_once");
    let results = once.within("", (), look).await?;
    rhythm("record_check_results")
        .call::<Value>("", (&results, installed))
        .await?;
    let to_json = new("operator:methodcaller", ["to_json"], json!({}));
    let results = new(
        "builtins:list",
        [new("builtins:map", (to_json, results), json!({}))],
        json!({}),
    );
    let rows = request.server("_plugin_rows").make("", ()).await?;
    Ok(request.ok(json!({"check_results": results, "plugins": rows})))
}
