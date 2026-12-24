//! The settings in the variables of the environment. It is `gateway/bridged_env.py` and a part of
//! `gateway/platforms/_shared.py` of Hermes.
//!
//! Some parts of Hermes read a setting only from a variable. So Hermes copies such settings from `config.yaml` to
//! variables. It puts a mark beside each one. The mark has a checksum of the value, and so Hermes knows its own values
//! after a restart. It never changes a value of the owner.
//!
//! A gateway for several profiles has only one environment. A variable of one profile must not open the bot of another
//! one, so each profile reads its own secrets first.

use std::collections::BTreeSet;

use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::{
    adapters::text,
    ask::{Done, ask, is_a, make, set_name, set_variable, things, variable},
    dictionary::Dictionary,
};
use crate::{
    python::{NoValue, json_dumps, parse, strip},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        macros::inner,
        values::{Object, Truth, Tuple, is_true},
    },
};

const MARK: &str = "HERMES_BRIDGED_";
const GRANT: &str = "GATEWAY_ALLOW_ALL_USERS";
const SHARED: &str = "gateway.platforms._shared:";
const LOCK: &str = "gateway.bridged_env:YAML_ENV_LOCK";
const SET_VARIABLE: &str = "gateway.platforms._shared:yaml_env_setter.<locals>.set_env";

/// A rule that asks Python.
macro_rules! flow {
    ($name:literal, |$call:ident| $body:expr) => {
        Rule::flow(concat!("gateway.platforms._shared:", $name), &[], |$call| {
            Box::pin(async move { Some(Answer::result($body.await)) })
        })
    };
}

