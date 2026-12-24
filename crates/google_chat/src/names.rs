//! The names of the Python libraries of Google that Hermes uses. The rules of the chat app call them as before.

mod events;
mod logins;
mod service;

use std::sync::Arc;

use ferrmes_objects::{Error, Names, Val};

use self::{logins::Keys, service::Head};
use crate::{chat::Chat, web::Problem};

/// All names of this package.
pub const NAMES: &[Names] = &[events::NAMES, logins::NAMES, service::NAMES];

/// The error that the Python libraries raise for a problem.
fn raised(problem: Problem) -> Error {
    match problem {
        Problem::Answer { status, text } => Error::new("googleapiclient.errors:HttpError", text)
            .with("status_code", status)
            .with("resp", Val::object(Head(status))),
        Problem::Login(text) => Error::new("google.auth.exceptions:RefreshError", text),
        Problem::TimeOut => Error::new("builtins:TimeoutError", "timed out"),
        Problem::Connection(text) => Error::new("builtins:ConnectionError", text),
        Problem::Request(text) => Error::new("builtins:TypeError", text),
    }
}

/// The error for the content of a file that is not a login.
fn wrong_file(class: &str, problem: Problem) -> Error {
    match problem {
        Problem::Login(text) => Error::new(class, text),
        other => raised(other),
    }
}

/// The connection of the login in an argument.
fn chat_of(login: &Val) -> Result<Arc<Chat>, Error> {
    let keys = login.as_object::<Keys>();
    let keys = keys.ok_or_else(|| wrong_type("this is no login of Google"))?;
    Ok(Arc::clone(&keys.0))
}

fn wrong_type(text: &str) -> Error {
    Error::new("builtins:TypeError", text)
}

/// The texts of a list, for example of the permissions.
fn texts(list: Option<&Val>) -> Vec<String> {
    let list = list.and_then(Val::to_json);
    let list = list.as_ref().and_then(|list| list.as_array());
    let texts = list.into_iter().flatten().filter_map(|text| text.as_str());
    texts.map(str::to_owned).collect()
}
