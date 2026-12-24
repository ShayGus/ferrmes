//! Who wrote a turn and what it answers: `agent.turn_author` and `agent.reply_quote`. The voice of the agent:
//! `hermes_cli.personality`.

use std::sync::LazyLock;

use ferrmes_commands::function;
use regex::Regex;
use serde_json::{Map, Value, json};

use crate::{
    loose::{dict, text, to_text},
    python::{first_letters, parse, pattern, strip, words},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::plain,
        values::{Bytes, HermesPath, Tuple, is_true},
    },
    step::{Step, except},
};

pub(super) const RULES: &[Rule] = &[
    plain!(
        "agent.turn_author:_clean_text",
        &[],
        |call, value: Value| { clean(&value) }
    ),
    plain!("agent.turn_author:_bot_flag", &[], |call, value: Value| {
        is_bot(&value)
    }),
    plain!("agent.turn_author:bot_author_id", &[], |call,
                                                    profile: String,
                                                    origin: Option<
        String,
    >| {
        bot_id(&profile, origin.as_deref())
    }),
    plain!(
        "agent.turn_author:parse_turn_author",
        &[],
        |call, raw: Value| { author(raw) }
    ),
    plain!(
        "agent.reply_quote:normalize_reply_to",
        &[],
        |call, value: Value| { quote(&value) }
    ),
    plain!(
        "agent.reply_quote:reply_context_note",
        &[],
        |call, reply_to: Value| { note(&reply_to).unwrap_or_default() }
    ),
    plain!(
        "agent.reply_quote:with_reply_context",
        &[],
        |call, message: Value, reply_to: Value| {
            match (note(&reply_to), message) {
                (Some(note), Value::String(message)) => format!("{note}\n\n{message}").into(),
                (Some(note), Value::Array(mut parts)) => {
                    parts.insert(0, json!({"type": "text", "text": note}));
                    parts.into()
                }
                (_, message) => message,
            }
        }
    ),
    plain!(
        "hermes_cli.personality:prompt_text",
        &[],
        |call, value: Value| { prompt(&value) }
    ),
    plain!(
        "hermes_cli.personality:render_personality_prompt",
        &[],
        |call, value: Value| { whole_prompt(&value) }
    ),
    plain!(
        "hermes_cli.personality:describe_personality",
        &[],
        |call, value: Value, width: usize| {
            let line = match &value {
                Value::Object(value)
                    if is_true(&value.get("description").cloned().unwrap_or_default()) =>
                {
                    to_text(&value["description"])
                }
                Value::Object(value) => value.get("system_prompt").map_or_default(to_text),
                value => to_text(value),
            };
            let line = strip(&line).replace('\n', " ");
            let more = if line.chars().count() > width {
                "..."
            } else {
                ""
            };
            format!("{}{more}", first_letters(&line, width))
        }
    ),
    plain!(
        "hermes_cli.personality:normalize_personality_name",
        &[],
        |call, value: Value| { personality_name(&value) }
    ),
    function!("hermes_cli.personality:available_personalities", |call| {
        let config: Value = call.get("cfg")?;
        personalities(&near(&call), &config).await
    }),
    function!("hermes_cli.personality:resolve_personality", |call| {
        let (value, config): (Value, Value) = (call.get("value")?, call.get("cfg")?);
        chosen(&near(&call), &value, &config)
            .await
            .map(|items| Tuple { items })
    }),
    function!("hermes_cli.personality:active_personality_name", |call| {
        let config: Value = call.get("cfg")?;
        personalities(&near(&call), &config)
            .await
            .map(|all| active(&config, &all))
    }),
    function!(
        "hermes_cli.personality:resolve_ephemeral_system_prompt",
        |call| {
            let config: Value = call.get("cfg")?;
            personalities(&near(&call), &config).await.map(|all| {
                match all.get(&active(&config, &all)) {
                    Some(definition) => whole_prompt(definition),
                    None => prompt(&config["agent"]["system_prompt"]),
                }
            })
        }
    ),
    function!("hermes_cli.personality:persist_personality", |call| {
        let name = personality_name(&call.get("value")?);
        except(save_personality(&near(&call), name).await).map(|saved| saved.is_ok())
    }),
];

