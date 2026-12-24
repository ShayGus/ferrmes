//! What a file or a folder looks like, so that a change shows without a look at the content.

use std::{
    fs, io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

use serde_json::{Map, Value, json};

use super::{hermes, home, put, resolved, server, text};
use crate::gateway::{
    commands::step::{Step, each, except, is_a, new},
    rules::{
        Rule,
        live::Live,
        values::{HermesPath, Items, Tuple},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!("tui_gateway.change_watcher:_watcher_home", |call| {
        let any = Live::name(&call, "tui_gateway.server:get_hermes_home_override");
        own_home(&any).await.map(|home| json!(home))
    }),
    Rule::plain(
        "tui_gateway.change_watcher:_watcher_mtime_ns",
        &[],
        |call| {
            let path: HermesPath = call.get("path")?;
            Some(changed(&path.path).into())
        },
    ),
    function!("tui_gateway.change_watcher:_home_mtime_ns", |call| {
        let Tuple::<Vec<String>> { items } = call.get("parts")?;
        let any = Live::name(&call, "tui_gateway.server:_watcher_home");
        let home = home(&any).await;
        home.map(|home| changed(&items.iter().fold(home, |path, part| path.join(part))))
    }),
    Rule::plain("tui_gateway.change_watcher:_newest_mtime_ns", &[], |call| {
        let Items(paths): Items<HermesPath> = call.get("paths")?;
        let newest = paths.iter().filter_map(|path| changed(&path.path)).max();
        Some(newest.into())
    }),
    Rule::plain("tui_gateway.change_watcher:_files_sig", &[], |call| {
        let Items(paths): Items<HermesPath> = call.get("paths")?;
        Some(state(paths.iter().map(|path| path.path.as_path())).into())
    }),
    Rule::plain("tui_gateway.change_watcher:_db_identity", &[], |call| {
        let path: HermesPath = call.get("db_path")?;
        Some(json!(identity(&path.path)).into())
    }),
    function!("tui_gateway.change_watcher:_resolve_path_cached", |call| {
        let path = Live::argument(&call, "path");
        real_path(&path, &call.get("path")?).await
    }),
    function!("tui_gateway.change_watcher:_watched_homes", |call| {
        let any = Live::name(&call, "tui_gateway.server:_served_profile_homes");
        all_homes(&any).await.map(|items| json!(Tuple { items }))
    }),
    function!(
        "tui_gateway.change_watcher:_profile_name_for_watched_home",
        |call| {
            let any = Live::name(&call, "tui_gateway.server:profile_name_for_home");
            let (home, start): (HermesPath, HermesPath) =
                (call.get("home")?, call.get("launch_home")?);
            let real: Option<HermesPath> = call.get("launch_resolved")?;
            name(&any, &home.path, &start.path, real.map(|real| real.path)).await
        }
    ),
    function!(
        "tui_gateway.change_watcher:_watched_profile_homes",
        |call| {
            let any = Live::name(&call, "tui_gateway.server:_watched_homes_cache");
            homes_with_names(&any).await.map(|homes| json!(homes))
        }
    ),
    function!("tui_gateway.change_watcher:_projects_sig", |call| {
        let any = Live::name(&call, "tui_gateway.server:_watched_profile_homes");
        projects(&any).await
    }),
    function!("tui_gateway.change_watcher:_model_catalog_sig", |call| {
        let any = Live::name(&call, "tui_gateway.server:_watched_profile_homes");
        models(&any).await
    }),
    function!("tui_gateway.change_watcher:_pairing_sig", |call| {
        let any = Live::name(&call, "tui_gateway.server:_pairing_roots");
        pairing(&any).await
    }),
    function!("tui_gateway.change_watcher:_pairing_roots", |call| {
        let home: HermesPath = call.get("home")?;
        let any = Live::name(&call, "tui_gateway.server:_pairing_roots_cache");
        folders_of_pairing(&any, &home.path).await
    }),
    function!("tui_gateway.change_watcher:_bot_relay_outbox_sig", |call| {
        letters(&Live::name(&call, "sys:modules")).await
    }),
];

/// The time of the last change in nanoseconds.
pub(super) fn changed(path: &Path) -> Option<i64> {
    let about = fs::metadata(path).ok()?;
    let seconds = about.mtime().checked_mul(1_000_000_000)?;
    seconds.checked_add(about.mtime_nsec())
}

/// The same in seconds, as `st_mtime` of Python has it.
pub(super) fn seconds(about: &fs::Metadata) -> f64 {
    #[expect(
        clippy::cast_precision_loss,
        reason = "`st_mtime` of Python is a float too"
    )]
    let (seconds, parts) = (about.mtime() as f64, about.mtime_nsec() as f64);
    parts.mul_add(1e-9, seconds)
}