pub(super) const RULES: &[Rule] = &[
    Rule::plain("gateway.bridged_env:bridged_env_digest", &[], |call| {
        let value: Option<String> = call.get("value")?;
        Some(value.map(|value| checksum(&value)).into())
    }),
    Rule::flow("gateway.bridged_env:bridged_text", &[], |call| {
        Box::pin(async move {
            let value: Value = call.get("value")?;
            Some(Answer::result(
                written(&Live::argument(&call, "value"), &value).await,
            ))
        })
    }),
    Rule::flow("gateway.bridged_env:check_bridged_env", &[], |call| {
        Box::pin(async move {
            let (name, value): (String, Value) = (call.get("name")?, call.get("value")?);
            Some(Answer::result(
                check(&Live::argument(&call, "value"), &name, &value).await,
            ))
        })
    }),
    Rule::plain("gateway.bridged_env:drop_bridge_markers", &[], |call| {
        let env = without_marks(call.get("env")?);
        Some(Answer::of(&Object::argument("env"))?.changes("env", env))
    }),
    Rule::flow("gateway.bridged_env:follow_bridged_env", &[], |call| {
        Box::pin(async move { Some(Answer::result(follow(&call).await)) })
    }),
    flow!("get_scoped_secret", |call| async {
        let name = Live::argument(&call, "name");
        let has_more = call.get("external_fallback").as_ref().is_some_and(is_true);
        let mut value: Value =
            match ask(&name, &shared("_scoped_get_secret"), json!([name, null])).await {
                Err(error) if error.is("agent.secret_scope:UnscopedSecretError") => {
                    ask(&name, "os:getenv", json!([name])).await?
                }
                value => value?,
            };
        if value.is_null()
            && has_more
            && make(&name, &shared("_current_scope"), json!([]))
                .await?
                .is_none()
        {
            let all = make(&name, &shared("_unscoped_profile_secrets"), json!([])).await?;
            if let Some(all) = all {
                value = all.call("get", json!([name])).await?;
            }
        }
        Ok::<_, HermesError>(if value.is_null() {
            json!(Object::argument("default"))
        } else {
            value
        })
    }),
    flow!("_current_scope", |call| async {
        scope(&Live::argument(&call, ""))
            .await
            .map(|scope| json!(scope))
    }),
    flow!("_unscoped_profile_secrets", |call| async {
        let near = Live::argument(&call, "");
        let name = shared("_UNSCOPED_PROFILE_SECRETS");
        if let Some(known) = near.other(&name).child("").await? {
            return Ok(json!(known));
        }
        let read = async {
            let home = make(&near, "hermes_constants:get_hermes_home", json!([])).await?;
            let secrets = make(
                &near,
                "agent.secret_scope:build_profile_secret_scope",
                json!([home]),
            );
            make(&near, "builtins:dict", json!([secrets.await?])).await
        };
        let secrets = if let Ok(secrets) = read.await {
            json!(secrets)
        } else {
            tracing::warn!(
                "Could not build the profile secret scope; externally managed credentials will not be visible to the \
                 startup gate (#95216)"
            );
            json!({})
        };
        set_name(&near, &name, &secrets).await?;
        Ok::<_, HermesError>(json!(near.other(&name)))
    }),
    flow!("platform_gate_env", |call| async {
        let name: String = call.get("name").unwrap_or_default();
        let default: String = call.get("default").unwrap_or_default();
        if name.is_empty() {
            return Ok(default);
        }
        let near = Live::argument(&call, "name");
        let own = async {
            let scope = scope(&near).await?;
            let has_profiles: Value =
                ask(&near, "agent.secret_scope:is_multiplex_active", json!([])).await?;
            let Some(scope) = scope.filter(|_| is_true(&has_profiles)) else {
                return Ok(None);
            };
            let value: Value = scope.call("get", json!([name])).await?;
            Ok::<_, HermesError>(Some(if value.is_null() {
                default.clone()
            } else {
                strip(&text(&near, &value).await?).to_owned()
            }))
        };
        // A list of allowed people of another profile must not count here.
        if let Ok(Some(value)) = own.await {
            return Ok(value);
        }
        let value = variable(&near, &name)
            .await?
            .filter(|value| !value.is_empty());
        Ok::<_, HermesError>(strip(&value.unwrap_or(default)).to_owned())
    }),
    Rule::plain(
        "gateway.platforms._shared:decode_json_list_literal",
        &[],
        |call| {
            let raw = Answer::of(&Object::argument("raw"));
            let text: Value = call.get("raw")?;
            let Some(text) = text.as_str().filter(|text| strip(text).starts_with('[')) else {
                return raw;
            };
            match parse(text) {
                Ok(list @ Value::Array(_)) => Some(list.into()),
                Ok(_) | Err(NoValue::Broken) => raw,
                Err(NoValue::OnlyPython) => None,
            }
        },
    ),
    flow!("extra_or_secret", |call| async {
        let near = Live::argument(&call, "extra");
        let env: String = call.get("env").unwrap_or_default();
        if !env.is_empty() {
            let value: Value = ask(&near, &shared("get_scoped_secret"), json!([env, null])).await?;
            if !value.is_null() && !strip(&text(&near, &value).await?).is_empty() {
                return Ok(value);
            }
        }
        let extra = Dictionary::or_empty(call.get("extra").as_ref());
        let value = extra.get(&call.get("key").unwrap_or_default());
        let is_blank = |value: &Value| value.as_str().is_some_and(|text| strip(text).is_empty());
        let counts_blank = !call.get("blank_is_unset").as_ref().is_some_and(is_true);
        let value = value.filter(|value| !value.is_null() && (counts_blank || !is_blank(value)));
        Ok::<_, HermesError>(
            value
                .cloned()
                .unwrap_or_else(|| json!(Object::argument("default"))),
        )
    }),
    flow!("profile_scoped", |call| async {
        let near = Live::argument(&call, "");
        Ok::<_, HermesError>(has_own_scope(&near).await.unwrap_or(false))
    }),
    Rule::plain(
        "gateway.platforms._shared:bridged_env_marker",
        &[],
        |call| Some(format!("{MARK}{}", call.get::<String>("name")?).into()),
    ),
    flow!("_is_bridge_leftover", |call| async {
        let name: String = call.get("name").unwrap_or_default();
        let mark: Option<String> = call.get("marker_value").unwrap_or_default();
        is_ours(&Live::argument(&call, "name"), &name, mark.as_deref()).await
    }),
    flow!("_foreign_home_load", |call| async {
        is_for_another_home(&Live::argument(&call, "")).await
    }),
    flow!("bridge_env_skipped", |call| async {
        let near = Live::argument(&call, "");
        let reload = near.other(&shared("_LAUNCH_GATE_RELOAD"));
        let Truth(is_reload) = reload.call("get", json!([])).await?;
        if !is_reload && ask(&near, &shared("profile_scoped"), json!([])).await? {
            return Ok(true);
        }
        is_for_another_home(&near).await
    }),
    flow!("_supplied_by_operator", |call| async {
        is_from_owner(&Live::argument(&call, "name")).await
    }),
    flow!("_YamlEnvLoad.retract_leftovers", |call| async {
        retract(&Live::argument(&call, "self")).await
    }),
    flow!("_YamlEnvLoad.restore", |call| async {
        restore(&Live::argument(&call, "self")).await
    }),
    flow!("cancel_yaml_env_refresh", |call| async {
        if let Some(load) = load_of_now(&Live::argument(&call, "")).await? {
            load.set("failed", true).await?;
        }
        Ok::<_, HermesError>(())
    }),
    flow!("abort_yaml_env_refresh", |call| async {
        let near = Live::argument(&call, "");
        locked(&near, async {
            let Some(load) = load_of_now(&near).await? else {
                return Ok(());
            };
            restore(&load).await?;
            for part in ["prior", "undo"] {
                if let Some(part) = load.child(part).await? {
                    part.call::<Value>("clear", json!([])).await?;
                }
            }
            load.set("failed", true).await
        })
        .await
    }),
    flow!("yaml_env_transaction", |call| async {
        let near = Live::argument(&call, "");
        if near.function(&shared("bridge_env_skipped"), ()).await? {
            return wait(&call).await;
        }
        near.other(LOCK).hold("", transaction(&call, &near)).await
    }),
    flow!("yaml_env_refresh", |call| async {
        let near = Live::argument(&call, "");
        if near.function(&shared("bridge_env_skipped"), ()).await? {
            return wait(&call).await;
        }
        let layer = near.other(LOCK);
        let layer = layer.hold("", layer_of(&call, &near));
        let all = near.other(&shared("yaml_env_transaction"));
        all.within("", (), layer).await
    }),
    flow!("yaml_env_setter", |call| async {
        let near = Live::argument(&call, "fallback");
        let skip: Value = near.function(&shared("bridge_env_skipped"), ()).await?;
        let known = json!({"fallback": near, "skip": skip});
        near.callback(SET_VARIABLE, known, &["name", "value"])
            .await
            .map(|function| json!(function))
    }),
    inner!(SET_VARIABLE, |call| set_env(call)),
    flow!("record_yaml_env_prior", |call| async {
        let near = Live::argument(&call, "name");
        let name: String = call.get("name").unwrap_or_default();
        locked(&near, async {
            let Some(load) = load_of_now(&near).await? else {
                return Ok(());
            };
            let old = load.child("prior").await?.unwrap_or_else(|| load.clone());
            if old.call("__contains__", json!([name])).await? {
                return Ok(());
            }
            note_old_values(&near, &old, &name).await?;
            if let Some(undo) = load.child("undo").await? {
                let args = json!([Object::argument("undo")]);
                undo.call::<Value>("append", args).await?;
            }
            Ok(())
        })
        .await
    }),
    flow!("bridge_owns_env", |call| async {
        let near = Live::argument(&call, "name");
        let name: String = call.get("name").unwrap_or_default();
        let mark = variable(&near, &format!("{MARK}{name}")).await?;
        Ok(is_ours(&near, &name, mark.as_deref()).await?
            && !ask::<bool>(&near, &shared("_supplied_by_operator"), json!([name])).await?)
    }),
    flow!("replace_bridged_env", |call| async {
        let near = Live::argument(&call, "name");
        let [name, value]: [String; 2] =
            ["name", "value"].map(|name| call.get(name).unwrap_or_default());
        locked(&near, async {
            let marker = format!("{MARK}{name}");
            let mark = variable(&near, &marker).await?;
            let is_ours = is_ours(&near, &name, mark.as_deref()).await?;
            set_variable(&near, &name, Some(&value)).await?;
            if is_ours {
                set_variable(&near, &marker, Some(&checksum(&value))).await?;
            }
            Ok(())
        })
        .await
    }),
    flow!("apply_yaml_bridge", |call| copy_settings(&call)),
    flow!("seed_extra_from_env", |call| from_variables(&call)),
];