fn near(call: &crate::rules::Call) -> Live<'_> {
    Live::name(call, "hermes_cli.personality:BUILTIN_PERSONALITIES")
}

/// A name without signs that nobody can see, and not longer than 200 letters. The parts of an emoji stay.
fn clean(value: &Value) -> Option<String> {
    static HIDDEN: LazyLock<Regex> = LazyLock::new(|| pattern(r"[\p{Cc}\p{Cn}\p{Co}]"));
    let shown = HIDDEN.replace_all(value.as_str()?, "");
    let text = first_letters(strip(&shown), 200);
    (!text.is_empty()).then(|| text.to_owned())
}

fn is_bot(value: &Value) -> bool {
    match value {
        Value::String(word) => matches!(strip(word).to_lowercase().as_str(), "true" | "1" | "yes"),
        Value::Bool(_) => is_true(value),
        Value::Number(number) => {
            number.is_i64() && is_true(value) || number.is_u64() && is_true(value)
        }
        _ => false,
    }
}

fn bot_id(profile: &str, origin: Option<&str>) -> String {
    match strip(origin.unwrap_or_default()) {
        "" => format!("bot:{profile}"),
        origin => format!("bot:{origin}/{profile}"),
    }
}

/// The author of a turn: `id`, `name` and `is_bot`. Without an id and a name there is no author.
fn author(raw: Value) -> Option<Value> {
    let raw = match raw {
        Value::String(text) => parse(&text).ok()?,
        raw => match serde_json::from_value::<Bytes>(raw.clone()) {
            Ok(Bytes(bytes)) => parse(str::from_utf8(&bytes).ok()?).ok()?,
            Err(_) => raw,
        },
    };
    let raw = dict(&raw)?;
    let field = |name| raw.get(name).unwrap_or(&Value::Null);
    let mut id = clean(field("id"));
    let name = clean(field("name"));
    if id.is_none() && name.is_none() {
        return None;
    }
    let origin = clean(field("origin"));
    if let (Some(known), Some(origin)) = (&id, origin)
        && let Some(profile) = known
            .strip_prefix("bot:")
            .filter(|profile| !profile.contains('/'))
    {
        id = clean(&bot_id(profile, Some(&origin)).into());
    }
    let mut author = json!({"id": id, "name": name, "is_bot": is_bot(field("is_bot"))});
    // How many bots gave the message to the next one.
    if let Some(hops) = field("hops")
        .as_i64()
        .filter(|hops| (1..=1000).contains(hops))
    {
        author["hops"] = hops.into();
    }
    Some(author)
}

/// A good quote of an older message.
fn quote(value: &Value) -> Option<Map<String, Value>> {
    let value = dict(value)?;
    let field = |name| value.get(name).unwrap_or(&Value::Null);
    let author = field("author")
        .as_str()
        .filter(|author| matches!(*author, "assistant" | "user"))?;
    let excerpt = strip(field("excerpt").as_str()?);
    if excerpt.is_empty() {
        return None;
    }
    let mut quote = Map::new();
    quote.insert("author".to_owned(), author.into());
    quote.insert("excerpt".to_owned(), first_letters(excerpt, 2000).into());
    if let Some(id) = field("message_id").as_str().filter(|id| !id.is_empty()) {
        quote.insert("message_id".to_owned(), first_letters(id, 256).into());
    }
    if let Some(id) = field("row_id").as_i64().filter(|id| *id > 0) {
        quote.insert("row_id".to_owned(), id.into());
    }
    (quote.len() > 2).then_some(quote)
}

