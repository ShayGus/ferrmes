//! How an answer gets to a chat app: live text, parts, buttons, files and voice.

/// The entry of a function that asks Python for nothing: the function, what it needs, and the work with its arguments.
macro_rules! plain {
    ($name:expr, $needs:expr, |$call:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        $crate::gateway::rules::Rule::plain($name, $needs, |$call| {
            $(let $param: $type = $call.get(stringify!($param))?;)*
            $crate::gateway::rules::Answer::of(&$work)
        })
    };
}

/// The same for a function that uses the objects of Python. The work is a future with a [`Result`].
macro_rules! flow {
    ($name:expr, $needs:expr, |$call:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        inner!($name, $needs, |$call $(, $param: $type)*| $work).in_step()
    };
}

/// The same for a function that Rust gives to a function of Python that calls it without `await`.
macro_rules! inner {
    ($name:expr, $needs:expr, |$call:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        $crate::gateway::rules::Rule::flow($name, $needs, |call| {
            Box::pin(async move {
                let $call = &call;
                $(let $param: $type = $call.get(stringify!($param))?;)*
                $crate::gateway::delivery::answer($work.await)
            })
        })
    };
}

mod address;
mod approval;
mod approval_notice;
mod bubbles;
pub(super) mod chunks;
mod clarify;
mod dead_targets;
mod directives;
mod failures;
mod fences;
mod filters;
mod final_answer;
mod last_edit;
mod ledger;
mod live;
mod objects;
pub(super) mod python_text;
mod secrets;
mod status;
mod values;

use serde::Serialize;

use super::{
    pattern,
    rules::{Answer, HermesError, Rule},
};

#[cfg(test)]
pub(super) use secrets::prepare;

pub(super) const RULES: &[&[Rule]] = &[
    address::RULES,
    approval::RULES,
    approval_notice::RULES,
    bubbles::RULES,
    chunks::RULES,
    clarify::RULES,
    dead_targets::RULES,
    directives::RULES,
    failures::RULES,
    fences::RULES,
    filters::RULES,
    final_answer::RULES,
    last_edit::RULES,
    ledger::RULES,
    live::RULES[0],
    live::RULES[1],
    live::RULES[2],
    live::RULES[3],
    live::RULES[4],
    secrets::RULES,
    status::RULES,
];

type Result<T, E = HermesError> = std::result::Result<T, E>;

/// The answer of a function that can fail. The error goes on in Python.
fn answer(result: Result<impl Serialize>) -> Option<Answer> {
    match result {
        Ok(value) => Answer::of(&value),
        Err(error) => Some(Answer::raises(error)),
    }
}

/// `except Exception`: the inner result has the error, but a cancel goes on.
fn caught<T>(result: Result<T>) -> Result<Result<T>> {
    match result {
        Err(error) if error.is_cancel() => Err(error),
        result => Ok(result),
    }
}
