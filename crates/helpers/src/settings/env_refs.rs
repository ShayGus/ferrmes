//! `${NAME}` in the settings: the value of a variable. It is `hermes_cli.config_env_refs`, and the part of
//! `hermes_cli.config` that puts the values in.

use std::{collections::BTreeMap, sync::LazyLock};

use regex::{Captures, Regex};
use serde_json::{Map, Value, json};

use super::Dictionary;
use crate::{
    helpers::{env::var, scope::current},
    python::{pattern, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
    },
    secrets::{
        env_files::is_global,
        scope::{get, is_multiplex, is_other_home, of_other_home},
    },
    step::Step,
};

macro_rules! refs {
    ($name:literal) => {
        concat!("hermes_cli.config_env_refs:", $name)
    };
}

const STAGED: &str = refs!("_STAGED_ENVIRON");
const MEMO: &str = "agent.secret_scope:_OVERRIDE_SCOPE_MEMO";

pub(super) const RULES: &[Rule] =
    &[
        plain!(refs!("process_env_key"), &[], |call, name: String| name),
        flow!(refs!("refs_read_from"), |call| async {
            let staged = Live::name(call, STAGED);
            let token = staged.part_of("set", [Live::argument(call, "env")]).await?;
            let given = call.give::<Value>(Value::Null).await;
            staged.call::<Value>("reset", [token]).await?;
            given.map(drop)
        }),
        flow!(refs!("_env_ref_lookup"), |call, name: String| async move {
            lookup(&Live::name(call, STAGED), &name).await
        })
        .alone(),
        flow!(refs!("env_snapshot_current"), |call,
                                              snapshot: Map<
            String,
            Value,
        >| async move {
            is_current(&Live::name(call, STAGED), &snapshot).await
        })
        .alone(),
        flow!(
            refs!("one_override_scope_per_read.<locals>.wrapper"),
            |call| async {
                let read = Live::argument(call, "read");
                let named = crate::step::named(&Live::argument(call, "kwargs")).await?;
                let args: Value = Live::argument(call, "args").field("").await?;
                let args = args.get("$tuple").cloned().unwrap_or(args);
                in_one_scope(&read, read.make_named("", args, named)).await
            }
        ),
        flow!("agent.secret_scope:override_scope_read", |call| async {
            let near = Live::name(call, MEMO);
            in_one_scope(&near, call.give::<Value>(Value::Null))
                .await
                .map(drop)
        }),
        flow!(
            "hermes_cli.config:_env_ref_var_name",
            |call, r#ref: String| async move {
                Ok::<_, HermesError>(name_in(&r#ref).map(str::to_owned))
            }
        )
        .alone(),
        plain!(
            "hermes_cli.config:_is_non_env_secret_ref",
            &[],
            |call, r#ref: String| { is_other_source(&r#ref) }
        ),
        flow!(
            "hermes_cli.config:_expand_env_vars",
            |call, obj: Value| async move { expand(&Live::name(call, STAGED), obj).await }
        )
        .alone(),
        flow!(
            "hermes_cli.config:_env_ref_snapshot",
            |call, obj: Value| async move {
                let near = Live::name(call, STAGED);
                let mut all = Map::new();
                snapshot(&near, &obj, &mut all).await?;
                match Live::optional(call, "snapshot") {
                    Some(given) => {
                        given.call::<Value>("update", [all]).await?;
                        Ok(json!(given))
                    }
                    None => Ok::<_, HermesError>(json!(all)),
                }
            }
        ),
    ];

/// The secrets of another home stay in the memory for one read.
pub(crate) async fn in_one_scope<T>(
    near: &Live<'_>,
    work: impl Future<Output = Step<T>>,
) -> Step<T> {
    let memo = near.other(MEMO);
    if memo.make("get", ()).await?.is_some() {
        return work.await;
    }
    let token = memo.part_of("set", [json!({})]).await?;
    let done = work.await;
    memo.call::<Value>("reset", [token]).await?;
    done
}

/// The value of a variable for the current task.
async fn lookup(near: &Live<'_>, name: &str) -> Step<Option<Value>> {
    if current(near).await?.child("secrets").await?.is_some() {
        return get(near, name).await;
    }
    if is_multiplex(near).await? && !is_global(name) && is_other_home(near).await? {
        return of_other_home(near, name).await;
    }
    match near.other(STAGED).make("get", ()).await? {
        Some(staged) => staged.call("get", [name]).await,
        None => Ok(var(near, name).await?.map(Value::from)),
    }
}

/// Whether the variables have the same values as at the time of a read.
pub(super) async fn is_current(near: &Live<'_>, snapshot: &Map<String, Value>) -> Step<bool> {
    for (name, known) in snapshot {
        if lookup(near, name).await?.unwrap_or_default() != *known {
            return Ok(false);
        }
    }
    Ok(true)
}

static REF: LazyLock<Regex> = LazyLock::new(|| pattern(r"\$\{([^}]+)\}"));
static SOURCE: LazyLock<Regex> = LazyLock::new(|| pattern(r"\A[a-z][a-z0-9_-]*:"));

fn is_other_source(name: &str) -> bool {
    SOURCE.is_match(name)
}

/// The name of the variable. `None` when another store of secrets has the value.
fn name_in(text: &str) -> Option<&str> {
    let text = strip(text);
    if let Some(name) = text.strip_prefix("env:") {
        return Some(strip(name)).filter(|name| !name.is_empty());
    }
    (!is_other_source(text)).then_some(text)
}

fn each_text(value: &Value, work: &mut impl FnMut(&str)) {
    match value {
        Value::String(text) => work(text),
        Value::Array(items) => items.iter().for_each(|item| each_text(item, work)),
        Value::Object(_) => {
            let rows = Dictionary::or_empty(Some(value)).0;
            rows.iter().for_each(|(_, value)| each_text(value, work));
        }
        _ => {}
    }
}

/// Adds the value that each variable of these settings has now.
pub(super) async fn snapshot(
    near: &Live<'_>,
    value: &Value,
    all: &mut Map<String, Value>,
) -> Step<()> {
    let mut names = Vec::new();
    each_text(value, &mut |text| {
        let found = REF
            .captures_iter(text)
            .filter_map(|found| name_in(&found[1]).map(str::to_owned));
        names.extend(found);
    });
    for name in names {
        if !all.contains_key(&name) {
            let known = lookup(near, &name).await?.unwrap_or_default();
            all.insert(name, known);
        }
    }
    Ok(())
}

fn replace(value: Value, known: &BTreeMap<String, String>) -> Value {
    match value {
        Value::String(text) if text.contains("${") => {
            let new = |found: &Captures<'_>| {
                known
                    .get(&found[0])
                    .cloned()
                    .unwrap_or_else(|| found[0].to_owned())
            };
            REF.replace_all(&text, new).into_owned().into()
        }
        Value::Array(items) => items.into_iter().map(|item| replace(item, known)).collect(),
        Value::Object(_) => match Dictionary::of(&value) {
            Some(rows) => {
                let rows = rows
                    .0
                    .into_iter()
                    .map(|(key, value)| (key, replace(value, known)));
                json!(Dictionary(rows.collect()))
            }
            None => value,
        },
        other => other,
    }
}

