//! The names of the chat apps: the ones of Hermes, the ones of its plugins, and old names. It is the class `Platform`
//! of Hermes (`gateway/config.py`). An app of a plugin gets its member of the class when somebody asks for it.

use std::{fs, io, path::Path};

use serde_json::{Map, Value, json};

use super::{
    adapters::text,
    ask::{Done, ask, make, must, set_name},
    dictionary::field,
};
use crate::gateway::{
    python::strip,
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{HermesPath, Set, Truth, Tuple, is_true, members},
    },
};

/// These apps have a web server of their own, so each one needs a port of the computer.
const WITH_PORT: [&str; 8] = [
    "webhook",
    "api_server",
    "msgraph_webhook",
    "bluebubbles",
    "sms",
    "whatsapp_cloud",
    "line",
    "teams",
];
const MEMBERS: &str = "gateway.config:Platform._value2member_map_";

/// A rule that asks Python.
macro_rules! flow {
    ($name:literal, |$call:ident| $body:expr) => {
        Rule::flow(concat!("gateway.config:", $name), &[], |$call| {
            Box::pin(async move { Some(Answer::result($body.await)) })
        })
    };
}

pub(super) const RULES: &[Rule] = &[
    flow!("_retired_platform_keys", |call| async {
        let known = Live::name(&call, "gateway.config:_retired_platform_keys_cache");
        if let Some(known) = known.child("").await? {
            return Ok(json!(known));
        }
        let read = "hermes_cli.left_core_migration:retired_platform_keys";
        let names = json!(make(&known, read, json!([])).await?);
        set_name(
            &known,
            "gateway.config:_retired_platform_keys_cache",
            &names,
        )
        .await?;
        Ok::<_, HermesError>(names)
    }),
    flow!("_bundled_platform_manifest_name", |call| async {
        let near = Live::argument(&call, "plugin_dir");
        let folder: HermesPath = near.field("").await?;
        Ok::<_, HermesError>(name_in_file(&near, &folder.path).await.unwrap_or_default())
    }),
    flow!("Platform._missing_", |call| find(&call)),
    flow!("Platform._bundled_plugin_platforms", |call| async {
        let [names, others] = ["names", "aliases"]
            .map(|part| format!("gateway.config:_Platform__bundled_plugin_{part}"));
        let known = Live::name(&call, &names);
        let mut parts = Vec::new();
        for name in [&names, &others] {
            parts.extend(known.other(name).child("").await?);
        }
        if parts.len() == 2 {
            return Ok(json!(Tuple { items: parts }));
        }
        let read = "gateway.config:Platform._scan_bundled_plugin_platforms";
        let found = must(make(&known, read, json!([])).await?)?;
        set_name(&known, &names, &json!(found.item(0).await?)).await?;
        set_name(&known, &others, &json!(found.item(1).await?)).await?;
        Ok::<_, HermesError>(json!(found))
    }),
    flow!("Platform._add_pseudo_member", |call| async {
        let value: String = call.get("value").unwrap_or_default();
        add(&Live::name(&call, MEMBERS), &value)
            .await
            .map(|app| json!(app))
    }),
    flow!("Platform._scan_bundled_plugin_platforms", |call| async {
        let near = Live::name(&call, "hermes_cli.plugins:get_bundled_plugins_dir");
        let (names, others) = scan(&near).await.unwrap_or_default();
        let is_frozen = false;
        let names = Set {
            items: names,
            is_frozen,
        };
        Ok::<_, HermesError>(json!(Tuple {
            items: (names, others)
        }))
    }),
    flow!("platform_value", |call| async {
        let near = Live::argument(&call, "key");
        let key: Value = call.get("key").unwrap_or_default();
        name_of(&near, &key).await
    }),
    flow!("_plugin_platform_trait", |call| async {
        ask_plugin(&call, Question::Function(Live::argument(&call, "read"))).await
    }),
    flow!("platform_binds_port", |call| async {
        let app: Value = call.get("platform_value").unwrap_or_default();
        if app.as_str().is_some_and(|app| WITH_PORT.contains(&app)) {
            return Ok(true.into());
        }
        ask_plugin(&call, Question::NeedsPort).await
    }),
];

/// What somebody wants to know about the plugin of an app.
enum Question<'a> {
    NeedsPort,
    Function(Live<'a>),
}

