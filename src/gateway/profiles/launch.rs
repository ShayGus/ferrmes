//! The settings and the keys of the profile that started the program.
//!
//! When the gateway serves only this profile, they are the variables of its environment. With a second profile they are
//! a copy of these variables from the last moment before, and nobody may read the environment for a key any more. The
//! keys do not leave Python: Rust sees only the names. The scopes, which are generators, stay in Python too, and so do
//! the functions that change the copy when a service gives a new key.

use serde_json::{Value, json};

use crate::gateway::{
    access::ask::{Done, except, set_name},
    busy::{NONE, made},
    python::is_true,
    rules::{
        Rule,
        live::Live,
        macros::flow,
        values::{Object, Tuple},
    },
    turn::tools::{inside, tell},
};

macro_rules! policy {
    ($name:literal) => {
        concat!("tui_gateway.launch_profile_policy:", $name)
    };
}

const LOCK: &str = policy!("_lock");
const COPY: &str = policy!("_snapshot");
const CAPTURE: &str = policy!("capture_launch_env");
const ENVIRONMENT: &str = policy!("_launch_env");
const SECRETS: &str = policy!("launch_secret_scope");
const SCOPE: &str = policy!("launch_profile_runtime_scope");
const ACTIVATE: &str = policy!("activate_multi_profile_hosting");
const HAS_MORE: &str = "agent.secret_scope:is_multiplex_active";
const OWN_FILES: &str = "agent.secret_scope:build_profile_secret_scope";
const FOLLOW: &str = "gateway.bridged_env:follow_bridged_env";
const HOME: &str = "hermes_constants:get_process_hermes_home";

const KEPT: &[&str] = &["launch_home", "template_env", "home"];

pub(super) const RULES: &[Rule] = &[
    flow!(CAPTURE, |call| async {
        let lock = Live::name(call, LOCK);
        let copy = lock.other(COPY);
        let known = async {
            let copy = copy.child("").await?;
            match copy {
                Some(copy) => copy.made_by("builtins:dict", [&copy]).await,
                None => Ok(None),
            }
        };
        if let Some(copy) = lock.hold("", known).await? {
            return Ok(Some(copy));
        }
        capture(&lock).await?;
        lock.hold("", copy.made_by("builtins:dict", [&copy])).await
    }),
    flow!(ENVIRONMENT, |call| async {
        let near = Live::name(call, CAPTURE);
        if is_true(&near.function(HAS_MORE, ()).await?) {
            return near.make("", ()).await;
        }
        let all = [Object::name("os:environ")];
        near.made_by("builtins:dict", all).await
    }),
    flow!(policy!("launch_terminal_env"), |call| async {
        let all = Live::name(call, CAPTURE).part_of("", ()).await?;
        let mut names: Vec<String> = all.function("builtins:list", [&all]).await?;
        names.retain(|name| name.starts_with("TERMINAL_"));
        some_of(&all, &names).await
    }),
    flow!(SECRETS, |call, process_home: Value| async {
        secrets(&Live::argument(call, "launch_home"), process_home).await
    })
    .keeps(KEPT),
    flow!(policy!("follow_launch_bridged_env"), |call| async {
        let near = Live::name(call, "agent.secret_scope:current_secret_scope");
        let Some(scope) = near.make("", ()).await? else {
            return Ok(());
        };
        if !scope.is_one_of(&["builtins:dict"]).await? {
            return Ok(());
        }
        near.function::<Value>(FOLLOW, [&scope]).await?;
        // The files of the profile win, as when the gateway made the list.
        let home = made("hermes_constants:get_hermes_home", &NONE);
        tell(&scope, "update", [made(OWN_FILES, &[home])]).await
    }),
    flow!(policy!("owner_secret_scope"), |call| async {
        let home = Live::argument(call, "home");
        let path = made("pathlib:Path", &[&home]);
        let is_own: Value = home.function(policy!("is_process_home"), [&path]).await?;
        if is_true(&is_own) {
            home.made_by(SECRETS, [&home]).await
        } else {
            home.made_by(OWN_FILES, [path]).await
        }
    })
    .keeps(KEPT),
    flow!(
        policy!("launch_profile_scope_if_multiplexed"),
        |call| async {
            let near = Live::name(call, SCOPE);
            if !is_true(&near.function(HAS_MORE, ()).await?) {
                return near.made_by("contextlib:nullcontext", ()).await;
            }
            near.make("", [made(HOME, &NONE)]).await
        }
    ),
    flow!(
        policy!("_prepare_launch_profile_runtime_scope"),
        |call| async {
            let home = Live::argument(call, "launch_home");
            let read = async {
                let secrets = "agent.secret_scope:current_secret_scope";
                let terminal = "terminal_backends.terminal_scope:get_terminal_scope";
                let secrets = home.made_by(secrets, ()).await?;
                let items = (secrets, home.made_by(terminal, ()).await?);
                Ok(Tuple { items })
            };
            home.other(SCOPE).within("", [&home], read).await
        }
    )
    .keeps(KEPT),
    flow!(policy!("prepare_launch_profile_scope"), |call| async {
        prepare(&Live::name(call, SCOPE)).await
    }),
    flow!(ACTIVATE, |call| async {
        let near = Live::name(call, CAPTURE);
        near.make("", ()).await?;
        // From now on, a key that no profile gives is an error.
        let set = "agent.secret_scope:set_multiplex_active";
        near.function::<Value>(set, [true]).await.map(drop)
    }),
    flow!(policy!("_servable_profile_homes"), |call| async {
        homes(&Live::name(call, HOME)).await
    }),
    flow!(
        policy!("activate_multi_profile_hosting_eagerly"),
        |call| async { activate_at_start(&Live::name(call, ACTIVATE)).await }
    ),
];

