//! The lists of allowed people in the settings, such as `TELEGRAM_ALLOWED_USERS`. It is a part of `gateway/pairing.py`
//! of Hermes.
//!
//! If the owner has such a list, an accepted person goes into it, and a removed person goes out of it. A chat app
//! without a list stays without one, because an empty list and no list mean different things.

use serde_json::{Value, json};

use super::{
    people::{People, platform_of, split},
    whatsapp,
};
use crate::gateway::{
    python::strip,
    rules::{
        Answer, Call, HermesError, Rule,
        values::{AnyText, Object, members, to_text},
    },
};

pub(super) const ADD: &str = ":_sync_allowlist_add";
pub(super) const REMOVE: &str = ":_sync_allowlist_remove";

const PLUGINS: &str = "hermes_cli.plugins:discover_plugins";
const PLATFORMS: &str = "gateway.platform_registry:platform_registry";
const PLATFORM_FIELD: &str = "gateway.platform_env:authz_field";
const READ: &str = "gateway.platforms._shared:get_scoped_secret";
const SAVE: &str = "hermes_cli.config:save_env_value";
const FORGET: &str = "hermes_cli.config:remove_env_value";
/// The gateway is a big module, and `hermes pairing` works without it. So only the last step loads it.
const IMPORT: &str = "importlib:import_module";

const LISTS: &[&str] = &[
    whatsapp::FOLDERS,
    whatsapp::HOME,
    whatsapp::LAUNCH_HOME,
    PLUGINS,
    PLATFORMS,
    PLATFORM_FIELD,
    READ,
    SAVE,
    FORGET,
    IMPORT,
];

pub(super) const RULES: &[Rule] = &[
    Rule::flow(
        "gateway.pairing:_allowlist_env_for_platform",
        &[PLUGINS, PLATFORMS, PLATFORM_FIELD],
        |call| {
            Box::pin(async move {
                let AnyText(platform) = call.get("platform")?;
                Some(name_of_list(&call, &platform).await.into())
            })
        },
    ),
    Rule::flow("gateway.pairing:_read_allowlist_env", &[READ], |call| {
        Box::pin(async move {
            let name: String = call.get("env_var")?;
            Some(Answer::result(read(&call, &name).await))
        })
    }),
    Rule::flow("gateway.pairing:_sync_allowlist_add", LISTS, |call| {
        Box::pin(async move {
            let AnyText(platform) = call.get("platform")?;
            let id = to_text(&call.get("user_id")?)?;
            Some(Answer::result(add(&call, &platform, &id).await))
        })
    }),
    Rule::flow("gateway.pairing:_sync_allowlist_remove", LISTS, |call| {
        Box::pin(async move {
            let AnyText(platform) = call.get("platform")?;
            let id = to_text(&call.get("user_id")?)?;
            let people = People::of(&call, &platform)?;
            Some(Answer::result(remove(&call, &people, &platform, &id).await))
        })
    }),
];

/// The setting with the list of a chat app. An app of a plugin can have one too, so the plugins must be there.
async fn name_of_list(call: &Call, platform: &str) -> Option<String> {
    let platform = strip(&platform.to_lowercase()).to_owned();
    // `hermes pairing` can work without the plugins.
    call.function::<Value>(PLUGINS, json!([])).await.ok();
    let platforms = Object::need(PLATFORMS);
    let entry = call.python::<Value>(&platforms, "get", json!([platform]), json!({}));
    let args = json!([platform, "allowed_users_env", entry.await.ok()?]);
    let name: Option<String> = call.function(PLATFORM_FIELD, args).await.ok()?;
    name.filter(|name| !name.is_empty())
}

/// The list belongs to the active profile. The reader of Hermes knows it, and its error must stop the work: the list of
/// another profile must not count.
async fn read(call: &Call, name: &str) -> Result<String, HermesError> {
    let list: Option<String> = call.function(READ, json!([name, ""])).await?;
    Ok(strip(&list.unwrap_or_default()).to_owned())
}

struct List {
    name: String,
    ids: Vec<String>,
}

/// `None` is a chat app without a list.
/// It is `gateway.pairing:_configured_allowlist` of Hermes.
async fn list_of(call: &Call, platform: &str) -> Result<Option<List>, HermesError> {
    let Some(name) = name_of_list(call, platform).await else {
        return Ok(None);
    };
    let list = read(call, &name).await?;
    let ids = split(&list).map(str::to_owned).collect();
    Ok((!list.is_empty()).then_some(List { name, ids }))
}

/// It is `gateway.pairing:_write_allowlist_env` of Hermes.
async fn write(call: &Call, List { name, ids }: List) {
    let written = if ids.is_empty() {
        call.function::<Value>(FORGET, json!([name])).await
    } else {
        call.function(SAVE, json!([name, ids.join(",")])).await
    };
    // The file of the accepted people counts too, so the person has the right also without this list.
    written.ok();
}

