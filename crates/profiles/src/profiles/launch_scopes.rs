//! The scopes of the profile that started the program, and the changes of its copy of the environment. The values of
//! the environment can be keys, so they stay in Python, which also compares them.

use serde_json::{Value, json};

use super::launch::some_of;
use crate::{
    access::ask::{Done, things},
    busy::{NONE, made},
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{Object, Tuple},
    },
    turn::tools::{give, given, inside, new, run_in, tell},
};

macro_rules! policy {
    ($name:literal) => {
        concat!("tui_gateway.launch_profile_policy:", $name)
    };
}

const LOCK: &str = policy!("_lock");
/// The copy of the environment, or nothing as long as the gateway serves one profile.
const COPY: &str = policy!("_snapshot");
/// What a service for keys put into the environment: `(home, name)` with the service, its value and the value before.
const WRITES: &str = policy!("_source_writes");
/// What the file `.env` of the profile put there.
const FROM_FILE: &str = policy!("_snapshot_dotenv_record");
const SECRETS: &str = policy!("launch_secret_scope");
const SCOPE: &str = policy!("launch_profile_runtime_scope");
const KEYS: &str = policy!("launch_body.<locals>.keys");
const LOADER: &str = "hermes_cli.env_loader";
const ITEM: &str = "operator:getitem";
const HOME: &str = "hermes_constants:get_process_hermes_home";
const PATH: &str = "pathlib:Path";

const KEPT: &[&str] = &[
    "value",
    "snapshot",
    "published",
    "prior",
    "launch_home",
    "prepared",
    "home",
];