fn shared(name: &str) -> String {
    format!("{SHARED}{name}")
}

/// What the mark beside a variable has.
fn checksum(value: &str) -> String {
    let sum = base16ct::lower::encode_string(&Sha256::digest(value));
    format!("sha256:{sum}")
}

/// The text of a setting for a variable. The things of a list get a comma between them.
async fn written(near: &Live<'_>, value: &Value) -> Done<String> {
    let Value::Array(items) = value else {
        return text(near, value).await;
    };
    let mut texts = Vec::new();
    for item in items {
        texts.push(text(near, item).await?);
    }
    Ok(texts.join(","))
}

/// The errors that the operating system has for a wrong variable. A setting must be right or wrong on all computers.
async fn check(near: &Live<'_>, name: &str, value: &Value) -> Done<()> {
    if value.is_null() {
        return Ok(());
    }
    let wrong = |text| Err(HermesError::new("builtins:ValueError", text));
    let value = written(near, value).await?;
    if name.contains('\0') || value.contains('\0') {
        return wrong("embedded null byte");
    }
    if name.is_empty() || name.contains('=') {
        return wrong("illegal environment variable name");
    }
    Ok(())
}

/// The environment for a program without the marks and without the values that Hermes copied. The program copies them
/// again from its own `config.yaml`.
fn without_marks(mut env: Dictionary) -> Dictionary {
    let is_mark = |key: &str| key.to_uppercase().starts_with(MARK);
    let marks = env
        .0
        .iter()
        .filter_map(|(key, mark)| Some((key.as_str()?, mark)));
    let marks: Vec<(String, Value)> = marks
        .filter(|(key, _)| is_mark(key))
        .map(|(key, mark)| (key.to_owned(), mark.clone()))
        .collect();
    for (key, mark) in &marks {
        let name = &key[MARK.len()..];
        let value = env.named(name).and_then(Value::as_str).map(checksum);
        if !name.is_empty() && value.as_deref() == mark.as_str() {
            env.remove(&name.into());
        }
    }
    env.0.retain(|(key, _)| !key.as_str().is_some_and(is_mark));
    env
}

