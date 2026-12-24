//! `agent.skill_bundles`: one command that loads more than one skill. Each bundle is a small YAML file.

use std::path::PathBuf;

use ferrmes_commands::function;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::{
    folders::Fields,
    messages::{Header, Loaded, Wanted},
};
use crate::{
    loose::{text, to_text},
    python::strip,
    rules::{
        Call, Rule,
        live::Live,
        macros::plain,
        values::{HermesPath, Set, Tuple, is_true},
    },
    step::{Step, except, is_a},
};

pub const RULES: &[Rule] = &[
    function!("agent.skill_bundles:_bundles_dir", |call| {
        folder(&near(&call)).await.map(|path| HermesPath { path })
    }),
    function!("agent.skill_bundles:_iter_bundle_files", |call| {
        let folder = near(&call)
            .function::<HermesPath>("agent.skill_bundles:_bundles_dir", ())
            .await;
        folder.map(|folder| files_in(&folder.path))
    }),
    plain!("agent.skill_bundles:_bundles_sig", &[], |call,
                                                     files: Vec<
        HermesPath,
    >| {
        let mut entries: Vec<_> = files
            .iter()
            .filter_map(|file| {
                let content = std::fs::read(&file.path).ok()?;
                let sum = Sha256::digest(content);
                let sum: String = sum.iter().map(|byte| format!("{byte:02x}")).collect();
                Some((file.path.to_string_lossy().into_owned(), sum))
            })
            .collect();
        entries.sort();
        Tuple {
            items: entries
                .into_iter()
                .map(|items| Tuple { items })
                .collect::<Vec<_>>(),
        }
    }),
    function!("agent.skill_bundles:_load_bundle_file", |call| {
        let path: HermesPath = call.get("path")?;
        load(&near(&call), &path).await
    }),
    function!("agent.skill_bundles:scan_bundles", |call| {
        scan(&near(&call)).await.map(|bundles| json!(bundles))
    }),
    function!("agent.skill_bundles:get_skill_bundles", |call| {
        bundles(&near(&call)).await.map(|bundles| json!(bundles))
    }),
    function!("agent.skill_bundles:resolve_bundle_command_key", |call| {
        let command: Value = call.get("command")?;
        let near = near(&call);
        async {
            let table = near
                .other("agent.skill_bundles:get_skill_bundles")
                .part_of("", ())
                .await?;
            near.function::<Value>("agent.skill_bundles:resolve_slash_key", (command, table))
                .await
        }
        .await
    }),
    function!(
        "agent.skill_bundles:build_bundle_invocation_message",
        |call| {
            let [key, instruction, task, app] = [
                call.get("cmd_key")?,
                call.get("user_instruction")?,
                call.get("task_id")?,
                call.get("platform")?,
            ];
            message(&near(&call), &key, &instruction, &task, &app).await
        }
    ),
];

fn near(call: &Call) -> Live<'_> {
    Live::name(call, "agent.skill_bundles:logger")
}

async fn folder(near: &Live<'_>) -> Step<PathBuf> {
    let own: Option<String> = near
        .function("agent.skill_bundles:os.environ.get", ["HERMES_BUNDLES_DIR"])
        .await?;
    if let Some(own) = own.filter(|own| !own.is_empty()) {
        return near.function("os.path:expanduser", [own]).await;
    }
    let home: HermesPath = near
        .function("agent.skill_bundles:get_hermes_home", ())
        .await?;
    Ok(home.path.join("skill-bundles"))
}

/// First all files with `.yaml` in the order of their names, and then those with `.yml`.
fn files_in(folder: &std::path::Path) -> Vec<HermesPath> {
    let mut files: Vec<_> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()))
        .collect();
    files.sort();
    let of = |end: &'static str| {
        files
            .iter()
            .filter(move |file| file.to_string_lossy().ends_with(end))
    };
    of(".yaml")
        .chain(of(".yml"))
        .map(|path| HermesPath { path: path.clone() })
        .collect()
}

/// Reads one file. A broken one gives a line in the log and no bundle.
async fn load(near: &Live<'_>, path: &HermesPath) -> Step<Option<Value>> {
    let read = async {
        let read = near.other("agent.skill_bundles:Path.read_text");
        let text: String = read
            .call_named("", [path], json!({"encoding": "utf-8-sig"}))
            .await?;
        near.function::<Value>("agent.skill_bundles:yaml.safe_load", [text])
            .await
    };
    let data = match except(read.await)? {
        Ok(data) => data,
        Err(error) => {
            let line = if is_a(near, &error, &["builtins:OSError"]).await? {
                "Could not read bundle %s: %s"
            } else if is_a(near, &error, &["agent.skill_bundles:yaml.YAMLError"]).await? {
                "Invalid YAML in bundle %s: %s"
            } else {
                return Err(error);
            };
            near.call::<()>("warning", json!([line, path, error.text()]))
                .await?;
            return Ok(None);
        }
    };
    let bundle = match data {
        Value::Object(data) => bundle(near, path, &data).await?,
        _ => Err("is not a mapping"),
    };
    match bundle {
        Ok(bundle) => Ok(Some(bundle)),
        Err(reason) => {
            near.call::<()>("warning", json!(["Bundle %s %s; skipping", path, reason]))
                .await?;
            Ok(None)
        }
    }
}

