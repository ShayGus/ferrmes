//! Where the skills are: the folder of the profile, the folders in the settings, and those of a project that the
//! person trusts.

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

use ferrmes_commands::function;
use serde_json::{Map, Value, json};

use crate::{
    files::resolve,
    loose::{dict, to_text},
    python::strip,
    rules::{
        Call, Rule,
        live::Live,
        macros::plain,
        values::{AnyPath, HermesPath, Set, Tuple, is_true},
    },
    step::{Step, except},
};

/// The order of the folders. A skill of a lower number wins over one with the same name.
const PROJECT: u8 = 0;
const LOCAL: u8 = 1;
const NEW: u8 = 2;
const OTHER: u8 = 3;

/// Folders of other tools, and of Hermes itself. No skill is in them.
const NO_SKILLS: [&str; 17] = [
    ".git",
    ".github",
    ".hub",
    ".archive",
    ".curator_backups",
    ".locks",
    ".hermes-dist",
    ".venv",
    "venv",
    "node_modules",
    "site-packages",
    "__pycache__",
    ".tox",
    ".nox",
    ".pytest_cache",
    ".mypy_cache",
    ".ruff_cache",
];

/// Folders in a skill. The agent opens their files by name.
const PARTS_OF_SKILL: [&str; 4] = ["references", "templates", "assets", "scripts"];

