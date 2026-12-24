//! The folders of the profiles on this computer. The window with the bots asks for them every five seconds, so what did
//! not change stays in memory.

use std::{
    collections::HashMap,
    fs::{self, Metadata},
    io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex, PoisonError},
};

use serde_json::{Value, json};

use crate::gateway::{
    access::{
        ask::{Done, is_a},
        dictionary::Dictionary,
    },
    automation::bots::door::text_of,
    python::str_of,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{HermesPath, Tuple},
    },
};

const FOLDERS: &str = "gateway.session_group_controls:_named_profile_dirs";
const META: &str = "gateway.session_group_controls:_discovered_profile_meta";
/// A folder with one of these files is a profile.
const MARKERS: [&str; 6] = [
    "config.yaml",
    ".env",
    "SOUL.md",
    "profile.yaml",
    "auth.json",
    "state.db",
];
/// The folder with a sign for each profile that a person deleted.
const DELETED: &str = ".deleted";
const PICTURES: [&str; 3] = ["avatar.png", "avatar.jpg", "avatar.webp"];

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(FOLDERS, |call| async {
        folders(&Live::name(call, FOLDERS)).await
    }),
    flow!(META, |call, name: Value, meta_path: HermesPath| async {
        let near = Live::name(call, META);
        meta(&near, &str_of(&name), &meta_path.path).await
    }),
    plain!(
        "gateway.session_group_controls:_has_avatar",
        &[],
        |_call, home: HermesPath| has_avatar(&home.path)
    ),
    plain!(
        "gateway.session_group_controls:_ui_meta_revisions",
        &[],
        |_call, meta: Value| revisions(&meta)
    ),
    plain!(
        "gateway.session_group_controls:_lstat_key",
        &[],
        |_call, path: Value| {
            let look = fs::symlink_metadata(text_of(&path)).ok();
            look.map(|look| {
                let (time, change, size, number) = stamp(&look);
                Tuple {
                    items: (look.mode(), time, change, size, number),
                }
            })
        }
    ),
    flow!("gateway.session_group_controls:_stat_key", |call| async {
        let names = ["st_mtime_ns", "st_ctime_ns", "st_size", "st_ino"];
        let look = Live::argument(call, "stat");
        let items: Vec<Value> = crate::gateway::busy::fields(&look, &names).await?;
        Ok(Tuple { items })
    })
    .keeps(&["stat"]),
];

/// The times, the size and the number of a file.
type Stamp = (i128, i128, u64, u64);

fn stamp(look: &Metadata) -> Stamp {
    let time = |seconds: i64, rest: i64| i128::from(seconds) * 1_000_000_000 + i128::from(rest);
    (
        time(look.mtime(), look.mtime_nsec()),
        time(look.ctime(), look.ctime_nsec()),
        look.size(),
        look.ino(),
    )
}

/// What a folder shows from outside: its own stamp, and which files make it a profile. Two changes can come so fast that
/// all times stay the same, so the files count too.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Look {
    name: PathBuf,
    folder: Stamp,
    markers: Vec<Option<(u32, Stamp)>>,
    is_deleted: bool,
}

type Folders = HashMap<PathBuf, ((Stamp, Vec<Look>), Vec<HermesPath>)>;

/// The bytes of each file and the value in them.
type Metas = HashMap<PathBuf, (Vec<u8>, Value)>;

static KNOWN: LazyLock<Mutex<Folders>> = LazyLock::new(Mutex::default);
static METAS: LazyLock<Mutex<Metas>> = LazyLock::new(Mutex::default);

fn look_at(root: &Path) -> io::Result<(Stamp, Vec<Look>)> {
    let mut looks = Vec::new();
    for entry in fs::read_dir(root)? {
        let path = entry?.path();
        let marker = |name: &str| {
            let look = fs::symlink_metadata(path.join(name)).ok()?;
            Some((look.mode(), stamp(&look)))
        };
        let name = path.file_name().unwrap_or_default();
        looks.push(Look {
            folder: stamp(&fs::metadata(&path)?),
            markers: MARKERS.into_iter().map(marker).collect(),
            is_deleted: root.join(DELETED).join(name).exists(),
            name: name.into(),
        });
    }
    looks.sort();
    Ok((stamp(&fs::metadata(root)?), looks))
}

