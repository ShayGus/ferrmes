//! The home of Hermes: the folder with the settings and the memory. Each profile has its own. It is the first half of
//! `hermes_constants.py`.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex, MutexGuard, PoisonError},
};

use nix::unistd::Uid;
use serde_json::{Value, json};

use super::{
    env::{var, word},
    paths::{
        account_home, expand, expand_user, has_parent_part, home_of_user, may_be_one, path, real,
        sent, text, tidy, user_home, without_parent_parts,
    },
    scope,
};
use crate::{
    files::is_deleted,
    python::{quoted, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{AnyPath, HermesPath},
    },
    step::Step,
};

const PINNED: &str = "_PINNED_PROCESS_HERMES_HOME";

macro_rules! home {
    ($name:literal) => {
        concat!("hermes_constants:", $name)
    };
}

pub(super) const RULES: &[Rule] = &[
    flow!(home!("set_hermes_home_override"), |call,
                                              path: Option<
        AnyPath,
    >| async {
        let near = Live::name(call, MODULE);
        let home = match path {
            // An empty text stays empty.
            Some(AnyPath(home)) if !home.as_os_str().is_empty() => {
                Some(expand(&near, &text(&home)).await?)
            }
            Some(AnyPath(home)) => Some(home),
            None => None,
        };
        if scope::current(&near).await?.child("scope").await?.is_some() {
            let switch = near.other("agent.runtime_scope:legacy_switch");
            if let Some(token) = switch.make("", [home.clone().map(sent)]).await? {
                return Ok(json!(token));
            }
        }
        let fields = json!({"home": home.map(|home| text(&home))});
        scope::push(&near, fields).await.map(|token| json!(token))
    })
    .alone(),
    flow!(home!("reset_hermes_home_override"), |call| async {
        Live::argument(call, "token")
            .call::<Value>("reset", ())
            .await?;
        Ok::<_, HermesError>(())
    }),
    flow!(home!("get_hermes_home_override"), |call| async {
        bound(&Live::name(call, MODULE)).await
    })
    .alone(),
    flow!(home!("get_hermes_home"), |call| async {
        active(&Live::name(call, MODULE)).await.map(sent)
    })
    .alone(),
    flow!(home!("get_process_hermes_home"), |call| async {
        of_process(&Live::name(call, MODULE)).await.map(sent)
    })
    .alone(),
    flow!(home!("get_routing_process_hermes_home"), |call| async {
        of_routing(&Live::name(call, MODULE)).await.map(sent)
    })
    .alone(),
    flow!(
        home!("pin_process_hermes_home"),
        |call, path: Option<AnyPath>| async {
            let pinned = path.map(|AnyPath(path)| text(&path));
            Live::name(call, MODULE).put("", PINNED, pinned).await
        }
    ),
    flow!(home!("process_hermes_home_is_pinned"), |call| async {
        let pinned: Value = Live::name(call, MODULE).call("get", [PINNED]).await?;
        Ok::<_, HermesError>(!pinned.is_null())
    }),
    flow!(home!("_get_platform_default_hermes_home"), |call| async {
        of_platform(&Live::name(call, MODULE)).await.map(sent)
    })
    .alone(),
    flow!(home!("account_default_hermes_home"), |call| async {
        of_account(&Live::name(call, MODULE)).await.map(sent)
    })
    .alone(),
    flow!(
        home!("get_default_hermes_root"),
        |call, home: Option<AnyPath>| async {
            let near = Live::name(call, MODULE);
            root_for(&near, home.map(|AnyPath(home)| text(&home)))
                .await
                .map(sent)
        }
    )
    .alone(),
    flow!(
        home!("hermes_home_key"),
        |call, path: Option<AnyPath>| async {
            let near = Live::name(call, MODULE);
            let home = match path {
                Some(AnyPath(home)) => tidy(&home),
                None => active(&near).await?,
            };
            key(&near, &home).await
        }
    )
    .alone(),
    plain!(home!("reset_hermes_home_key_cache"), &[], || keys().clear()),
    plain!(
        home!("profile_layout_root"),
        &[],
        |call, env_path: HermesPath| { sent(layout_root(&env_path.path)) }
    ),
    plain!(
        home!("profile_layout_name"),
        &[],
        |call, env_path: HermesPath| {
            let home = layout_home(&env_path.path);
            let is_named = home
                .parent()
                .is_some_and(|folder| folder.ends_with("profiles"));
            home.file_name()
                .filter(|_| is_named)
                .map(|name| name.to_string_lossy().into_owned())
        }
    ),
    plain!(home!("_apply_pardir"), &[], |call, spelled: String| {
        text(&without_parent_parts(Path::new(&spelled)))
    }),
    flow!(home!("sudo_invoker_default_home"), |call| async {
        let near = Live::name(call, MODULE);
        if !Uid::effective().is_root() {
            return Ok(None);
        }
        let name = word(&near, "SUDO_USER").await?;
        if name.is_empty() || name == "root" {
            return Ok(None);
        }
        Ok(home_of_user(&name).map(|home| sent(home.join(".hermes"))))
    })
    .alone(),
    flow!(home!("named_profile_home"), |call, path: AnyPath| async {
        let home = named_home(&Live::name(call, MODULE), &tidy(&path.0)).await?;
        Ok::<_, HermesError>(home.map(sent))
    })
    .alone(),
    flow!(
        home!("profile_name_for_home"),
        |call, path: Option<AnyPath>| async {
            let near = Live::name(call, MODULE);
            match path {
                Some(AnyPath(home)) => name_of(&near, &text(&home)).await,
                None => Ok(None),
            }
        }
    )
    .alone(),
    plain!(
        home!("profile_tombstone_path"),
        &[],
        |call, profile_home: HermesPath| { sent(note_of(&profile_home.path)) }
    ),
    plain!(
        home!("named_profile_is_deleted"),
        &[],
        |call, profile_home: AnyPath| { is_deleted(&tidy(&profile_home.0)) }
    ),
    plain!(
        home!("named_profile_has_identity"),
        &[],
        |call, profile_home: AnyPath| { has_identity(&profile_home.0) }
    ),
    plain!(
        home!("named_profile_has_servable_identity"),
        &[],
        |call, profile_home: AnyPath| can_serve(&profile_home.0)
    ),
    plain!(
        home!("named_profile_is_live"),
        &[],
        |call, profile_home: AnyPath| {
            let home = tidy(&profile_home.0);
            home.is_dir() && has_identity(&home) && !is_deleted(&home)
        }
    ),
    plain!(
        home!("named_profile_delete_incomplete"),
        &[],
        |call, profile_home: AnyPath| {
            let home = tidy(&profile_home.0);
            let is_noted = home.is_dir() && is_deleted(&home);
            is_noted
                && (has_identity(&home)
                    || fs::read(note_of(&home))
                        .map_or(true, |note| note.trim_ascii() != b"deleted"))
        }
    ),
    flow!(
        home!("display_hermes_home"),
        |call, home: Option<HermesPath>| async {
            shown(&Live::name(call, MODULE), home.map(|home| home.path)).await
        }
    )
    .alone(),
    flow!(home!("profile_cli_selector"), |call| async {
        let near = Live::name(call, MODULE);
        let name = name_of(&near, &text(&active(&near).await?)).await?;
        if name.as_deref() != Some("default") {
            return Ok(name.map_or_else(String::new, |name| format!("-p {name} ")));
        }
        let file = root_for(&near, None).await?.join("active_profile");
        let chosen = fs::read_to_string(file).unwrap_or_default();
        let chosen = strip(chosen.trim_start_matches('\u{feff}'));
        // Without it, a bare `hermes` follows this file to another profile.
        let is_other = !chosen.is_empty() && chosen != "default";
        Ok::<_, HermesError>(if is_other {
            "-p default ".to_owned()
        } else {
            String::new()
        })
    })
    .alone(),
];

