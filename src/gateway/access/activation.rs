//! Which chat apps the owner maybe uses. Hermes starts the plugin of an app only then, because all of them together
//! need half a second. It is `gateway/platform_activation.py` of Hermes.

use std::{collections::BTreeSet, fs, io::ErrorKind, path::Path};

use serde_json::{Map, Value, json};

use super::{
    ask::{Done, ask, make, things},
    dictionary::{Dictionary, is_dictionary},
};
use crate::gateway::{
    python::{NoValue, parse, strip},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{HermesPath, Set, is_true, members, to_text},
    },
};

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
    Rule::flow(
        "gateway.platform_activation:configured_plugin_entries",
        &[],
        |call| Box::pin(async move { Some(Answer::result(plugins(&call).await)) }),
    ),
];

fn set(names: BTreeSet<String>) -> Set<String> {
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
            let file = near.make("__truediv__", json!([".env"]), json!({})).await?;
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
        let value = evidence.make("get", json!([name]), json!({})).await?;
        given.insert(name, json!(value));
    }
    // The list of the plugins calls the function that decides, so Python makes it.
    let decide = evidence.other("gateway.platform_activation:activation_predicate");
    let decide = decide.make("", json!([]), given.into()).await?;
    let entries = registry
        .make("configured_entries", json!([decide]), json!({}))
        .await?;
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
