//! The classes of `slack_sdk` and `slack_bolt` as objects of the store, for the functions of Hermes.
//!
//! They have the names, the arguments and the errors of the Python classes. The work is that of [`Client`],
//! [`App`](crate::app::App) and [`Socket`](crate::socket::Socket).

mod bot;
mod web;

use ferrmes_objects::{Args, Error, Names, Native, Result, Val};

use crate::{
    client::{Answer, Named},
    error::Error as Problem,
};

/// All names of this package for the store.
pub static NAMES: Names = &[
    (
        "slack_sdk.web.async_client:AsyncWebClient",
        Native::Class {
            bases: &["slack_sdk.web.async_base_client:AsyncBaseClient"],
            make: |args, _| Box::pin(async move { web::WebClient::make(&args) }),
        },
    ),
    (
        "slack_sdk.errors:SlackClientError",
        Native::Error(&["builtins:Exception"]),
    ),
    (
        "slack_sdk.errors:SlackApiError",
        Native::Error(&["slack_sdk.errors:SlackClientError"]),
    ),
    (
        "slack_sdk.errors:SlackRequestError",
        Native::Error(&["slack_sdk.errors:SlackClientError"]),
    ),
    (
        "slack_bolt.error:BoltError",
        Native::Error(&["builtins:Exception"]),
    ),
    (
        bot::APP,
        Native::Class {
            bases: &[],
            make: |args, world| Box::pin(bot::Bot::make(args, world)),
        },
    ),
    ("slack_bolt.async_app:AsyncApp", Native::Same(bot::APP)),
    (
        bot::HANDLER,
        Native::Class {
            bases: &[
                "slack_bolt.adapter.socket_mode.async_base_handler:AsyncBaseSocketModeHandler",
            ],
            make: |args, _| Box::pin(async move { bot::Handler::make(&args) }),
        },
    ),
    (
        "slack_bolt.adapter.socket_mode.async_handler:AsyncSocketModeHandler",
        Native::Same(bot::HANDLER),
    ),
];

/// An error of a call as the error that Python raises. The one of Slack has the answer.
fn raised(problem: &Problem) -> Error {
    let error = Error::new(problem.kind.class(), problem.to_string());
    match problem.answer() {
        Some(answer) => error.with("response", web::Response::of(answer)),
        None => error,
    }
}

fn wrong_type(text: impl Into<String>) -> Error {
    Error::new("builtins:TypeError", text.into())
}

fn wrong_value(text: &str) -> Error {
    Error::new("builtins:ValueError", text)
}

/// The arguments with a name as JSON.
fn as_json(named: &[(String, Val)]) -> Result<Named> {
    let json = named.iter().map(|(name, value)| {
        let json = value.to_json();
        let json = json.ok_or_else(|| wrong_type(format!("{name} is not JSON serializable")))?;
        Ok((name.clone(), json))
    });
    json.collect()
}

/// `value[name]` of a dictionary, or nothing for `None`.
fn field(value: &Val, name: &str) -> Option<Val> {
    match value {
        Val::Dict(dict) => dict.get(name).filter(|value| !value.is_none()),
        _ => None,
    }
}

/// An argument that is a text, or nothing.
fn text(args: &Args, place: usize, name: &str) -> Option<String> {
    Some(args.get(place, name)?.text()?.to_owned())
}

/// An answer of Slack, or the error that Python raises for it.
fn given(answer: std::result::Result<Answer, Problem>) -> Result {
    match answer {
        Ok(answer) => Ok(web::Response::of(&answer)),
        Err(problem) => Err(raised(&problem)),
    }
}