pub const RULES: &[Rule] = &[
    plain!(
        "agent.skill_utils:is_excluded_skill_path",
        &[],
        |call, path: AnyPath, root: Option<HermesPath>| {
            let is_other = path
                .0
                .iter()
                .any(|part| NO_SKILLS.iter().any(|name| part == *name));
            is_other || is_part(&path.0, root.as_ref())
        }
    ),
    plain!(
        "agent.skill_utils:is_skill_support_path",
        &[],
        |call, path: AnyPath, root: Option<HermesPath>| { is_part(&path.0, root.as_ref()) }
    ),
    function!("agent.skill_utils:_config_cache_key", |call| {
        let file: HermesPath = call.get("config_path")?;
        let near = near(&call);
        let version = near.function::<Option<Tuple<Vec<Value>>>>(
            "hermes_cli.config_backend:config_cache_version_or_none",
            [&file],
        );
        version.await.map(|version| {
            version.map(|version| {
                let mut items = vec![file.path.to_string_lossy().into()];
                items.extend(version.items);
                Tuple { items }
            })
        })
    }),
    function!("agent.skill_utils:_load_skill_config", |call| {
        near(&call)
            .function::<Value>(
                "hermes_cli.config_effective:load_user_config_raw_last_good",
                (),
            )
            .await
    }),
    function!("agent.skill_utils:_skills_cfg", |call| {
        let config = near(&call)
            .function::<Value>("agent.skill_utils:_load_skill_config", ())
            .await;
        config.map(|config| dict(&config["skills"]).cloned())
    }),
    function!("agent.skill_utils:_skills_cfg_get", |call| {
        let key: String = call.get("key")?;
        setting(&near(&call), &key).await
    }),
    function!("agent.skill_utils:_expand_path", |call| {
        let entry: String = call.get("entry")?;
        expanded(&near(&call), &entry)
            .await
            .map(|path| HermesPath { path })
    }),
    function!("agent.skill_utils:_home_relative", |call| {
        let path: HermesPath = call.get("p")?;
        in_home(&near(&call), path.path)
            .await
            .map(|path| HermesPath { path })
    }),
    function!("agent.skill_utils:get_disabled_skill_names", |call| {
        let app: Option<String> = call.get("platform")?;
        disabled(&near(&call), app).await.map(|items| Set {
            items,
            is_frozen: false,
        })
    }),
    function!("agent.skill_utils:parse_config_string_list", |call| {
        let value: Value = call.get("value")?;
        names(&near(&call), value).await
    }),
    function!("agent.skill_utils:_normalize_string_set", |call| {
        let value: Value = call.get("values")?;
        let names = names(&near(&call), value).await;
        names.map(|names| {
            let names: BTreeSet<_> = names.iter().map(|name| strip(name).to_owned()).collect();
            let items = names
                .into_iter()
                .filter(|name| !name.is_empty())
                .collect::<Vec<_>>();
            Set {
                items,
                is_frozen: false,
            }
        })
    }),
    plain!(
        "agent.skill_utils:_config_str_list",
        &[],
        |call, raw: Value| { texts(&raw) }
    ),
    function!("agent.skill_utils:get_external_skills_dirs", |call| {
        others(&near(&call)).await.map(paths)
    }),
    function!("agent.skill_utils:get_skill_create_dir", |call| {
        for_new(&near(&call))
            .await
            .map(|path| path.map(|path| HermesPath { path }))
    }),
    function!("agent.skill_utils:get_skill_search_roots", |call| {
        let local: Option<AnyPath> = call.get("local")?;
        let with_project = is_true(&call.get("include_project")?);
        let all = all(&near(&call), local.map(|local| local.0), with_project).await;
        all.map(|all| {
            let all = all.into_iter().map(|(order, path)| Tuple {
                items: (order, HermesPath { path }),
            });
            all.collect::<Vec<_>>()
        })
    }),
    function!("agent.skill_utils:get_all_skills_dirs", |call| {
        let search = near(&call).other("agent.skill_utils:get_skill_search_roots");
        let all = search.call_named::<Vec<Tuple<(Value, Value)>>>(
            "",
            (),
            json!({"include_project": false}),
        );
        all.await
            .map(|all| all.into_iter().map(|root| root.items.1).collect::<Vec<_>>())
    }),
    function!("agent.skill_utils:find_project_root", |call| {
        let start: Option<AnyPath> = call.get("start")?;
        project(&near(&call), start.map(|start| start.0))
            .await
            .map(|path| path.map(|path| HermesPath { path }))
    }),
    function!(
        "agent.skill_utils:_project_trusted_dirs_from_config",
        |call| {
            trusted(&near(&call)).await.map(|items| Set {
                items: paths(items),
                is_frozen: false,
            })
        }
    ),
    function!("agent.skill_utils:is_project_root_trusted", |call| {
        let root: AnyPath = call.get("root")?;
        let trusted = near(&call)
            .function::<Set<HermesPath>>("agent.skill_utils:_project_trusted_dirs_from_config", ());
        trusted.await.map(|trusted| {
            trusted
                .items
                .iter()
                .any(|known| known.path == resolve(&root.0))
        })
    }),
    function!("agent.skill_utils:_candidate_project_skills_dirs", |call| {
        let root: HermesPath = call.get("root")?;
        local(&near(&call)).await.map(|local| {
            let folders = [".hermes", ".agents"].map(|name| root.path.join(name).join("skills"));
            let folders = folders
                .into_iter()
                .filter(|folder| folder.is_dir())
                .map(|folder| resolve(&folder));
            paths(
                folders
                    .filter(|folder| *folder != resolve(&local))
                    .collect(),
            )
        })
    }),
    function!("agent.skill_utils:_current_project_root", |call| {
        let trusted = is_true(&call.get("trusted")?);
        current(&near(&call), trusted).await
    }),
    function!("agent.skill_utils:get_project_skills_dirs", |call| {
        let near = near(&call);
        async {
            let root: Option<HermesPath> = near
                .function("agent.skill_utils:_current_project_root", [true])
                .await?;
            match root {
                Some(root) => {
                    near.function("agent.skill_utils:_candidate_project_skills_dirs", [root])
                        .await
                }
                None => Ok(json!([])),
            }
        }
        .await
    }),
    function!("agent.skill_utils:normalize_skill_lookup_name", |call| {
        let name: Option<String> = call.get("identifier")?;
        short_name(&near(&call), strip(&name.unwrap_or_default())).await
    }),
];

fn near(call: &Call) -> Live<'_> {
    Live::name(call, "agent.skill_utils:logger")
}

