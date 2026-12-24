//! The answers to HTTP requests, and the calls of Python that this folder needs.

use std::panic::Location;

use serde::{Deserialize, Serialize, Serializer, de::DeserializeOwned, ser::SerializeMap};
use serde_json::{Value, json};

use crate::rules::{
    Answer, Call, HermesError,
    live::Live,
    values::{Member, NEW, Object, PlainRef, Tuple},
};

/// An answer with a JSON body.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Reply {
    pub(super) status: u16,
    pub(super) body: Value,
}

impl Reply {
    pub(super) fn new(status: u16, body: Value) -> Self {
        Self { status, body }
    }

    /// `{"error": text}`.
    /// `gateway.platforms.webhook:_json_error` of Hermes.
    pub(super) fn error(status: u16, text: impl Into<Value>) -> Self {
        Self::new(status, json!({"error": text.into()}))
    }

    /// The answer as the object that `aiohttp` sends.
    pub(super) fn response(&self) -> Made<(PlainRef<'_>,), Value> {
        Made::by(
            "aiohttp.web:json_response",
            (PlainRef(&self.body),),
            json!({"status": self.status}),
        )
    }
}

impl From<Reply> for Answer {
    fn from(reply: Reply) -> Self {
        // To write a value of JSON as JSON cannot fail.
        Self::of(&reply.response()).unwrap_or_else(|| Value::Null.into())
    }
}

/// The state of Hermes refuses the work. The reason is a short code.
pub(super) fn refusal(reason: &str, field: Option<&str>, detail: Option<&str>) -> HermesError {
    HermesError::new("persistence.core.errors:AuthorityRefusal", reason)
        .with("reason", reason)
        .with("field", field)
        .with("detail", detail)
}

/// Why a function ends before its last step.
pub(super) enum Halt {
    /// Rust cannot do it for these values. Python does all of it, so nothing may have changed before.
    ForPython,
    /// The answer is there already, for example a refusal.
    Done(Box<Answer>),
}

impl From<HermesError> for Halt {
    fn from(error: HermesError) -> Self {
        Self::Done(Box::new(Answer::raises(error)))
    }
}

impl From<Reply> for Halt {
    fn from(reply: Reply) -> Self {
        Self::Done(Box::new(reply.into()))
    }
}

/// A refusal that Python makes, or that it gave.
impl From<Value> for Halt {
    fn from(answer: Value) -> Self {
        Self::Done(Box::new(answer.into()))
    }
}

/// An object of Python as the answer.
impl From<Object> for Halt {
    fn from(object: Object) -> Self {
        Self::Done(Box::new(object.into()))
    }
}

/// The end of a [`Rule::flow`](crate::rules::Rule::flow).
pub(super) fn finish(result: Result<impl Into<Answer>, Halt>) -> Option<Answer> {
    match result {
        Ok(answer) => Some(answer.into()),
        Err(Halt::Done(answer)) => Some(*answer),
        Err(Halt::ForPython) => None,
    }
}

/// `value` if there is one. Otherwise Python does the work.
#[track_caller]
pub(super) fn or_python<T>(value: Option<T>) -> Result<T, Halt> {
    if value.is_none() {
        tracing::debug!(place = %Location::caller(), "Rust cannot read this");
    }
    value.ok_or(Halt::ForPython)
}

/// The result of a call that changes nothing. Rust cannot hold each text of Python, and then Python does the work.
pub(super) fn readable<T>(result: Result<T, HermesError>) -> Result<T, Halt> {
    result.map_err(|error| {
        if error.is("builtins:RuntimeError") {
            Halt::ForPython
        } else {
            error.into()
        }
    })
}

/// A word from a list of words. Hermes gives some of them as a member of an enumeration, and some as a text.
#[derive(Deserialize)]
#[serde(untagged)]
pub(super) enum Word {
    Member(Member<String>),
    Text(String),
}

impl Word {
    pub(super) fn text(self) -> String {
        match self {
            Self::Member(member) => member.value,
            Self::Text(text) => text,
        }
    }
}

/// The result of a function that Python calls when it gets this value.
pub(super) struct Made<A, N> {
    function: &'static str,
    args: A,
    named: N,
}