/// Runs the work while no other thread changes the copied variables.
async fn locked<T>(near: &Live<'_>, work: impl Future<Output = Done<T>>) -> Done<T> {
    near.other(LOCK).hold("", work).await
}

/// Brings the secrets of the first profile up to date with the variables that Hermes copied since the start. A value of
/// the owner stays.
async fn follow(call: &Call) -> Done<()> {
    let scope = Live::argument(call, "scope");
    let known: Dictionary = scope.field("").await?;
    let (now, grant): (Dictionary, Value) = locked(&scope, async {
        let now = ask(&scope, "builtins:dict", json!([Object::name("os:environ")])).await?;
        let grant = ask(
            &scope,
            "gateway.config_loader:bridged_allow_all_users",
            json!([]),
        );
        Ok((now, grant.await?))
    })
    .await?;
    let forget = async |name: &str| {
        let args = json!([name, null]);
        scope.call::<Value>("pop", args).await.map(drop)
    };
    // The right for everybody goes first. Without a list and with this right, everybody could write for a moment.
    if grant.is_null() && !now.has(GRANT) {
        forget(GRANT).await?;
    }
    let marked = |all: &Dictionary| -> Vec<String> {
        let name = |(key, _): &(Value, Value)| Some(key.as_str()?.strip_prefix(MARK)?.to_owned());
        all.0
            .iter()
            .filter_map(name)
            .filter(|name| !name.is_empty())
            .collect()
    };
    let names: BTreeSet<_> = marked(&known).into_iter().chain(marked(&now)).collect();
    let value =
        |all: &Dictionary, name: &str| all.named(name).and_then(Value::as_str).map(str::to_owned);
    let mut gone = Vec::new();
    for name in names {
        let mark = format!("{MARK}{name}");
        let sum = |all: &Dictionary| value(all, &name).as_deref().map(checksum);
        if known.has(&name) && sum(&known) != value(&known, &mark) {
            continue;
        }
        let new_mark = value(&now, &mark);
        if new_mark.is_some() && sum(&now) == new_mark {
            for (name, value) in [(&name, value(&now, &name)), (&mark, new_mark)] {
                let args = json!([name, value]);
                scope.call::<Value>("__setitem__", args).await?;
            }
        } else if !now.has(&name) && !now.has(&mark) {
            gone.extend([name, mark]);
        }
    }
    // All new lists come before an old one goes, so nobody sees a moment without a list.
    for name in gone {
        forget(&name).await?;
    }
    Ok(())
}