fn paths(paths: Vec<PathBuf>) -> Vec<HermesPath> {
    paths.into_iter().map(|path| HermesPath { path }).collect()
}

/// Whether the path is in a folder that belongs to one skill, such as `scripts`.
fn is_part(path: &Path, root: Option<&HermesPath>) -> bool {
    let base = root
        .filter(|_| !path.is_absolute())
        .map_or(Path::new(""), |root| &root.path);
    path.ancestors().skip(1).any(|folder| {
        let is_part = folder
            .file_name()
            .is_some_and(|name| PARTS_OF_SKILL.iter().any(|part| name == *part));
        let skill = folder
            .parent()
            .filter(|skill| is_part && !skill.as_os_str().is_empty());
        skill.is_some_and(|skill| base.join(skill).join("SKILL.md").exists())
    })
}

async fn setting(near: &Live<'_>, name: &str) -> Step<Value> {
    let config: Value = near.function("agent.skill_utils:_skills_cfg", ()).await?;
    Ok(config[name].clone())
}

/// A path of the settings, with `~` and `${NAME}` in it.
async fn expanded(near: &Live<'_>, entry: &str) -> Step<PathBuf> {
    let entry: String = near
        .function("agent.skill_utils:os.path.expandvars", [entry])
        .await?;
    near.function("agent.skill_utils:os.path.expanduser", [entry])
        .await
}

/// A path of the settings without a start is in the home of Hermes.
async fn in_home(near: &Live<'_>, path: PathBuf) -> Step<PathBuf> {
    if path.is_absolute() {
        return Ok(path);
    }
    let home: HermesPath = near
        .function("hermes_constants:get_hermes_home", ())
        .await?;
    Ok(home.path.join(path))
}

async fn local(near: &Live<'_>) -> Step<PathBuf> {
    near.function::<HermesPath>("agent.skill_utils:get_skills_dir", ())
        .await
        .map(|folder| folder.path)
}

/// The skills that the person switched off, for all chat apps and for this one.
async fn disabled(near: &Live<'_>, app: Option<String>) -> Step<Vec<String>> {
    let config: Value = near.function("agent.skill_utils:_skills_cfg", ()).await?;
    let config = json!({"skills": if is_true(&config) { config } else { json!({}) }});
    let config: Value = near
        .function("hermes_cli.managed_scope:apply_managed_overlay", [config])
        .await?;
    let Some(config) = dict(&config["skills"]) else {
        return Ok(Vec::new());
    };
    let is_known = |app: &Option<String>| app.as_ref().is_some_and(|app| !app.is_empty());
    let mut app = app;
    if !is_known(&app) {
        app = near
            .function("agent.skill_utils:os.getenv", ["HERMES_PLATFORM"])
            .await?;
    }
    if !is_known(&app) {
        app = near
            .function(
                "gateway.session_context:get_session_env",
                ["HERMES_SESSION_PLATFORM"],
            )
            .await?;
    }
    let app = app.filter(|app| !app.is_empty());
    let of_app = app.and_then(|app| dict(config.get("platform_disabled")?)?.get(&app));
    let lists = [
        config.get("disabled"),
        of_app.filter(|names| !names.is_null()),
    ];
    let mut all = BTreeSet::new();
    for list in lists.into_iter().flatten() {
        let names: Set<String> = near
            .function("agent.skill_utils:_normalize_string_set", [list])
            .await?;
        all.extend(names.items);
    }
    // The agent has its own manual in this skill.
    all.remove("hermes-agent");
    Ok(all.into_iter().collect())
}

/// A list of the settings. `hermes config set` writes a list as a text.
async fn names(near: &Live<'_>, value: Value) -> Step<Vec<String>> {
    if let Some(text) = value.as_str() {
        if strip(text).starts_with('[') {
            let list = near.function::<Value>("agent.skill_utils:ast.literal_eval", [strip(text)]);
            if let Ok(Value::Array(items)) = except(list.await)? {
                return Ok(items.iter().map(to_text).collect());
            }
        }
        return Ok(vec![text.to_owned()]);
    }
    let items = match &value {
        Value::Array(items) => Some(items),
        Value::Object(tagged) => ["$tuple", "$set", "$frozenset"]
            .iter()
            .find_map(|tag| tagged.get(*tag)?.as_array()),
        _ => None,
    };
    Ok(items.into_iter().flatten().map(to_text).collect())
}