pub(super) const RULES: &[Rule] = &[
    flow!(policy!("_launch_env_dotenv_publication"), |call| async {
        let copy = Live::name(call, COPY);
        let look = async {
            let (name, value) = (given("name"), given("value"));
            if copy.child("").await?.is_none() || !holds(&copy, &name, &value).await? {
                return Ok(false);
            }
            let names = copy.other(policy!("_snapshot_dotenv_names"));
            if names.call("__contains__", [&name]).await? {
                return Ok(true);
            }
            match copy.other(FROM_FILE).make("get", [name]).await? {
                Some(row) => copy.function("operator:eq", (part(&row, 1), value)).await,
                None => Ok(false),
            }
        };
        copy.other(LOCK).hold("", look).await
    })
    .keeps(KEPT),
    flow!(policy!("launch_template_env"), |call| async {
        let near = Live::name(call, COPY);
        near.made_by(policy!("capture_launch_env"), ()).await?;
        let read = async {
            let copy = near.other("builtins:dict").part_of("", [&near]).await?;
            let mut held = Vec::new();
            for (key, name, _) in writes(&near).await? {
                let row = made(ITEM, &(Object::name(WRITES), key));
                if holds(&copy, &name, &made(ITEM, &(row, 1))).await? {
                    held.push(name);
                }
            }
            // The value of a service is never the one of the file, also when both are equal.
            let all = near.other(FROM_FILE);
            let names: Vec<String> = near.function("builtins:list", [&all]).await?;
            let is_free = |name: &String| !held.iter().any(|held| held == name.as_str());
            let names: Vec<_> = names.into_iter().filter(is_free).collect();
            Ok((copy, some_of(&all, &names).await?))
        };
        let (copy, record) = near.other(LOCK).hold("", read).await?;
        match near.made_by("sys:modules.get", [LOADER]).await? {
            Some(loader) => loader.make("dotenv_lookup_from", (copy, record)).await,
            None => Ok(Some(copy)),
        }
    }),
    flow!(policy!("_source_writes_held_by"), |call| async {
        // Before the second profile, the environment is the copy. So the value before a write is the one of the copy.
        let copy = Live::argument(call, "snapshot");
        let held = new(&copy, "builtins:dict").await?;
        let Some(loader) = copy.made_by("sys:modules.get", [LOADER]).await? else {
            return Ok(held);
        };
        let all = run_in(&loader, "_recorded_environ_writes", Vec::new());
        for row in things(&copy, all).await? {
            if holds(&copy, &part(&row, 1), &part(&row, 3)).await? {
                let key = Tuple {
                    items: (part(&row, 0), part(&row, 1)),
                };
                let value = Tuple {
                    items: (part(&row, 2), part(&row, 3), part(&row, 4)),
                };
                held.put("", key, value).await?;
            }
        }
        Ok::<_, HermesError>(held)
    })
    .keeps(KEPT),
    flow!(policy!("_launch_env_captured"), |call| async {
        let copy = Live::name(call, COPY);
        let look = async { Ok(copy.child("").await?.is_some()) };
        copy.other(LOCK).hold("", look).await
    }),
    flow!(
        policy!("_launch_env_source_writes"),
        |call, home: String| async {
            let copy = Live::name(call, COPY);
            let look = async {
                let sources = new(&copy, "builtins:dict").await?;
                if copy.child("").await?.is_some() {
                    for (key, name, its_home) in writes(&copy).await? {
                        if its_home == home {
                            let row = made(ITEM, &(Object::name(WRITES), key));
                            sources.put("", name, made(ITEM, &(row, 0))).await?;
                        }
                    }
                }
                Ok(sources)
            };
            copy.other(LOCK).hold("", look).await
        }
    ),
    flow!(
        policy!("_track_launch_env_write"),
        |call, adopt: bool| async {
            let copy = Live::name(call, COPY);
            copy.other(LOCK).hold("", follow(&copy, adopt)).await
        }
    )
    .keeps(KEPT),
    flow!(policy!("_revoke_launch_env_write"), |call| async {
        let copy = Live::name(call, COPY);
        let take_back = async {
            let row = copy.other(WRITES).make("pop", (key(), Value::Null));
            let Some(row) = row.await? else {
                return Ok(());
            };
            let name = given("name");
            if copy.child("").await?.is_none() || !holds(&copy, &name, &part(&row, 1)).await? {
                return Ok(());
            }
            // The value before the service comes back. A value that somebody else set later never comes in.
            match row.make("__getitem__", [2]).await? {
                Some(before) => copy.put("", name, before).await,
                None => copy.make("pop", (name, Value::Null)).await.map(drop),
            }
        };
        copy.other(LOCK).hold("", take_back).await
    }),
    flow!(policy!("launch_body"), |call| async {
        let near = Live::name(call, HOME);
        let known = json!({"home": near.part_of("", ()).await?});
        let keys = near.callback(KEYS, known, &[]).await?;
        let set = near.other("agent.secret_scope:set_launch_body_scope");
        let token = set.part_of("", [keys]).await?;
        let done = give(call).await;
        tell(
            &near.other("agent.secret_scope:reset_launch_body_scope"),
            "",
            [token],
        )
        .await?;
        done
    }),
    inner!(KEYS, |call| async {
        Live::name(call, SECRETS).make("", [given("home")]).await
    })
    .keeps(KEPT),
    flow!(SCOPE, |call| bind(call)).keeps(KEPT),
    flow!(policy!("profile_config_scope"), |call| for_settings(call)).keeps(KEPT),
    flow!(
        policy!("async_launch_profile_scope_if_multiplexed"),
        |call| async {
            let near = Live::name(call, SCOPE);
            let launch = near.made_by(policy!("prepare_launch_profile_scope"), ());
            let Some(launch) = launch.await? else {
                return give(call).await;
            };
            let [home, prepared, number] = [0, 1, 2].map(|place| part(&launch, place));
            let remember = near.other("agent.prepared_scopes:remember_prepared");
            let args = (&home, &prepared, number, "launch");
            let work = remember.within("", args, give(call));
            let named = json!({"prepared": prepared});
            near.within_named("", [&home], named, work).await
        }
    ),
];

fn part(row: &Live<'_>, place: usize) -> Value {
    made(ITEM, &(row, place))
}

fn key() -> Value {
    json!(Tuple {
        items: (given("home"), given("name"))
    })
}

/// `values.get(name) == value`.
async fn holds(values: &Live<'_>, name: &Value, value: &Value) -> Done<bool> {
    let own = made(
        "operator:call",
        &(inside(values, "get"), name),
    );
    values.function("operator:eq", (own, value)).await
}

/// The key, the name and the home of each write of a service.
async fn writes(near: &Live<'_>) -> Done<Vec<(Value, Value, Value)>> {
    let keys: Vec<Tuple<(Value, Value)>> = near
        .function("builtins:list", [Object::name(WRITES)])
        .await?;
    let row = |Tuple {
                   items: (home, name),
               }| {
        let key = json!(Tuple {
            items: (&home, &name)
        });
        (key, name, home)
    };
    Ok(keys.into_iter().map(row).collect())
}