impl Question<'_> {
    async fn ask(&self, call: &Call, plugin: Option<Live<'_>>) -> Done<Value> {
        match self {
            Self::NeedsPort => needs_port(call, plugin).await.map(Value::from),
            Self::Function(read) => {
                let answer = read.make("", json!([plugin]), json!({})).await?;
                Ok(json!(answer))
            }
        }
    }
}

/// The name in the description of a plugin. It can be another one than the name of its folder.
async fn name_in_file(near: &Live<'_>, folder: &Path) -> Done<Option<String>> {
    let files = ["plugin.yaml", "plugin.yml"].map(|name| folder.join(name));
    let Some(file) = files.iter().find(|file| file.exists()) else {
        return Ok(None);
    };
    let content = fs::read_to_string(file).map_err(|error| HermesError::os(&error))?;
    let content = content.strip_prefix('\u{feff}').unwrap_or(&content);
    let content: Value = ask(near, "gateway.config:fast_safe_load", json!([content])).await?;
    // Python writes a name that is not there as the text `None`.
    let name = field(&content, "name").cloned().unwrap_or_default();
    let name = text(near, &name).await?;
    Ok(Some(strip(&name).to_lowercase()).filter(|name| !name.is_empty()))
}

/// The folders of the plugins with an app that come with Hermes, and their other names.
async fn scan(near: &Live<'_>) -> Done<(Vec<String>, Map<String, Value>)> {
    let HermesPath { path } = near.call("", json!([]), json!({})).await?;
    let folders = folders(&path.join("platforms")).map_err(|error| HermesError::os(&error))?;
    let name = |folder: &Path| {
        folder
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase()
    };
    let names: Vec<_> = folders.iter().map(|folder| name(folder)).collect();
    let mut others = Map::new();
    for folder in &folders {
        let other = name_in_file(near, folder).await.unwrap_or_default();
        if let Some(other) =
            other.filter(|other| !names.contains(other) && !others.contains_key(other))
        {
            others.insert(other, name(folder).into());
        }
    }
    Ok((names, others))
}

fn folders(home: &Path) -> io::Result<Vec<std::path::PathBuf>> {
    let mut folders = Vec::new();
    if home.is_dir() {
        for folder in fs::read_dir(home)? {
            let folder = folder?.path();
            let has = |name: &str| folder.join(name).exists();
            if folder.is_dir() && has("__init__.py") && (has("plugin.yaml") || has("plugin.yml")) {
                folders.push(folder);
            }
        }
    }
    Ok(folders)
}

/// The member of the class with this name, if there is one now.
async fn member<'a>(near: &Live<'a>, name: &str) -> Done<Option<Live<'a>>> {
    near.other(MEMBERS)
        .make("get", json!([name]), json!({}))
        .await
}

/// Makes a member for the app of a plugin.
async fn add<'a>(near: &Live<'a>, name: &str) -> Done<Live<'a>> {
    let class = near.other("gateway.config:Platform");
    let app = must(make(near, "builtins:object.__new__", json!([class])).await?)?;
    let long = name.to_uppercase().replace(['-', ' '], "_");
    app.set("_value_", name).await?;
    app.set("_name_", &long).await?;
    let put = async |all: &str, key: &str| {
        let all = class.other(&format!("gateway.config:Platform.{all}"));
        all.call::<Value>("__setitem__", json!([key, app]), json!({}))
            .await
    };
    put("_value2member_map_", name).await?;
    put("_member_map_", &long).await?;
    Ok(app)
}

/// The names of the plugins that come with Hermes, and the name of the folder for another name.
async fn known_plugins(near: &Live<'_>) -> Done<(Vec<Value>, Value)> {
    let known = "gateway.config:Platform._bundled_plugin_platforms";
    let Tuple {
        items: (names, others),
    } = ask::<Tuple<(Value, Value)>>(near, known, json!([])).await?;
    Ok((members(&names).cloned().unwrap_or_default(), others))
}

/// The name of today for the name of an app that Hermes had before.
async fn name_of_today(near: &Live<'_>, name: &str) -> Done<String> {
    let old: Value = ask(near, "gateway.config:_retired_platform_keys", json!([])).await?;
    Ok(field(&old, name)
        .and_then(Value::as_str)
        .unwrap_or(name)
        .to_owned())
}