/// The names of the module, as an object to begin with.
pub(crate) const MODULE: &str = "hermes_constants:__dict__";

/// The home of the profile that the current task works for, when it is not the one of the program.
pub(crate) async fn bound(near: &Live<'_>) -> Step<Option<String>> {
    let home: Option<String> = scope::current(near).await?.field("home").await?;
    Ok(home.filter(|home| !home.is_empty()))
}

/// The home that the current task reads and writes.
pub(crate) async fn active(near: &Live<'_>) -> Step<PathBuf> {
    if let Some(home) = bound(near).await? {
        return Ok(path(&home));
    }
    let given = word(near, "HERMES_HOME").await?;
    if given.is_empty() {
        warn_once(near).await?;
        return of_platform(near).await;
    }
    expand(near, &given).await
}

/// The home of the whole program.
pub(crate) async fn of_process(near: &Live<'_>) -> Step<PathBuf> {
    let given = word(near, "HERMES_HOME").await?;
    if given.is_empty() {
        of_platform(near).await
    } else {
        expand(near, &given).await
    }
}

/// The home that decides which profile is the one of the program. A gateway for many profiles holds it fast.
pub(crate) async fn of_routing(near: &Live<'_>) -> Step<PathBuf> {
    let pinned: Option<String> = near.other(MODULE).call("get", [PINNED]).await?;
    match pinned.filter(|home| !home.is_empty()) {
        Some(home) => expand(near, &home).await,
        None => of_process(near).await,
    }
}

