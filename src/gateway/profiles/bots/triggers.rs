//! When the gateway looks at the bots of a profile: at its start, again and again, and when somebody says that there is a
//! change.

use serde_json::{Value, json};

use super::{apps_in, gateway, name_of, own};
use crate::gateway::{
    profiles::{
        http::{ask, later, made, part_of},
        served::{SIGNATURE, TO_THREAD, dict_in, dict_or_new, first_profile, is_set, quiet},
    },
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Truth},
    },
};

const RECONCILE: &str = "reconcile_profile_platforms";
const NOTED: &str = "_primary_platform_signature";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(gateway!("_unreadable_platform_configs"), &[], |call| {
        Box::pin(async move {
            let dict = dict_in(&own(&call), "_unreadable_signatures").await;
            Some(Answer::result(dict.map(|dict| json!(dict))))
        })
    }),
    Rule::flow(gateway!("_note_unreadable_platform_config"), &[], |call| {
        Box::pin(async move { Some(Answer::result(note_unreadable(&call).await)) })
    }),
    Rule::flow(gateway!("_note_boot_platform_signature"), &[], |call| {
        Box::pin(async move { Some(Answer::result(note_start(&call).await)) })
    })
    .in_step(),
    Rule::flow(gateway!("_primary_config_is_file_backed"), &[], |call| {
        Box::pin(async move { Some(Answer::result(has_files(&own(&call)).await)) })
    }),
    Rule::flow(gateway!("_start_primary_platform_watch"), &[], |call| {
        Box::pin(async move { Some(Answer::result(begin(&call).await)) })
    })
    .in_step(),
    Rule::flow(
        gateway!("_plugin_platform_unknown_to_boot_config"),
        &[],
        |call| Box::pin(async move { Some(Answer::result(has_new_plugin(&call).await)) }),
    ),
    Rule::flow(
        gateway!("_reconcile_primary_platforms_if_changed"),
        &[],
        |call| Box::pin(async move { Some(Answer::result(check(&call).await)) }),
    )
    .in_step(),
    Rule::flow(gateway!("_schedule_platform_reconcile"), &[], |call| {
        Box::pin(async move { Some(Answer::result(schedule(&call).await)) })
    }),
];

/// The log gets one line for each change that cannot be read, not one for each check.
async fn note_unreadable(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let profile: String = call.get("profile").unwrap_or_default();
    let known = own.part("_unreadable_platform_configs").await?;
    let state: Value = call.get("signature").unwrap_or_default();
    if known.call::<Value>("get", [&profile]).await? != state {
        let error: String = ask(call, "builtins:str", json!([Object::argument("error")])).await?;
        tracing::warn!(
            "Platform reconcile: profile '{profile}' config.yaml cannot be read; keeping its current platforms until \
             it is fixed: {error}"
        );
    }
    known
        .call(
            "__setitem__",
            json!([profile, Object::argument("signature")]),
        )
        .await
}

/// Keeps the state of the files that the start of the gateway read. A change during a slow start is a change too.
async fn note_start(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let home: Value = own.call("_primary_platform_home", ()).await?;
    let note = async {
        let key = async |home: Value| {
            ask::<Value>(call, "hermes_constants:hermes_home_key", json!([home])).await
        };
        let known = own.child("_boot_platform_baseline").await?;
        let is_its = match &known {
            Some(known) => key(part_of(known, "home")).await? == key(home.clone()).await?,
            None => false,
        };
        let known = if let Some(known) = known.filter(|_| is_its) {
            known
        } else {
            let read = Object::name("gateway.run_platform_reconcile:boot_platform_baseline");
            Live::name(call, TO_THREAD)
                .part_of("", json!([read, home]))
                .await?
        };
        for (field, part) in [
            ("_primary_credential_print", "credential_print"),
            ("_primary_dotenv", "dotenv"),
            (NOTED, "signature"),
        ] {
            own.set(field, part_of(&known, part)).await?;
        }
        Ok(Value::Null)
    };
    quiet(note, |error| {
        let kind = error.class_name();
        tracing::debug!("primary platform baseline failed: {kind}");
    })
    .await
}