fn texts(raw: &Value) -> Vec<String> {
    let one = [raw.clone()];
    let list = match raw {
        Value::String(_) => &one[..],
        Value::Array(list) => list,
        _ => &[],
    };
    let list = list.iter().map(|entry| strip(&to_text(entry)).to_owned());
    list.filter(|entry| !entry.is_empty()).collect()
}

/// More folders with skills from the settings. The result stays until the settings change.
async fn others(near: &Live<'_>) -> Step<Vec<PathBuf>> {
    let file: HermesPath = near
        .function("agent.skill_utils:get_config_path", ())
        .await?;
    if !near
        .function::<bool>("hermes_cli.config_backend:config_exists", [&file])
        .await?
    {
        return Ok(Vec::new());
    }
    let key: Value = near
        .function("agent.skill_utils:_config_cache_key", [&file])
        .await?;
    let known = near.other("agent.skill_utils:_EXTERNAL_DIRS_CACHE");
    if !key.is_null()
        && let Some(found) = known.call::<Option<Vec<HermesPath>>>("get", [&key]).await?
    {
        return Ok(found.into_iter().map(|folder| folder.path).collect());
    }
    let config: Value = near.function("agent.skill_utils:_skills_cfg", ()).await?;
    if config.is_null() {
        return Ok(Vec::new());
    }
    let local = resolve(&local(near).await?);
    let mut found = Vec::new();
    for entry in texts(&config["external_dirs"]) {
        let folder = resolve(&in_home(near, expanded(near, &entry).await?).await?);
        if folder == local || found.contains(&folder) {
            continue;
        }
        if folder.is_dir() {
            found.push(folder);
        } else {
            let text = "External skills dir does not exist, skipping: %s";
            near.call::<()>("debug", (text, HermesPath { path: folder }))
                .await?;
        }
    }
    if !key.is_null() {
        known.put("", &key, paths(found.clone())).await?;
    }
    Ok(found)
}

/// The folder for new skills. It is `None` when it is the folder of the profile.
async fn for_new(near: &Live<'_>) -> Step<Option<PathBuf>> {
    let entry = match setting(near, "create_dir").await? {
        Value::String(entry) => entry,
        path => serde_json::from_value::<HermesPath>(path)
            .map(|path| path.path.to_string_lossy().into_owned())
            .unwrap_or_default(),
    };
    if strip(&entry).is_empty() {
        return Ok(None);
    }
    let folder = resolve(&in_home(near, expanded(near, strip(&entry)).await?).await?);
    let local = resolve(&local(near).await?);
    Ok((folder != local).then_some(folder))
}

async fn all(
    near: &Live<'_>,
    own: Option<PathBuf>,
    with_project: bool,
) -> Step<Vec<(u8, PathBuf)>> {
    let list = async |name: &str, order: u8| {
        let folders: Vec<HermesPath> = near
            .function(&format!("agent.skill_utils:{name}"), ())
            .await?;
        Step::Ok(folders.into_iter().map(move |folder| (order, folder.path)))
    };
    let mut roots = Vec::new();
    if with_project {
        roots.extend(list("get_project_skills_dirs", PROJECT).await?);
    }
    let own = match own {
        Some(own) => own,
        None => local(near).await?,
    };
    roots.push((LOCAL, own));
    let new: Option<HermesPath> = near
        .function("agent.skill_utils:get_skill_create_dir", ())
        .await?;
    roots.extend(
        new.filter(|new| new.path.is_dir())
            .map(|new| (NEW, new.path)),
    );
    roots.extend(list("get_external_skills_dirs", OTHER).await?);
    let mut seen = Vec::new();
    roots.retain(|(_, folder)| {
        let is_new = !seen.contains(folder);
        seen.push(folder.clone());
        is_new
    });
    Ok(roots)
}