impl<A: Serialize, N: Serialize> Serialize for Made<A, N> {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        let mut call = to.serialize_map(Some(3))?;
        call.serialize_entry(NEW.as_str(), self.function)?;
        call.serialize_entry("args", &self.args)?;
        call.serialize_entry("named", &self.named)?;
        call.end()
    }
}

impl<A, N> Made<A, N> {
    pub(super) fn by(function: &'static str, args: A, named: N) -> Self {
        Self {
            function,
            args,
            named,
        }
    }
}

/// A field or a method of an object, as an argument for Python.
pub(super) fn part_of(object: impl Serialize, path: &str) -> Value {
    let find = Made::by("operator:attrgetter", [path], json!({}));
    json!(Made::by("operator:call", json!([find, object]), json!({})))
}

/// The result of a method that Python calls when it gets this value. `args` is a list.
pub(super) fn later(object: impl Serialize, method: &str, args: Value, named: Value) -> Value {
    let mut all = vec![part_of(object, method)];
    if let Value::Array(args) = args {
        all.extend(args);
    }
    json!(Made::by("operator:call", all, named))
}

/// Makes all these calls, see [`later`]. Nothing else can happen in the event loop between them.
pub(super) async fn together(call: &Call, calls: Vec<Value>) -> Result<(), HermesError> {
    ask::<usize>(call, "builtins:len", json!([calls])).await?;
    Ok(())
}

/// The results of all these calls, see [`later`]. They need only one step.
pub(super) async fn all_of<const N: usize>(
    call: &Call,
    calls: [Value; N],
) -> Result<[Value; N], HermesError> {
    let calls: Vec<_> = calls.into();
    let all: Vec<Value> = ask(call, "builtins:list", json!([calls])).await?;
    all.try_into()
        .map_err(|_| HermesError::new("builtins:TypeError", "Python gave another list"))
}

/// Calls a function outside the gateway, such as `os.path:expandvars`.
pub(super) async fn ask<T: DeserializeOwned>(
    call: &Call,
    function: &str,
    args: Value,
) -> Result<T, HermesError> {
    let function = Object::name(function);
    call.python(&function, "", args, json!({})).await
}

/// Calls a method of an argument, such as `self` or `self._routes`.
pub(super) async fn tell<T: DeserializeOwned>(
    call: &Call,
    object: &str,
    method: &str,
    args: Value,
) -> Result<T, HermesError> {
    let object = Object::argument(object);
    call.python(&object, method, args, json!({})).await
}

/// Whether an `except` with this class takes the error. `classes` is a class, or a tuple of classes.
pub(super) async fn is_a(call: &Call, error: &HermesError, classes: impl Serialize) -> bool {
    let class = Object::name(error.class());
    let is_a = ask(call, "builtins:issubclass", json!([class, classes])).await;
    is_a.unwrap_or_default()
}

/// The text of an error as Python writes it. The class of the error can have its own way.
pub(super) async fn text_of(call: &Call, error: &HermesError) -> String {
    let text = ask(call, "builtins:str", json!([error])).await;
    text.unwrap_or_else(|_| error.text())
}

/// A line in the log about an error that nobody expected, with the place where it happened.
pub(super) async fn log_error(
    call: &Call,
    line: impl Serialize,
    error: &HermesError,
) -> Result<(), HermesError> {
    let named = json!({"exc_info": error});
    Live::name(call, "gateway.platforms.api_server:logger")
        .call_named("error", line, named)
        .await
}

/// The names of the profiles that this gateway serves.
pub(super) async fn served_profiles(call: &Call) -> Result<Vec<String>, HermesError> {
    let list = Object::name("hermes_cli.profiles:profiles_to_serve");
    let profiles: Vec<Tuple<(String, Value)>> = call
        .python(&list, "", json!([]), json!({"multiplex": true}))
        .await?;
    let names = profiles.into_iter().map(|profile| profile.items.0);
    Ok(names.collect())
}

/// The result of a function that Python calls when it gets this value. `args` is a list.
pub(super) fn made(function: &'static str, args: Value) -> Value {
    json!(Made::by(function, args, json!({})))
}
