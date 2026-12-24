//! The steps of a function that calls Python: their errors, and how a request is refused.

use serde::{
    Serialize,
    de::{DeserializeOwned, IgnoredAny},
};
use serde_json::{Map, Value, json};

use super::loose::to_text;
use crate::rules::values::NEW;
use crate::{
    python::{first_letters, is_printable, words},
    rules::{Call, HermesError, live::Live, values::Tuple},
};

/// The result of a step that Python can break.
pub type Step<T> = Result<T, HermesError>;

/// Takes the errors that `except Exception` takes. A cancel goes on.
pub fn except<T>(result: Step<T>) -> Step<Step<T>> {
    match result {
        Err(error) if error.is_cancel() => Err(error),
        result => Ok(result),
    }
}

/// Writes a line with an error and its place in the code into the log of a module, as `exc_info=True` does.
pub async fn log_error(
    any: &Live<'_>,
    module: &str,
    level: &str,
    text: &str,
    error: &HermesError,
) -> Step<()> {
    let logger = any.other(&format!("{module}:logger"));
    logger
        .call_named(level, ("%s", text), json!({"exc_info": error}))
        .await
}

/// Whether `except classes:` catches the error, such as `builtins:ValueError`.
pub async fn is_a(any: &Live<'_>, error: &HermesError, classes: &[&str]) -> Step<bool> {
    if classes.iter().any(|class| error.is(class)) {
        return Ok(true);
    }
    let items: Vec<_> = classes.iter().map(|class| any.other(class)).collect();
    any.function("builtins:isinstance", (error, Tuple { items }))
        .await
}

/// What a function gives for each of the things, in one step: `[function(thing) for thing in things]`.
pub async fn each<'a>(function: &Live<'a>, things: impl Serialize) -> Step<Live<'a>> {
    let all = function.made_by("builtins:map", (function, things)).await?;
    function.other("builtins:list").part_of("", [all]).await
}

/// Two or more fields of an object, in one step. Their type is a tuple.
pub async fn read<T: DeserializeOwned>(thing: &Live<'_>, names: &[&str]) -> Step<T> {
    let get = thing
        .other("operator:attrgetter")
        .part_of("", names)
        .await?;
    get.call("", [thing]).await
}

/// Two or more fields of each of the objects in a list, in one step. Their type is a tuple.
pub async fn read_each<T: DeserializeOwned>(things: &Live<'_>, names: &[&str]) -> Step<Vec<T>> {
    let get = new("operator:attrgetter", names, json!({}));
    let all = new("builtins:map", (get, things), json!({}));
    things.function("builtins:list", [all]).await
}

/// A new object of Python as an argument, for example of a class or of a function such as `builtins:map`.
/// `args` is a tuple or a list.
pub fn new(class: &str, args: impl Serialize, named: impl Serialize) -> Value {
    let args = match json!(args) {
        Value::Null => json!([]),
        args => args,
    };
    json!({(NEW.as_str()): class, "args": args, "named": named})
}

/// The arguments of `**all` for `call_named`. Their values stay where they are.
pub async fn named(all: &Live<'_>) -> Step<Value> {
    let mut known = Map::new();
    let pairs = all.part_of("items", ()).await?;
    for pair in all
        .other("builtins:list")
        .part_of("", [pairs])
        .await?
        .items()
        .await?
    {
        known.insert(pair.value(0).await?, json!(pair.item(1).await?));
    }
    Ok(known.into())
}

/// The whole work of a scope that gives a context variable another value for its time.
pub async fn bound(call: &Call, variable: &str, value: impl Serialize) -> Step<()> {
    bound_with(call, variable, value, Value::Null).await
}

/// The same for a scope that gives something, as after the word `as`.
pub async fn bound_with(
    call: &Call,
    variable: &str,
    value: impl Serialize,
    gives: impl Serialize,
) -> Step<()> {
    let variable = Live::name(call, variable);
    let token = variable.part_of("set", [value]).await?;
    let done = call.give::<IgnoredAny>(gives).await;
    variable.call::<IgnoredAny>("reset", [token]).await?;
    done.map(drop)
}

/// The lock in this field of the owner. The first one who asks for it makes it.
pub async fn lock<'a>(owner: &Live<'a>, name: &str) -> Step<Live<'a>> {
    if let Some(lock) = owner.child(name).await? {
        return Ok(lock);
    }
    let lock = owner.other("asyncio:Lock").part_of("", ()).await?;
    owner.set(name, &lock).await?;
    Ok(lock)
}

const REFUSAL: &str = "persistence.core.errors:AuthorityRefusal";

/// The refusal of a request. A client reads `reason`.
pub fn refusal(reason: &str) -> HermesError {
    let none = Value::Null;
    HermesError::new(REFUSAL, reason)
        .with("reason", reason)
        .with("field", none.clone())
        .with("detail", none)
}

/// The refusal of a request with a wrong value in this field.
pub fn wrong(field: &str) -> HermesError {
    refusal("invalid_params").at(field)
}

/// More about a refusal. As in Hermes, each part is one short line.
pub(super) trait Explain {
    /// The field of the request.
    fn at(self, field: impl Into<Value>) -> Self;
    /// Why, in words.
    fn explain(self, why: impl Into<Value>) -> Self;
}

impl Explain for HermesError {
    fn at(self, field: impl Into<Value>) -> Self {
        self.with("field", one_line(&field.into(), 80))
    }

    fn explain(self, why: impl Into<Value>) -> Self {
        self.with("detail", one_line(&why.into(), 160))
    }
}

fn one_line(value: &Value, most: usize) -> Value {
    if value.is_null() {
        return Value::Null;
    }
    let value = to_text(value);
    let all: Vec<_> = words(&value).collect();
    let mut line = all.join(" ");
    line.retain(is_printable);
    let line = first_letters(&line, most);
    Some(line).filter(|line| !line.is_empty()).into()
}

/// Why a request was refused. `None` is another error.
pub fn reason(error: &HermesError) -> Option<&str> {
    // Each kind of refusal has these fields, and no other error has them.
    let is_refusal = !error.field("reason").is_null() && error.has("detail");
    error.field("reason").as_str().filter(|_| is_refusal)
}

/// The database of the profile that this `SessionAuthority` serves.
pub async fn storage<'a>(owner: &Live<'a>) -> Step<Live<'a>> {
    let find = "gateway.session_persistence:authority_persistence";
    owner.other(find).part_of("", [owner]).await
}
