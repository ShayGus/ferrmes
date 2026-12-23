//! The answers to HTTP requests, and the calls of Python that this folder needs.

use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};

use crate::gateway::rules::{
    Answer, Call, HermesError,
    values::{Object, PlainRef},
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

/// An object of Python as the answer.
impl From<Object> for Halt {
    fn from(object: Object) -> Self {
        Self::Done(Box::new(object.into()))
    }
}

/// The end of a [`Rule::flow`](crate::gateway::rules::Rule::flow).
pub(super) fn finish(result: Result<impl Into<Answer>, Halt>) -> Option<Answer> {
    match result {
        Ok(answer) => Some(answer.into()),
        Err(Halt::Done(answer)) => Some(*answer),
        Err(Halt::ForPython) => None,
    }
}

/// `value` if there is one. Otherwise Python does the work.
pub(super) fn or_python<T>(value: Option<T>) -> Result<T, Halt> {
    value.ok_or(Halt::ForPython)
}

/// The result of a function that Python calls when it gets this value.
#[derive(Serialize)]
pub(super) struct Made<A, N> {
    #[serde(rename = "$new")]
    function: &'static str,
    args: A,
    named: N,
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

/// The result of a method, for an argument of another call. The object that the method belongs to, and the result, stay
/// in Python.
pub(super) fn result_of(object: impl Serialize, method: &str, args: Value) -> Value {
    let mut all = vec![json!(Made::by(
        "builtins:getattr",
        (object, method),
        json!({})
    ))];
    if let Value::Array(args) = args {
        all.extend(args);
    }
    json!(Made::by("operator:call", all, json!({})))
}

/// Calls a function outside the gateway, such as `os.path:expandvars`.
pub(super) async fn ask<T: DeserializeOwned>(
    call: &Call,
    function: &str,
    args: Value,
) -> Result<T, HermesError> {
    let function = Object::global(function);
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

/// Does the work inside a `with` block of Python.
pub(super) async fn within<T>(
    call: &Call,
    scope: &Object,
    work: impl Future<Output = T>,
) -> Result<T, HermesError> {
    call.python::<Value>(scope, "__enter__", json!([]), json!({}))
        .await?;
    let result = work.await;
    let nothing = json!([null, null, null]);
    call.python::<Value>(scope, "__exit__", nothing, json!({}))
        .await?;
    Ok(result)
}
