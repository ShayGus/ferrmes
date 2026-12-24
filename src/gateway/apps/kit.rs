//! What the code of more than one chat app uses.

use std::{fs, io, path::Path};

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::gateway::rules::values::NEW;
use crate::gateway::{
    commands::step::Step,
    python::repr,
    rules::{
        live::Live,
        values::{Tuple, is_true, to_text},
    },
};

/// `str(value or "")`.
pub(in crate::gateway) fn text_of(value: Option<&Value>) -> String {
    let value = value.filter(|value| is_true(value));
    value.map_or_else(String::new, |value| {
        to_text(value).unwrap_or_else(|| repr(value))
    })
}

/// `str(map.get(key) or "").strip()`.
pub(in crate::gateway) fn word_of(map: &Map<String, Value>, key: &str) -> String {
    crate::gateway::python::strip(&text_of(map.get(key))).to_owned()
}

/// `bool(map.get(key))`.
pub(in crate::gateway) fn is_set(map: &Map<String, Value>, key: &str) -> bool {
    map.get(key).is_some_and(is_true)
}

/// `SendResult(...)`: what happened to a message.
pub(in crate::gateway) fn sent(fields: &Value) -> Value {
    json!({(NEW.as_str()): "gateway.platforms.base:SendResult", "args": [], "named": fields})
}

/// `SendResult(success=False, error=...)`.
pub(in crate::gateway) fn failed(problem: impl Serialize) -> Value {
    sent(&json!({"success": false, "error": problem}))
}

/// `print(text)`.
pub(in crate::gateway) async fn say(any: &Live<'_>, text: &str) -> Step<()> {
    any.function("builtins:print", [text]).await
}

/// `print(text, flush=True)`.
pub(in crate::gateway) async fn say_now(any: &Live<'_>, text: &str) -> Step<()> {
    let print = any.other("builtins:print");
    print.call_named("", [text], json!({"flush": true})).await
}

/// `path.read_text(encoding="utf-8-sig")`.
pub(in crate::gateway) fn read_text(path: &Path) -> io::Result<String> {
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
pub(in crate::gateway) fn quote(text: &str) -> String {
    utf8_percent_encode(text, IN_ADDRESS).to_string()
}

/// `Path(name).suffix`: the ending of a file with its dot, or an empty text.
pub(in crate::gateway) fn ending(name: &str) -> String {
    let name = Path::new(name).file_name().unwrap_or_default();
    let name = name.to_string_lossy();
    let name = name.trim_start_matches('.');
    name.rfind('.')
        .map_or_else(String::new, |dot| name[dot..].to_owned())
}

/// The kind of a file for its name, such as `image/png`.
pub(in crate::gateway) async fn mime_of(any: &Live<'_>, name: &str) -> Step<Option<String>> {
    let guess = any.function("mimetypes:guess_type", [name]).await?;
    let Tuple { items: (kind, _) }: Tuple<(Option<String>, Value)> = guess;
    Ok(kind.filter(|kind| !kind.is_empty()))
}