async fn add(call: &Call, platform: &str, id: &str) -> Result<(), HermesError> {
    let Some(mut list) = list_of(call, platform).await? else {
        return Ok(());
    };
    if !list.ids.iter().any(|other| other == "*" || other == id) {
        list.ids.push(id.to_owned());
        write(call, list).await;
    }
    Ok(())
}

/// The owner can write the id in another way than the list has it, for example the phone number of a `WhatsApp` person.
async fn remove(call: &Call, people: &People, platform: &str, id: &str) -> Result<(), HermesError> {
    let Some(mut list) = list_of(call, platform).await? else {
        return Ok(());
    };
    let count = list.ids.len();
    list.ids.retain(|other| stays(people, other, id));
    if list.ids.len() == count {
        return Ok(());
    }
    write(call, list).await;
    let platform = strip(platform).to_lowercase();
    if platform.is_empty() || strip(id).is_empty() {
        return Ok(());
    }
    for adapter in live_adapters(call).await.unwrap_or_default() {
        if platform_of(call, &adapter).await? == platform {
            forget(call, &adapter, people, id).await?;
        }
    }
    Ok(())
}

/// `*` means everybody, and it stays.
fn stays(people: &People, entry: &str, id: &str) -> bool {
    strip(entry) == "*" || !people.are_same(entry, id)
}

/// The adapters of the gateway in this program, those of the other profiles too. An error means that there is none.
/// It is `gateway.pairing:_iter_live_gateway_adapters` of Hermes.
async fn live_adapters(call: &Call) -> Result<Vec<Object>, HermesError> {
    let module: Object = call.function(IMPORT, json!(["gateway.run"])).await?;
    let runner: Option<Object> = call
        .python(&module, "_gateway_runner_ref", json!([]), json!({}))
        .await?;
    let Some(runner) = runner else {
        return Ok(Vec::new());
    };
    let own: Option<Value> = call.field(&runner, "adapters").await?;
    let others: Option<Value> = call.field(&runner, "_profile_adapters").await?;
    let others = others.iter().flat_map(values);
    let adapters = own.iter().chain(others).flat_map(values);
    Ok(adapters
        .filter_map(|adapter| serde_json::from_value(adapter.clone()).ok())
        .collect())
}

/// The values of a dictionary.
fn values(dictionary: &Value) -> Vec<&Value> {
    match dictionary {
        Value::Object(content) => match content.get("$map") {
            Some(Value::Array(rows)) => rows.iter().filter_map(|row| row.get(1)).collect(),
            _ => content.values().collect(),
        },
        _ => Vec::new(),
    }
}

/// An adapter has its own copies of the list. Without this step, the person has the right until the next start.
/// It is `gateway.pairing:_sync_live_adapter_allowlist_remove` of Hermes.
async fn forget(
    call: &Call,
    adapter: &Object,
    people: &People,
    id: &str,
) -> Result<(), HermesError> {
    for name in ["_allow_from", "_allowed_user_ids"] {
        let Some(list) = call.field::<Value>(adapter, name).await? else {
            continue;
        };
        let Some(rest) = without(&list, people, id) else {
            continue;
        };
        let is_set = list.get("$set").is_some() && list["frozen"] == false;
        let (method, args) = if is_set {
            // Other objects have this same set, so it must stay the same object.
            (format!("{name}.intersection_update"), json!([rest]))
        } else {
            ("__setattr__".to_owned(), json!([name, rest]))
        };
        let changed = call.python::<Value>(adapter, &method, args, json!({}));
        changed.await.ok();
    }
    let extra: Option<Value> = call.field(adapter, "config.extra").await?;
    for name in ["allow_from", "allowed_users"] {
        let list = extra.as_ref().and_then(|extra| extra.get(name));
        if let Some(rest) = list.and_then(|list| without(list, people, id)) {
            let args = json!([name, rest]);
            let changed =
                call.python::<Value>(adapter, "config.extra.__setitem__", args, json!({}));
            changed.await.ok();
        }
    }
    Ok(())
}

/// The list, the set or the text without this person. `None` is something else, and it stays as it is.
/// It is `gateway.pairing:_purge_allowlist_entries` of Hermes.
fn without(list: &Value, people: &People, id: &str) -> Option<Value> {
    if let Value::String(text) = list {
        let kept: Vec<_> = split(text)
            .filter(|other| stays(people, other, id))
            .collect();
        return Some(kept.join(",").into());
    }
    let kept = members(list)?.iter().filter(|other| {
        // An object is no id of a person.
        to_text(other).is_none_or(|other| stays(people, &other, id))
    });
    let kept: Vec<_> = kept.cloned().collect();
    Some(if list.get("$set").is_some() {
        json!({"$set": kept})
    } else {
        kept.into()
    })
}