/// The home when nobody names one.
async fn of_platform(near: &Live<'_>) -> Step<PathBuf> {
    let user = user_home(near).await?;
    below(near, &user).await
}

async fn below(near: &Live<'_>, user: &Path) -> Step<PathBuf> {
    let suffix = var(near, "HERMES_DATA_DIR_SUFFIX")
        .await?
        .unwrap_or_default();
    Ok(tidy(&user.join(format!(".hermes{suffix}"))))
}

/// The same for the user of the system, also when `HOME` names another folder.
async fn of_account(near: &Live<'_>) -> Step<PathBuf> {
    let user = user_home(near).await?;
    match account_home() {
        Some(account) if real(&user) != real(&account) => below(near, &account).await,
        _ => below(near, &user).await,
    }
}

/// The folder that has all profiles: the home of the default profile.
pub(crate) async fn root_for(near: &Live<'_>, home: Option<String>) -> Step<PathBuf> {
    let native = of_platform(near).await?;
    let given = match home {
        Some(home) => strip(&home).to_owned(),
        None => word(near, "HERMES_HOME").await?,
    };
    if given.is_empty() {
        return Ok(native);
    }
    let home = expand(near, &given).await?;
    Ok(if real(&home).starts_with(real(&native)) {
        native
    } else {
        layout_root(&home)
    })
}

/// The root of a home in `profiles`. Another home is its own root.
pub(crate) fn layout_root(home: &Path) -> PathBuf {
    let full = layout_home(home);
    match full.parent() {
        Some(folder) if folder.ends_with("profiles") => folder
            .parent()
            .map_or_else(|| home.to_owned(), Path::to_owned),
        _ => home.to_owned(),
    }
}

fn layout_home(home: &Path) -> PathBuf {
    if has_parent_part(home) {
        without_parent_parts(home)
    } else {
        tidy(home)
    }
}

fn keys() -> MutexGuard<'static, HashMap<PathBuf, String>> {
    static KEYS: LazyLock<Mutex<HashMap<PathBuf, String>>> = LazyLock::new(Mutex::default);
    KEYS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One text for each home, also when a link leads to it. It is kept, because each message asks for it.
pub(crate) async fn key(near: &Live<'_>, home: &Path) -> Step<String> {
    if let Some(key) = keys().get(home) {
        return Ok(key.clone());
    }
    let full = expand_user(near, &text(home)).await?;
    let Ok(real_home) = fs::canonicalize(&full) else {
        return Ok(text(&real(&full)));
    };
    let key = text(&real_home);
    keys().insert(home.to_owned(), key.clone());
    Ok(key)
}

/// Whether a folder with the name `profiles` is one of Hermes.
async fn is_of_hermes(near: &Live<'_>, profiles: &Path) -> Step<bool> {
    let Some(root) = profiles.parent() else {
        return Ok(false);
    };
    let files = ["config.yaml", ".env", "state.db"];
    if root.ends_with(".hermes")
        || files.iter().any(|name| root.join(name).exists())
        || profiles.join(".deleted").is_dir()
    {
        return Ok(true);
    }
    Ok(real(root) == real(&root_for(near, None).await?))
}