/// A service gave a new value for a key. The copy takes it only when the old value there is from the same service.
async fn follow(copy: &Live<'_>, is_first: bool) -> Done<()> {
    if copy.child("").await?.is_none() {
        return Ok(());
    }
    let (name, new) = (given("name"), given("published"));
    let writes = copy.other(WRITES);
    let write = |before: Value| {
        writes.put(
            "",
            key(),
            Tuple {
                items: (given("source"), given("published"), before),
            },
        )
    };
    let Some(row) = writes.make("get", [key()]).await? else {
        // The second profile came between the write and this line, so the copy has the value already.
        if is_first && holds(copy, &name, &new).await? {
            write(given("prior")).await?;
        }
        return Ok(());
    };
    let is_same = "operator:eq";
    if copy
        .function(is_same, (part(&row, 0), given("source")))
        .await?
        && holds(copy, &name, &part(&row, 1)).await?
        && !copy
            .function::<bool>(is_same, (part(&row, 1), &new))
            .await?
    {
        copy.put("", name, new).await?;
        write(part(&row, 2)).await?;
    }
    Ok(())
}

/// The keys and the settings of the first profile, for the work of the caller. A gateway with more than one profile
/// needs them there too: without a home, code of a plugin sees a program that works for nobody.
async fn bind(call: &Call) -> Done<()> {
    let near = Live::argument(call, "launch_home");
    let home = near.other(PATH).part_of("", [&near]).await?;
    let prepared = match Live::optional(call, "prepared") {
        Some(prepared) => Some(prepared),
        None => {
            let known = "agent.prepared_scopes:prepared_for";
            near.made_by(known, (&home, "launch")).await?
        }
    };
    let (secrets, terminal) = match &prepared {
        Some(prepared) => (
            part(prepared, 0),
            prepared.make("__getitem__", [1]).await?,
        ),
        None => (made(SECRETS, &[&home]), None),
    };
    let variables = match terminal {
        Some(_) => Value::Null,
        None => made(policy!("launch_terminal_env"), &NONE),
    };
    // It is the own home of the program, so the keys do not get the mark of another one.
    let named = json!({
        "secrets": secrets, "stamp_home": false, "env_overlay": variables, "terminal_policy": terminal,
    });
    let state = made("agent.runtime_scope:scope_for_profile", &[&home]);
    let set = near.other("agent.runtime_scope:bind_state");
    let set = set.part_of_named("", [state], named).await?;
    let done = give(call).await;
    tell(&set, "reset", ()).await?;
    done
}

/// The home, the keys and the terminal of a profile, for work that reads and writes its settings.
async fn for_settings(call: &Call) -> Done<()> {
    let near = Live::argument(call, "home");
    let path = near.other(PATH);
    let home = path.part_of("", [&near]).await?;
    let launch = match Live::optional(call, "launch_home") {
        Some(launch) => json!(launch),
        None => made(HOME, &NONE),
    };
    let launch = path.part_of("", [launch]).await?;
    let full = |path: &Live<'_>| run_in(path, "resolve", Vec::new());
    let is_launch: bool = near
        .function("operator:eq", (full(&home), full(&launch)))
        .await?;
    let has_more = "agent.secret_scope:is_multiplex_active";
    if is_launch && near.function(has_more, ()).await? {
        return near.other(SCOPE).within("", [launch], give(call)).await;
    }
    let mut open = Vec::new();
    let work = async {
        let mut set = async |name: &str, reset: &'static str, args: Vec<Value>, named: Value| {
            let token = near.other(name).part_of_named("", args, named).await?;
            open.push((reset, token));
            Ok::<_, HermesError>(())
        };
        let (own_home, reset_home) = (
            "hermes_constants:set_hermes_home_override",
            "hermes_constants:reset_hermes_home_override",
        );
        let (keys, reset_keys) = (
            "agent.secret_scope:set_secret_scope",
            "agent.secret_scope:reset_secret_scope",
        );
        let reset_terminal = "terminal_backends.terminal_scope:reset_terminal_scope";
        if is_launch {
            // Another profile can be around this work. Its home and its terminal do not go with the keys of the first.
            set(own_home, reset_home, vec![Value::Null], json!({})).await?;
            let secrets = made(SECRETS, &[&launch]);
            set(keys, reset_keys, vec![secrets], json!({})).await?;
            let terminal = "terminal_backends.terminal_scope:set_terminal_scope";
            set(terminal, reset_terminal, vec![Value::Null], json!({})).await?;
        } else {
            let build = near.other("agent.secret_scope:build_profile_secret_scope");
            let secrets = build.part_of("", [&home]).await?;
            let text = made("builtins:str", &[&home]);
            set(own_home, reset_home, vec![text.clone()], json!({})).await?;
            let named = json!({"profile_home": text});
            set(keys, reset_keys, vec![json!(secrets)], named).await?;
            let terminal = "terminal_backends.terminal_scope:install_profile_terminal_scope";
            set(terminal, reset_terminal, vec![json!(home)], json!({})).await?;
        }
        give(call).await
    };
    let done = work.await;
    for (reset, token) in open.iter().rev() {
        tell(&near.other(reset), "", [token]).await?;
    }
    done
}
