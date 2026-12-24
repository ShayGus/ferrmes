//! How an answer gets to a chat app: live text, parts, buttons, files and voice.

/// The entry of a function that asks Python for nothing: the function, what it needs, and the work with its arguments.
macro_rules! plain {
    ($name:expr, $needs:expr, |$call:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        $crate::gateway::rules::Rule::plain($name, $needs, |$call| {
            $(let $param: $type = $call.get(stringify!($param))?;)*
            $crate::gateway::rules::Answer::of(&$work)
        })
        .in_step()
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
pub(super) mod address;
mod approval;
mod approval_notice;
mod attachments;
mod background_task;
mod bubbles;
pub(in crate::gateway) mod chunks;
mod claims;
mod clarify;
mod dashboard_restart;
mod dead_targets;
mod directives;
mod directory;
mod failures;
mod fences;
pub(super) mod filters;
mod final_answer;
mod footer;
mod handoff;
mod homes;
mod last_edit;
mod ledger;
mod live;
mod media;
mod message_times;
mod mirror;
mod notices;
pub(super) mod objects;
mod outbound;
pub(super) mod owner;
mod plugin_cards;
mod plugin_messages;
mod programs;
mod progress;
pub(super) mod python_text;
mod queue_watch;
mod quiet_reply;
mod restart;
mod results;
mod router;
mod secrets;
mod sent;
mod sent_texts;
mod status;
mod stickers;
mod update;
mod values;
mod voice;
mod warnings;

use serde::Serialize;

use super::{
    pattern,
    rules::{Answer, HermesError, Rule},
};

pub(super) use adapter::with_caption;
pub(super) use media::{Address, PICTURES, VIDEOS, ending, file_address};
pub(super) use outbound::{caption as caption_of, without_passwords};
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
    adapter::RULES[9],
    adapter::RULES[10],
    adapter::RULES[11],
    adapter::RULES[12],
    adapter::RULES[13],
    adapter::RULES[14],
    adapter::RULES[15],
    adapter::RULES[16],
    adapter::RULES[17],
    address::RULES,
    approval::RULES,
    approval_notice::RULES,
    attachments::RULES,
    background_task::RULES,
    bubbles::RULES,
    chunks::RULES,
    claims::RULES,
    clarify::RULES,
    dashboard_restart::RULES,
    dead_targets::RULES,
    directives::RULES,
    directory::RULES[0],
    directory::RULES[1],
    directory::RULES[2],
    failures::RULES,
    fences::RULES,
    filters::RULES,
    final_answer::RULES,
    footer::RULES,
    handoff::RULES,
    homes::RULES,
    last_edit::RULES,
    ledger::RULES,
    live::RULES[0],
    live::RULES[1],
    live::RULES[2],
    live::RULES[3],
    live::RULES[4],
    notices::RULES,
    outbound::RULES[0],
    outbound::RULES[1],
    outbound::RULES[2],
    outbound::RULES[3],
    outbound::RULES[4],
    outbound::RULES[5],
    owner::RULES,
    plugin_cards::RULES,
    plugin_messages::RULES,
    programs::RULES,
    media::RULES[0],
    media::RULES[1],
    media::RULES[2],
    media::RULES[3],
    media::RULES[4],
    media::RULES[5],
    media::RULES[6],
    media::RULES[7],
    media::RULES[8],
    media::RULES[9],
    media::RULES[10],
    media::RULES[11],
    media::RULES[12],
    media::RULES[13],
    media::RULES[14],
    message_times::RULES,
    mirror::RULES,
    progress::RULES[0],
    progress::RULES[1],
    progress::RULES[2],
    progress::RULES[3],
    queue_watch::RULES,
    quiet_reply::RULES,
    restart::RULES,
    results::RULES,
    router::RULES,
    sent_texts::RULES,
    secrets::RULES,
    status::RULES,
    stickers::RULES,
    update::RULES,
    voice::RULES[0],
    voice::RULES[1],
    voice::RULES[2],
    voice::RULES[3],
    voice::RULES[4],
    voice::RULES[5],
    voice::RULES[6],
    voice::RULES[7],
    voice::RULES[8],
    voice::RULES[9],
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
pub(in crate::gateway) fn caught<T>(result: Result<T>) -> Result<Result<T>> {
    match result {
        Err(error) if error.is_cancel() => Err(error),
        result => Ok(result),
    }
}