/// The number of the disk and the one of the file on it.
pub(super) fn identity(path: &Path) -> Option<Tuple<(u64, u64)>> {
    let about = fs::metadata(path).ok()?;
    Some(Tuple {
        items: (about.dev(), about.ino()),
    })
}

/// The path, the time and the size of each file that is there.
fn state<'a>(paths: impl Iterator<Item = &'a Path>) -> Value {
    let mut found: Vec<_> = paths
        .filter_map(|path| Some((text(path), changed(path)?, fs::metadata(path).ok()?.len())))
        .collect();
    found.sort();
    let items: Vec<_> = found.into_iter().map(|items| Tuple { items }).collect();
    json!(Tuple { items })
}

async fn own_home(any: &Live<'_>) -> Step<HermesPath> {
    let other: Value = any.call("", ()).await?;
    let home = match other {
        Value::String(home) if !home.is_empty() => home.into(),
        _ => server(any, "_hermes_home").field("").await?,
    };
    // The home is a text or a path.
    match home {
        Value::String(home) => Ok(hermes(home)),
        home => any.function("pathlib:Path", [home]).await,
    }
}

const MOST_PATHS: usize = 256;

async fn real_path(path: &Live<'_>, known: &HermesPath) -> Step<Value> {
    let (cache, key) = (server(path, "_resolved_paths_cache"), text(&known.path));
    let found: Value = cache.call("get", [&key]).await?;
    if !found.is_null() {
        return Ok(found);
    }
    let real: Value = path.call("resolve", ()).await?;
    if cache.length().await? >= MOST_PATHS {
        cache.call::<Value>("clear", ()).await?;
    }
    cache.put("", key, &real).await?;
    Ok(real)
}

/// The homes of the other profiles that this program serves.
pub(super) async fn served(any: &Live<'_>) -> Step<Vec<HermesPath>> {
    any.function("builtins:list", [server(any, "_served_profile_homes")])
        .await
}

pub(super) async fn all_homes(any: &Live<'_>) -> Step<Vec<HermesPath>> {
    let mut homes = vec![hermes(home(any).await?)];
    homes.extend(served(any).await?);
    Ok(homes)
}

/// The name of the profile with this home.
async fn name(
    any: &Live<'_>,
    home: &Path,
    start: &Path,
    start_resolved: Option<PathBuf>,
) -> Step<String> {
    let name: Option<String> = server(any, "profile_name_for_home")
        .call("", [hermes(home)])
        .await?;
    if let Some(name) = name.filter(|name| !name.is_empty()) {
        return Ok(name);
    }
    let same = async {
        let start = match start_resolved {
            Some(start) => start,
            None => resolved(any, start).await?,
        };
        Ok(resolved(any, home).await? == start)
    };
    match same.await {
        Ok(true) => return Ok("default".to_owned()),
        Err(error) if !is_a(any, &error, &["builtins:OSError"]).await? => return Err(error),
        _ => {}
    }
    let name = home.file_name().map(|name| name.to_string_lossy());
    Ok(name.map_or_else(|| "default".to_owned(), Into::into))
}

