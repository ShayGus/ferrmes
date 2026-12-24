//! Secrets that Hermes knows by their text: those of the secret stores and of the vault.

use std::iter;

use serde_json::{Map, Value, json};

use super::{
    Ways, for_egress, hide,
    names::{has_password, has_secret_word, is_glued},
    patterns::{PLAIN_WORD_OR_HOST, SECRET_LINE},
    shapes,
    tokens::kinds,
};
use crate::{
    helpers::{
        homes::{active, key},
        paths::text,
    },
    python::{json_dumps, json_dumps_utf8, parse, repr, strip},
    rules::{HermesError, Rule, live::Live, macros::flow, values::AnyPath},
    settings,
    step::{Step, is_a},
};
use ferrmes_access::access::dictionary::Dictionary;
use ferrmes_commands::commands::loose::split_lines;

macro_rules! source {
    ($name:literal) => {
        concat!("agent.redact_secret_sources:", $name)
    };
}
macro_rules! vault {
    ($name:literal) => {
        concat!("agent.redact_vault_values:", $name)
    };
}
macro_rules! phone {
    ($name:literal) => {
        concat!("agent.redact_phone_policy:", $name)
    };
}

const VALUES: &str = source!("_VALUES_BY_HOME");
const LOCK: &str = source!("_LOCK");
const APPLIED: &str = source!("_Applied");
const VAULT: &str = vault!("_VAULT_REDACTION_VALUES");
const VAULT_LOCK: &str = vault!("_VAULT_REDACTION_LOCK");
/// The vault of one profile keeps this many values.
const MOST: usize = 64;
/// A shorter value is no secret, and hiding it would spoil other texts.
const SHORTEST: usize = 8;

pub(super) const RULES: &[Rule] = &[
    flow!(
        source!("publish_secret_source_values"),
        |call,
         hermes_home: AnyPath,
         values: Map<String, Value>,
         origin: String,
         min_chars: usize| async move {
            let near = Live::name(call, VALUES);
            let applied: Map<_, _> = values
                .into_iter()
                .filter(|(_, value)| value.is_string())
                .collect();
            let key = json!({"$tuple": [key(&near, &hermes_home.0).await?, origin]});
            let made = if applied.is_empty() {
                None
            } else {
                Some(
                    near.other(APPLIED)
                        .part_of("", (applied, min_chars.max(4)))
                        .await?,
                )
            };
            let work = async {
                match made {
                    Some(made) => near.put("", key, made).await,
                    None => near
                        .call::<Value>("pop", (key, Value::Null))
                        .await
                        .map(drop),
                }
            };
            near.other(LOCK).hold("", work).await
        }
    )
    .alone(),
    flow!(
        source!("secret_source_values"),
        |call, home: String| async move { values_of(&Live::name(call, VALUES), &home).await }
    )
    .alone(),
    flow!(
        source!("redact_secret_source_values"),
        |call, text: Value| async move {
            match text {
                Value::String(text) => hide_values(&Live::name(call, VALUES), text)
                    .await
                    .map(Value::from),
                text => Ok(text),
            }
        }
    )
    .alone(),
    flow!(vault!("vault_scope"), |call| async {
        vault_of(&Live::name(call, VAULT)).await
    })
    .alone(),
    flow!(
        vault!("register_vault_redaction_value"),
        |call, value: Value| async move {
            match value.as_str().filter(|value| !value.is_empty()) {
                Some(value) => add_to_vault(&Live::name(call, VAULT), value).await,
                None => Ok(()),
            }
        }
    )
    .alone(),
    flow!(vault!("clear_vault_redaction_values"), |call| async {
        let all = Live::name(call, VAULT);
        let scope = vault_of(&all).await?;
        let work = all.call::<Value>("pop", (scope, Value::Null));
        all.other(VAULT_LOCK).hold("", work).await.map(drop)
    })
    .alone(),
    flow!(vault!("vault_values"), |call, scope: String| async move {
        let items = in_vault(&Live::name(call, VAULT), &scope).await?;
        Ok::<_, HermesError>(json!({"$tuple": items}))
    })
    .alone(),
    flow!(
        vault!("redact_registered_vault_values"),
        |call, text: Value| async move {
            match text {
                Value::String(text) => hide_vault(&Live::name(call, VAULT), text)
                    .await
                    .map(Value::from),
                text => Ok(text),
            }
        }
    )
    .alone(),
    flow!(phone!("chat_keeps_phone_numbers"), |call| async {
        keeps_phones(&Live::name(call, VAULT)).await
    })
    .alone(),
    flow!(
        phone!("redact_for_chat_egress"),
        |call, text: Option<String>| async move {
            let near = Live::name(call, VAULT);
            let keeps = keeps_phones(&near).await?;
            for_egress(&near, text.unwrap_or_default(), false, keeps).await
        }
    )
    .alone(),
    flow!(
        phone!("redact_assistant_reply"),
        |call, text: Option<String>| async move {
            let near = Live::name(call, VAULT);
            let ways = Ways {
                keep_phone_numbers: keeps_phones(&near).await?,
                ..Ways::default()
            };
            match text {
                Some(text) => hide(&near, text, ways).await.map(Some),
                None => Ok(None),
            }
        }
    )
    .alone(),
];