/// The note for the model about the message that a person answers.
fn note(reply_to: &Value) -> Option<String> {
    let quote = quote(reply_to)?;
    let whose = if quote["author"] == "assistant" {
        "your earlier reply"
    } else {
        "their own earlier message"
    };
    let excerpt = words(quote["excerpt"].as_str().unwrap_or_default())
        .collect::<Vec<_>>()
        .join(" ");
    // The quote must not end the note.
    let excerpt = excerpt.replace("[End reply context]", "(End reply context)");
    let excerpt = excerpt.replace("[Reply context]", "(Reply context)");
    Some(format!(
        "[Reply context] The user is replying to {whose}. Quoted excerpt:\n> {excerpt}\n[End reply context]"
    ))
}

/// A text of the settings: one text, or a list with a line for each.
fn prompt(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::Array(lines) => {
            let lines: Vec<_> = lines.iter().map(to_text).collect();
            let lines = lines
                .iter()
                .map(|line| strip(line))
                .filter(|line| !line.is_empty());
            lines.collect::<Vec<_>>().join("\n")
        }
        value => strip(&to_text(value)).to_owned(),
    }
}

fn whole_prompt(value: &Value) -> String {
    let Value::Object(value) = value else {
        return prompt(value);
    };
    let field = |name: &str| value.get(name).map_or_default(text);
    let mut parts = vec![value.get("system_prompt").map_or_default(to_text)];
    parts.extend(
        [("Tone", field("tone")), ("Style", field("style"))]
            .into_iter()
            .filter_map(|(label, text)| (!text.is_empty()).then(|| format!("{label}: {text}"))),
    );
    let parts = parts
        .iter()
        .map(|part| strip(part))
        .filter(|part| !part.is_empty());
    parts.collect::<Vec<_>>().join("\n")
}

fn is_neutral(name: &str) -> bool {
    matches!(name, "" | "none" | "default" | "neutral")
}

fn personality_name(value: &Value) -> String {
    let name = strip(&text(value)).to_lowercase();
    if is_neutral(&name) {
        String::new()
    } else {
        name
    }
}

/// The personalities of Hermes, and over them those of the person.
async fn personalities(near: &Live<'_>, config: &Value) -> Step<Map<String, Value>> {
    let mut all: Map<String, Value> = near.field("").await?;
    for own in [&config["personalities"], &config["agent"]["personalities"]] {
        for (name, definition) in dict(own).into_iter().flatten() {
            let name = strip(name).to_lowercase();
            if !is_neutral(&name) {
                all.insert(name, definition.clone());
            }
        }
    }
    Ok(all)
}

fn active(config: &Value, all: &Map<String, Value>) -> String {
    let name = personality_name(&config["display"]["personality"]);
    if all.contains_key(&name) {
        name
    } else {
        String::new()
    }
}

async fn chosen(near: &Live<'_>, value: &Value, config: &Value) -> Step<(String, String)> {
    let name = personality_name(value);
    if name.is_empty() {
        return Ok((name, String::new()));
    }
    let all = personalities(near, config).await?;
    if let Some(definition) = all.get(&name) {
        return Ok((name, whole_prompt(definition)));
    }
    let mut names: Vec<_> = all.keys().map(|name| format!("`{name}`")).collect();
    names.sort_by(|a, b| a.trim_matches('`').cmp(b.trim_matches('`')));
    let (value, names) = (to_text(value), names.join(", "));
    let text = format!(
        "Unknown personality: `{}`.\n\nAvailable: `none`, {names}",
        strip(&value)
    );
    Err(HermesError::new("builtins:ValueError", text))
}

async fn save_personality(near: &Live<'_>, name: String) -> Step<()> {
    let home: HermesPath = near
        .function("hermes_constants:get_hermes_home", ())
        .await?;
    let file = HermesPath {
        path: home.path.join("config.yaml"),
    };
    near.function::<Value>("hermes_constants:mkdir_under_hermes_home", [&home])
        .await?;
    let write = near.function::<Value>(
        "hermes_cli.config_backend:write_config_key",
        (&file, "display.personality", name),
    );
    write.await?;
    near.function::<Value>(
        "hermes_cli.config_backend:finish_interactive_config_save",
        [&file],
    )
    .await?;
    Ok(())
}
