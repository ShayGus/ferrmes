//! What the list of the profiles remembers. It looks at the size and the time of the files, and reads a profile again
//! only after a change.

use std::{fs, os::unix::fs::MetadataExt, path::Path};

use serde_json::{Value, json};

use crate::{
    access::ask::{Done, things},
    busy::made,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{HermesPath, Object, Tuple},
    },
    turn::tools::{given, tell},
};

macro_rules! cache {
    ($name:literal) => {
        concat!("tui_gateway.profile_roster_cache:", $name)
    };
}

const FILES: [&str; 2] = ["state.db", "state.db-wal"];
const OF_READERS: &str = cache!("_READER_SESSION_CACHE");

pub(super) const RULES: &[Rule] = &[
    plain!(
        cache!("_file_parts"),
        &[],
        |call, path: HermesPath, with_inode: bool| {
            let state = State::of(Path::new(&path.path));
            state.map(|state| state.parts(with_inode))
        }
    ),
    flow!(cache!("_cached"), |call| async {
        let cache = Live::argument(call, "cache");
        let compute = cache.given("compute");
        let Some(state) = Live::optional(call, "signature") else {
            return compute.make("", ()).await;
        };
        let copy = cache.given("copier");
        let item = "operator:getitem";
        if let Some(known) = cache.make("get", [given("key")]).await?
            && cache
                .function("operator:eq", (made(item, &(&known, 0)), &state))
                .await?
        {
            return copy.make("", [made(item, &(known, 1))]).await;
        }
        let fields = compute.make("", ()).await?;
        let most: usize = cache.other(cache!("_MAX_ENTRIES")).field("").await?;
        if cache.length().await? >= most {
            tell(&cache, "clear", ()).await?;
        }
        let row = Tuple {
            items: (state, copy.make("", [&fields]).await?),
        };
        cache.put("", given("key"), row).await?;
        Ok(fields)
    })
    .keeps(&["cache", "compute", "copier", "signature", "key"]),
    flow!(
        cache!("store_signature"),
        |call, profile_path: HermesPath| async {
            let folder = Path::new(&profile_path.path);
            let files = FILES
                .iter()
                .filter_map(|name| State::of(&folder.join(name)));
            // A program that only reads makes an empty second file. It is no change.
            let files: Vec<_> = files
                .filter(|file| !(file.name.ends_with("-wal") && file.size == 0))
                .collect();
            let is_new = Live::name(call, cache!("mtime_is_racy"));
            for file in &files {
                // A second write in the same moment would have the same time and the same size.
                if is_new.call("", [file.changed]).await? {
                    return Ok(None);
                }
            }
            let items: Vec<_> = files.iter().map(|file| file.parts(false)).collect();
            Ok::<_, HermesError>((!items.is_empty()).then(|| json!(Tuple { items })))
        }
    ),
    flow!(cache!("cached_reader_session_fields"), |call| async {
        let path = given("profile_path");
        let key = Tuple {
            items: (made("builtins:str", &[&path]), given("reader")),
        };
        let state = made(cache!("store_signature"), &[path]);
        let copy = Object::name("builtins:dict");
        let args = (Object::name(OF_READERS), key, state, given("compute"), copy);
        Live::name(call, cache!("_cached")).make("", args).await
    })
    .keeps(&["reader", "compute"]),
    flow!(cache!("invalidate"), |call| async {
        forget(
            &Live::name(call, OF_READERS),
            call.get::<Value>("profile_path"),
        )
        .await
    }),
];

/// What a file looks like from outside.
struct State {
    name: String,
    /// The time of the last change, in nanoseconds.
    changed: i64,
    size: u64,
    number: u64,
}

impl State {
    fn of(path: &Path) -> Option<Self> {
        let state = fs::metadata(path).ok()?;
        Some(Self {
            name: path.file_name()?.to_string_lossy().into_owned(),
            changed: state.mtime() * 1_000_000_000 + state.mtime_nsec(),
            size: state.size(),
            number: state.ino(),
        })
    }

    fn parts(&self, with_number: bool) -> Value {
        let mut items = vec![json!(self.name), self.changed.into(), self.size.into()];
        if with_number {
            items.push(self.number.into());
        }
        json!(Tuple { items })
    }
}

/// Forgets one profile, or all of them.
async fn forget(readers: &Live<'_>, profile: Option<Value>) -> Done<()> {
    let profile = profile.filter(|profile| !profile.is_null());
    let one = made("builtins:str", &[given("profile_path")]);
    for cache in [cache!("_SESSION_CACHE"), cache!("_UI_META_CACHE")] {
        let cache = readers.other(cache);
        match profile {
            Some(_) => cache.make("pop", (&one, Value::Null)).await.map(drop)?,
            None => tell(&cache, "clear", ()).await?,
        }
    }
    let Some(_) = profile else {
        return tell(readers, "clear", ()).await;
    };
    let one: String = readers
        .function("builtins:str", [given("profile_path")])
        .await?;
    for key in things(readers, made("builtins:list", &[readers])).await? {
        if key.value::<String>(0).await? == one {
            readers.make("pop", (key, Value::Null)).await?;
        }
    }
    Ok(())
}
