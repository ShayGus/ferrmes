//! What each command of a chat app gets: the gateway, the message and the place where it came from.

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};

use super::{
    origin::Source,
    step::{Step, except},
};
use crate::gateway::{
    python::strip,
    rules::{Call, HermesError, live::Live, values::Record},
};

/// Where a person wrote a command: the gateway, and the source of the message.
#[derive(Clone)]
pub(super) struct Place<'a> {
    pub(super) gateway: Live<'a>,
    /// The source, as the object of Python.
    pub(super) source: Live<'a>,
    /// The fields of the source.
    pub(super) from: Source,
}

impl<'a> Place<'a> {
    /// The place of the message in `event`.
    pub(super) async fn of_event(call: &'a Call) -> Option<Self> {
        #[derive(Deserialize)]
        struct Event {
            source: Record<Source>,
        }
        let source = Live::argument(call, "event.source");
        let from = match call.get::<Record<Event>>("event") {
            Some(event) => event.fields.source.fields,
            // Some tests of Hermes have only an object with the same fields.
            None => Source::read(&source).await.ok()?,
        };
        Some(Self {
            gateway: Live::argument(call, "self"),
            source,
            from,
        })
    }

    /// The place for a function that gets only the source of the message.
    pub(super) async fn of_source(call: &'a Call) -> Option<Self> {
        let source = Live::argument(call, "source");
        let from = match Source::argument(call, "source") {
            Some(from) => from,
            None => Source::read(&source).await.ok()?,
        };
        Some(Self {
            gateway: Live::argument(call, "self"),
            source,
            from,
        })
    }

    /// The place with the form of its source that the key of the chat uses.
    pub(super) async fn normal(self) -> Step<Self> {
        let change = self
            .gateway
            .child("_normalize_source_for_session_key")
            .await?;
        let source = self
            .gateway
            .other("asyncio:to_thread")
            .make("", (&change, &self.source))
            .await?
            .unwrap_or(self.source);
        let from = match except(source.field::<Record<Source>>("").await)? {
            Ok(from) => from.fields,
            Err(_) => Source::read(&source).await?,
        };
        Ok(Self {
            gateway: self.gateway,
            source,
            from,
        })
    }

    /// The message, as the object of Python.
    pub(super) fn event(&self) -> Live<'a> {
        self.gateway.given("event")
    }

    /// What the person wrote after the name of the command.
    pub(super) async fn args(&self) -> Step<String> {
        let args: Value = self.event().call("get_command_args", ()).await?;
        Ok(strip(args.as_str().unwrap_or_default()).to_owned())
    }

    /// The bot that got the message and that answers it.
    pub(super) async fn app(&self) -> Step<Option<Live<'a>>> {
        self.gateway
            .make("_delivery_adapter_for", [&self.source])
            .await
    }

    /// Who can use which commands here.
    pub(super) async fn policy(&self) -> Step<Live<'a>> {
        let policy = self
            .gateway
            .other("gateway.slash_access:policy_for_runner_source");
        policy.part_of("", (&self.gateway, &self.source)).await
    }

    /// An answer that the app deletes after a while.
    pub(super) async fn brief(&self, text: impl Serialize) -> Step<Value> {
        let class = "gateway.platforms.base:EphemeralReply";
        let reply = self.gateway.made_by(class, [text]).await?;
        Ok(json!(reply))
    }

    /// The same for the text of a key.
    pub(super) async fn brief_text(&self, key: &str, values: Value) -> Step<Value> {
        self.brief(self.text(key, values).await?).await
    }

    /// The chat of the person. A new person gets a new one.
    pub(super) async fn chat(&self) -> Step<Chat<'a>> {
        let entry = self
            .gateway
            .make("async_session_store.get_or_create_session", [&self.source])
            .await?;
        let entry = entry
            .ok_or_else(|| HermesError::new("builtins:RuntimeError", "the message has no chat"))?;
        let id = entry.known_field("session_id").await?;
        let id = id.unwrap_or_default();
        Ok(Chat { entry, id })
    }

    pub(super) async fn chat_key(&self) -> Step<Value> {
        self.gateway
            .call("_session_key_for_source", [&self.source])
            .await
    }

    /// Calls a method of the gateway with plain arguments.
    pub(super) async fn ask<T: DeserializeOwned>(
        &self,
        method: &str,
        args: impl Serialize,
    ) -> Step<T> {
        self.gateway.call(method, args).await
    }

    /// Calls a function of a module, such as `agent.i18n:t`.
    pub(super) async fn function<T: DeserializeOwned>(
        &self,
        name: &str,
        args: impl Serialize,
    ) -> Step<T> {
        self.gateway.other(name).call("", args).await
    }

    /// Calls a function in another thread, because it waits for a file or for the database. `args` begins with the
    /// function.
    pub(super) async fn off_loop<T: DeserializeOwned>(&self, args: impl Serialize) -> Step<T> {
        self.function("asyncio:to_thread", args).await
    }

    /// Does the work with the settings and the files of the profile that this chat belongs to.
    pub(super) async fn in_profile<T>(&self, work: impl Future<Output = Step<T>>) -> Step<T> {
        self.gateway
            .within("_profile_scope_for_source", [&self.source], work)
            .await
    }

    /// The text of a key in the language of the person. `values` has what stands in its gaps.
    pub(super) async fn text(&self, key: &str, values: Value) -> Step<String> {
        text(&self.gateway, key, values).await
    }

    /// The answer when the database cannot be used.
    pub(super) async fn no_database(&self) -> Step<String> {
        self.ask("_session_db_unavailable_reply", ()).await
    }
}

/// The text of a key in the language of the person. `values` has what stands in its gaps.
pub(super) async fn text(any: &Live<'_>, key: &str, values: Value) -> Step<String> {
    any.other("agent.i18n:t")
        .call_named("", [&key], values)
        .await
}

/// Calls a function of a module in another thread, because it waits for a file or for the net. What it makes stays in
/// Python.
pub(super) async fn apart<'a>(
    any: &Live<'a>,
    function: &str,
    named: Value,
) -> Step<Option<Live<'a>>> {
    any.other("asyncio:to_thread")
        .make_named("", [any.other(function)], named)
        .await
}

/// These fields of an object, each under the name that a function has for it.
pub(super) async fn fields(object: &Live<'_>, names: &[(&str, &str)]) -> Step<Value> {
    let mut values = json!({});
    for (name, field) in names {
        values[*name] = object.field(field).await?;
    }
    Ok(values)
}

/// Runs a command that the terminal has too, such as `/version`. The reply has `text` and `data`.
pub(super) async fn execute<'a>(any: &Live<'a>, command: &str, mut with: Value) -> Step<Live<'a>> {
    with["surface"] = "gateway".into();
    let context = any
        .other("hermes_cli.slash_exec:CommandContext")
        .make_named("", (), with)
        .await?;
    any.other("hermes_cli.slash_exec:execute_command")
        .part_of("", (command, &context))
        .await
}

/// The start of a text, for the answer.
pub(super) fn preview(text: &str) -> String {
    const LONGEST: usize = 60;
    match text.char_indices().nth(LONGEST) {
        Some((end, _)) => format!("{}...", &text[..end]),
        None => text.to_owned(),
    }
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
