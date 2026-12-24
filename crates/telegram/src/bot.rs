//! The bot: one method for each thing that Telegram can do.

use std::sync::{Mutex, PoisonError};

use bytes::Bytes;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde_json::Value;

use super::{
    client::{Client, OwnLimits},
    error::{Kind, TelegramError},
    form::Field,
    methods::{self, Question, Wrong},
    things::{self, Part, Thing},
    wire::Wire,
};

/// These letters stay in the path of a file, as with `quote` of Python.
const IN_PATH: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'/')
    .remove(b'_')
    .remove(b'.')
    .remove(b'-')
    .remove(b'~');

/// Why a call gave no answer.
#[derive(Clone, Debug, PartialEq)]
pub enum Failure {
    /// The library does not take such a call.
    Wrong(Wrong),
    Telegram(TelegramError),
}

impl From<Wrong> for Failure {
    fn from(wrong: Wrong) -> Self {
        Self::Wrong(wrong)
    }
}

impl From<TelegramError> for Failure {
    fn from(error: TelegramError) -> Self {
        Self::Telegram(error)
    }
}

/// One bot of Telegram.
pub struct Bot<W> {
    pub client: Client<W>,
    /// Who the bot is. It is known after the first `get_me`.
    me: Mutex<Option<Thing>>,
}

impl<W: Wire> Bot<W> {
    pub const fn new(client: Client<W>) -> Self {
        Self {
            client,
            me: Mutex::new(None),
        }
    }

    /// Who the bot is, if it asked already.
    pub fn me(&self) -> Option<Thing> {
        self.me
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Calls a method by its name in the library. `None` when there is no such method.
    pub async fn call(
        &self,
        name: &str,
        args: Vec<Field>,
        named: Vec<(String, Field)>,
    ) -> Option<Result<Part, Failure>> {
        let question = methods::question(name, args, named, self.client.settings.is_local).await?;
        Some(match question {
            Ok(question) => self.ask(question).await.map_err(Failure::from),
            Err(wrong) => Err(wrong.into()),
        })
    }

    async fn ask(&self, question: Question) -> Result<Part, TelegramError> {
        let Question {
            endpoint,
            form,
            limits,
            answer,
        } = question;
        let mut value = self.client.call(&endpoint, &form, limits).await?;
        if endpoint == "getFile" {
            self.whole_address(&mut value).await;
        }
        let answer = things::answer(answer, value);
        if let ("getMe", Part::Thing(me)) = (endpoint.as_str(), &answer) {
            *self.me.lock().unwrap_or_else(PoisonError::into_inner) = Some(me.clone());
        }
        Ok(answer)
    }

    /// Telegram gives only the last part of the address of a file. An own server can give a path on this computer.
    async fn whole_address(&self, file: &mut Value) {
        if let Some(Value::String(path)) = file.get_mut("file_path")
            && !path.is_empty()
            && !is_file(path).await
        {
            *path = self.client.file_address(path);
        }
    }

    /// Sends a request that the library does not know, such as a new one of Telegram. The answer stays as it is.
    pub async fn call_raw(
        &self,
        endpoint: &str,
        fields: Value,
        own: OwnLimits,
    ) -> Result<Value, Failure> {
        let question = methods::raw(endpoint, fields)?;
        let endpoint = &question.endpoint;
        let answer = self.client.call(endpoint, &question.form, own).await;
        Ok(answer.map_err(|error| {
            if error.kind != Kind::InvalidToken {
                return error;
            }
            // Telegram gives the same answer for a wrong token and for a name that it does not know.
            if self.me().is_some() {
                let text = format!("Endpoint '{endpoint}' not found in Bot API");
                TelegramError::new(Kind::EndPointNotFound, &text)
            } else {
                let text = format!(
                    "Either the bot token was rejected by Telegram or the endpoint '{endpoint}' does not exist."
                );
                TelegramError::new(Kind::InvalidToken, &text)
            }
        })?)
    }

    /// Loads the file that `getFile` gave.
    pub async fn load(&self, address: &str, own: OwnLimits) -> Result<Bytes, TelegramError> {
        if is_file(address).await {
            let content = tokio::fs::read(address).await;
            return content
                .map(Bytes::from)
                .map_err(|error| TelegramError::new(Kind::Telegram, &error.to_string()));
        }
        self.client.load(&quoted(address), own).await
    }
}

async fn is_file(path: &str) -> bool {
    tokio::fs::metadata(path).await.is_ok_and(|it| it.is_file())
}

/// A path without special letters, as in an address.
pub(crate) fn quoted_path(path: &str) -> String {
    utf8_percent_encode(path, IN_PATH).to_string()
}

/// The address with a path that has no special letters.
fn quoted(address: &str) -> String {
    let start = address.find("://").map_or(0, |scheme| scheme + 3);
    let Some(path) = address[start..].find('/').map(|slash| start + slash) else {
        return address.to_owned();
    };
    let end = address[path..]
        .find(['?', '#'])
        .map_or(address.len(), |end| path + end);
    let middle = quoted_path(&address[path..end]);
    format!("{}{middle}{}", &address[..path], &address[end..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_path_of_an_address_changes() {
        assert_eq!(
            quoted("https://a.org/file/bot1:x/photos/my cat%.png?a=b c"),
            "https://a.org/file/bot1%3Ax/photos/my%20cat%25.png?a=b c"
        );
        assert_eq!(quoted("https://a.org"), "https://a.org");
    }
}
