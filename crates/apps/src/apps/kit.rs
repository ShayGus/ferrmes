//! What the code of more than one chat app uses.

use std::{fs, io, path::Path};

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::rules::values::NEW;
use crate::{
    commands::step::Step,
    python::{class_name, repr},
    rules::{
        HermesError,
        live::Live,
        values::{Tuple, is_true, to_text},
    },
};

/// `str(value or "")`.
pub fn text_of(value: Option<&Value>) -> String {
    let value = value.filter(|value| is_true(value));
    value.map_or_else(String::new, |value| {
        to_text(value).unwrap_or_else(|| repr(value))
    })
}

/// `str(map.get(key) or "").strip()`.
pub fn word_of(map: &Map<String, Value>, key: &str) -> String {
    crate::python::strip(&text_of(map.get(key))).to_owned()
}

/// `bool(map.get(key))`.
pub fn is_set(map: &Map<String, Value>, key: &str) -> bool {
    map.get(key).is_some_and(is_true)
}

/// Gives a new object its fields.
pub async fn fill(this: &Live<'_>, fields: Value) -> Step<()> {
    this.call("__dict__.update", [fields]).await
}

/// Does the part of a new adapter that is the same for all chat apps.
pub async fn begin(this: &Live<'_>, app: impl Serialize) -> Step<()> {
    let base = this.other("gateway.platforms.base:BasePlatformAdapter.__init__");
    base.call("", (this, this.given("config"), app)).await
}

/// `config.extra or {}`: the settings of the app in `config.yaml`, for a function of Python and as values.
pub async fn settings_of<'a>(this: &Live<'a>) -> Step<(Live<'a>, Map<String, Value>)> {
    let config = this.given("config");
    let known: Option<Value> = config.known_field("extra").await?;
    match known {
        Some(Value::Object(known)) if !known.is_empty() => Ok((config.part("extra").await?, known)),
        _ => {
            let none = this.other("builtins:dict").part_of("", ()).await?;
            Ok((none, Map::new()))
        }
    }
}

/// The text, for a function that only a text has, such as `strip`.
pub fn text_for<'v>(value: &'v Value, function: &str) -> Step<&'v str> {
    value.as_str().ok_or_else(|| {
        let class = class_name(value);
        let why = format!("'{class}' object has no attribute '{function}'");
        HermesError::new("builtins:AttributeError", why)
    })
}

/// Gives a chat app to the gateway. The names of its settings are in the file `gateway_env.py` beside the adapter.
pub async fn plug_in(context: &Live<'_>, folder: &str, mut about: Value) -> Step<()> {
    let own = |name: &str| context.other(&format!("{folder}.gateway_env:{name}"));
    about["env_overrides"] = json!(own("ENV_OVERRIDES"));
    about["env_enable_credentials"] = json!(own("ENV_ENABLE_CREDENTIALS"));
    if let (Some(about), Value::Object(rights)) =
        (about.as_object_mut(), own("AUTHZ").field("").await?)
    {
        about.extend(rights);
    }
    context.call_named("register_platform", (), about).await
}

/// `SendResult(...)`: what happened to a message.
pub fn sent(fields: &Value) -> Value {
    json!({(NEW.as_str()): "gateway.platforms.base:SendResult", "args": [], "named": fields})
}

/// `SendResult(success=False, error=...)`.
pub fn failed(problem: impl Serialize) -> Value {
    sent(&json!({"success": false, "error": problem}))
}

/// `print(text)`.
pub async fn say(any: &Live<'_>, text: &str) -> Step<()> {
    any.function("builtins:print", [text]).await
}

/// `print(text, flush=True)`.
pub async fn say_now(any: &Live<'_>, text: &str) -> Step<()> {
    let print = any.other("builtins:print");
    print.call_named("", [text], json!({"flush": true})).await
}

/// `path.read_text(encoding="utf-8-sig")`.
pub fn read_text(path: &Path) -> io::Result<String> {
    let text = fs::read_to_string(path)?;
    Ok(text.strip_prefix('\u{feff}').unwrap_or(&text).to_owned())
}

/// These letters stay in an address, as with `quote(text, safe="")`.
const IN_ADDRESS: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'_')
    .remove(b'.')
    .remove(b'-')
    .remove(b'~');

/// `quote(text, safe="")`.
pub fn quote(text: &str) -> String {
    utf8_percent_encode(text, IN_ADDRESS).to_string()
}

/// `Path(name).suffix`: the ending of a file with its dot, or an empty text.
pub fn ending(name: &str) -> String {
    let name = Path::new(name).file_name().unwrap_or_default();
    let name = name.to_string_lossy();
    let name = name.trim_start_matches('.');
    name.rfind('.')
        .map_or_else(String::new, |dot| name[dot..].to_owned())
}

/// The kind of a file for its name, such as `image/png`.
pub async fn mime_of(any: &Live<'_>, name: &str) -> Step<Option<String>> {
    let guess = any.function("mimetypes:guess_type", [name]).await?;
    let Tuple { items: (kind, _) }: Tuple<(Option<String>, Value)> = guess;
    Ok(kind.filter(|kind| !kind.is_empty()))
}
