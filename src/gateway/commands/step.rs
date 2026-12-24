//! The steps of a function that calls Python: their errors, and how a request is refused.

use serde::Serialize;
use serde_json::{Value, json};

use crate::gateway::rules::{HermesError, live::Live, values::Tuple};

/// The result of a step that Python can break.
pub(in crate::gateway) type Step<T> = Result<T, HermesError>;

/// Takes the errors that `except Exception` takes. A cancel goes on.
pub(in crate::gateway) fn except<T>(result: Step<T>) -> Step<Step<T>> {
    match result {
        Err(error) if error.is_cancel() => Err(error),
        result => Ok(result),
    }
}

/// Writes a line with an error and its place in the code into the log of a module, as `exc_info=True` does.
pub(in crate::gateway) async fn log_error(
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
pub(in crate::gateway) async fn is_a(
    any: &Live<'_>,
    error: &HermesError,
    classes: &[&str],
) -> Step<bool> {
    if classes.iter().any(|class| error.is(class)) {
        return Ok(true);
    }
    let items: Vec<_> = classes.iter().map(|class| any.other(class)).collect();
    any.function("builtins:isinstance", (error, Tuple { items }))
        .await
}

/// What a function gives for each of the things, in one step: `[function(thing) for thing in things]`.
pub(in crate::gateway) async fn each<'a>(
    function: &Live<'a>,
    things: impl Serialize,
) -> Step<Live<'a>> {
    let all = function.made_by("builtins:map", (function, things)).await?;
    function.other("builtins:list").part_of("", [all]).await
}

const REFUSAL: &str = "persistence.core.errors:AuthorityRefusal";

/// The refusal of a request. A client reads `reason`.
pub(in crate::gateway) fn refusal(reason: &str) -> HermesError {
    let none = Value::Null;
    HermesError::new(REFUSAL, reason)
        .with("reason", reason)
        .with("field", none.clone())
        .with("detail", none)
}

/// The refusal of a request with a wrong value in this field.
pub(in crate::gateway) fn wrong(field: &str) -> HermesError {
    refusal("invalid_params").with("field", field)
}

/// Why a request was refused. `None` is another error.
pub(in crate::gateway) fn reason(error: &HermesError) -> Option<&str> {
    // Each kind of refusal has these fields, and no other error has them.
    let is_refusal = !error.field("reason").is_null() && error.has("detail");
    error.field("reason").as_str().filter(|_| is_refusal)
}