/// The name and the home of each profile that this program serves, the own one first.
pub(super) async fn homes_with_names(any: &Live<'_>) -> Step<Map<String, Value>> {
    let start = home(any).await?;
    let mut others = served(any).await?;
    others.sort_by_cached_key(|home| text(&home.path));
    let items: Vec<_> = others.iter().map(|home| text(&home.path)).collect();
    let key = json!(Tuple {
        items: (
            text(&start),
            Tuple { items },
            server(any, "profile_name_for_home")
        )
    });
    if let Some(known) = server(any, "_watched_homes_cache").child("").await?
        && any
            .function("operator:eq", (known.item(0).await?, &key))
            .await?
    {
        return known.value(1).await;
    }
    let start_resolved = resolved(any, &start).await?;
    let own = name(any, &start, &start, Some(start_resolved.clone())).await?;
    let mut homes = Map::from_iter([(own, json!(hermes(&start)))]);
    let mut seen = vec![start_resolved.clone()];
    for home in others {
        let real = resolved(any, &home.path).await?;
        if seen.contains(&real) {
            continue;
        }
        seen.push(real);
        let name = name(any, &home.path, &start, Some(start_resolved.clone())).await?;
        homes.entry(name).or_insert_with(|| json!(home));
    }
    let items = (key, &homes);
    put(any, "_watched_homes_cache", Tuple { items }).await?;
    Ok(homes)
}

/// The name and the home of each profile, as the server has them.
pub(super) async fn profiles(any: &Live<'_>) -> Step<Vec<(String, PathBuf)>> {
    let homes: Map<String, Value> = server(any, "_watched_profile_homes").call("", ()).await?;
    let homes = homes.into_iter().filter_map(|(name, home)| {
        let home: HermesPath = serde_json::from_value(home).ok()?;
        Some((name, home.path))
    });
    Ok(homes.collect())
}

/// The files of the projects in this folder. An empty write log does not count: each reader makes one.
fn projects_in(folder: &Path) -> Value {
    let (store, log) = (folder.join("projects.db"), folder.join("projects.db-wal"));
    let has_log = fs::metadata(&log).is_ok_and(|about| about.len() > 0);
    let files = [Some(store.as_path()), has_log.then_some(log.as_path())];
    state(files.into_iter().flatten())
}

/// The projects of each profile. The profiles of one place share a store, and an old one can still have its own.
async fn projects(any: &Live<'_>) -> Step<Value> {
    let homes = profiles(any).await?;
    let paths: Vec<_> = homes.iter().map(|(_, home)| hermes(home)).collect();
    let root_of = any.other("hermes_constants:profile_layout_root");
    let roots: Vec<HermesPath> = each(&root_of, paths).await?.field("").await?;
    let none = json!({"$tuple": []});
    let mut found = Map::new();
    for ((name, home), root) in homes.into_iter().zip(roots) {
        let shared = projects_in(&root.path);
        let own = if home == root.path {
            none.clone()
        } else {
            projects_in(&home)
        };
        if shared != none || own != none {
            let items = (shared, own);
            found.insert(name, json!(Tuple { items }));
        }
    }
    Ok(Value::Object(found))
}

/// The list of the models that each profile has, and the short one that comes from it.
async fn models(any: &Live<'_>) -> Step<Value> {
    let homes = profiles(any).await?.into_iter();
    let mut found: Vec<_> = homes
        .map(|(name, home)| {
            let of = |file: &str| changed(&home.join("cache").join(file));
            let (all, short) = (
                of("model_catalog.json"),
                of("openrouter_curated_catalog.json"),
            );
            (name, all, short)
        })
        .collect();
    found.sort();
    let items: Vec<_> = found.into_iter().map(|items| Tuple { items }).collect();
    Ok(json!(Tuple { items }))
}

