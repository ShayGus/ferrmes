//! The skin: the colours, the signs and the names that each surface shows: `hermes_cli.skin_engine`.
//!
//! Each profile has its own. A call for a profile keeps its skin by the home of that profile, and all other calls have
//! one skin together.

use std::path::Path;

use ferrmes_commands::function;
use serde_json::{Map, Value, json};

use crate::{
    loose::to_text,
    python::{class_name, first_letters, strip},
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::plain,
        values::{HermesPath, Tuple, is_true},
    },
    step::{Step, except},
};

pub(super) const RULES: &[Rule] = &[
    function!("hermes_cli.skin_engine:_routed_home_key", |call| {
        home_key(&near(&call)).await
    }),
    function!("hermes_cli.skin_engine:_profile_config", |call| {
        let load = Live::name(&call, "hermes_cli.config:load_config_readonly");
        except(load.make("", ()).await).map(|config| {
            config
                .ok()
                .flatten()
                .map_or(json!({}), |config| json!(config))
        })
    }),
    function!("hermes_cli.skin_engine:_skins_dir", |call| {
        let home = near(&call).function::<HermesPath>("hermes_cli.skin_engine:get_hermes_home", ());
        home.await.map(|home| HermesPath {
            path: home.path.join("skins"),
        })
    }),
    function!("hermes_cli.skin_engine:_load_skin_from_yaml", |call| {
        let file: HermesPath = call.get("path")?;
        of_file(&near(&call), &file.path).await
    }),
    function!("hermes_cli.skin_engine:_build_skin_config", |call| {
        let data: Value = call.get("data")?;
        build(&near(&call), &texts(&data)?)
            .await
            .map(|skin| json!(skin))
    }),
    function!("hermes_cli.skin_engine:load_skin", |call| {
        let name: String = call.get("name")?;
        load(&near(&call), &name).await.map(|skin| json!(skin))
    }),
    function!("hermes_cli.skin_engine:get_active_skin", |call| {
        active(&near(&call)).await.map(|skin| json!(skin))
    }),
    function!("hermes_cli.skin_engine:set_active_skin", |call| {
        let name: String = call.get("name")?;
        set(&near(&call), &name).await.map(|skin| json!(skin))
    }),
    function!("hermes_cli.skin_engine:get_active_skin_name", |call| {
        active_name(&near(&call)).await
    }),
    plain!(
        "hermes_cli.skin_engine:configured_skin_name",
        &[],
        |call, config: Value| { configured(&config) }
    ),
    function!("hermes_cli.skin_engine:init_skin_from_config", |call| {
        let config: Value = call.get("config")?;
        let set = near(&call).other("hermes_cli.skin_engine:set_active_skin");
        let set = set.make("", [configured(&config)]).await;
        set.map(|_| ())
    }),
];

fn near(call: &Call) -> Live<'_> {
    Live::name(call, "hermes_cli.skin_engine:_active_skin_by_home")
}

/// The pairs of a dictionary whose names are texts. Nobody reads the other ones.
pub fn texts(value: &Value) -> Option<Map<String, Value>> {
    let pairs = value.as_object()?;
    match pairs.get("$map") {
        Some(Value::Array(items)) => {
            let pairs = items.iter().filter_map(|pair| {
                let name = pair.get(0)?.as_str()?;
                Some((name.to_owned(), pair.get(1)?.clone()))
            });
            Some(pairs.collect())
        }
        _ if pairs.contains_key("$") => None,
        _ => Some(pairs.clone()),
    }
}

/// The name of the home, when the call is for a profile.
async fn home_key(near: &Live<'_>) -> Step<Option<String>> {
    let home: Option<Value> = near
        .function("hermes_constants:get_hermes_home_override", ())
        .await?;
    match home {
        Some(_) => near.function("hermes_constants:hermes_home_key", ()).await,
        None => Ok(None),
    }
}

async fn routed(near: &Live<'_>) -> Step<Option<String>> {
    near.function("hermes_cli.skin_engine:_routed_home_key", ())
        .await
}

async fn read_file(near: &Live<'_>, file: &Path) -> Step<Value> {
    let text = std::fs::read(file).map_err(|error| HermesError::os(&error))?;
    let text = String::from_utf8(text)
        .map_err(|error| HermesError::new("builtins:ValueError", error.to_string()))?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    near.function("hermes_yaml:safe_load", [text]).await
}

async fn of_file(near: &Live<'_>, file: &Path) -> Step<Option<Value>> {
    match except(read_file(near, file).await)? {
        Ok(data) => {
            let has_name = texts(&data).is_some_and(|data| data.contains_key("name"));
            Ok(Some(data).filter(|_| has_name))
        }
        Err(error) => {
            let text = "Failed to load skin from %s: %s";
            let file = file.to_string_lossy();
            near.other("hermes_cli.skin_engine:logger")
                .call::<Value>("debug", (text, file, error.text()))
                .await?;
            Ok(None)
        }
    }
}

/// A skin that Hermes has, or `None`.
async fn builtin(near: &Live<'_>, name: &str) -> Step<Option<Value>> {
    near.other("hermes_cli.skin_engine:_BUILTIN_SKINS")
        .call("get", [name])
        .await
}

/// A part of the skin. A part with a wrong form does not count.
async fn section(
    near: &Live<'_>,
    skin: &Map<String, Value>,
    key: &str,
) -> Step<Map<String, Value>> {
    let Some(value) = skin.get(key).filter(|value| !value.is_null()) else {
        return Ok(Map::new());
    };
    if let Some(value) = texts(value) {
        return Ok(value);
    }
    let name = skin.get("name").map_or("unknown".into(), to_text);
    let text = "Skin '%s' has invalid '%s' section type (%s); ignoring section";
    near.other("hermes_cli.skin_engine:logger")
        .call::<Value>("warning", (text, name, key, class_name(value)))
        .await?;
    Ok(Map::new())
}