/// The folder with `.git` around the place where the agent works. The home of the person is no project.
async fn project(near: &Live<'_>, start: Option<PathBuf>) -> Step<Option<PathBuf>> {
    let start = match start {
        Some(start) => start,
        None => match except(
            near.function::<AnyPath>("agent.runtime_cwd:resolve_agent_cwd", ())
                .await,
        )? {
            Ok(start) => start.0,
            Err(error)
                if error.is("builtins:OSError") || error.is("builtins:FileNotFoundError") =>
            {
                return Ok(None);
            }
            Err(error) => return Err(error),
        },
    };
    let home: HermesPath = near.function("agent.skill_utils:Path.home", ()).await?;
    let start = resolve(&start);
    let found = start
        .ancestors()
        .take(64)
        .find(|folder| folder.join(".git").exists());
    Ok(found
        .filter(|folder| *folder != resolve(&home.path))
        .map(Path::to_owned))
}

async fn trusted(near: &Live<'_>) -> Step<Vec<PathBuf>> {
    let mut found = Vec::new();
    let entries: Value = near
        .function(
            "agent.skill_utils:_skills_cfg_get",
            ["trusted_project_dirs"],
        )
        .await?;
    for entry in texts(&entries) {
        let folder = resolve(&expanded(near, &entry).await?);
        if !found.contains(&folder) {
            found.push(folder);
        }
    }
    Ok(found)
}

async fn current(near: &Live<'_>, trusted: bool) -> Step<Option<HermesPath>> {
    let is_on: Value = near
        .function("agent.skill_utils:_skills_cfg_get", ["project_discovery"])
        .await?;
    if is_on == false {
        return Ok(None);
    }
    let root: Option<HermesPath> = near
        .function("agent.skill_utils:find_project_root", ())
        .await?;
    let Some(root) = root else {
        return Ok(None);
    };
    let is_trusted: bool = near
        .function("agent.skill_utils:is_project_root_trusted", [&root])
        .await?;
    Ok((is_trusted == trusted).then_some(root))
}

/// The name that `skill_view` knows, for a full path of a skill.
async fn short_name(near: &Live<'_>, name: &str) -> Step<String> {
    if name.is_empty() {
        return Ok(String::new());
    }
    let path: PathBuf = near
        .function("agent.skill_utils:os.path.expanduser", [name])
        .await?;
    if !path.is_absolute() {
        return Ok(name.trim_start_matches('/').to_owned());
    }
    let main = near
        .function::<HermesPath>("tools.skills_tool:_skills_dir", ())
        .await;
    let main = match except(main)? {
        Ok(main) => main.path,
        Err(_) => local(near).await?,
    };
    let mut roots = vec![main.clone()];
    for more in ["get_project_skills_dirs", "get_external_skills_dirs"] {
        let more = near
            .function::<Vec<HermesPath>>(&format!("agent.skill_utils:{more}"), ())
            .await;
        roots.extend(
            except(more)?
                .unwrap_or_default()
                .into_iter()
                .map(|root| root.path),
        );
    }
    // The path as it is comes first, because a skill can be a link to another folder.
    let short = roots
        .iter()
        .find_map(|root| path.strip_prefix(root).ok().map(Path::to_owned));
    let short = short.or_else(|| {
        resolve(&path)
            .strip_prefix(resolve(&main))
            .ok()
            .map(Path::to_owned)
    });
    let Some(short) = short else {
        let text = "Skill identifier %r is an absolute path outside trusted skills roots — passing through unchanged \
                    (skill_view will reject it)";
        near.call::<()>("debug", (text, name)).await?;
        return Ok(name.to_owned());
    };
    let short = short.to_string_lossy();
    Ok(if short.is_empty() {
        ".".to_owned()
    } else {
        short.into_owned()
    })
}

pub(super) type Fields = Map<String, Value>;