/// The folder of each profile that has a name.
pub(super) async fn folders(near: &Live<'_>) -> Done<Vec<HermesPath>> {
    let find = "hermes_cli.profiles:_get_profiles_root";
    let root: HermesPath = near.function(find, ()).await?;
    let root = root.path;
    let look = look_at(&root).ok();
    let known = {
        let known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
        known.get(&root).cloned()
    };
    if let (Some(look), Some((old, folders))) = (&look, known)
        && *look == old
    {
        return Ok(folders);
    }
    let find = "hermes_cli.profiles:_iter_named_profile_dirs";
    let folders: Vec<HermesPath> = match near.function(find, ()).await {
        Err(error) if is_a(near, &error, &["builtins:OSError"]).await? => {
            let (root, text) = (root.display(), error.text());
            tracing::warn!("profiles.list: cannot list {root}: {text}");
            return Ok(Vec::new());
        }
        folders => folders?,
    };
    if let Some(look) = look {
        let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
        known.insert(root, (look, folders.clone()));
    }
    Ok(folders)
}

/// What the file `profile.yaml` of a profile says. A file that nobody can read gives nothing, and the list goes on.
pub(super) async fn meta(near: &Live<'_>, name: &str, path: &Path) -> Done<Value> {
    let warn = |text: &str| {
        let path = path.display();
        tracing::warn!(
            "profiles.list: skipping unreadable profile.yaml for {name} ({path}): {text}"
        );
    };
    let raw = match fs::read(path) {
        Ok(raw) => raw,
        Err(error) => {
            use io::ErrorKind::{IsADirectory, NotADirectory, NotFound};
            if ![NotFound, NotADirectory, IsADirectory].contains(&error.kind()) {
                warn(&HermesError::os(&error).text());
            }
            return Ok(json!({}));
        }
    };
    {
        let metas = METAS.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((old, meta)) = metas.get(path)
            && *old == raw
        {
            return Ok(meta.clone());
        }
    }
    let text = raw.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&raw);
    let meta = match std::str::from_utf8(text) {
        Ok(text) => read(near, text).await?,
        Err(error) => Err(error.to_string()),
    };
    let meta = meta.unwrap_or_else(|error| {
        warn(&error);
        json!({})
    });
    let mut metas = METAS.lock().unwrap_or_else(PoisonError::into_inner);
    metas.insert(path.to_owned(), (raw, meta.clone()));
    Ok(meta)
}

/// The content of a file in the format YAML, or what is wrong with it.
async fn read(near: &Live<'_>, text: &str) -> Done<Result<Value, String>> {
    let wrong = ["builtins:ValueError", "yaml:YAMLError"];
    match near.function("hermes_yaml:safe_load", [text]).await {
        Err(error) if is_a(near, &error, &wrong).await? => Ok(Err(error.text())),
        content => content.map(Ok),
    }
}

pub(super) fn has_avatar(home: &Path) -> bool {
    let folder = home.join("assets");
    PICTURES.iter().any(|name| folder.join(name).is_file())
}

/// The number of changes for each part of the look of a profile. A profile that nobody changed has an empty list.
pub(super) fn revisions(meta: &Value) -> Dictionary {
    let mut answer = Dictionary::default();
    let meta = Dictionary::or_empty(Some(meta)).part("_ui_meta_revisions");
    for (key, number) in meta.0 {
        if let Some(number) = number.as_i64() {
            answer.set(str_of(&key).into(), number.max(0).into());
        }
    }
    answer
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{look_at, revisions};

    #[test]
    fn a_profile_that_comes_and_goes_changes_the_look_of_its_folder() {
        let root = tempfile::tempdir().unwrap();
        let home = root.path().join("lone");
        std::fs::create_dir(&home).unwrap();
        std::fs::write(home.join("profile.yaml"), "a: 1").unwrap();
        let first = look_at(root.path()).unwrap();
        assert_eq!(look_at(root.path()).unwrap(), first);
        std::fs::remove_file(home.join("profile.yaml")).unwrap();
        assert!(look_at(root.path()).unwrap().1[0].markers[3].is_none());
        assert_ne!(look_at(root.path()).unwrap(), first);
    }

    #[test]
    fn a_number_of_changes_is_never_below_zero() {
        let meta = json!({"_ui_meta_revisions": {"color": 3, "name": -2, "on": true, "x": "4"}});
        let known = json!(revisions(&meta));
        assert_eq!(known, json!({"color": 3, "name": 0}));
        assert_eq!(json!(revisions(&json!([]))), json!({}));
    }
}
