//! Which folders can become a project without a person, and the search for repositories on the disk.

use std::{
    collections::{BTreeSet, HashSet},
    fs, io,
    path::{MAIN_SEPARATOR, Path},
};

use serde::Serialize;
use serde_json::{Map, Value, json};

use super::{
    super::step::{Step, except},
    paths::{real, without_end},
};
use crate::{
    python::{json_dumps_compact, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Dict, Plain, Tuple},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!("tui_gateway.methods_projects:_is_repo_junk", |call| {
        let any = Live::name(&call, HOME);
        let root: Option<String> = call.get("root")?;
        is_bad_root(&any, &root.unwrap_or_default()).await
    }),
    function!(
        "tui_gateway.methods_projects:_is_session_cwd_junk",
        |call| {
            let any = Live::name(&call, HOME);
            let folder: Option<String> = call.get("cwd")?;
            is_bad_folder(&any, &folder.unwrap_or_default()).await
        }
    ),
    function!(
        "tui_gateway.methods_projects:_repo_discovery_policy",
        |call| {
            let any = Live::name(&call, HOME);
            let raw: Plain = call.get("raw")?;
            Policy::of(&any, raw.0).await.map(|policy| json!(policy))
        }
    ),
    function!(
        "tui_gateway.methods_projects:reconcile_repo_discovery_policy",
        |call| {
            let any = Live::name(&call, HOME);
            let policy = Policy::read(&call.get("policy")?)?;
            keep(&any, &Live::argument(&call, "conn"), &policy).await
        }
    ),
    function!(
        "tui_gateway.methods_projects:_scan_discovered_repos_remote",
        |call| {
            let any = Live::name(&call, HOME);
            let policy = Policy::read(&call.get("policy")?)?;
            search(&any, &Live::argument(&call, "conn"), &policy).await
        }
    )
    .alone(),
];

const HOME: &str = "hermes_constants:get_hermes_home";

async fn hermes_home(any: &Live<'_>) -> Step<String> {
    let home = any.other(HOME).part_of("", ()).await?;
    real(any, &any.function::<String>("builtins:str", [home]).await?).await
}

async fn own_home(any: &Live<'_>) -> Step<String> {
    any.function("os.path:expanduser", ["~"]).await
}

/// Folders with everything in them: the root, the home of the person, and the folder that has the homes. A shell on
/// another computer can give each form. It is `tui_gateway.methods_projects:_non_workspace_dirs` of Hermes.
async fn is_for_all(any: &Live<'_>, path: &str) -> Step<bool> {
    if ["/", "/home", "/Users"].contains(&path) {
        return Ok(true);
    }
    let home = real(any, &own_home(any).await?).await?;
    let above = Path::new(&home).parent().and_then(Path::to_str);
    if home == path || above == Some(path) {
        return Ok(true);
    }
    // On a Mac these two are links.
    for folder in ["/home", "/Users"] {
        if real(any, folder).await? == path {
            return Ok(true);
        }
    }
    Ok(false)
}

/// A repository that never becomes a project by itself: a folder for everything, or one of Hermes.
pub(super) async fn is_bad_root(any: &Live<'_>, root: &str) -> Step<bool> {
    if root.is_empty() {
        return Ok(true);
    }
    let path = real(any, root).await?;
    let home = hermes_home(any).await?;
    let is_inside = path.strip_prefix(&home);
    let is_inside =
        is_inside.is_some_and(|rest| rest.is_empty() || rest.starts_with(MAIN_SEPARATOR));
    Ok(is_inside || is_for_all(any, &path).await?)
}

/// A folder without a repository that never becomes a project. A folder inside of the one of Hermes can be meant.
async fn is_bad_folder(any: &Live<'_>, folder: &str) -> Step<bool> {
    if folder.is_empty() {
        return Ok(true);
    }
    let path = real(any, folder).await?;
    Ok(path == hermes_home(any).await? || is_for_all(any, &path).await?)
}

/// Where the search for repositories looks.
#[derive(Serialize)]
pub(super) struct Policy {
    pub(super) enabled: bool,
    roots: Vec<String>,
    exclude_paths: Vec<String>,
}

fn texts(value: &Value) -> Option<Vec<String>> {
    let texts = value
        .as_array()?
        .iter()
        .filter_map(Value::as_str)
        .map(strip);
    Some(
        texts
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
            .collect(),
    )
}

impl Policy {
    /// The one in the settings.
    pub(super) async fn now(any: &Live<'_>) -> Step<Self> {
        Self::of(any, Value::Null).await
    }

