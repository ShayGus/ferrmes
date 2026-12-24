//! The saved trees of helper agents (`spawn_tree.*`): a terminal saves one after each answer and can show it again.

use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use chrono::DateTime;
use serde_json::{Value, json};

use super::{super::step::Step, Request};
use crate::gateway::{
    python,
    rules::{
        HermesError, Rule,
        live::Live,
        log::blocking,
        values::{HermesPath, Plain, PlainRef, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!("tui_gateway.methods_session:_.spawn_tree.save", |call| {
        save(&Request::of(&call)?).await
    }),
    function!("tui_gateway.methods_session:_.spawn_tree.list", |call| {
        list(&Request::of(&call)?).await
    }),
    function!("tui_gateway.methods_session:_.spawn_tree.load", |call| {
        load(&Request::of(&call)?).await
    }),
];

async fn root(request: &Request<'_>) -> Step<PathBuf> {
    let root: HermesPath = request.server("_spawn_trees_root").call("", ()).await?;
    Ok(root.path)
}

/// The folder with the trees of the chat in the request.
async fn folder(request: &Request<'_>) -> Step<PathBuf> {
    let id = request.text("session_id");
    let id = if id.is_empty() { "default" } else { &id };
    let folder: HermesPath = request
        .server("_spawn_tree_session_dir")
        .call("", [id])
        .await?;
    Ok(folder.path)
}

/// `float(value)`.
async fn float(any: &Live<'_>, value: &Value) -> Step<f64> {
    match value.as_f64() {
        Some(number) => Ok(number),
        None => any.function("builtins:float", [PlainRef(value)]).await,
    }
}

async fn save(request: &Request<'_>) -> Step<Value> {
    let agents = request.get("subagents");
    let Some(count) = agents.as_array().map(Vec::len).filter(|count| *count > 0) else {
        return Ok(request.no(4000, "subagents list required"));
    };
    let folder = folder(request).await?;
    let end = if request.is_set("finished_at") {
        float(&request.any, request.get("finished_at")).await?
    } else {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs_f64()
    };
    let start = if request.is_set("started_at") {
        Some(float(&request.any, request.get("started_at")).await?)
    } else {
        None
    };
    let seconds = Duration::try_from_secs_f64(end)
        .ok()
        .map(|time| time.as_secs());
    let time = seconds.and_then(|time| DateTime::from_timestamp(time.try_into().ok()?, 0));
    let Some(time) = time else {
        let error = format!("year is out of range: {end}");
        return Err(HermesError::new("builtins:ValueError", error));
    };
    let label = request.get("label");
    let mut tree = json!({
        "session_id": request.text("session_id"), "started_at": start, "finished_at": end,
        "label": if is_true(label) { python::str_of(label) } else { String::new() },
    });
    let mut line = tree.clone();
    let path = folder.join(format!("{}.json", time.format("%Y%m%dT%H%M%S")));
    line["path"] = path.to_string_lossy().into();
    line["count"] = count.into();
    tree["subagents"] = agents.clone();
    let file = path.clone();
    let write = move || {
        let mut text = Vec::new();
        python::write_json_line(&mut text, &tree)?;
        fs::write(file, text)
    };
    if let Err(error) = blocking(write).await? {
        let error = HermesError::os(&error).text();
        return Ok(request.no(5000, format!("spawn_tree.save failed: {error}")));
    }
    let answer = json!({"path": line["path"], "session_id": line["session_id"]});
    let add = request.server("_append_spawn_tree_index");
    add.call::<Value>("", (HermesPath { path: folder }, line))
        .await?;
    Ok(request.ok(answer))
}

/// The saved trees, the newest one first.
async fn list(request: &Request<'_>) -> Step<Value> {
    let folders = if request.is_set("cross_session") {
        let root = root(request).await?;
        blocking(move || folders_in(&root))
            .await?
            .map_err(|error| HermesError::os(&error))?
    } else {
        vec![folder(request).await?]
    };
    let mut all: Vec<Value> = Vec::new();
    for path in folders {
        let folder = HermesPath { path };
        let read = request.server("_read_spawn_tree_index");
        let known: Vec<Plain> = read.call("", [&folder]).await?;
        let found = blocking(move || {
            if known.is_empty() {
                return old_trees(&folder.path);
            }
            let is_there = |tree: &Value| {
                let path = tree["path"].as_str().filter(|path| !path.is_empty());
                path.is_some_and(|path| Path::new(path).exists())
            };
            // A person can delete the file of a tree.
            Ok(known
                .into_iter()
                .map(|Plain(tree)| tree)
                .filter(is_there)
                .collect())
        });
        all.extend(found.await?.map_err(|error| HermesError::os(&error))?);
    }
    all.sort_by(|a, b| {
        let end = |tree: &Value| tree["finished_at"].as_f64().unwrap_or_default();
        end(b).total_cmp(&end(a))
    });
    let most = request.number("limit", 50)?;
    // A number below 0 counts from the end, as in `entries[:limit]`.
    let most = match usize::try_from(most) {
        Ok(most) => most,
        Err(_) => all
            .len()
            .saturating_sub(usize::try_from(most.unsigned_abs()).unwrap_or(usize::MAX)),
    };
    all.truncate(most);
    Ok(request.ok(json!({"entries": Plain(all.into())})))
}

fn folders_in(root: &Path) -> io::Result<Vec<PathBuf>> {
    let mut folders = Vec::new();
    for entry in fs::read_dir(root)? {
        let path = entry?.path();
        if path.is_dir() {
            folders.push(path);
        }
    }
    Ok(folders)
}

/// The trees of a folder from before Hermes had a list of them.
fn old_trees(folder: &Path) -> io::Result<Vec<Value>> {
    let mut trees = Vec::new();
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if path.extension().is_some_and(|kind| kind == "json") {
            trees.extend(old_tree(&path));
        }
    }
    Ok(trees)
}

/// It is `tui_gateway.methods_session:_legacy_spawn_tree_entry` of Hermes. A broken file has an entry too, so that the
/// person sees it.
fn old_tree(path: &Path) -> Option<Value> {
    let changed = fs::metadata(path).ok()?.modified().ok()?;
    let changed = changed.duration_since(UNIX_EPOCH).ok()?.as_secs_f64();
    let tree = fs::read_to_string(path)
        .ok()
        .and_then(|text| python::parse(&text).ok());
    let part = |name: &str| {
        tree.as_ref()
            .and_then(|tree| tree.get(name))
            .filter(|value| is_true(value))
    };
    let folder = path.parent().and_then(Path::file_name).unwrap_or_default();
    Some(json!({
        "path": path.to_string_lossy(),
        "session_id": part("session_id").cloned().unwrap_or_else(|| folder.to_string_lossy().into()),
        "finished_at": part("finished_at").cloned().unwrap_or_else(|| changed.into()),
        "started_at": tree.as_ref().and_then(|tree| tree.get("started_at")),
        "label": part("label").cloned().unwrap_or_else(|| "".into()),
        "count": part("subagents").and_then(Value::as_array).map_or(0, Vec::len),
    }))
}

async fn load(request: &Request<'_>) -> Step<Value> {
    let path = request.text("path");
    if path.is_empty() {
        return Ok(request.no(4000, "path required"));
    }
    let real = async |path: &str| {
        request
            .any
            .function::<String>("os.path:realpath", [path])
            .await
    };
    let root = real(&root(request).await?.to_string_lossy()).await?;
    let file = real(&path).await?;
    if !Path::new(&file).starts_with(&root) {
        let (file, root) = (python::quoted(&file), python::quoted(&root));
        let error =
            format!("path outside spawn-trees root: {file} is not in the subpath of {root}");
        return Ok(request.no(4030, error));
    }
    let failed = |error: String| Ok(request.no(5000, format!("spawn_tree.load failed: {error}")));
    let text = match blocking(move || fs::read_to_string(file)).await? {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::InvalidData => {
            return Err(HermesError::new("builtins:ValueError", error.to_string()));
        }
        Err(error) => return failed(HermesError::os(&error).text()),
    };
    // Python tells the place of a mistake in the text.
    match request.any.function::<Plain>("json:loads", [text]).await {
        Ok(tree @ Plain(Value::Object(_))) => Ok(request.ok(tree)),
        Ok(_) => failed("snapshot is not a JSON object".to_owned()),
        Err(error) if error.is("json.decoder:JSONDecodeError") => failed(error.text()),
        Err(error) => Err(error),
    }
}
