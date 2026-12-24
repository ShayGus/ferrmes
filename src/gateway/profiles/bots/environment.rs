//! The settings of the first profile as its files have them, and as its bots know them.

use base16ct::lower;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::{HOME_SCOPE, UNREADABLE, beside, gateway, get, keys, module, name_of, own};
use crate::gateway::{
    profiles::{
        http::{ask, is_a, made, part_of},
        served::{SIGNATURE, path, quiet, says},
    },
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Bytes, Object, Truth, Tuple},
    },
};

const UNDO: &str = gateway!("_apply_dotenv_changes.<locals>._undo");
const KNOWN: &str = "_primary_dotenv";
const SECRETS: &str = "_primary_credential_print";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::plain(module!("_read_dotenv"), &[], |_| {
        let file = beside(&json!(Object::argument("home")), ".env");
        Some(made(module!("load_env_file"), json!([file])).into())
    }),
    Rule::flow(module!("_credential_print"), &[], |call| {
        Box::pin(async move { Some(Answer::result(secrets(&call).await)) })
    }),
    Rule::flow(module!("boot_platform_baseline"), &[], |call| {
        Box::pin(async move { Some(Answer::result(baseline(&call).await)) })
    }),
    Rule::flow(module!("_dependency_blocked"), &[], |call| {
        Box::pin(async move { Some(Answer::result(blocked(&call).await)) })
    }),
    Rule::flow(module!("publish_runner_owned_settings"), &[], |call| {
        Box::pin(async move { Some(Answer::result(publish(&call).await)) })
    }),
    Rule::flow(gateway!("_recover_primary_plugins"), &[], |call| {
        Box::pin(async move { Some(Answer::result(recover(&call).await)) })
    }),
    Rule::flow(gateway!("_load_primary_platforms_now"), &[], |call| {
        Box::pin(async move { Some(Answer::result(load(&call).await)) })
    }),
    Rule::flow(gateway!("_read_primary_platforms"), &[], |call| {
        Box::pin(async move { Some(Answer::result(read(&call).await)) })
    }),
    Rule::flow(gateway!("_apply_dotenv_changes"), &[], |call| {
        Box::pin(async move { Some(Answer::result(apply(&call).await)) })
    }),
    Rule::flow(UNDO, &[], |call| {
        Box::pin(async move { Some(Answer::result(undo(&call).await)) })
    }),
];

/// The hash of the secrets of a profile. Only a change of them installs the plugin of an app, so an install that fails
/// does not start again for each other change.
async fn secrets(call: &Call) -> Result<Value, HermesError> {
    let file = beside(&json!(Object::argument("home")), ".env");
    match ask::<Bytes>(call, "pathlib:Path.read_bytes", json!([file])).await {
        Err(error) if is_a(call, &error, Object::name("builtins:OSError")).await => Ok(json!("")),
        Err(error) => Err(error),
        Ok(Bytes(content)) => Ok(json!(lower::encode_string(&Sha256::digest(content)))),
    }
}

/// The files of the first profile just before the gateway reads them at its start.
async fn baseline(call: &Call) -> Result<Value, HermesError> {
    let home = path(Object::argument("home"));
    let part = |function: &'static str| made(function, json!([home]));
    let parts = json!([
        home,
        part(module!("_credential_print")),
        part(module!("_read_dotenv")),
        part(SIGNATURE),
    ]);
    let make = Live::name(call, module!("BootPlatformBaseline"));
    Ok(json!(make.part_of("", parts).await?))
}

