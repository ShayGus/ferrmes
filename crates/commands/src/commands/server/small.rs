//! Small requests of a terminal: the battery, a picture, a long paste, the languages, the learning timeline and the
//! numbers for the makers of Hermes.

use std::{
    fs, io,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

use chrono::Local;
use serde_json::{Map, Value, json};

use super::{
    super::step::{Step, except, new, read},
    Request,
};
use crate::{
    python::{self, whole_number},
    rules::{
        HermesError, Rule,
        live::Live,
        log::blocking,
        values::{HermesPath, Items, Record, Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!("tui_gateway.methods_tools:_.system.battery", |call| {
        battery(&Request::of(&call)?).await
    }),
    function!("tui_gateway.methods_session:_.terminal.resize", |call| {
        let session = Live::argument(&call, "session");
        resize(&Request::of(&call)?, &session).await
    }),
    function!("tui_gateway.methods_session:_.delegation.status", |call| {
        helpers(&Request::of(&call)?).await
    }),
    function!("tui_gateway.methods_complete:_.paste.collapse", |call| {
        paste(&Request::of(&call)?).await
    }),
    function!("tui_gateway.methods_images:_.image.render", |call| {
        picture(&Request::of(&call)?).await
    }),
    function!("tui_gateway.methods_i18n:_load_language_packs", |call| {
        load_packs(&Live::name(&call, PLUGINS))
            .await
            .map(|()| Value::Null)
    }),
    function!("tui_gateway.methods_i18n:_.i18n.languages", |call| {
        languages(&Request::of(&call)?).await
    }),
    function!("tui_gateway.methods_i18n:_.i18n.catalog", |call| {
        catalog(&Request::of(&call)?).await
    }),
    function!("tui_gateway.methods_tools:_.learning.frames", |call| {
        timeline(&Request::of(&call)?).await
    }),
    function!("tui_gateway.methods_tools:_.learning.detail", |call| {
        learned(&Request::of(&call)?, "node_detail", &["id"]).await
    }),
    function!("tui_gateway.methods_tools:_.learning.delete", |call| {
        learned(&Request::of(&call)?, "delete_node", &["id"]).await
    }),
    function!("tui_gateway.methods_tools:_.learning.edit", |call| {
        learned(&Request::of(&call)?, "edit_node", &["id", "content"]).await
    }),
    function!("tui_gateway.methods_machine:_.machine.facts", |call| {
        computer(&Request::of(&call)?).await
    }),
    function!(
        "tui_gateway.methods_session:_.session.events.stats",
        |call| { kept_events(&Request::of(&call)?).await }
    ),
    function!(
        "tui_gateway.methods_shared_metrics:_.shared_metrics.slash_command",
        |call| { count_command(&Request::of(&call)?).await }
    ),
    function!(
        "tui_gateway.methods_shared_metrics:_.shared_metrics.startup_latency",
        |call| { count_start(&Request::of(&call)?).await }
    ),
];

const PLUGINS: &str = "hermes_cli.plugins:discover_plugins";

/// The computer of the gateway. The name of the person is left out: only the first start shows it.
async fn computer(request: &Request<'_>) -> Step<Value> {
    let read = "hermes_platform.host.summary:summary";
    let mut facts: Map<String, Value> = request.any.function(read, ()).await?;
    facts.shift_remove("full_name");
    Ok(request.ok(facts))
}

/// How many of the newest events the gateway keeps for a client that comes back.
async fn kept_events(request: &Request<'_>) -> Step<Value> {
    let read = request.any.other("tui_gateway.event_replay:replay_stats");
    Ok(request.ok(read.make("", ()).await?))
}

/// The width of the terminal has changed.
async fn resize(request: &Request<'_>, session: &Live<'_>) -> Step<Value> {
    let width = request.given("cols").unwrap_or(80.into());
    let width: Value = session.function("builtins:int", [width]).await?;
    session.put("", "cols", &width).await?;
    Ok(request.ok(json!({"cols": width})))
}

/// The battery of the computer, for the status line. A computer without one gives an answer too.
async fn battery(request: &Request<'_>) -> Step<Value> {
    let read = async {
        let read = request.any.other("agent.battery:read_battery");
        let battery = read.part_of("", ()).await?;
        let Tuple { items }: Tuple<(Value, Value, Value)> =
            self::read(&battery, &["available", "percent", "plugged"]).await?;
        let (available, percent, plugged) = items;
        let kind: Value = request
            .any
            .function("agent.battery:battery_category", [battery])
            .await?;
        Ok(
            json!({"available": available, "percent": percent, "plugged": plugged, "category": kind}),
        )
    };
    let none = json!({"available": false, "percent": null, "plugged": null, "category": "dim"});
    Ok(request.ok(except(read.await)?.unwrap_or(none)))
}

/// The helper agents that work now, and how many there can be.
async fn helpers(request: &Request<'_>) -> Step<Value> {
    let ask = async |name: &str| {
        let name = format!("agent.subagents.spawn:{name}");
        request.any.function::<Value>(&name, ()).await
    };
    Ok(request.ok(json!({
        "active": ask("list_active_subagents").await?, "paused": ask("is_spawn_paused").await?,
        "max_spawn_depth": ask("_get_max_spawn_depth").await?,
        "max_concurrent_children": ask("_get_max_concurrent_children").await?,
    })))
}

/// Saves a long paste as a file, and the terminal shows only its name.
async fn paste(request: &Request<'_>) -> Step<Value> {
    static COUNT: AtomicU64 = AtomicU64::new(0);

    let Some(text) = request.get("text").as_str().filter(|text| !text.is_empty()) else {
        return Ok(request.no(4004, "empty paste"));
    };
    let number = COUNT.fetch_add(1, Ordering::Relaxed) + 1;
    let lines = text.matches('\n').count() + 1;
    // The request can come from another profile than the one of the gateway.
    let home = "tui_gateway.ws_legacy_fallback:connection_profile_home";
    let home: Option<String> = request.any.function(home, ()).await?;
    let home = match home.filter(|home| !home.is_empty()) {
        Some(home) => PathBuf::from(home),
        None => {
            request
                .server("_hermes_home")
                .field::<HermesPath>("")
                .await?
                .path
        }
    };
    let folder = home.join("pastes");
    let file = folder.join(format!(
        "paste_{number}_{}.txt",
        Local::now().format("%H%M%S")
    ));
    let (path, text) = (file.to_string_lossy().into_owned(), text.to_owned());
    let write = move || -> io::Result<()> {
        fs::create_dir_all(folder)?;
        fs::write(file, text)
    };
    blocking(write)
        .await?
        .map_err(|error| HermesError::os(&error))?;
    let short = format!("[Pasted text #{number}: {lines} lines \u{2192} {path}]");
    Ok(request.ok(json!({"placeholder": short, "path": path, "lines": lines})))
}

/// A picture as text for the terminal of the person. The gateway serves many terminals, so its own one says nothing.
async fn picture(request: &Request<'_>) -> Step<Value> {
    const MOST_COLUMNS: i64 = 64;
    const MOST_ROWS: i64 = 16;

    let of = |name: &str| request.any.other(&format!("agent.terminal_image:{name}"));
    let settings: Map<String, Value> = request.server("_display_cfg").call("", ()).await?;
    let wish = settings
        .get("inline_images")
        .cloned()
        .unwrap_or_else(|| "auto".into());
    let is_kitty = request.get("terminal") == "kitty";
    let named = json!({
        "graphics": *request.get("graphics") == true, "detected": if is_kitty { "kitty" } else { "unicode" },
    });
    let mode: Value = of("resolve_inline_mode")
        .call_named("", [wish], named)
        .await?;
    let path: Value = of("local_image_path")
        .call("", [request.given("path")])
        .await?;
    let (Ok(columns), Ok(rows)) = (request.number("cols", 0), request.number("rows", 0)) else {
        return Ok(request.no(4072, "cols and rows must be integers"));
    };
    let off = json!({"mode": "off"});
    if !is_true(&path) {
        return Ok(request.ok(off));
    }
    let named = json!({
        "mode": mode, "max_cols": columns.min(MOST_COLUMNS), "max_rows": rows.min(MOST_ROWS),
    });
    let image: Option<Record<Map<String, Value>>> = of("render_inline_image")
        .call_named("", [path], named)
        .await?;
    let Some(Record {
        fields: mut image, ..
    }) = image
    else {
        return Ok(request.ok(off));
    };
    let cells = image.remove("cells").unwrap_or_default();
    let fields = if image.get("mode").is_some_and(|mode| mode == "kitty") {
        &["mode", "cols", "rows", "color", "transmit", "placeholder"][..]
    } else {
        image.insert("cells".to_owned(), joined(cells)?);
        image.insert("mode".to_owned(), "unicode".into());
        &["mode", "cols", "rows", "cells"]
    };
    image.retain(|name, _| fields.contains(&name.as_str()));
    Ok(request.ok(image))
}

/// Each cell has an upper and a lower color. The terminal wants the numbers of both in one list.
pub(super) fn joined(rows: Value) -> Step<Value> {
    type Cell = Items<Items<Value>>;
    let rows: Vec<Vec<Cell>> = serde_json::from_value(rows)
        .map_err(|error| HermesError::new("builtins:TypeError", error.to_string()))?;
    let cell = |Items(colors): Cell| colors.into_iter().flat_map(|Items(color)| color).collect();
    let row = |row: Vec<Cell>| row.into_iter().map(cell).collect::<Vec<Vec<Value>>>();
    Ok(json!(rows.into_iter().map(row).collect::<Vec<_>>()))
}

/// Plugins can bring languages, and maybe nothing loaded the plugins until now.
async fn load_packs(plugins: &Live<'_>) -> Step<()> {
    if let Err(error) = except(plugins.call::<Value>("", ()).await)? {
        let error = error.text();
        tracing::warn!(
            "i18n: plugin discovery failed; serving languages without plugin packs: {error}"
        );
    }
    Ok(())
}

const FAILED: i64 = 5400;

async fn languages(request: &Request<'_>) -> Step<Value> {
    let work = async {
        request
            .server("_load_language_packs")
            .call::<Value>("", ())
            .await?;
        request
            .any
            .function::<Value>("agent.i18n:language_options", ())
            .await
    };
    Ok(match except(work.await)? {
        Ok(all) => request.ok(json!({"languages": all})),
        Err(error) => request.no(FAILED, error.text()),
    })
}

/// The texts of one language for one program, such as the terminal.
async fn catalog(request: &Request<'_>) -> Step<Value> {
    let Items(programs): Items<String> = request
        .any
        .other("agent.i18n_layers:SURFACES")
        .field("")
        .await?;
    let program = if request.is_set("surface") {
        python::str_of(request.get("surface"))
    } else {
        request
            .any
            .other("agent.i18n_layers:CORE_SURFACE")
            .field("")
            .await?
    };
    if !programs.contains(&program) {
        return Ok(request.no(
            4002,
            format!("surface must be one of {}", programs.join(", ")),
        ));
    }
    let work = async {
        request
            .server("_load_language_packs")
            .call::<Value>("", ())
            .await?;
        let wish = request.given("lang").unwrap_or_else(|| "".into());
        let language: Option<String> = request
            .any
            .function("agent.i18n:resolve_language_id", [wish])
            .await?;
        let language = language.filter(|language| !language.is_empty());
        let language = language.unwrap_or_else(|| "en".to_owned());
        let texts = "agent.i18n:surface_catalog";
        let texts: Value = request.any.function(texts, (&language, &program)).await?;
        Ok(json!({"lang": language, "surface": program, "messages": texts}))
    };
    Ok(match except(work.await)? {
        Ok(catalog) => request.ok(catalog),
        Err(error) => request.no(FAILED, error.text()),
    })
}

/// The pictures of `/journey`: what the agent learned, day by day.
async fn timeline(request: &Request<'_>) -> Step<Value> {
    let size = |name, other| {
        let value = request.get(name);
        if is_true(value) {
            whole_number(value)
        } else {
            Some(other)
        }
    };
    let sizes = [size("cols", 80), size("rows", 24), size("frames", 48)];
    // One wrong number gives the normal size for all.
    let [columns, rows, frames] = match sizes {
        [Some(columns), Some(rows), Some(frames)] => [columns, rows, frames],
        _ => [80, 24, 48],
    };
    let graph = new("agent.learning_graph:build_learning_graph", (), json!({}));
    let named = json!({"cols": columns.max(20), "rows": rows.max(10), "frames": frames});
    let draw = request
        .any
        .other("agent.learning_graph_render:render_frames");
    Ok(request.ok(draw.make_named("", [graph], named).await?))
}

/// It is `tui_gateway.methods_tools:_learning_mutation` of Hermes: shows, removes or changes one thing that the agent
/// learned.
async fn learned(request: &Request<'_>, work: &str, names: &[&str]) -> Step<Value> {
    let text = |name: &&str| {
        request
            .params
            .get(*name)
            .map_or_else(String::new, python::str_of)
    };
    let args: Vec<_> = names.iter().map(text).collect();
    let work = request
        .any
        .other(&format!("agent.learning_mutations:{work}"));
    Ok(request.ok(work.make("", args).await?))
}

async fn count_command(request: &Request<'_>) -> Step<Value> {
    let command = request.get("command");
    let command = if is_true(command) {
        python::str_of(command)
    } else {
        String::new()
    };
    let place: Value = request
        .server("_resolve_session_platform")
        .call("", ())
        .await?;
    let count = "hermes_cli.observability.shared_metrics_events:record_slash_command";
    let named = json!({"command": command, "surface": place});
    request
        .any
        .other(count)
        .call_named::<Value>("", (), named)
        .await?;
    Ok(request.ok(json!({"ok": true})))
}

async fn count_start(request: &Request<'_>) -> Step<Value> {
    let place = if request.is_set("surface") {
        request.given("surface").unwrap_or_default()
    } else {
        request
            .server("_resolve_session_platform")
            .call("", ())
            .await?
    };
    let named = json!({
        "client_surface": place, "elapsed_ms": request.given("elapsed_ms"), "launch_id": request.given("launch_id"),
    });
    let count = "hermes_cli.observability.shared_metrics_startup:record_rpc_startup_latency";
    request
        .any
        .other(count)
        .call_named::<Value>("", (), named)
        .await?;
    Ok(request.ok(json!({"ok": true})))
}
