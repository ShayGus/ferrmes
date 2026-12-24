//! Email: the bot reads a mailbox with IMAP and answers with SMTP. It is `plugins/platforms/email` of Hermes.
//!
//! The libraries of Python keep the connections and read the form of a mail (MIME). The rules around them are here.

mod incoming;
mod mailbox;
mod outgoing;
mod run;
mod sender;
mod servers;
mod standalone;
mod text;

use serde_json::Value;

use crate::gateway::{
    commands::step::Step,
    rules::{HermesError, Rule, live::Live},
};

/// A function of the chat app.
macro_rules! app {
    ($name:literal, |$bot:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        $crate::gateway::rules::macros::flow!(
            concat!("plugins.platforms.email.adapter:EmailAdapter.", $name),
            |call $(, $param: $type)*| async move {
                let $bot = &$crate::gateway::rules::live::Live::argument(call, "self");
                $work.await
            }
        )
    };
}

/// A function beside the class.
macro_rules! file {
    ($name:literal, |$any:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        $crate::gateway::rules::macros::flow!(
            concat!("plugins.platforms.email.adapter:", $name),
            |call $(, $param: $type)*| async move {
                let $any = &$crate::gateway::rules::live::Live::name(call, "builtins:str");
                $work.await
            }
        )
    };
}

use {app, file};

pub(in crate::gateway) const RULES: &[&[Rule]] = &[
    incoming::RULES,
    mailbox::RULES,
    outgoing::RULES,
    run::RULES,
    sender::RULES,
    servers::RULES,
    standalone::RULES,
    text::RULES,
];

/// A name that the file of Hermes sees.
fn own<'a>(any: &Live<'a>, name: &str) -> Live<'a> {
    any.other(&format!("plugins.platforms.email.adapter:{name}"))
}

/// A setting of this profile that can be a secret. An absent one is an empty text.
async fn secret(any: &Live<'_>, name: &str) -> Step<String> {
    own(any, "_get_secret").call("", (name, "")).await
}

/// `str(value)`.
async fn say(any: &Live<'_>, value: &Value) -> Step<String> {
    match value {
        Value::String(text) => Ok(text.clone()),
        value => any.function("builtins:str", [value]).await,
    }
}

/// The text of an error. An error of a mail server holds the bytes of the answer, and Python knows their form.
async fn said(any: &Live<'_>, error: &HermesError) -> Step<String> {
    any.function("builtins:str", [error]).await
}

/// A short sum of an address for the log.
async fn hidden(any: &Live<'_>, address: &str) -> Step<String> {
    own(any, "hash_for_log").call("", [address]).await
}