/// The rows of a dictionary with these names, as another dictionary of Python.
async fn some_of<'a>(all: &Live<'a>, names: &[String]) -> Done<Live<'a>> {
    let values = made("builtins:map", &(inside(all, "__getitem__"), names));
    let rows = made("builtins:zip", &(names, values));
    all.other("builtins:dict").part_of("", [rows]).await
}

/// Takes the copy of the environment. Nobody may load a file with settings at the same time.
async fn capture(lock: &Live<'_>) -> Done<()> {
    let own = |name: &str| format!("tui_gateway.launch_profile_policy:{name}");
    let loader = lock
        .made_by("sys:modules.get", ["hermes_cli.env_loader"])
        .await?;
    let copy = lock.other(COPY);
    let work = async {
        if copy.child("").await?.is_some() {
            return Ok(());
        }
        let new = lock.other("builtins:dict");
        let new = new.part_of("", [Object::name("os:environ")]).await?;
        set_name(lock, COPY, &json!(new)).await?;
        let (record, names) = match &loader {
            Some(loader) => (
                loader.make("dotenv_publication_record", ()).await?,
                loader.make("_reload_published_names", [&new]).await?,
            ),
            None => (
                lock.made_by("builtins:dict", ()).await?,
                lock.made_by("builtins:frozenset", ()).await?,
            ),
        };
        set_name(lock, &own("_snapshot_dotenv_record"), &json!(record)).await?;
        set_name(lock, &own("_snapshot_dotenv_names"), &json!(names)).await?;
        let writes = lock.made_by(policy!("_source_writes_held_by"), [&new]);
        set_name(lock, &own("_source_writes"), &json!(writes.await?)).await
    };
    let work = lock.hold("", work);
    match &loader {
        // The loader takes its lock first too.
        Some(loader) => loader.within("dotenv_publication_lock", (), work).await,
        None => work.await,
    }
}

/// The keys of the profile: its files first, then the environment.
async fn secrets<'a>(home: &Live<'a>, is_own: Value) -> Done<Live<'a>> {
    let all = home.other(ENVIRONMENT).part_of("", ()).await?;
    let names: Vec<String> = home.function("builtins:list", [&all]).await?;
    let is_global = Object::name(policy!("is_global_env"));
    let is_global = made("builtins:map", &(is_global, &names));
    let is_global: Vec<Value> = home.function("builtins:list", [is_global]).await?;
    let names = names.into_iter().zip(is_global);
    let names: Vec<_> = names
        .filter(|(_, is_global)| !is_true(is_global))
        .map(|(name, _)| name)
        .collect();
    let scope = some_of(&all, &names).await?;
    // A person that the owner took off a list must not stay on it until the next start.
    home.function::<Value>(FOLLOW, [&scope]).await?;
    let read = home.other("hermes_cli.secret_snapshot:build_profile_secret_snapshot");
    let given = json!({
        "process_home": is_own,
        "template_env": home.given_or_none("template_env"),
        "launch_env": scope,
    });
    let path = made("pathlib:Path", &[home]);
    let keys = read.part_of_named("", [path], given).await?;
    keys.part_of("as_env", ()).await
}