/// The secrets of the profile that works now.
pub(super) async fn scope<'a>(near: &Live<'a>) -> Done<Option<Live<'a>>> {
    make(near, "agent.secret_scope:current_secret_scope", json!([])).await
}

/// Whether one of several profiles works now with its own secrets.
async fn has_own_scope(near: &Live<'_>) -> Done<bool> {
    let Truth(has_profiles) =
        ask(near, "agent.secret_scope:is_multiplex_active", json!([])).await?;
    Ok(has_profiles && scope(near).await?.is_some())
}

/// Whether the settings are for another home than the one of the program.
async fn is_for_another_home(near: &Live<'_>) -> Done<bool> {
    let key = async |home: Value| {
        ask::<Value>(near, "hermes_constants:hermes_home_key", json!([home])).await
    };
    let own = make(
        near,
        "hermes_constants:get_routing_process_hermes_home",
        json!([]),
    )
    .await?;
    let own = key(json!(own)).await?;
    for home in [
        "hermes_constants:get_hermes_home_override",
        "agent.secret_scope:current_secret_scope_home",
    ] {
        let home: Value = ask(near, home, json!([])).await?;
        if is_true(&home) && key(home).await? != own {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether the variable still has the value that Hermes copied.
async fn is_ours(near: &Live<'_>, name: &str, mark: Option<&str>) -> Done<bool> {
    let Some(mark) = mark else {
        return Ok(false);
    };
    let value = variable(near, name).await?;
    Ok(value.as_deref().map(checksum).as_deref() == Some(mark))
}

/// Whether the owner gave the value, in the file `.env` or in a store for secrets. Hermes never changes such a value.
async fn is_from_owner(name: &Live<'_>) -> Done<bool> {
    let in_file: Value = match ask(
        name,
        "hermes_cli.env_loader:has_nonblank_dotenv_value",
        json!([name]),
    )
    .await
    {
        Err(error) if is_a(name, &error, &["builtins:ImportError"]).await? => return Ok(false),
        answer => answer?,
    };
    if is_true(&in_file) {
        return Ok(true);
    }
    let home = make(
        name,
        "hermes_constants:get_routing_process_hermes_home",
        json!([]),
    )
    .await?;
    let secrets = "hermes_cli.env_loader:get_secret_source_values";
    let secrets = make(name, secrets, json!([home])).await?;
    match secrets {
        Some(secrets) => secrets.call("__contains__", json!([name])).await,
        None => Ok(false),
    }
}

/// The reading of the settings that runs now in this thread.
async fn load_of_now<'a>(near: &Live<'a>) -> Done<Option<Live<'a>>> {
    near.other(&shared("_YAML_ENV_LOAD")).child("current").await
}

/// The work of the caller in a scope that gives nothing.
async fn wait(call: &Call) -> Done<()> {
    call.give::<Value>(Value::Null).await.map(drop)
}

/// One reading of the settings. When it fails, all variables get their old values back.
async fn transaction(call: &Call, near: &Live<'_>) -> Done<()> {
    if load_of_now(near).await?.is_some() {
        // A reading inside another one never ends the outer one.
        return wait(call).await;
    }
    let now: Dictionary = near
        .function("builtins:dict", [Object::name("os:environ")])
        .await?;
    let mark =
        |(key, sum): (Value, Value)| Some((key.as_str()?.strip_prefix(MARK)?.to_owned(), sum));
    let marks = now.0.into_iter().filter_map(mark);
    let marks: Map<String, Value> = marks.filter(|(name, _)| !name.is_empty()).collect();
    let load = near.other(&shared("_YamlEnvLoad"));
    let load = load.part_of_named("", (), json!({"before": marks})).await?;
    let current = near.other(&shared("_YAML_ENV_LOAD"));
    current.set("current", &load).await?;
    let done = async {
        if let Err(error) = wait(call).await {
            load.run("restore", ()).await?;
            return Err(error);
        }
        if !is_true(&load.field("committed").await?) {
            load.run("retract_leftovers", ()).await?;
        }
        Ok(())
    };
    let done = done.await;
    current.run("__delattr__", ["current"]).await?;
    done
}

/// The part of a reading that takes the settings from `config.yaml`. Only the first one removes old variables.
async fn layer_of(call: &Call, near: &Live<'_>) -> Done<()> {
    let load = near
        .other(&shared("_YAML_ENV_LOAD"))
        .part("current")
        .await?;
    for part in ["in_layer", "committed"] {
        if is_true(&load.field(part).await?) {
            return wait(call).await;
        }
    }
    load.set("in_layer", true).await?;
    let done = async {
        wait(call).await?;
        load.run("retract_leftovers", ()).await
    };
    let done = done.await;
    load.set("in_layer", false).await?;
    done
}

/// Copies one setting to a variable. The owner's own value in `.env` or in a store for secrets stays.
async fn set_env(call: &Call) -> Done<()> {
    let near = Live::argument(call, "value");
    let name: String = Live::argument(call, "name").field("").await?;
    let check = near.other(&shared("check_bridged_env"));
    check.run("", (&name, &near)).await?;
    let value: Value = near.field("").await?;
    let is_on = |name| call.get(name).as_ref().is_some_and(is_true);
    if value.is_null() || is_on("skip") {
        return Ok(());
    }
    locked(&near, async {
        let load = load_of_now(&near).await?;
        if let Some(load) = &load {
            let seen = load.part("seen").await?;
            // The plugin already chose between the owner and the administrator.
            if is_on("fallback") && seen.call("__contains__", [&name]).await? {
                return Ok(());
            }
            seen.run("add", [&name]).await?;
        }
        let new = written(&near, &value).await?;
        let marker = format!("{MARK}{name}");
        let now = variable(&near, &name).await?;
        if now.as_deref().is_some_and(|now| !strip(now).is_empty()) {
            let from_owner = shared("_supplied_by_operator");
            if near.function(&from_owner, [&name]).await? {
                return Ok(());
            }
            let mark = variable(&near, &marker).await?;
            if !is_ours(&near, &name, mark.as_deref()).await? {
                if now.as_ref() == Some(&new) {
                    return Ok(());
                }
                tracing::info!(
                    "config.yaml sets {name}; replacing the inherited environment value"
                );
            }
        }
        if let Some(load) = &load {
            note_old_values(&near, &load.part("prior").await?, &name).await?;
        }
        set_variable(&near, &name, Some(&new)).await?;
        set_variable(&near, &marker, Some(&checksum(&new))).await
    })
    .await
}

/// Notes the value and the mark of a variable before the first change, if nobody did it.
async fn note_old_values(near: &Live<'_>, old: &Live<'_>, name: &str) -> Done<()> {
    let value = variable(near, name).await?;
    let mark = variable(near, &format!("{MARK}{name}")).await?;
    let values = Tuple {
        items: (value, mark),
    };
    old.call::<Value>("setdefault", json!([name, values]))
        .await
        .map(drop)
}

/// Removes the variables of settings that are not in `config.yaml` any more.
async fn retract(load: &Live<'_>) -> Done<()> {
    load.set("committed", true).await?;
    if is_true(&load.field("failed").await?) {
        return Ok(());
    }
    let before: Dictionary = load.field("before").await?;
    let seen = load.child("seen").await?;
    let old = load.child("prior").await?.unwrap_or_else(|| load.clone());
    for (name, mark) in before.0 {
        let (Some(name), Some(mark)) = (name.as_str(), mark.as_str()) else {
            continue;
        };
        let is_seen = match &seen {
            Some(seen) => seen.call("__contains__", json!([name])).await?,
            None => false,
        };
        let marker = format!("{MARK}{name}");
        if is_seen
            || variable(load, &marker).await?.as_deref() != Some(mark)
            || !is_ours(load, name, Some(mark)).await?
            || ask(load, &shared("_supplied_by_operator"), json!([name])).await?
        {
            continue;
        }
        note_old_values(load, &old, name).await?;
        set_variable(load, name, None).await?;
        set_variable(load, &marker, None).await?;
    }
    Ok(())
}

/// Gives all changed variables their old values.
async fn restore(load: &Live<'_>) -> Done<()> {
    let old: Dictionary = load.field("prior").await?;
    for (name, values) in old.0 {
        let name = name.as_str().unwrap_or_default();
        let values: Option<Tuple<(Option<String>, Option<String>)>> =
            serde_json::from_value(values).ok();
        let Some(Tuple {
            items: (value, mark),
        }) = values
        else {
            continue;
        };
        set_variable(load, name, value.as_deref()).await?;
        set_variable(load, &format!("{MARK}{name}"), mark.as_deref()).await?;
    }
    for undo in things(load, json!(load.child("undo").await?)).await? {
        undo.call::<Value>("", json!([])).await?;
    }
    Ok(())
}

/// Copies the settings of a table to variables, and returns them for the adapter. Each row has the setting, the
/// variable and the kind of the value.
async fn copy_settings(call: &Call) -> Done<Value> {
    let near = Live::argument(call, "cfg");
    let settings: Dictionary = near.field("").await?;
    let set = make(&near, &shared("yaml_env_setter"), json!([])).await?;
    let mut found = Dictionary::default();
    for row in things(&near, json!(Object::argument("spec"))).await? {
        let key: String = row.value(0).await?;
        let kind: String = row.value(2).await?;
        let value = settings.named(&key);
        let is_there = match kind.as_str() {
            "lower" | "json" => value.is_some(),
            "str" => value.is_some_and(|value| !value.is_null() && value != ""),
            "csv" => value.is_some_and(|value| !value.is_null()),
            _ => return Err(HermesError::new("builtins:KeyError", kind)),
        };
        let Some(value) = value.filter(|_| is_there) else {
            continue;
        };
        found.set(key.into(), value.clone());
        let for_variable = match kind.as_str() {
            "lower" => text(&near, value).await?.to_lowercase().into(),
            "str" => text(&near, value).await?.into(),
            "json" => match json_dumps(value) {
                Ok(text) if !text.contains("\"$") => text.into(),
                _ => ask(&near, "json:dumps", json!([value])).await?,
            },
            _ => value.clone(),
        };
        if let Some(set) = &set {
            let args = json!([row.value::<Value>(1).await?, for_variable]);
            set.call::<Value>("", args).await?;
        }
    }
    Ok(if found.0.is_empty() {
        Value::Null
    } else {
        found.into()
    })
}

/// Makes the settings of an adapter from variables. Each row has the variable, the setting and maybe a function for the
/// value.
async fn from_variables(call: &Call) -> Done<Value> {
    let near = Live::argument(call, "spec");
    let read = async |name: &str| {
        let value: Value = ask(&near, &shared("get_scoped_secret"), json!([name, ""])).await?;
        let value = if is_true(&value) {
            text(&near, &value).await?
        } else {
            String::new()
        };
        Ok::<_, HermesError>(strip(&value).to_owned())
    };
    let mut found = Dictionary::default();
    for row in things(&near, json!(near)).await? {
        let raw = read(&row.value::<String>(0).await?).await?;
        if raw.is_empty() {
            continue;
        }
        let value = match row.item(2).await? {
            Some(change) => match change.call("", json!([raw])).await {
                Err(error) if is_value_error(&near, &error).await? => continue,
                value => value?,
            },
            None => raw.into(),
        };
        found.set(row.value(1).await?, value);
    }
    let home: Option<String> = call.get("home_env").unwrap_or_default();
    if let Some(home) = home.filter(|home| !home.is_empty()) {
        let mut chat = read(&home).await?;
        if chat.is_empty() {
            chat = call.get("home_default").unwrap_or_default();
        }
        if !chat.is_empty() {
            let args = json!([format!("{home}_NAME"), "Home"]);
            let name: Value = ask(&near, &shared("get_scoped_secret"), args).await?;
            found.set(
                "home_channel".into(),
                json!({"chat_id": chat, "name": name}),
            );
        }
    }
    Ok(found.into())
}

/// Whether `except ValueError` catches the error. Other classes can come from this one, such as a wrong JSON text.
pub(super) async fn is_value_error(near: &Live<'_>, error: &HermesError) -> Done<bool> {
    is_a(near, error, &["builtins:ValueError"]).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_gets_no_marks_and_no_copied_values() {
        let env = json!({
            "TELEGRAM_ALLOWED_USERS": "1,2",
            "HERMES_BRIDGED_TELEGRAM_ALLOWED_USERS": checksum("1,2"),
            "SLACK_ALLOWED_USERS": "of the owner",
            "HERMES_BRIDGED_SLACK_ALLOWED_USERS": checksum("old"),
            "PATH": "/bin",
        });
        let env = without_marks(Dictionary::of(&env).unwrap());
        let left = json!({"SLACK_ALLOWED_USERS": "of the owner", "PATH": "/bin"});
        assert_eq!(Value::from(env), left);
    }
}
