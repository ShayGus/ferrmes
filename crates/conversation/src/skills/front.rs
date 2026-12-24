//! The head of a `SKILL.md`: its name, its settings, and what it needs.

use std::sync::LazyLock;

use ferrmes_commands::function;
use regex::Regex;
use serde_json::{Map, Value, json};

use super::folders::Fields;
use crate::{
    loose::{dict, to_text},
    python::{pattern, strip},
    rules::{Call, Rule, live::Live, macros::plain, values::Tuple},
    step::{Step, except},
};

pub const RULES: &[Rule] = &[
    function!("agent.skill_utils:yaml_load", |call| {
        let text: String = call.get("content")?;
        near(&call)
            .function::<Value>("hermes_yaml:safe_load", [text])
            .await
    }),
    function!("agent.skill_utils:parse_frontmatter", |call| {
        let text: String = call.get("content")?;
        head_of(&near(&call), &text)
            .await
            .map(|items| Tuple { items })
    }),
    plain!(
        "agent.skill_utils:_hermes_metadata",
        &[],
        |call, frontmatter: Fields| { own_part(&frontmatter) }
    ),
    plain!(
        "agent.skill_utils:extract_skill_config_vars",
        &[],
        |call, frontmatter: Fields| { settings(&frontmatter) }
    ),
    plain!(
        "agent.skill_utils:_resolve_dotpath",
        &[],
        |call, config: Value, dotted_key: String| { value_at(&config, &dotted_key) }
    ),
    function!("agent.skill_utils:_expand_skill_config_path", |call| {
        let value: String = call.get("value")?;
        path_for_tools(&near(&call), value).await
    }),
    function!("agent.skill_utils:resolve_skill_config_values", |call| {
        let settings: Vec<Fields> = call.get("config_vars")?;
        values(&near(&call), &settings).await
    }),
];

fn near(call: &Call) -> Live<'_> {
    Live::name(call, "agent.skill_utils:logger")
}

/// The head between two lines with `---`, and the text after it. A head that is no YAML is read line by line.
async fn head_of(near: &Live<'_>, text: &str) -> Step<(Fields, String)> {
    static END: LazyLock<Regex> = LazyLock::new(|| pattern(r"\n---\s*\n"));
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let end = text
        .strip_prefix("---")
        .and_then(|rest| Some((rest, END.find(rest)?)));
    let Some((rest, end)) = end else {
        return Ok((Fields::new(), text.to_owned()));
    };
    let (head, body) = (&rest[..end.start()], &rest[end.end()..]);
    let fields = match except(
        near.function::<Value>("agent.skill_utils:yaml_load", [head])
            .await,
    )? {
        Ok(Value::Object(fields)) => fields,
        Ok(_) => Fields::new(),
        Err(_) => {
            let lines = strip(head)
                .split('\n')
                .filter_map(|line| line.split_once(':'));
            lines
                .map(|(name, value)| (strip(name).to_owned(), strip(value).into()))
                .collect()
        }
    };
    Ok((fields, body.to_owned()))
}

fn own_part(head: &Fields) -> Map<String, Value> {
    let own = head
        .get("metadata")
        .and_then(dict)
        .and_then(|own| dict(own.get("hermes")?));
    own.cloned().unwrap_or_default()
}

/// The settings that a skill has, each with a text for the person.
fn settings(head: &Fields) -> Vec<Value> {
    let own = own_part(head).remove("config").unwrap_or_default();
    let list = match own {
        Value::Object(_) => vec![own],
        Value::Array(list) => list,
        _ => Vec::new(),
    };
    let mut found: Vec<Value> = Vec::new();
    for item in list.iter().filter_map(dict) {
        let text = |name: &str| {
            item.get(name)
                .map(|value| strip(&to_text(value)).to_owned())
                .unwrap_or_default()
        };
        let (key, about) = (text("key"), text("description"));
        if key.is_empty() || about.is_empty() || found.iter().any(|known| known["key"] == key) {
            continue;
        }
        let mut setting = json!({"key": key, "description": about});
        if let Some(default) = item.get("default").filter(|default| !default.is_null()) {
            setting["default"] = default.clone();
        }
        let question = item
            .get("prompt")
            .and_then(Value::as_str)
            .map(strip)
            .filter(|text| !text.is_empty());
        setting["prompt"] = question.unwrap_or(&about).into();
        found.push(setting);
    }
    found
}

fn value_at(config: &Value, path: &str) -> Value {
    let value = path
        .split('.')
        .try_fold(config, |value, name| dict(value)?.get(name));
    value.cloned().unwrap_or_default()
}

/// A path in a setting, as the tools of the agent see it. Their home can be another one.
async fn path_for_tools(near: &Live<'_>, mut value: String) -> Step<String> {
    static HOME: LazyLock<Regex> = LazyLock::new(|| pattern(r"\$(?:\{HOME\}|HOME)([/\\]|$)"));
    let home: Option<String> = near
        .function("agent.skill_utils:get_subprocess_home", ())
        .await?;
    if let Some(home) = home.filter(|home| !home.is_empty()) {
        if value == "~" || value.starts_with("~/") || value.starts_with("~\\") {
            value = format!("{home}{}", &value[1..]);
        }
        let with_home = HOME.replace_all(&value, |found: &regex::Captures<'_>| {
            format!("{home}{}", &found[1])
        });
        value = with_home.into_owned();
    }
    let value: String = near
        .function("agent.skill_utils:os.path.expandvars", [value])
        .await?;
    near.function("agent.skill_utils:os.path.expanduser", [value])
        .await
}

async fn values(near: &Live<'_>, settings: &[Fields]) -> Step<Fields> {
    let config: Value = near
        .function("agent.skill_utils:_load_skill_config", ())
        .await?;
    let mut found = Fields::new();
    for setting in settings {
        let key = setting.get("key").map_or_default(to_text);
        let mut value = value_at(&config, &format!("skills.config.{key}"));
        if value.is_null() || value.as_str().is_some_and(|text| strip(text).is_empty()) {
            value = setting.get("default").cloned().unwrap_or_else(|| "".into());
        }
        if let Some(path) = value.as_str().filter(|text| text.contains(['~', '$'])) {
            value = near
                .function("agent.skill_utils:_expand_skill_config_path", [path])
                .await?;
        }
        found.insert(key, value);
    }
    Ok(found)
}