/// Who may write to the bots, and who asks for it. A file with the number of tries is no change.
async fn pairing(any: &Live<'_>) -> Step<Value> {
    let home = hermes(home(any).await?);
    let folders: Vec<HermesPath> = server(any, "_pairing_roots").call("", [home]).await?;
    let mut files = Vec::new();
    for folder in folders {
        files.extend(names_in(&folder.path).into_iter().flatten().filter(|file| {
            let name = file.to_string_lossy();
            name.ends_with("-pending.json") || name.ends_with("-approved.json")
        }));
    }
    Ok(state(files.iter().map(PathBuf::as_path)))
}

fn names_in(folder: &Path) -> io::Result<Vec<PathBuf>> {
    fs::read_dir(folder)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect()
}

/// After this time, a profile that was made or deleted without a change of the folder shows too.
const SECONDS_OF_FOLDERS: f64 = 30.0;

type Known = Tuple<(HermesPath, Option<i64>, f64, Value)>;

async fn folders_of_pairing(any: &Live<'_>, home: &Path) -> Step<Value> {
    let profiles = home.join("profiles");
    let time = changed(&profiles);
    let now: f64 = any.function("time:monotonic", ()).await?;
    let known = server(any, "_pairing_roots_cache");
    if let Some(Tuple { items }) = known.field::<Option<Known>>("").await?
        && items.0.path == home
        && items.1 == time
        && now - items.2 < SECONDS_OF_FOLDERS
    {
        return Ok(items.3);
    }
    let of = |home: &Path| [home.join("pairing"), home.join("platforms/pairing")].map(hermes);
    let mut folders = of(home).to_vec();
    let all = names_in(&profiles).unwrap_or_default();
    let is_live = any.other("hermes_constants:named_profile_is_live");
    let live = async {
        let paths: Vec<_> = all.iter().map(hermes).collect();
        each(&is_live, paths).await?.field::<Vec<bool>>("").await
    };
    match live.await {
        Ok(live) => {
            let live = all.iter().zip(live).filter(|(_, is_live)| *is_live);
            folders.extend(live.flat_map(|(home, _)| of(home)));
        }
        Err(error) if is_a(any, &error, &["builtins:OSError"]).await? => {}
        Err(error) => return Err(error),
    }
    let folders = json!(folders);
    let items = (hermes(home), time, now, &folders);
    put(any, "_pairing_roots_cache", Tuple { items }).await?;
    Ok(folders)
}

/// The newest letter that a bot has for another computer. It never goes back when the letters are gone.
async fn letters(modules: &Live<'_>) -> Step<Value> {
    // Without the server, this part of Hermes has its state in its own module.
    let name = "tui_gateway.server";
    let program = if modules.call("__contains__", [name]).await? {
        name
    } else {
        "tui_gateway.change_watcher"
    };
    let of = |name: &str| modules.other(&format!("{program}:{name}"));
    let mut newest: i64 = of("_bot_relay_outbox_seen").field("").await?;
    let home: Value = of("_watcher_home").call("", ()).await?;
    let folder: HermesPath = modules.function("bots.relay:relay_root", [home]).await?;
    let part: String = modules.other("bots.relay:OUTBOX_DIR").field("").await?;
    let files = names_in(&folder.path.join(part)).unwrap_or_default();
    let files = files
        .iter()
        .filter(|file| file.to_string_lossy().ends_with(".json"));
    newest = files
        .filter_map(|file| changed(file))
        .fold(newest, i64::max);
    let module = new("importlib:import_module", [program], json!({}));
    modules
        .function::<Value>(
            "builtins:setattr",
            (module, "_bot_relay_outbox_seen", newest),
        )
        .await?;
    Ok(Some(newest).filter(|newest| *newest != 0).into())
}

/// The result, or nothing after an error.
pub(super) async fn or_nothing<T>(work: impl Future<Output = Step<T>>) -> Step<Option<T>> {
    Ok(except(work.await)?.ok())
}