async fn bundle(
    near: &Live<'_>,
    path: &HermesPath,
    data: &Fields,
) -> Step<Result<Value, &'static str>> {
    let field = |name: &str| strip(&text(data.get(name).unwrap_or(&Value::Null))).to_owned();
    let mut name = data
        .get("name")
        .filter(|name| is_true(name))
        .map(to_text)
        .unwrap_or_default();
    if name.is_empty() {
        name = path
            .path
            .file_stem()
            .map_or_default(|name| name.to_string_lossy().into_owned());
    }
    let name = strip(&name);
    if name.is_empty() {
        return Ok(Err("has no name"));
    }
    let Some(Value::Array(skills)) = data.get("skills").filter(|skills| is_true(skills)) else {
        return Ok(Err("has no skills list"));
    };
    let skills: Vec<_> = skills
        .iter()
        .map(|skill| strip(&to_text(skill)).to_owned())
        .collect();
    let skills: Vec<_> = skills
        .into_iter()
        .filter(|skill| !skill.is_empty())
        .collect();
    if skills.is_empty() {
        return Ok(Err("has empty skills list"));
    }
    let slug: String = near
        .function("agent.skill_bundles:_slugify", [name])
        .await?;
    if slug.is_empty() {
        return Ok(Err("yielded empty slug"));
    }
    let mut about = field("description");
    if about.is_empty() {
        about = format!("Load {} skills as a bundle", skills.len());
    }
    Ok(Ok(json!({
        "name": name, "slug": slug, "skills": skills, "path": path.path, "description": about,
        "instruction": field("instruction"),
    })))
}

/// Reads all files and keeps the bundles. When two have the same command, the first one wins.
async fn scan<'a>(near: &Live<'a>) -> Step<Live<'a>> {
    let files: Vec<HermesPath> = near
        .function("agent.skill_bundles:_iter_bundle_files", ())
        .await?;
    // The sum comes first. When a file changes in the middle, the next look reads all again.
    let sum: Value = near
        .function("agent.skill_bundles:_bundles_sig", [&files])
        .await?;
    let mut found = Map::new();
    for file in &files {
        let bundle: Option<Value> = near
            .function("agent.skill_bundles:_load_bundle_file", [file])
            .await?;
        let Some(bundle) = bundle else {
            continue;
        };
        let key = format!("/{}", to_text(&bundle["slug"]));
        if let Some(first) = found.get(&key) {
            let line = "Duplicate bundle slug %s from %s; keeping %s";
            near.call::<()>("warning", json!([line, key, file, first["path"]]))
                .await?;
            continue;
        }
        found.insert(key, bundle);
    }
    let found = near.other("builtins:dict").part_of("", [found]).await?;
    let names = near.other("agent.skill_bundles:__dict__");
    names.put("", "_bundles_cache", &found).await?;
    names.put("", "_bundles_cache_mtime", sum).await?;
    Ok(found)
}

async fn bundles<'a>(near: &Live<'a>) -> Step<Live<'a>> {
    let files: Vec<HermesPath> = near
        .function("agent.skill_bundles:_iter_bundle_files", ())
        .await?;
    let sum: Value = near
        .function("agent.skill_bundles:_bundles_sig", [files])
        .await?;
    let known = near.other("agent.skill_bundles:_bundles_cache");
    let old: Value = near
        .other("agent.skill_bundles:_bundles_cache_mtime")
        .field("")
        .await?;
    if !known.is_true().await? || old != sum {
        near.function::<Value>("agent.skill_bundles:scan_bundles", ())
            .await?;
    }
    known.part_of("copy", ()).await?;
    near.other("agent.skill_bundles:__dict__")
        .part_of("__getitem__", ["_bundles_cache"])
        .await
}

/// The message for the agent with all skills of a bundle, the names of the loaded ones, and of those that are missing.
async fn message(
    near: &Live<'_>,
    key: &Value,
    instruction: &Value,
    task: &Value,
    app: &Value,
) -> Step<Option<Loaded>> {
    let all = near
        .other("agent.skill_bundles:get_skill_bundles")
        .part_of("", ())
        .await?;
    let info: Option<Fields> = all.call("get", [key]).await?;
    let Some(info) = info.filter(|info| !info.is_empty()) else {
        return Ok(None);
    };
    let name = info.get("name").map_or_default(to_text);
    let skills = info
        .get("skills")
        .and_then(Value::as_array)
        .into_iter()
        .flatten();
    let off: Set<String> = near
        .function("agent.skill_commands:_disabled_skill_names", [app])
        .await?;
    let wanted = Wanted {
        ids: skills.map(|skill| strip(&text(skill)).to_owned()).collect(),
        off: off.items,
        ..Wanted::default()
    };
    let note = |_: &str| format!("[Loaded as part of the \"{name}\" skill bundle.]");
    let blocks = wanted.blocks(near, task, note).await?;
    if blocks.texts.is_empty() {
        return Ok(None);
    }
    let header = Header {
        subject: format!("\"{name}\" skill bundle"),
        lead: Some(format!("Bundle: {name}")),
        more: info.get("instruction").map_or_default(text),
        instruction: text(instruction),
    };
    Ok(Some(blocks.message(&header)))
}