    /// The one that these settings of the app give, or the one in the settings file.
    pub(super) async fn of(any: &Live<'_>, raw: Value) -> Step<Self> {
        let usual = usual(any).await?;
        let settings = match raw {
            Value::Object(raw) => raw,
            _ => {
                let all: Dict = any.function("tui_gateway.server:_load_cfg", ()).await?;
                match all.0.get("desktop") {
                    Some(Value::Object(own)) => own.clone(),
                    _ => Map::new(),
                }
            }
        };
        Self::from(&settings, &usual)
    }

    fn from(settings: &Map<String, Value>, usual: &Map<String, Value>) -> Step<Self> {
        let get = |name: &str| {
            let long = format!(
                "repo_scan_{}",
                if name == "enabled" { "enabled" } else { name }
            );
            let without = usual.get(&long).unwrap_or(&Value::Null);
            let own = settings.get(name).or_else(|| settings.get(&long));
            (own.unwrap_or(without), without)
        };
        let folders = |name| {
            let (own, without) = get(name);
            texts(own).or_else(|| texts(without)).unwrap_or_default()
        };
        let (enabled, without) = get("enabled");
        let enabled = enabled.as_bool().or_else(|| without.as_bool());
        Ok(Self {
            enabled: enabled
                .ok_or_else(|| HermesError::new("builtins:KeyError", "repo_scan_enabled"))?,
            roots: folders("roots"),
            exclude_paths: folders("exclude_paths"),
        })
    }

    /// A policy that Python has.
    fn read(policy: &Value) -> Option<Self> {
        let folders = |name: &str| texts(policy.get(name)?);
        Some(Self {
            enabled: policy.get("enabled").is_some_and(crate::python::is_true),
            roots: folders("roots").unwrap_or_default(),
            exclude_paths: folders("exclude_paths").unwrap_or_default(),
        })
    }

    /// The same text for each policy that means the same.
    /// It is `tui_gateway.methods_projects:_repo_discovery_policy_key` of Hermes.
    pub(super) async fn key(&self, any: &Live<'_>) -> Step<String> {
        let roots: BTreeSet<_> = full(any, &self.roots).await?.into_iter().collect();
        let others: BTreeSet<_> = full(any, &self.exclude_paths).await?.into_iter().collect();
        let key = json!({"enabled": self.enabled, "exclude_paths": others, "roots": roots});
        Ok(json_dumps_compact(&key).unwrap_or_default())
    }

    /// It is `tui_gateway.methods_projects:_repo_discovery_policy_is_default` of Hermes.
    pub(super) async fn is_usual(&self, any: &Live<'_>) -> Step<bool> {
        let usual = usual(any).await?;
        Ok(Self::from(&usual, &usual)?.key(any).await? == self.key(any).await?)
    }
}

async fn usual(any: &Live<'_>) -> Step<Map<String, Value>> {
    let all = any.other("hermes_cli.config:DEFAULT_CONFIG");
    let own: Dict = all.call("__getitem__", ["desktop"]).await?;
    Ok(own.0)
}

/// The whole path of each folder. It is `tui_gateway.methods_projects:_resolve_scan_path` of Hermes.
async fn full(any: &Live<'_>, folders: &[String]) -> Step<Vec<String>> {
    let home = own_home(any).await?;
    let mut all = Vec::with_capacity(folders.len());
    for folder in folders {
        let folder: String = any.function("os.path:expanduser", [folder]).await?;
        let folder = Path::new(&home).join(folder);
        all.push(
            any.function("os.path:abspath", [folder.to_string_lossy()])
                .await?,
        );
    }
    Ok(all)
}

/// Forgets the repositories that a search with another policy found. It is
/// `tui_gateway.methods_config:_reconcile_repo_discovery` of Hermes.
pub(super) async fn keep(any: &Live<'_>, connection: &Live<'_>, policy: &Policy) -> Step<bool> {
    let keep = any.other("hermes_cli.projects_db:reconcile_discovered_repos_policy");
    let named = json!({"preserve_unversioned": policy.is_usual(any).await?});
    keep.call_named("", (connection, policy.key(any).await?), named)
        .await
}

