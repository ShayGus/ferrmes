//! The bots of this computer, `bots.roster_probe`, and the files of the messages between them, `bots.dm_delivery`.

use std::{
    fs, io,
    os::unix::fs::{DirBuilderExt as _, MetadataExt as _, PermissionsExt as _},
    path::{Path, PathBuf},
};

use rustix::process::getuid;
use serde_json::{Value, json};

use crate::{
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::inner,
        values::{AnyPath, HermesPath, Tuple},
    },
    step::{Step, except, is_a},
};

pub const RULES: &[Rule] = &[
    inner!("bots.roster_probe:_hermes_root", |call| async {
        let near = near(call);
        near.made_by(
            "bots.roster_probe:profile_layout_root",
            [near.given("home")],
        )
        .await
    }),
    inner!("bots.roster_probe:_default_home", |call| async {
        let home: AnyPath = near(call)
            .function("hermes_constants:get_process_hermes_home", ())
            .await?;
        Ok(home.0)
    }),
    inner!("bots.roster_probe:_handle", |call, name: String| async {
        let names = near(call).given("names");
        // An old profile can have the name `hermes`. Then the first profile has another one.
        let is_first = name == "default" && !names.call::<bool>("__contains__", ["hermes"]).await?;
        Ok(if is_first { "hermes".into() } else { name })
    }),
    inner!("bots.roster_probe:_roster", |call, root: AnyPath| async {
        let near = near(call);
        let named = except(named(&near, &root.0.join("profiles")).await)?.unwrap_or_default();
        let mut all = vec![("default".to_owned(), root.0)];
        all.extend(named);
        let row = |(name, path)| Tuple {
            items: (name, HermesPath { path }),
        };
        Ok(all.into_iter().map(row).collect::<Vec<_>>())
    }),
    inner!("bots.dm_delivery:_dm_dir", |call| async {
        let folder = letters(&near(call)).await?;
        Ok(HermesPath { path: folder })
    }),
    inner!(
        "bots.dm_delivery:cleanup_bot_dm_cache",
        |call, max_age_hours: f64| async {
            let near = near(call);
            let now: Option<Value> = call.get("now");
            let temporary: AnyPath = near
                .function("bots.dm_delivery:tempfile.gettempdir", ())
                .await?;
            let mut places = vec![
                (temporary.0.clone(), "hermes-dm-*.txt"),
                (temporary.0, "hermes-relay-dm-*.txt"),
            ];
            let folder = near.function::<AnyPath>("bots.dm_delivery:_dm_dir", ());
            match folder.await {
                Ok(folder) => {
                    let names = ["*.txt", "*.live.json", "fanout-*.json"];
                    places.extend(names.map(|name| (folder.0.clone(), name)));
                }
                Err(error) if is_a(&near, &error, &["builtins:OSError"]).await? => {}
                Err(error) => return Err(error),
            }
            let remove = near.other("utils:unlink_files_older_than");
            let mut count = 0;
            for (path, names) in places {
                let args = (HermesPath { path }, names, max_age_hours * 3600.0);
                count += remove
                    .call_named::<u64>("", args, json!({"now": now}))
                    .await?;
            }
            Ok(count)
        }
    ),
];

fn near(call: &Call) -> Live<'_> {
    Live::name(call, "bots.roster_probe:_lock")
}

/// Each profile with a name. Other folders beside them, such as an old copy, are no bots.
async fn named(near: &Live<'_>, folder: &Path) -> Step<Vec<(String, PathBuf)>> {
    let Ok(files) = fs::read_dir(folder) else {
        return Ok(Vec::new());
    };
    let mut all: Vec<_> = files.flatten().map(|file| file.path()).collect();
    all.sort();
    let mut named = Vec::new();
    for path in all {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if name == "default" || !is_profile(&name) {
            continue;
        }
        let folder = HermesPath { path: path.clone() };
        let is_live = near.function("hermes_constants:named_profile_is_live", [folder]);
        if is_live.await? {
            named.push((name.into_owned(), path));
        }
    }
    Ok(named)
}

fn is_profile(name: &str) -> bool {
    let is_letter = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit();
    name.len() <= 64
        && name.bytes().next().is_some_and(is_letter)
        && name
            .bytes()
            .all(|byte| is_letter(byte) || matches!(byte, b'_' | b'-'))
}

/// The folder of the messages. Each user has one, because all users can write into the folder around it. A folder that
/// somebody else made there is an error.
async fn letters(near: &Live<'_>) -> Step<PathBuf> {
    let temporary: AnyPath = near
        .function("bots.dm_delivery:tempfile.gettempdir", ())
        .await?;
    let user = getuid().as_raw();
    let folder = temporary.0.join(format!("hermes-dm-{user}"));
    let refused = |text: &str| {
        let text = format!("{text}: {}", folder.display());
        HermesError::new("builtins:PermissionError", text)
    };
    let os = |error: io::Error| HermesError::os(&error);
    let made = fs::DirBuilder::new().mode(0o700).create(&folder);
    if let Err(error) = made
        && !(error.kind() == io::ErrorKind::AlreadyExists && folder.is_dir())
    {
        return Err(os(error).with("filename", json!(folder)));
    }
    let state = folder.symlink_metadata().map_err(os)?;
    if !state.is_dir() {
        return Err(refused("DM temp path is not a directory"));
    }
    if state.uid() != user {
        return Err(refused("DM temp directory is owned by another user"));
    }
    if state.mode() & 0o7777 != 0o700 {
        let own = fs::Permissions::from_mode(0o700);
        fs::set_permissions(&folder, own).map_err(os)?;
    }
    Ok(folder)
}