/// Whether the settings came from the files of the home. A person can give the gateway another file, and then a change in
/// the home is not for these bots.
pub(super) async fn has_files(own: &Live<'_>) -> Result<bool, HermesError> {
    let Some(config) = own.child("config").await? else {
        return Ok(true);
    };
    let has_files = config.known_field::<Truth>("loaded_from_home").await?;
    Ok(has_files.is_none_or(|Truth(has_files)| has_files))
}

/// Takes over at once what changed since the start read the settings, and the app of a plugin that came after that.
async fn begin(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let Truth(has_files) = own.call("_primary_config_is_file_backed", ()).await?;
    if !has_files {
        return Ok(Value::Null);
    }
    let Truth(has_new) = own
        .call("_plugin_platform_unknown_to_boot_config", ())
        .await?;
    if own.child(NOTED).await?.is_none() {
        own.call::<Value>("_note_boot_platform_signature", ())
            .await?;
        if !has_new {
            return Ok(Value::Null);
        }
    }
    let work = async {
        if has_new {
            let why = json!({"reason": "plugin-loaded-during-start"});
            own.call_named::<Value>(RECONCILE, [Value::Null], why).await
        } else {
            let why = json!({"reason": "startup"});
            own.call_named("_reconcile_primary_platforms_if_changed", (), why)
                .await
        }
    };
    quiet(work, |error| {
        let kind = error.class_name();
        tracing::warn!("startup platform reconcile failed: {kind}");
    })
    .await?;
    Ok(Value::Null)
}

/// Whether a plugin that a person installed has an app that the settings do not know. The start leaves out an app whose
/// plugin is not there yet.
async fn has_new_plugin(call: &Call) -> Result<bool, HermesError> {
    let platform = Live::name(call, "gateway.config:Platform");
    let known = platform.part_of("_bundled_plugin_platforms", ()).await?;
    let known: Vec<String> = ask(call, "builtins:list", json!([known.item(0).await?])).await?;
    let own = own(call);
    let apps = match own.child("config").await? {
        Some(config) => apps_in(&config, "platforms").await?,
        None => Vec::new(),
    };
    let name = made("operator:attrgetter", json!(["name"]));
    let entries = Object::name("gateway.platform_registry:platform_registry");
    let entries = later(entries, "plugin_entries", json!([]), json!({}));
    let names = made("builtins:map", json!([name, entries]));
    let names: Vec<String> = ask(call, "builtins:list", json!([names])).await?;
    let is_known =
        |name: &String| known.contains(name) || apps.iter().any(|app| name_of(app) == *name);
    Ok(!names.iter().all(is_known))
}

/// Looks for a change of the settings of the first profile.
async fn check(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let Truth(has_files) = own.call("_primary_config_is_file_backed", ()).await?;
    if !has_files {
        return Ok(Value::Null);
    }
    let home: Value = own.call("_primary_platform_home", ()).await?;
    let read = json!([Object::name(SIGNATURE), home]);
    let state: Value = ask(call, TO_THREAD, read).await?;
    let first = first_profile(&own).await?;
    let unreadable = dict_or_new(&own, "_unreadable_platform_configs").await?;
    let unreadable: Value = unreadable.call("get", [first]).await?;
    let seen: Value = own.field(NOTED).await?;
    if state != seen && state != unreadable {
        let why = json!({"reason": Object::argument("reason")});
        own.call_named::<Value>(RECONCILE, [Value::Null], why)
            .await?;
    }
    Ok(Value::Null)
}

/// A plugin has a new app, or an old connection ended: the event loop looks at the bots as soon as it can.
async fn schedule(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    if !is_set(&own, "_running").await? {
        return Ok(Value::Null);
    }
    let why = json!({"reason": Object::argument("reason")});
    let work = later(
        &own,
        RECONCILE,
        json!([Object::argument("profile_name")]),
        why,
    );
    let task = Live::name(call, "asyncio:ensure_future");
    let task = task.later("", [work]).await?;
    let task = own.later("_retain_background_task", [task]).await?;
    Ok(json!(task))
}