/// Looks for repositories on this disk and keeps them in the database. The answer says whether the search saw all
/// folders. Only then the new list takes the place of the old one: a folder that cannot be read now must not empty the
/// list of the app.
pub(super) async fn search(any: &Live<'_>, connection: &Live<'_>, policy: &Policy) -> Step<bool> {
    let roots = full(any, &policy.roots).await?;
    let has_roots = !roots.is_empty();
    let excluded = full(any, &policy.exclude_paths).await?;
    let walk = tokio::task::spawn_blocking(move || {
        let mut walk = Walk::new(excluded);
        walk.all(&roots);
        walk
    });
    let broken = |error: tokio::task::JoinError| {
        HermesError::new("builtins:RuntimeError", error.to_string())
    };
    let Walk { found, saw_all, .. } = walk.await.map_err(broken)?;
    if found.is_empty() && !(saw_all && has_roots) {
        return Ok(saw_all);
    }
    let pairs = found.iter().map(|root| {
        let name = root.rsplit('/').next().unwrap_or_default();
        Tuple {
            items: (root, name),
        }
    });
    let pairs: Vec<_> = pairs.collect();
    let named = json!({
        "replace": saw_all, "policy_key": policy.key(any).await?, "only_if_current_policy": true,
    });
    let write = any.other("hermes_cli.projects_db:record_discovered_repos");
    let done = write
        .call_named::<Value>("", (connection, pairs), named)
        .await;
    if let Err(error) = except(done)? {
        tracing::debug!("discover_repos cache write failed: {error}");
        return Ok(false);
    }
    Ok(saw_all)
}

/// A search through folders. It does not go into a repository, a hidden folder or a folder of packages.
struct Walk {
    excluded: Vec<String>,
    known: HashSet<String>,
    found: Vec<String>,
    saw_all: bool,
}

impl Walk {
    const MOST: usize = 500;

    fn new(mut excluded: Vec<String>) -> Self {
        excluded.retain(|path| !path.is_empty());
        Self {
            excluded,
            known: HashSet::new(),
            found: Vec::new(),
            saw_all: true,
        }
    }

    fn is_excluded(&self, path: &str) -> bool {
        self.excluded.iter().any(|excluded| {
            let rest = path.strip_prefix(without_end(excluded));
            path == excluded || rest.is_some_and(|rest| rest.starts_with(MAIN_SEPARATOR))
        })
    }

    fn all(&mut self, roots: &[String]) {
        for root in roots {
            if Path::new(root).is_dir() {
                self.one(root);
            } else {
                self.saw_all = false;
                tracing::debug!("discover_repos scan root missing, skipping: {root}");
            }
            if self.found.len() >= Self::MOST {
                self.saw_all = false;
                return;
            }
        }
    }

    fn one(&mut self, root: &str) {
        let mut open = vec![root.to_owned()];
        while let Some(folder) = open.pop() {
            let inside = match folders(&folder) {
                Ok(inside) => inside,
                Err(_) if self.is_excluded(&folder) => continue,
                Err(error) => {
                    self.saw_all = false;
                    tracing::debug!("discover_repos scan could not read {folder}: {error}");
                    continue;
                }
            };
            if self.is_excluded(&folder) {
                continue;
            }
            if inside.iter().any(|(name, _)| name == ".git") {
                if self.known.insert(folder.clone()) {
                    self.found.push(folder);
                }
                if self.found.len() >= Self::MOST {
                    return;
                }
                continue;
            }
            let good = inside.into_iter().rev().filter(|(name, is_link)| {
                !is_link && !name.starts_with('.') && name != "node_modules"
            });
            let folder = without_end(&folder);
            open.extend(good.map(|(name, _)| format!("{folder}{MAIN_SEPARATOR}{name}")));
        }
    }
}

/// The names of the folders in a folder, and whether each one is a link.
fn folders(path: &str) -> io::Result<Vec<(String, bool)>> {
    let mut all = Vec::new();
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        let is_link = entry.file_type().is_ok_and(|kind| kind.is_symlink());
        if entry.path().is_dir()
            && let Ok(name) = entry.file_name().into_string()
        {
            all.push((name, is_link));
        }
    }
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_search_goes_into_no_repository_and_into_no_excluded_folder() {
        let home = tempfile::tempdir().unwrap();
        let path = |name: &str| home.path().join(name).to_str().unwrap().to_owned();
        for folder in [
            "a/.git",
            "a/inside/.git",
            "b/c/.git",
            ".hidden/d/.git",
            "not/e/.git",
        ] {
            fs::create_dir_all(path(folder)).unwrap();
        }
        let mut walk = Walk::new(vec![path("not/")]);
        walk.all(&[path("")]);
        walk.found.sort();
        assert_eq!(walk.found, [path("a"), path("b/c")]);
        assert!(walk.saw_all);
        walk.all(&[path("gone")]);
        assert!(!walk.saw_all);
    }
}