/// Puts the values of the variables into the settings. A name without a value stays as it is.
pub(super) async fn expand(near: &Live<'_>, value: Value) -> Step<Value> {
    let mut refs = Vec::new();
    each_text(&value, &mut |text| {
        refs.extend(
            REF.captures_iter(text)
                .map(|found| (found[0].to_owned(), strip(&found[1]).to_owned())),
        );
    });
    if refs.is_empty() {
        return Ok(value);
    }
    let mut known = BTreeMap::new();
    for (raw, inner) in refs {
        if known.contains_key(&raw) {
            continue;
        }
        let logger = near.other("hermes_cli.config:logger");
        let is_variable = inner.starts_with("env:");
        match name_in(&inner) {
            None if !is_variable && is_other_source(&inner) => {
                let source = inner.split(':').next().unwrap_or_default();
                let text = "Config ref %r uses source %r which is not resolvable in config.yaml — external secret sources inject env vars at startup, so reference the variable as ${env:NAME} instead";
                logger.call::<()>("warning", (text, &raw, source)).await?;
            }
            None => {}
            Some(name) => match lookup(near, name).await? {
                Some(Value::String(found)) => drop(known.insert(raw, found)),
                _ if is_variable => {
                    let text = "Config ref %r: %s is not set (check ~/.hermes/.env); keeping the literal placeholder";
                    logger.call::<()>("warning", (text, &raw, name)).await?;
                }
                _ => {}
            },
        }
    }
    Ok(replace(value, &known))
}
