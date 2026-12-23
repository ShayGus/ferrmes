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

mod adapter;
mod address;
mod approval;
mod approval_notice;
mod attachments;
mod bubbles;
mod chunks;
mod claims;
mod clarify;
mod dead_targets;
mod directives;
mod failures;
mod fences;
mod filters;
mod final_answer;
mod homes;
mod last_edit;
mod ledger;
mod live;
mod notices;
mod objects;
mod owner;
mod programs;
mod progress;
mod python_text;
mod queue_watch;
mod restart;
mod results;
mod secrets;
mod sent;
mod status;
mod update;
mod values;
mod warnings;

use serde::Serialize;

use super::{
    pattern,
    rules::{Answer, HermesError, Rule},
};

#[cfg(test)]
pub(super) use secrets::prepare;

pub(super) const RULES: &[&[Rule]] = &[
    adapter::RULES[0],
    adapter::RULES[1],
    adapter::RULES[2],
    adapter::RULES[3],
    adapter::RULES[4],
    adapter::RULES[5],
    adapter::RULES[6],
    adapter::RULES[7],
    adapter::RULES[8],
    address::RULES,
    approval::RULES,
    approval_notice::RULES,
    attachments::RULES,
    bubbles::RULES,
    chunks::RULES,
    claims::RULES,
    clarify::RULES,
    dead_targets::RULES,
    directives::RULES,
    failures::RULES,
    fences::RULES,
    filters::RULES,
    final_answer::RULES,
    homes::RULES,
    last_edit::RULES,
    ledger::RULES,
    live::RULES[0],
    live::RULES[1],
    live::RULES[2],
    live::RULES[3],
    live::RULES[4],
    notices::RULES,
    owner::RULES,
    programs::RULES,
    progress::RULES[0],
    progress::RULES[1],
    progress::RULES[2],
    progress::RULES[3],
    queue_watch::RULES,
    restart::RULES,
    results::RULES,
    secrets::RULES,
    status::RULES,
    update::RULES,
    warnings::RULES,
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
