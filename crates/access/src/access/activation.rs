//! Which chat apps the owner maybe uses. Hermes starts the plugin of an app only then, because all of them together
//! need half a second. It is `gateway/platform_activation.py` of Hermes.

use std::{collections::BTreeSet, fs, io::ErrorKind, path::Path};

use serde_json::{Map, Value, json};

use super::{
    ask::{Done, ask, except, make, things},
    dictionary::{Dictionary, is_dictionary},
};
use crate::{
    python::{NoValue, parse, strip},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        macros::inner,
        values::{HermesPath, Set, is_true, members, to_text},
    },
};

const HAS_EVIDENCE: &str = "gateway.platform_activation:activation_predicate.<locals>.has_evidence";

pub(super) const RULES: &[Rule] = &[
    Rule::plain(
        "gateway.platform_activation:_yaml_block_names",
        &[],
        |call| {
            let settings: Value = call.get("yaml_cfg")?;
            Answer::of(&set(names_of_blocks(&Dictionary::or_empty(Some(
                &settings,
            )))?))
        },
    ),
    Rule::flow("gateway.platform_activation:_env_names", &[], |call| {
        Box::pin(async move {
            Some(Answer::result(
                variables(&call).await.map(|names| json!(set(names))),
            ))
        })
    }),
    Rule::plain(
        "gateway.platform_activation:_credential_pool_names",
        &[],
        |call| {
            let home: Option<HermesPath> = call.get("home")?;
            let Some(home) = home else {
                return Answer::of(&set(BTreeSet::new()));
            };
            let names = match read(&home.path.join("auth.json"))? {
                Content::Missing => BTreeSet::new(),
                Content::Broken => unreadable("auth.json"),
                Content::Is(content) => keys(content.named("credential_pool"))?,
            };
            Answer::of(&set(names))
        },
    ),
    Rule::plain("gateway.platform_activation:_matches", &[], |call| {
        let name: String = call.get("name")?;
        let candidates: Value = call.get("candidates")?;
        let candidates = members(&candidates)?.iter().map(Value::as_str);
        let is_near = candidates.map(|other| Some(is_name_of(&name, other?)));
        let is_near: Option<Vec<bool>> = is_near.collect();
        Some(is_near?.contains(&true).into())
    }),
    Rule::plain(
        "gateway.platform_activation:_legacy_gateway_json_names",
        &[],
        |call| {
            let home: HermesPath = call.get("home")?;
            let names = match read(&home.path.join("gateway.json"))? {
                Content::Missing => BTreeSet::new(),
                Content::Broken => unreadable("gateway.json"),
                Content::Is(content) => keys(content.named("platforms"))?,
            };
            Answer::of(&set(names))
        },
    ),
    function!(
        "gateway.platform_activation:activation_predicate",
        &[],
        |call| {
            let decide = predicate(&call).await;
            decide.map(|decide| json!(decide))
        }
    ),
    inner!(HAS_EVIDENCE, |call,
                          name: String,
                          blocks: Names,
                          pools: Names,
                          upper_env: Names| async {
        let is_mine = |other: &String| is_name_of(&name, other);
        let start = name.to_uppercase().replace('-', "_") + "_";
        let mut variables = upper_env.items.iter();
        if blocks.items.iter().any(is_mine)
            || pools.items.iter().any(is_mine)
            || variables.any(|other| other.starts_with(&start))
        {
            return Ok(true);
        }
        let Some(table) = Live::optional(call, "registry") else {
            return Ok(false);
        };
        let own: Names = table.call("activation_env", [&name]).await?;
        let mut own = own.items.iter().map(|own| own.to_uppercase());
        Ok(own.any(|own| upper_env.items.contains(&own)))
    }),
    Rule::flow(
        "gateway.platform_activation:configured_plugin_entries",
        &[],
        |call| Box::pin(async move { Some(Answer::result(plugins(&call).await)) }),
    ),
];

type Names = Set<String>;

fn set(names: BTreeSet<String>) -> Names {
    Set {
        items: names.into_iter().collect(),
        is_frozen: false,
    }
}

/// The names of all dictionaries in the places where the settings of an app can be. `None` is a name that only Python
/// can write.
fn names_of_blocks(settings: &Dictionary) -> Option<BTreeSet<String>> {
    let section = settings.part("gateway");
    let places = [settings.part("platforms"), section.part("platforms")];
    let blocks = places
        .iter()
        .chain([settings, &section])
        .flat_map(|place| &place.0);
    blocks
        .filter(|(_, block)| is_dictionary(block))
        .map(|(name, _)| to_text(name))
        .collect()
}

/// The keys of a dictionary as texts.
fn keys(dictionary: Option<&Value>) -> Option<BTreeSet<String>> {
    Dictionary::or_empty(dictionary)
        .0
        .iter()
        .map(|(name, _)| to_text(name))
        .collect()
}

/// `telegram` is the name of `telegram`, `TELEGRAM_BOT` and `telegram_2`, and not of `telegrams`.
fn is_name_of(name: &str, other: &str) -> bool {
    let (name, other) = (name.to_lowercase(), other.to_lowercase());
    other
        .strip_prefix(&name)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('_'))
}

enum Content {
    Missing,
    Broken,
    Is(Dictionary),
}

/// `None` is a content that only Python can read.
fn read(file: &Path) -> Option<Content> {
    let text = match fs::read_to_string(file) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => return Some(Content::Missing),
        Err(_) => return Some(Content::Broken),
    };
    Some(
        match parse(text.strip_prefix('\u{feff}').unwrap_or(&text)) {
            Ok(value) if !is_true(&value) => Content::Is(Dictionary::default()),
            Ok(value) => Dictionary::of(&value).map_or(Content::Broken, Content::Is),
            Err(NoValue::Broken) => Content::Broken,
            Err(NoValue::OnlyPython) => return None,
        },
    )
}