/// Finds the app for a name that is not a member of the class. Only a plugin makes a new app.
async fn find(call: &Call) -> Done<Value> {
    let near = Live::name(call, MEMBERS);
    let name: Value = call.get("value").unwrap_or_default();
    let name = strip(name.as_str().unwrap_or_default()).to_lowercase();
    if name.is_empty() {
        return Ok(Value::Null);
    }
    if let Some(known) = member(&near, &name).await? {
        return Ok(json!(known));
    }
    let (names, others) = known_plugins(&near).await?;
    if names.contains(&name.as_str().into()) {
        return Ok(json!(add(&near, &name).await?));
    }
    if let Some(folder) = field(&others, &name).and_then(Value::as_str) {
        return Ok(json!(match member(&near, folder).await? {
            Some(known) => known,
            None => add(&near, folder).await?,
        }));
    }
    let name = name_of_today(&near, &name).await?;
    if let Some(known) = member(&near, &name).await? {
        return Ok(json!(known));
    }
    let is_there = "gateway.platform_registry:platform_registry.is_registered";
    let Truth(is_there) = ask(&near, is_there, json!([name]))
        .await
        .unwrap_or_default();
    Ok(if is_there {
        json!(add(&near, &name).await?)
    } else {
        Value::Null
    })
}

/// The name of the app for a key of the settings. It does not make a member. A key without a meaning has no name.
async fn name_of(near: &Live<'_>, key: &Value) -> Done<String> {
    let name = strip(key.as_str().unwrap_or_default()).to_lowercase();
    if name.is_empty() {
        return Ok(name);
    }
    if let Some(known) = member(near, &name).await? {
        return known.field("value").await;
    }
    let (names, others) = known_plugins(near).await?;
    if names.contains(&name.as_str().into()) {
        return Ok(name);
    }
    match field(&others, &name).and_then(Value::as_str) {
        Some(folder) => Ok(folder.to_owned()),
        None => name_of_today(near, &name).await,
    }
}

/// Asks what a plugin says about its app. Each profile has its own plugins. After an error the answer is the one for
/// an app without a plugin.
async fn ask_plugin(call: &Call, question: Question<'_>) -> Done<Value> {
    let near = Live::argument(call, "platform_value");
    let has_home = call
        .get::<Value>("home")
        .is_some_and(|home| !home.is_null());
    let answer = async {
        if !has_home {
            return question.ask(call, find_plugin(call, true).await?).await;
        }
        let bind = near.other("agent.runtime_scope:bind_profile_scope");
        let args = json!([Live::argument(call, "home")]);
        let scope = bind
            .enter("", args, json!({"hydrate_secrets": false}))
            .await?;
        let answer = async { question.ask(call, find_plugin(call, false).await?).await };
        match answer.await {
            Ok(answer) => scope.leave().await.map(|()| answer),
            Err(error) => Err(scope.fail(error).await),
        }
    };
    if let Ok(answer) = answer.await {
        return Ok(answer);
    }
    let app: Value = call.get("platform_value").unwrap_or_default();
    tracing::debug!(
        "platform entry lookup failed for {}",
        text(&near, &app).await?
    );
    question.ask(call, None).await
}

/// `any_profile` also finds a plugin that only another profile has.
async fn find_plugin(call: &Call, any_profile: bool) -> Done<Option<Live<'_>>> {
    let near = Live::argument(call, "platform_value");
    if call.get("discover").as_ref().is_some_and(is_true) {
        make(&near, "hermes_cli.plugins:discover_plugins", json!([])).await?;
    }
    let registry = near.other("gateway.platform_registry:platform_registry");
    let plugin = registry.make("get", json!([near]), json!({})).await?;
    if plugin.is_some() || !any_profile {
        return Ok(plugin);
    }
    registry
        .make("loaded_entry_any_scope", json!([near]), json!({}))
        .await
}

async fn needs_port(call: &Call, entry: Option<Live<'_>>) -> Done<bool> {
    let Some(entry) = entry else {
        return Ok(false);
    };
    let Some(ask) = entry.child("binds_port_fn").await? else {
        let port: Value = entry.known_field("listen_port").await?.unwrap_or_default();
        return Ok(members(&port).is_some_and(|port| port.len() == 2));
    };
    let settings: Value = call
        .get("extra")
        .filter(is_true)
        .unwrap_or_else(|| json!({}));
    if let Ok(Truth(needs)) = ask.call("", json!([settings]), json!({})).await {
        return Ok(needs);
    }
    let app: Value = call.get("platform_value").unwrap_or_default();
    let app = text(&entry, &app).await?;
    tracing::warn!("binds_port_fn for {app} raised; treating it as not binding a port");
    Ok(false)
}
