//! The steps of a function that calls Python: their errors, and how a request is refused.

use serde::Serialize;
use serde_json::Value;

use crate::gateway::rules::{HermesError, live::Live, values::Tuple};

/// The result of a step that Python can break.
pub(super) type Step<T> = Result<T, HermesError>;

/// Takes the errors that `except Exception` takes. A cancel goes on.
pub(super) fn except<T>(result: Step<T>) -> Step<Step<T>> {
    match result {
        Err(error) if error.is_cancel() => Err(error),
        result => Ok(result),
    }
}

/// Whether `except classes:` catches the error, such as `builtins:ValueError`.
pub(super) async fn is_a(any: &Live<'_>, error: &HermesError, classes: &[&str]) -> Step<bool> {
    if classes.iter().any(|class| error.is(class)) {
        return Ok(true);
    }
    let items: Vec<_> = classes.iter().map(|class| any.other(class)).collect();
    any.function("builtins:isinstance", (error, Tuple { items }))
        .await
}

/// Ends a scope that Rust entered with `__enter__`, as Python does at the end of `with scope as object:`. `done` is the
/// result of the work.
pub(super) async fn leave<T>(scope: &Live<'_>, done: Step<T>) -> Step<T> {
    let error = done.as_ref().err();
    let class = match error {
        Some(error) => scope.made_by("builtins:type", [error]).await?,
        None => None,
    };
    let none = Value::Null;
    let left = scope.call::<Value>("__exit__", (class, error, none));
    left.await?;
    done
}

/// What a function gives for each of the things, in one step: `[function(thing) for thing in things]`.
pub(super) async fn each<'a>(function: &Live<'a>, things: impl Serialize) -> Step<Live<'a>> {
    let all = function.made_by("builtins:map", (function, things)).await?;
    function.other("builtins:list").part_of("", [all]).await
}

const REFUSAL: &str = "persistence.core.errors:AuthorityRefusal";

/// The refusal of a request. A client reads `reason`.
pub(super) fn refusal(reason: &str) -> HermesError {
    let none = Value::Null;
    HermesError::new(REFUSAL, reason)
        .with("reason", reason)
        .with("field", none.clone())
        .with("detail", none)
}

/// The refusal of a request with a wrong value in this field.
pub(super) fn wrong(field: &str) -> HermesError {
    refusal("invalid_params").with("field", field)
}

/// Why a request was refused. `None` is another error.
pub(super) fn reason(error: &HermesError) -> Option<&str> {
    // Each kind of refusal has these fields, and no other error has them.
    let is_refusal = !error.field("reason").is_null() && error.has("detail");
    error.field("reason").as_str().filter(|_| is_refusal)
}
