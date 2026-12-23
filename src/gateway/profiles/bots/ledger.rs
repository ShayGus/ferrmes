//! The answers about the bots of a profile. Each change is in exactly one answer, the first one after it.

use serde_json::{Map, Value, json};

use super::{UNREADABLE, module, name_of, names_of};
use crate::gateway::{
    profiles::http::{ask, text_of},
    python::str_of,
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, members},
    },
};

/// The parts of an answer that grow until somebody gets them.
pub(super) const LISTS: [&str; 4] = ["started", "restarted", "stopped", "installed"];

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(module!("PlatformChangeLedger.record"), &[], |call| {
        Box::pin(async move {
            let own = Live::argument(&call, "self");
            Some(Answer::result(own.hold("_lock", record(&call, &own)).await))
        })
    }),
    Rule::flow(module!("PlatformChangeLedger.drain"), &[], |call| {
        Box::pin(async move {
            let own = Live::argument(&call, "self");
            let latest = own.hold("_lock", drain(&own)).await;
            Some(Answer::result(latest))
        })
    }),
    Rule::flow(module!("PlatformChangeLedger.forget"), &[], |call| {
        Box::pin(async move {
            let own = Live::argument(&call, "self");
            let forget = async {
                for field in ["_lists.pop", "_latest.pop"] {
                    let args = json!([Object::argument("profile"), null]);
                    own.call::<Value>(field, args).await?;
                }
                Ok(Value::Null)
            };
            Some(Answer::result(own.hold("_lock", forget).await))
        })
    }),
    Rule::plain(module!("_receipt"), &[], |call| {
        let apps = |name: &str| members(&call.need::<Value>(name)?).cloned();
        let [started, restarted, stopped] =
            [apps("started")?, apps("restarted")?, apps("stopped")?];
        let answer = receipt(
            &call.need::<Value>("profile")?,
            [&started, &restarted, &stopped],
            call.need("states")?,
            call.need("reasons")?,
            json!(apps("installed")?),
        );
        Some(answer.into())
    }),
    Rule::plain(module!("_unserved_receipt"), &[], |call| {
        let stopped: Value = call.need("stopped")?;
        Some(unserved(&call.need("profile")?, members(&stopped)?).into())
    }),
    Rule::flow(module!("_unreadable_receipt"), &[], |call| {
        Box::pin(async move {
            let error: Value = call.need("error")?;
            let installed: Value = call.need("installed")?;
            // The caller has the error, or its text.
            let text = match serde_json::from_value::<HermesError>(error.clone()) {
                Ok(error) => text_of(&call, &error).await,
                Err(_) => str_of(&error),
            };
            let installed = json!(members(&installed)?);
            let answer = unreadable(
                &call.need("profile")?,
                &text,
                &call.need("states")?,
                &installed,
            );
            Some(answer.into())
        })
    }),
    Rule::flow(module!("load_platform_config_strict"), &[], |call| {
        Box::pin(async move { Some(Answer::result(load(&call).await)) })
    }),
];

/// What one profile got.
pub(super) fn receipt(
    profile: &Value,
    [started, restarted, stopped]: [&[Value]; 3],
    states: Value,
    reasons: Value,
    installed: Value,
) -> Value {
    let is_changed = !(started.is_empty() && restarted.is_empty() && stopped.is_empty());
    let mut answer = json!({
        "applied": true,
        "profile": profile,
        "changed": is_changed,
        "started": names_of(started),
        "restarted": names_of(restarted),
        "stopped": names_of(stopped),
    });
    for (name, value) in [
        ("platforms", states),
        ("reasons", reasons),
        ("installed", installed),
    ] {
        answer[name] = value;
    }
    answer
}