/// The skin with these settings. What it leaves out comes from the usual skin, but not its other two sets of colours: a
/// terminal then makes them from the colours of this skin.
async fn build<'a>(near: &Live<'a>, skin: &Map<String, Value>) -> Step<Live<'a>> {
    let usual = builtin(near, "default").await?.unwrap_or_default();
    let merged = async |key: &str| {
        let mut all = texts(&usual[key]).unwrap_or_default();
        all.extend(section(near, skin, key).await?);
        Ok::<_, HermesError>(all)
    };
    let or = |key: &str, other: Value| skin.get(key).cloned().unwrap_or(other);
    let css = skin.get("customCSS").map(to_text).unwrap_or_default();
    let prefix = match &usual["tool_prefix"] {
        Value::Null => "┊".into(),
        prefix => prefix.clone(),
    };
    let fields = json!({
        "name": to_text(&or("name", "unknown".into())),
        "description": or("description", "".into()),
        "colors": merged("colors").await?,
        "light_colors": section(near, skin, "light_colors").await?,
        "dark_colors": section(near, skin, "dark_colors").await?,
        "spinner": merged("spinner").await?,
        "branding": merged("branding").await?,
        "tool_prefix": or("tool_prefix", prefix),
        "tool_emojis": section(near, skin, "tool_emojis").await?,
        "banner_logo": or("banner_logo", "".into()),
        "banner_hero": or("banner_hero", "".into()),
        "custom_css": first_letters(strip(&css), 32768),
    });
    near.other("hermes_cli.skin_engine:SkinConfig")
        .part_of_named("", (), fields)
        .await
}

/// The skin with this name: first one of the person, then one of Hermes, then the usual one.
async fn load<'a>(near: &Live<'a>, name: &str) -> Step<Live<'a>> {
    let folder: HermesPath = near
        .function("hermes_cli.skin_engine:_skins_dir", ())
        .await?;
    let file = folder.path.join(format!("{name}.yaml"));
    let own: Option<Value> = if file.is_file() {
        let load = "hermes_cli.skin_engine:_load_skin_from_yaml";
        near.function(load, [HermesPath { path: file }]).await?
    } else {
        None
    };
    let data = match own {
        Some(own) => Some(own),
        None => {
            let known = builtin(near, name).await?;
            if known.is_none() {
                near.other("hermes_cli.skin_engine:logger")
                    .call::<Value>("warning", ("Skin '%s' not found, using default", name))
                    .await?;
            }
            match known.filter(is_true) {
                Some(known) => Some(known),
                None => builtin(near, "default").await?,
            }
        }
    };
    near.other("hermes_cli.skin_engine:_build_skin_config")
        .part_of("", [data])
        .await
}

/// The skin of a profile, with its name.
async fn of_home<'a>(near: &Live<'a>, home: &str) -> Step<Option<Live<'a>>> {
    near.make("get", [home]).await
}

async fn active<'a>(near: &Live<'a>) -> Step<Live<'a>> {
    let nothing = || HermesError::new("builtins:KeyError", "skin");
    if let Some(home) = routed(near).await? {
        let found = match of_home(near, &home).await? {
            Some(found) => found,
            None => {
                // Nobody read the settings of this profile before.
                let config = near
                    .other("hermes_cli.skin_engine:_profile_config")
                    .part_of("", ())
                    .await?;
                near.other("hermes_cli.skin_engine:init_skin_from_config")
                    .call::<Value>("", [config])
                    .await?;
                of_home(near, &home).await?.ok_or_else(nothing)?
            }
        };
        return found.item(1).await?.ok_or_else(nothing);
    }
    let known = near.other("hermes_cli.skin_engine:_active_skin");
    if let Some(skin) = known.child("").await? {
        return Ok(skin);
    }
    let name = near.other("hermes_cli.skin_engine:_active_skin_name");
    let load = near.other("hermes_cli.skin_engine:load_skin");
    let skin = load.part_of("", [name]).await?;
    keep(near, "_active_skin", &skin).await?;
    Ok(skin)
}

async fn keep(near: &Live<'_>, name: &str, value: impl serde::Serialize) -> Step<()> {
    near.other("hermes_cli.skin_engine:__dict__")
        .put("", name, value)
        .await
}

async fn set<'a>(near: &Live<'a>, name: &str) -> Step<Live<'a>> {
    let load = near.other("hermes_cli.skin_engine:load_skin");
    let skin = load.part_of("", [name]).await?;
    if let Some(home) = routed(near).await? {
        let items = (name, &skin);
        near.put("", home, Tuple { items }).await?;
    } else {
        keep(near, "_active_skin_name", name).await?;
        keep(near, "_active_skin", &skin).await?;
    }
    Ok(skin)
}

async fn active_name(near: &Live<'_>) -> Step<String> {
    let Some(home) = routed(near).await? else {
        let name = near.other("hermes_cli.skin_engine:_active_skin_name");
        return name.field("").await;
    };
    match of_home(near, &home).await? {
        Some(found) => found.value(0).await,
        None => Ok("default".into()),
    }
}

/// The name in the setting `display.skin`.
fn configured(config: &Value) -> String {
    let display = texts(config).and_then(|config| texts(config.get("display")?));
    let name = display.as_ref().and_then(|display| display.get("skin"));
    let name = name.and_then(Value::as_str).map(strip);
    name.filter(|name| !name.is_empty())
        .unwrap_or("default")
        .into()
}
