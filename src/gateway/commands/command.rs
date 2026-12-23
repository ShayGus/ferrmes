//! What each command of a chat app gets: the gateway, the message and the place where it came from.

use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};

use super::origin::Source;
use crate::gateway::rules::{Answer, Call, HermesError, live::Live, values::Record};

/// The result of a step that Python can break.
pub(super) type Step<T> = Result<T, HermesError>;

/// The answer of a command. `None` at its start leaves the command to Python.
pub(super) fn reply(answer: Step<String>) -> Option<Answer> {
    Some(Answer::result(answer))
}

/// A command that a person wrote in a chat app.
pub(super) struct Command<'a> {
    pub(super) gateway: Live<'a>,
    pub(super) event: Live<'a>,
    /// The place of the message, as the object of Python and with its fields.
    pub(super) source: Live<'a>,
    pub(super) from: Source,
}

impl<'a> Command<'a> {
    /// The command in `event`. It is `None` when the event is not a normal message.
    pub(super) fn of(call: &'a Call) -> Option<Self> {
        #[derive(Deserialize)]
        struct Event {
            source: Record<Source>,
        }
        let event: Record<Event> = call.get("event")?;
        Some(Self {
            gateway: Live::argument(call, "self"),
            event: Live::argument(call, "event"),
            source: Live::argument(call, "event.source"),
            from: event.fields.source.fields,
        })
    }

    /// The same for a function that gets only the source of the message.
    pub(super) fn from_source(call: &'a Call) -> Option<Self> {
        Some(Self {
            gateway: Live::argument(call, "self"),
            event: Live::argument(call, "source"),
            source: Live::argument(call, "source"),
            from: Source::argument(call, "source")?,
        })
    }

    /// What the person wrote after the name of the command.
    pub(super) async fn args(&self) -> Step<String> {
        let args: String = self
            .event
            .call("get_command_args", json!([]), json!({}))
            .await?;
        Ok(args.trim().to_owned())
    }

    /// The chat of the person. A new person gets a new one.
    pub(super) async fn chat(&self) -> Step<Chat<'a>> {
        let entry = self
            .gateway
            .make(
                "async_session_store.get_or_create_session",
                json!([self.source]),
                json!({}),
            )
            .await?;
        let entry = entry
            .ok_or_else(|| HermesError::new("builtins:RuntimeError", "the message has no chat"))?;
        let id = entry.field("session_id").await?;
        Ok(Chat { entry, id })
    }

    pub(super) async fn chat_key(&self) -> Step<Value> {
        self.gateway
            .call("_session_key_for_source", json!([self.source]), json!({}))
            .await
    }

    /// Calls a method of the gateway with plain arguments.
    pub(super) async fn ask<T: DeserializeOwned>(&self, method: &str, args: Value) -> Step<T> {
        self.gateway.call(method, args, json!({})).await
    }

    /// Calls a function of a module, such as `agent.i18n:t`.
    pub(super) async fn function<T: DeserializeOwned>(&self, name: &str, args: Value) -> Step<T> {
        self.gateway.other(name).call("", args, json!({})).await
    }

    /// Calls a function of a module or a method in another thread, because it waits for a file or for the database.
    pub(super) async fn off_loop<T: DeserializeOwned>(&self, args: Value) -> Step<T> {
        self.function("asyncio:to_thread", args).await
    }

    /// The text of a key in the language of the person. `values` has what stands in its gaps.
    pub(super) async fn text(&self, key: &str, values: Value) -> Step<String> {
        text(&self.gateway, key, values).await
    }

    /// The answer when the database cannot be used.
    pub(super) async fn no_database(&self) -> Step<String> {
        self.ask("_session_db_unavailable_reply", json!([])).await
    }

    /// Writes a line into the log of the gateway. `args` begins with the text.
    pub(super) async fn log(
        &self,
        level: &str,
        args: Value,
        error: Option<&HermesError>,
    ) -> Step<()> {
        let logger = self.gateway.other("gateway.slash_commands:logger");
        let named = error.map_or_else(|| json!({}), |error| json!({"exc_info": error}));
        logger.call::<Value>(level, args, named).await.map(drop)
    }
}

/// The text of a key in the language of the person. `values` has what stands in its gaps.
pub(super) async fn text(any: &Live<'_>, key: &str, values: Value) -> Step<String> {
    any.other("agent.i18n:t")
        .call("", json!([key]), values)
        .await
}

/// Whether `except class:` catches the error.
pub(super) async fn is_a(any: &Live<'_>, error: &HermesError, class: &str) -> Step<bool> {
    if error.is(class) {
        return Ok(true);
    }
    let args = json!([error, any.other(class)]);
    any.other("builtins:isinstance")
        .call("", args, json!({}))
        .await
}

/// A chat, as the list of the running chats has it.
pub(super) struct Chat<'a> {
    pub(super) entry: Live<'a>,
    pub(super) id: Value,
}

/// The number at the start of a command, as `int(text)` reads it.
pub(super) fn whole_number(text: &str) -> Option<i64> {
    let digits = text.trim();
    let (sign, digits) = match digits.strip_prefix('-') {
        Some(digits) => (-1, digits),
        None => (1, digits.strip_prefix('+').unwrap_or(digits)),
    };
    let mut number = 0_i64;
    for group in digits.split('_') {
        if group.is_empty() {
            return None;
        }
        for digit in group.chars() {
            let digit = i64::from(digit.to_digit(10)?);
            number = number.saturating_mul(10).saturating_add(digit);
        }
    }
    Some(sign * number)
}

#[cfg(test)]
mod tests {
    use super::whole_number;

    #[test]
    fn a_number_is_read_as_in_python() {
        for (text, number) in [
            ("3", Some(3)),
            (" +1_000 ", Some(1000)),
            ("-2", Some(-2)),
            ("99999999999999999999", Some(i64::MAX)),
            ("1__0", None),
            ("_1", None),
            ("--1", None),
            ("1.5", None),
            ("", None),
        ] {
            assert_eq!(whole_number(text), number, "{text:?}");
        }
    }
}