fn unreadable(file: &str) -> BTreeSet<String> {
    tracing::debug!("platform activation: {file} unreadable");
    BTreeSet::new()
}

/// The names of all variables with a value: of the program, of the profile, and of the administrator.
async fn variables(call: &Call) -> Done<BTreeSet<String>> {
    let near = Live::argument(call, "home");
    let mut names = BTreeSet::new();
    let mut add = |all: Dictionary| {
        // A value that is no plain text is some text all the same.
        let has_value = |value: &Value| to_text(value).is_none_or(|text| !strip(&text).is_empty());
        let rows = all.0.into_iter().filter(|(_, value)| has_value(value));
        names.extend(rows.filter_map(|(name, _)| to_text(&name)));
    };
    add(ask(&near, "builtins:dict", json!([near.other("os:environ")])).await?);
    let more = async {
        let scope = "agent.secret_scope:current_secret_scope";
        if let Some(scope) = make(&near, scope, json!([])).await? {
            add(ask(&near, "builtins:dict", json!([scope])).await?);
        }
        if call.get::<Value>("home").is_none_or(|home| !home.is_null()) {
            let file = near.make("__truediv__", json!([".env"])).await?;
            add(ask(
                &near,
                "gateway.platform_activation:load_env_file",
                json!([file]),
            )
            .await?);
            let from_outside = "hermes_cli.env_loader:get_secret_source_values";
            add(ask(&near, from_outside, json!([near])).await?);
        }
        add(ask(
            &near,
            "hermes_cli.managed_scope:load_managed_env",
            json!([]),
        )
        .await?);
        Ok::<_, HermesError>(())
    };
    if more.await.is_err() {
        tracing::debug!("platform activation: env scan degraded");
    }
    Ok(names)
}

/// A function that says for the name of an app whether the profile has settings or keys for it.
async fn predicate(call: &Call) -> Done<Option<Live<'_>>> {
    let near = Live::argument(call, "platform_names");
    let mine = |name: &str| near.other(&format!("gateway.platform_activation:{name}"));
    let home = match Live::optional(call, "home") {
        Some(home) => Some(home),
        None => near.made_by("hermes_constants:get_hermes_home", ()).await?,
    };
    let mut settings: Value = call.get("yaml_cfg").unwrap_or_default();
    if let Some(home) = home.as_ref().filter(|_| settings.is_null()) {
        let read = "gateway.config_loader:read_yaml_layers";
        if let Ok(read) = except(near.function(read, [home]).await)? {
            settings = read
        } else {
            tracing::debug!("platform activation: config.yaml unreadable")
        }
    }
    let mut blocks: Set<String> = mine("_yaml_block_names").call("", [settings]).await?;
    for name in things(&near, json!(near)).await? {
        let name = name.child("value").await?.unwrap_or(name);
        blocks
            .items
            .push(near.function("builtins:str", [name]).await?);
    }
    if let Some(home) = &home {
        let old: Set<String> = mine("_legacy_gateway_json_names").call("", [home]).await?;
        blocks.items.extend(old.items);
    }
    let names: Set<String> = mine("_env_names").call("", [&home]).await?;
    let names = names.items.iter().map(|name| name.to_uppercase());
    let pools: Value = mine("_credential_pool_names").call("", [&home]).await?;
    let known = json!({
        "blocks": set(blocks.items.into_iter().collect()),
        "upper_env": set(names.collect()),
        "pools": pools,
        "registry": near.given_or_none("registry"),
    });
    near.callback(HAS_EVIDENCE, known, &["name"]).await
}

/// The plugins of the apps that the owner maybe uses.
async fn plugins(call: &Call) -> Done<Value> {
    if call
        .get::<Value>("registry")
        .is_some_and(|registry| registry.is_null())
    {
        return Ok(json!([]));
    }
    let registry = Live::argument(call, "registry");
    let evidence = Live::argument(call, "evidence");
    let mut given = Map::from_iter([("registry".to_owned(), json!(registry))]);
    let names: Vec<String> = ask(&registry, "builtins:list", json!([evidence])).await?;
    for name in names {
        let value = evidence.make("get", json!([name])).await?;
        given.insert(name, json!(value));
    }
    // The list of the plugins calls the function that decides, so Python makes it.
    let decide = evidence.other("gateway.platform_activation:activation_predicate");
    let decide = decide.make_named("", json!([]), given.into()).await?;
    let entries = registry.make("configured_entries", json!([decide])).await?;
    let mut plugins = Vec::new();
    for entry in things(&registry, json!(entries)).await? {
        if entry.field::<Value>("source").await? == "plugin" {
            plugins.push(entry);
        }
    }
    Ok(json!(plugins))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_has_the_names_with_its_name_in_front() {
        assert!(is_name_of("telegram", "Telegram"));
        assert!(is_name_of("Telegram", "TELEGRAM_BOT_TOKEN"));
        assert!(!is_name_of("telegram", "telegrams"));
        assert!(!is_name_of("telegram_bot", "telegram"));
    }

    #[test]
    fn a_block_can_be_in_four_places() {
        let settings = json!({
            "telegram": {}, "model": "x", "platforms": {"slack": {}, "sms": true},
            "gateway": {"discord": {}, "platforms": {"matrix": {}}},
        });
        let names = names_of_blocks(&Dictionary::of(&settings).unwrap()).unwrap();
        let expected = [
            "discord",
            "gateway",
            "matrix",
            "platforms",
            "slack",
            "telegram",
        ];
        assert_eq!(names.into_iter().collect::<Vec<_>>(), expected);
    }
}