fn letters(text: &str) -> usize {
    text.chars().count()
}

/// Longer texts first, so that a short secret does not cut a long one.
fn longest_first(values: &mut [String]) {
    values.sort_by_key(|value| std::cmp::Reverse(letters(value)));
}

/// Whether this value is a secret, and not a common word or the name of a server.
/// It is `agent.redact_secret_sources:_worth_registering` of Hermes.
fn is_secret(name: &str, value: &str, shortest: usize) -> bool {
    let stripped = strip(value);
    if letters(stripped) < shortest {
        return false;
    }
    let ways = Ways {
        force: true,
        ..Ways::default()
    };
    stripped.contains('\n')
        || shapes::hide(stripped.to_owned(), &kinds(Vec::new()), ways) != stripped
        || has_password(name)
        || is_glued(name)
        || (has_secret_word(name) && PLAIN_WORD_OR_HOST.fits(stripped).is_none())
}

/// The private keys in a value, also those inside of JSON.
/// It is `agent.redact_secret_sources:_pem_texts` of Hermes.
fn key_texts(value: &str) -> Vec<String> {
    const START: &str = "-----BEGIN ";
    if !value.contains(START) {
        return Vec::new();
    }
    let mut texts = vec![value.to_owned()];
    if !value.contains("\\n") {
        return texts;
    }
    let content = parse(value).unwrap_or_else(|_| value.replace("\\n", "\n").into());
    let mut stack = vec![content];
    while let Some(item) = stack.pop() {
        match item {
            Value::Object(fields) => stack.extend(fields.into_iter().map(|(_, value)| value)),
            Value::Array(items) => stack.extend(items),
            Value::String(item) if item.contains(START) => {
                let plain = item.replace("\\r\\n", "\n").replace("\\n", "\n");
                let is_escaped = item.contains("\\n");
                texts.push(item);
                texts.extend(is_escaped.then_some(plain));
            }
            _ => {}
        }
    }
    texts
}

/// The parts of a value with more than one line that hide alone.
/// It is `agent.redact_secret_sources:_multiline_fragments` of Hermes.
fn lines_of(value: &str) -> Vec<String> {
    let mut parts = Vec::new();
    if value.contains(['\n', '\r']) {
        let joined = value.replace(['\r', '\n'], "");
        parts.extend((letters(&joined) >= SHORTEST * 2).then_some(joined));
    }
    for text in key_texts(value) {
        let lines = split_lines(&text).into_iter().map(strip);
        let lines = lines.filter(|line| SECRET_LINE.fits(line).is_some());
        parts.extend(lines.map(str::to_owned));
    }
    parts
}

/// All forms in which the secrets can be in a text.
/// It is `agent.redact_secret_sources:_exact_forms` of Hermes.
fn forms(values: &Map<String, Value>, shortest: usize) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    let secrets = values
        .iter()
        .filter_map(|(name, value)| Some((name, value.as_str()?)));
    for (_, value) in secrets.filter(|(name, value)| is_secret(name, value, shortest)) {
        let inside = |text: serde_json::Result<String>| {
            let text = text.unwrap_or_default();
            text[1..text.len().max(2) - 1].to_owned()
        };
        let plain = iter::once(value.to_owned()).chain(iter::once(strip(value).to_owned()));
        let quoted = [json_dumps(&value), json_dumps_utf8(&value)].map(inside);
        for form in plain.chain(quoted).chain(lines_of(value)) {
            if !all.contains(&form) {
                all.push(form);
            }
        }
    }
    longest_first(&mut all);
    all
}

fn tuple(items: &[String]) -> Value {
    json!({"$tuple": items})
}

/// The texts that a home and a store have, ready to search for.
/// It is `agent.redact_secret_sources:_registered` of Hermes.
async fn registered(all: &Live<'_>, key: &Value) -> Step<Vec<String>> {
    loop {
        let Some(entry) = all.make("get", [key]).await? else {
            return Ok(Vec::new());
        };
        if !entry.is_one_of(&[APPLIED]).await? {
            let list = all.other("builtins:list");
            return list.call("", [entry]).await;
        }
        let exact = forms(
            &entry.field("values").await?,
            entry.field("min_chars").await?,
        );
        let keep = async {
            let is_same = match all.make("get", [key]).await? {
                Some(now) => now.same(&entry).await?,
                None => false,
            };
            if is_same && exact.is_empty() {
                all.call::<Value>("pop", (key, Value::Null)).await?;
            } else if is_same {
                all.put("", key, tuple(&exact)).await?;
            }
            Ok(is_same)
        };
        if all.other(LOCK).hold("", keep).await? {
            return Ok(exact);
        }
    }
}