/// The profile does not run here any more.
pub(super) fn unserved(profile: &String, stopped: &[Value]) -> Value {
    let mut names: Vec<_> = stopped.iter().map(name_of).collect();
    names.sort_unstable();
    json!({
        "applied": false,
        "profile": profile,
        "changed": !names.is_empty(),
        "started": [],
        "restarted": [],
        "stopped": names,
        "platforms": {},
        "reasons": {},
        "installed": [],
        "reason": "not_served",
        "error": format!(
            "profile '{profile}' is no longer served by this gateway (parked or removed); see its log"
        ),
    })
}

/// The settings of the profile cannot be read, so all its bots go on as before.
pub(super) fn unreadable(
    profile: &String,
    error: &str,
    states: &Value,
    installed: &Value,
) -> Value {
    json!({
        "applied": false,
        "profile": profile,
        "changed": false,
        "started": [],
        "restarted": [],
        "stopped": [],
        "platforms": states,
        "reasons": {},
        "installed": installed,
        "reason": "config_unreadable",
        "error": format!(
            "config.yaml cannot be read; the running gateway kept its current platforms ({error})"
        ),
    })
}

/// Adds the changes to the ones that nobody got yet. The states of the bots are always the newest ones.
async fn record(call: &Call, own: &Live<'_>) -> Result<Value, HermesError> {
    let receipt: Map<String, Value> = call.get("receipt").unwrap_or_default();
    let Some(profile) = receipt.get("profile").filter(|profile| !profile.is_null()) else {
        return Ok(Value::Null);
    };
    let is_list = |name: &String| LISTS.contains(&name.as_str());
    let (changes, state): (Map<_, _>, Map<_, _>) = receipt
        .clone()
        .into_iter()
        .partition(|(name, _)| is_list(name));
    own.call::<Value>("_latest.__setitem__", json!([profile, state]))
        .await?;
    let has = |list: &Value| list.as_array().is_some_and(|names| !names.is_empty());
    if !changes.values().any(has) {
        return Ok(Value::Null);
    }
    let known: Option<Map<String, Value>> = own.call("_lists.get", [profile]).await?;
    let known = known.unwrap_or_default();
    let mut lists = Map::new();
    for list in LISTS {
        let names = |all: &Map<String, Value>| {
            all.get(list)
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
        };
        let mut all = names(&known);
        for name in names(&changes) {
            if !all.contains(&name) {
                all.push(name);
            }
        }
        lists.insert(list.to_owned(), json!(all));
    }
    own.call("_lists.__setitem__", json!([profile, lists]))
        .await
}

async fn drain(own: &Live<'_>) -> Result<Value, HermesError> {
    let profile = Object::argument("profile");
    let latest: Option<Value> = own.call("_latest.get", [&profile]).await?;
    let Some(mut latest) = latest else {
        return Ok(Value::Null);
    };
    let lists: Option<Value> = own.call("_lists.pop", json!([profile, null])).await?;
    let lists = lists.unwrap_or_else(|| json!({}));
    let list = |name: &str| lists.get(name).cloned().unwrap_or_else(|| json!([]));
    for name in LISTS {
        latest[name] = list(name);
    }
    let is_changed = LISTS[..3].iter().any(|name| latest[name] != json!([]));
    latest["changed"] = json!(is_changed);
    Ok(latest)
}

/// Reads the settings of all apps. The usual way takes the values of `.env` when `config.yaml` has an error, and then all
/// other apps look as if they were gone.
async fn load(call: &Call) -> Result<Value, HermesError> {
    let load = Live::name(call, "gateway.config:load_gateway_config");
    match load.make_named("", (), json!({"strict": true})).await {
        Err(error) if !error.is_cancel() => {
            let text = text_of(call, &error).await;
            let text: Vec<_> = text.split_whitespace().collect();
            let name = Object::name(error.class());
            let name: String = ask(call, "builtins:getattr", json!([name, "__name__"])).await?;
            let text = format!("{name}: {}", text.join(" "));
            Err(HermesError::new(UNREADABLE, text).because(&error))
        }
        settings => settings.map(|settings| json!(settings)),
    }
}