/// The home of the named profile that has this path, or `None` for a path of the default profile.
pub(crate) async fn named_home(near: &Live<'_>, given: &Path) -> Step<Option<PathBuf>> {
    let full = layout_home(given);
    for home in full.ancestors() {
        let (Some(name), Some(folder)) = (home.file_name(), home.parent()) else {
            break;
        };
        if is_visible_profile(home) && is_of_hermes(near, folder).await? {
            return Ok(Some(home.to_owned()));
        }
        if name == ".hermes" {
            break;
        }
    }
    Ok(None)
}

fn is_visible_profile(home: &Path) -> bool {
    let is_visible = |name: &std::ffi::OsStr| !name.as_encoded_bytes().starts_with(b".");
    home.file_name().is_some_and(is_visible)
        && home
            .parent()
            .is_some_and(|folder| folder.ends_with("profiles"))
}

/// The name of the profile with this home. `None` is a home outside of all profiles.
pub(crate) async fn name_of(near: &Live<'_>, home: &str) -> Step<Option<String>> {
    if strip(home).is_empty() {
        return Ok(None);
    }
    let mut current = expand_user(near, home).await?;
    if has_parent_part(&current) {
        current = without_parent_parts(&current);
    }
    let root = root_for(near, None).await?;
    let resolved = real(&current);
    for candidate in [current, resolved] {
        if candidate == root || (may_be_one(&candidate, &root) && candidate == real(&root)) {
            return Ok(Some("default".to_owned()));
        }
        let named = named_home(near, &candidate).await?;
        let named = named.or_else(|| is_visible_profile(&candidate).then_some(candidate));
        if let Some(name) = named.as_deref().and_then(Path::file_name) {
            return Ok(Some(name.to_string_lossy().into_owned()));
        }
    }
    Ok(None)
}

/// The note that the user deleted or renamed the profile with this home.
pub(crate) fn note_of(home: &Path) -> PathBuf {
    let home = tidy(home);
    let name = home.file_name().unwrap_or_default();
    home.with_file_name(".deleted").join(name)
}

/// A folder in `profiles` is a profile when it has one of these files.
const FILES: [&str; 6] = [
    "config.yaml",
    ".env",
    "SOUL.md",
    "profile.yaml",
    "auth.json",
    "state.db",
];

pub(crate) fn has_identity(home: &Path) -> bool {
    let is_there = |file: PathBuf| file.is_file() || file.is_symlink();
    FILES.iter().any(|name| is_there(home.join(name)))
}

/// The same for a gateway that wants to work for the profile. An empty `.env` is not enough.
fn can_serve(home: &Path) -> bool {
    FILES.iter().any(|name| {
        let file = home.join(name);
        if file.is_symlink() {
            return true;
        }
        let facts = fs::metadata(&file).ok().filter(fs::Metadata::is_file);
        facts.is_some_and(|facts| *name != ".env" || facts.len() > 0)
    })
}

/// The home as a person reads it: `~/.hermes`.
pub(crate) async fn shown(near: &Live<'_>, home: Option<PathBuf>) -> Step<String> {
    let home = match home {
        Some(home) => home,
        None => active(near).await?,
    };
    let user = user_home(near).await?;
    Ok(match home.strip_prefix(user) {
        // `Path("/home/me").relative_to("/home/me")` is `.`.
        Ok(rest) => format!("~/{}", text(&tidy(rest))),
        Err(_) => text(&home),
    })
}

/// Says one time that nobody named the home although another profile is the active one.
async fn warn_once(near: &Live<'_>) -> Step<()> {
    let module = near.other(MODULE);
    if module.call("get", ["_profile_fallback_warned"]).await? {
        return Ok(());
    }
    module.put("", "_profile_fallback_warned", true).await?;
    let home = of_platform(near).await?;
    let active = fs::read_to_string(home.join("active_profile")).unwrap_or_default();
    let active = strip(&active);
    if active.is_empty() || active == "default" {
        return Ok(());
    }
    let (active, home) = (quoted(active), home.display());
    let text = format!(
        "[HERMES_HOME fallback] HERMES_HOME is unset but active profile is {active}. Falling back to {home}, which is the DEFAULT profile — not {active}. Any data this process writes will land in the wrong profile. The subprocess spawner should pass HERMES_HOME explicitly (see issue #18594).\n"
    );
    let out = near.other("sys:stderr");
    // A program without this output has nobody to tell.
    if out.call::<Value>("write", [text]).await.is_ok() {
        out.call::<Value>("flush", ()).await.ok();
    }
    Ok(())
}