/// Reads the keys and the settings of the terminal in another thread, if the gateway serves more than one profile.
async fn prepare(scope: &Live<'_>) -> Done<Option<Value>> {
    if !is_true(&scope.function(HAS_MORE, ()).await?) {
        return Ok(None);
    }
    let path = scope.other("pathlib:Path");
    let home = path.part_of("", [made(HOME, &NONE)]).await?;
    let number = "agent.prepared_scopes:scope_generation";
    let number: Value = scope.function(number, ()).await?;
    let known = "agent.prepared_scopes:prepared_for";
    let known = scope.made_by(known, (&home, "launch")).await?;
    let prepared = if let Some(prepared) = known {
        prepared
    } else {
        let read = Object::name(policy!("_prepare_launch_profile_runtime_scope"));
        let thread = scope.other("asyncio:to_thread");
        thread.part_of("", (read, &home)).await?
    };
    let items = (home, prepared, number);
    Ok(Some(json!(Tuple { items })))
}

/// The folders of all profiles that this program could have to serve.
async fn homes<'a>(home: &Live<'a>) -> Done<Live<'a>> {
    let all = home.other("hermes_cli.profiles:profiles_to_serve");
    let named = json!({
        "multiplex": true,
        "include_standalone": true,
        "include_parked": true,
        "include_run_elsewhere": true,
    });
    let full = |path: Value| {
        let resolve = made("operator:methodcaller", &["resolve"]);
        made("operator:call", &(resolve, made("pathlib:Path", &[path])))
    };
    let mut found = Vec::new();
    for profile in all.part_of_named("", (), named).await?.items().await? {
        let folder = made("operator:getitem", &(&profile, 1));
        // A profile that was only half made has an empty file with settings. It does not count.
        let is_real = "hermes_constants:named_profile_has_servable_identity";
        if profile.value::<Value>(0).await? == "default"
            || is_true(&home.function(is_real, [&folder]).await?)
        {
            found.push(full(folder));
        }
    }
    let own: Option<String> = home.function("os:environ.get", ["HERMES_HOME"]).await?;
    let usual = || {
        let user = made("pathlib:Path.home", &NONE);
        made("operator:truediv", &(user, ".hermes"))
    };
    let own = own.filter(|own| !own.is_empty());
    found.push(full(own.map_or_else(usual, Value::from)));
    home.other("builtins:set").part_of("", [found]).await
}

/// At the start, and not only when a person asks for the second profile. What the gateway did before that would have the
/// keys of the first one.
async fn activate_at_start(activate: &Live<'_>) -> Done<bool> {
    if is_true(&activate.function(HAS_MORE, ()).await?) {
        return Ok(false);
    }
    let homes = activate.other(policy!("_servable_profile_homes"));
    let homes = match except(homes.part_of("", ()).await)? {
        Ok(homes) => homes,
        Err(error) => {
            tracing::warn!(
                "Could not enumerate this host's profile homes; activating multi-profile hosting \
                 fail-closed (unscoped credential reads will raise instead of borrowing the launch \
                 profile's): {error}"
            );
            activate.make("", ()).await?;
            return Ok(true);
        }
    };
    let count = homes.length().await?;
    if count < 2 {
        return Ok(false);
    }
    tracing::info!("Multi-profile hosting activated at startup ({count} servable profile homes)");
    activate.make("", ()).await?;
    let route = "hermes_logging:enable_profile_log_routing";
    let homes = made("builtins:sorted", &[homes]);
    activate.function::<Value>(route, [homes]).await?;
    Ok(true)
}