/// Why an app of the settings is not there: its Python packages came after the start of the gateway, or are missing.
async fn blocked(call: &Call) -> Result<Value, HermesError> {
    let config = Live::argument(call, "config");
    let apps = config.part("platforms").await?;
    let names: Vec<Value> = keys(&apps).await?;
    let find = Live::name(
        call,
        "gateway.platform_activation:configured_plugin_entries",
    );
    let registry = [Object::name("gateway.platform_registry:platform_registry")];
    let how = json!({"yaml_cfg": {}, "platform_names": apps});
    let entries = find.part_of_named("", registry, how).await?;
    let entries = Live::name(call, "builtins:list")
        .part_of("", [entries])
        .await?;
    let mut blocked = Map::new();
    for place in 0..entries.length().await? {
        let Some(entry) = entries.item(place).await? else {
            continue;
        };
        let name: String = entry.field("name").await?;
        if names.iter().any(|app| name_of(app) == name) {
            continue;
        }
        let check = quiet(entry.call::<Truth>("check_fn", ()), |error| {
            let kind = error.class_name();
            tracing::debug!("check_fn for {name} raised: {kind}");
        });
        let Truth(is_ready) = check.await?;
        if !is_ready {
            let why = "the running gateway cannot import this platform's Python dependencies \
                       (installed after it started, or missing); restart the gateway";
            blocked.insert(name, json!(why));
        }
    }
    Ok(Value::Object(blocked))
}

/// The gateway reads the home chat of an app itself. A new one needs no new bot, only the same object with a new value.
async fn publish(call: &Call) -> Result<Value, HermesError> {
    let (now, new) = (
        Live::argument(call, "live_platforms"),
        Live::argument(call, "fresh_platforms"),
    );
    for app in keys(&now).await? {
        let (Some(now), Some(new)) = (get(&now, &app).await?, get(&new, &app).await?) else {
            continue;
        };
        if now.same(&new).await? {
            continue;
        }
        let field = "home_channel";
        let is_other = json!([part_of(&now, field), part_of(&new, field)]);
        if ask::<Truth>(call, "operator:ne", is_other).await?.0 {
            now.set(field, part_of(&new, field)).await?;
        }
    }
    Ok(Value::Null)
}

/// Installs the plugin of an app whose secrets came just now, as at the start of the gateway.
async fn recover(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let home = Object::argument("home");
    let secrets: Value = ask(call, module!("_credential_print"), json!([home])).await?;
    if secrets == own.field::<Value>(SECRETS).await? {
        return Ok(json!([]));
    }
    let running = "_primary_installing";
    own.set(running, true).await?;
    let install = async {
        let key = async |home: Value| {
            ask::<Value>(call, "hermes_constants:hermes_home_key", json!([home])).await
        };
        let first = made("hermes_constants:get_process_hermes_home", json!([]));
        // The start of the gateway already read the secrets of its own home.
        let is_first = key(json!(home)).await? == key(first).await?;
        let install = Live::name(call, "gateway.run_startup:recover_left_core_in");
        let named = json!({"hydrate_secrets": !is_first});
        install.call_named::<Value>("", [&home], named).await
    };
    let installed = install.await;
    own.set(running, false).await?;
    let installed = installed?;
    own.set(SECRETS, secrets).await?;
    if installed.as_array().is_some_and(|names| !names.is_empty()) {
        tracing::info!(
            "Platform reconcile: installed {installed} for the credentials this profile now has"
        );
    }
    Ok(installed)
}

/// Reads all apps of the first profile as its files have them now. It also says which plugins it installed, and the state
/// of the settings after that. A change by a person after this is another change.
async fn load(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let home: Value = own.call("_primary_platform_home", ()).await?;
    let secrets: Value = own.field(SECRETS).await?;
    let installed: Value = own.call("_recover_primary_plugins", [&home]).await?;
    let has_new = installed.as_array().is_some_and(|names| !names.is_empty());
    let mut state = Value::Null;
    if has_new {
        let signature = made(SIGNATURE, json!([home]));
        state = ask(call, "operator:getitem", json!([signature, 0])).await?;
    }
    match own
        .part_of("_read_primary_platforms", json!([home, installed]))
        .await
    {
        Ok(all) => {
            let state = Tuple { items: [state] };
            let all = Live::name(call, "operator:add")
                .part_of("", json!([all, state]))
                .await?;
            Ok(json!(all))
        }
        Err(error) => {
            if error.is(UNREADABLE) {
                // The next settings that can be read install the plugins too.
                own.set(SECRETS, secrets).await?;
            }
            Err(error)
        }
    }
}

