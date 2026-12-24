//! Objects of a chat library, and what all chat apps give back to the gateway.

use serde::{Serialize, de::IgnoredAny};
use serde_json::{Map, Value, json};

use super::text::strip_start;
use crate::gateway::{
    commands::step::{Step, new},
    python::class_name,
    rules::{HermesError, live::Live, values::Object},
};

/// `getattr(thing, name, default)` for each of the names, in one step.
pub(super) fn some(thing: &Live<'_>, names: &[&str], default: impl Serialize) -> Value {
    let same = |value: Value| new("itertools:repeat", [value], json!({}));
    let read = Object::name("builtins:getattr");
    new(
        "builtins:map",
        (read, same(json!(thing)), names, same(json!(default))),
        json!({}),
    )
}

/// These fields of an object. One that the object does not have is `None`.
pub(super) async fn fields(thing: &Live<'_>, names: &[&str]) -> Step<Vec<Value>> {
    fields_or(thing, names, Value::Null).await
}

/// The same with another value for a field that the object does not have.
pub(super) async fn fields_or(
    thing: &Live<'_>,
    names: &[&str],
    default: impl Serialize,
) -> Step<Vec<Value>> {
    thing
        .function("builtins:list", [some(thing, names, default)])
        .await
}

/// `getattr(thing, name, None)` for each thing in a list, in one step.
pub(super) async fn field_of_each(things: &Live<'_>, name: &str) -> Step<Vec<Value>> {
    let same = |value: Value| new("itertools:repeat", [value], json!({}));
    let read = Object::name("builtins:getattr");
    let all = new(
        "builtins:map",
        (read, things, same(name.into()), same(Value::Null)),
        json!({}),
    );
    things.function("builtins:list", [all]).await
}

/// A text of Hermes in the language of the person.
pub(super) async fn say(me: &Live<'_>, key: &str, named: Value) -> Step<String> {
    me.other("agent.i18n:t").call_named("", [key], named).await
}

/// The result of a message for the gateway.
pub(super) fn result(named: Value) -> Value {
    new("gateway.platforms.base:SendResult", (), named)
}

/// The result of a message that the app did not take.
pub(super) fn failed(problem: &str) -> Value {
    result(json!({"success": false, "error": problem}))
}

/// Starts a method of the bot as a task of its own. The bot keeps the task until it ends. `here` is the module of the
/// bot.
pub(super) async fn start(
    me: &Live<'_>,
    here: &str,
    method: &str,
    args: impl Serialize,
) -> Step<()> {
    let work = me.later(method, args).await?;
    let task = me
        .other(&format!("{here}asyncio.create_task"))
        .later("", [work])
        .await?;
    let Some(task) = task else { return Ok(()) };
    me.call::<IgnoredAny>("_background_tasks.add", [&task])
        .await?;
    let forget = me.given("self._background_tasks.discard");
    task.call::<IgnoredAny>("add_done_callback", [forget])
        .await
        .map(|_| ())
}

/// The dictionary in a value from outside. Another value has no `get`, as in Python.
pub(super) fn table(value: &Value) -> Step<&Map<String, Value>> {
    value.as_object().ok_or_else(|| {
        let problem = format!("'{}' object has no attribute 'get'", class_name(value));
        HermesError::new("builtins:AttributeError", problem)
    })
}

/// Whether a text has a word that calls the bot. A person can write a pattern that only `re` knows.
pub(super) async fn calls_the_bot(me: &Live<'_>, text: &str) -> Step<bool> {
    if text.is_empty() {
        return Ok(false);
    }
    let patterns = me.part("_mention_patterns").await?;
    for number in 0..patterns.length().await? {
        if let Some(pattern) = patterns.item(number).await?
            && pattern.make("search", [text]).await?.is_some()
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The text without a word at its start that calls the bot. The same word later in the text can be a normal word.
pub(super) async fn without_the_call(me: &Live<'_>, text: &str) -> Step<String> {
    let start = strip_start(text);
    let patterns = me.part("_mention_patterns").await?;
    for number in 0..patterns.length().await? {
        if let Some(pattern) = patterns.item(number).await?
            && let Some(found) = pattern.make("match", [start]).await?
        {
            let end: usize = found.call("end", ()).await?;
            let rest: String = start.chars().skip(end).collect();
            let rest = rest.trim_start_matches([' ', ',', ':', '-']);
            return Ok(if rest.is_empty() { text } else { rest }.to_owned());
        }
    }
    Ok(text.to_owned())
}