async fn values_of(near: &Live<'_>, home: &str) -> Step<Vec<String>> {
    let all = near.other(VALUES);
    if all.length().await? == 0 {
        return Ok(Vec::new());
    }
    let keys = near.other("builtins:list");
    let keys = keys.call::<Vec<Value>>("", [&all]);
    let keys: Vec<Value> = near.other(LOCK).hold("", keys).await?;
    let is_here = |key: &&Value| key["$tuple"][0] == home || key[0] == home;
    let mut values = Vec::new();
    let mut count = 0;
    for key in keys.iter().filter(is_here) {
        values.extend(registered(&all, key).await?);
        count += 1;
    }
    if count > 1 {
        longest_first(&mut values);
    }
    Ok(values)
}

/// Hides the secrets that came from a secret store.
pub(super) async fn hide_values(near: &Live<'_>, text: String) -> Step<String> {
    if text.is_empty() || near.other(VALUES).length().await? == 0 {
        return Ok(text);
    }
    let home = key(near, &active(near).await?).await?;
    let mut text = text;
    for value in values_of(near, &home).await? {
        text = text.replace(&value, "«redacted:secret-source»");
    }
    Ok(text)
}

async fn vault_of(near: &Live<'_>) -> Step<String> {
    Ok(text(&active(near).await?))
}

/// Remembers a secret of the vault, with and without its line ends. The oldest ones go.
async fn add_to_vault(all: &Live<'_>, value: &str) -> Step<()> {
    let scope = vault_of(all).await?;
    let empty = all.other("builtins:dict").part_of("", ()).await?;
    let work = async {
        let bucket = all.part_of("setdefault", (scope, empty)).await?;
        for form in [value.to_owned(), value.replace(['\r', '\n'], "")] {
            if !form.is_empty() {
                bucket.call::<Value>("pop", (&form, Value::Null)).await?;
                bucket.put("", form, Value::Null).await?;
            }
        }
        let names: Vec<String> = all.other("builtins:list").call("", [&bucket]).await?;
        for name in names.iter().take(names.len().saturating_sub(MOST)) {
            bucket.call::<Value>("pop", (name, Value::Null)).await?;
        }
        Ok(())
    };
    all.other(VAULT_LOCK).hold("", work).await
}

async fn in_vault(near: &Live<'_>, scope: &str) -> Step<Vec<String>> {
    let all = near.other(VAULT);
    let work = async {
        match all.make("get", [scope]).await? {
            Some(bucket) => near.other("builtins:list").call("", [bucket]).await,
            None => Ok(Vec::new()),
        }
    };
    let mut values = near.other(VAULT_LOCK).hold("", work).await?;
    longest_first(&mut values);
    Ok(values)
}

/// Hides the secrets that the vault gave out.
pub(super) async fn hide_vault(near: &Live<'_>, text: String) -> Step<String> {
    if text.is_empty() || near.other(VAULT).length().await? == 0 {
        return Ok(text);
    }
    let mut text = text;
    for value in in_vault(near, &vault_of(near).await?).await? {
        text = text.replace(&value, "«redacted-vault-secret»");
    }
    Ok(text)
}

/// The settings of the current profile under `security`.
pub(super) async fn security(near: &Live<'_>) -> Step<Dictionary> {
    let config = settings::config::load(near, true).await?;
    let config = near.other("builtins:dict").part_of("", [json!(config)]);
    let part: Value = config.await?.call("get", ["security"]).await?;
    Ok(Dictionary::or_empty(Some(&part)))
}

/// Whether the chat shows phone numbers. Without readable settings it does not.
async fn keeps_phones(near: &Live<'_>) -> Step<bool> {
    let raw = match security(near).await {
        Ok(settings) if settings.has("redact_phone_numbers") => {
            settings.value("redact_phone_numbers")
        }
        Ok(_) => Value::Bool(true),
        Err(error) => {
            let classes = [
                "builtins:Exception",
                "hermes_cli.config_backend:ConfigBackendUnavailable",
            ];
            return if is_a(near, &error, &classes).await? {
                Ok(false)
            } else {
                Err(error)
            };
        }
    };
    if let Value::Bool(hides) = raw {
        return Ok(!hides);
    }
    let (told, shown) = (near.other(phone!("_WARNED")), repr(&raw));
    if !told.call::<bool>("__contains__", [&shown]).await? {
        told.call::<Value>("add", [&shown]).await?;
        let text = "security.redact_phone_numbers must be true or false, got %r; phone numbers stay masked";
        let logger = near.other(phone!("logger"));
        logger.call::<Value>("warning", (text, raw)).await?;
    }
    Ok(false)
}