async fn read(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let home = json!(Object::argument("home"));
    let (settings, apps) = if says(&own, "_multiplex_on").await? {
        let forget = module!("invalidate_env_file_cache");
        ask::<Value>(call, forget, json!([beside(&home, ".env")])).await?;
        let scope = Live::name(call, HOME_SCOPE);
        scope
            .within("", [&home], wanted(call, &own, Some(&home)))
            .await?
    } else {
        let undo = own.part_of("_apply_dotenv_changes", [&home]).await?;
        match wanted(call, &own, None).await {
            Err(error) if error.is(UNREADABLE) => {
                // The bots go on with the values that they were made from.
                undo.call::<Value>("", ()).await?;
                return Err(error);
            }
            found => found?,
        }
    };
    let blocked = made(module!("_dependency_blocked"), json!([settings]));
    Ok(json!(Tuple {
        items: (settings, apps, blocked, Object::argument("installed"))
    }))
}

/// The settings, and the apps that shall have a bot with what the bot is made from. `home` is there for a gateway with
/// more than one profile.
async fn wanted<'a>(
    call: &'a Call,
    own: &Live<'a>,
    home: Option<&Value>,
) -> Result<(Live<'a>, Live<'a>), HermesError> {
    let load = Live::name(call, module!("load_platform_config_strict"));
    let settings = load.part_of("", ()).await?;
    let all = settings.part("platforms").await?;
    let mut wanted = Vec::new();
    for app in keys(&all).await? {
        let config = all.part_of("__getitem__", [&app]).await?;
        let args = json!([app, config]);
        let Truth(is_wanted) = own.call("_primary_platform_wanted", args).await?;
        if is_wanted {
            wanted.push((app, config));
        }
    }
    let prints = Live::name(call, "builtins:dict").part_of("", ()).await?;
    for (app, config) in wanted {
        let print: Value = match home {
            Some(home) => {
                let print = module!("platform_build_print");
                ask(call, print, json!([app, config, home])).await?
            }
            None => {
                own.call("_primary_build_print", json!([app, config]))
                    .await?
            }
        };
        let value = Tuple {
            items: (config, print),
        };
        prints
            .call::<Value>("__setitem__", json!([app, value]))
            .await?;
    }
    Ok((settings, prints))
}

/// Brings the changes of `.env` into the environment of this program, where the bots of its only profile read them. A
/// value goes away only if `.env` had it before. One that came with the start of the program stays.
async fn apply(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let read = module!("_read_dotenv");
    let new: Map<String, Value> = ask(call, read, json!([Object::argument("home")])).await?;
    let old: Option<Map<String, Value>> = own.field(KNOWN).await?;
    let environment = Live::name(call, "os:environ");
    let names: Vec<&String> = new.keys().chain(old.iter().flat_map(Map::keys)).collect();
    let values = made("builtins:map", json!([part_of(&environment, "get"), names]));
    let values: Vec<Value> = ask(call, "builtins:list", json!([values])).await?;
    let now: Map<String, Value> = names.into_iter().cloned().zip(values).collect();
    let mut before = Map::new();
    for (name, value) in &new {
        if now[name] == *value {
            continue;
        }
        let is_fixed = "hermes_constants:is_launch_only_env_key";
        let Truth(is_fixed) = ask(call, is_fixed, json!([name])).await?;
        if !is_fixed {
            before.insert(name.clone(), now[name].clone());
            environment
                .call::<Value>("__setitem__", json!([name, value]))
                .await?;
        }
    }
    for (name, value) in old.iter().flatten() {
        if !new.contains_key(name) && now[name] == *value {
            before.insert(name.clone(), value.clone());
            environment
                .call::<Value>("pop", json!([name, null]))
                .await?;
        }
    }
    own.set(KNOWN, &new).await?;
    let known = json!({"self": own, "before": before, "previous": old});
    Ok(json!(own.callback(UNDO, known, &[]).await?))
}

async fn undo(call: &Call) -> Result<Value, HermesError> {
    let before: Map<String, Value> = call.get("before").unwrap_or_default();
    let environment = Live::name(call, "os:environ");
    for (name, value) in before {
        if value.is_null() {
            environment
                .call::<Value>("pop", json!([name, null]))
                .await?;
        } else {
            environment
                .call::<Value>("__setitem__", json!([name, value]))
                .await?;
        }
    }
    own(call).set(KNOWN, Object::argument("previous")).await?;
    Ok(Value::Null)
}
