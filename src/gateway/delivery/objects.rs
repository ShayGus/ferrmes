//! Short ways to use the objects of Python.

use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::{Result, live::text_of};
use crate::gateway::rules::{Call, live::Live};

impl Live<'_> {
    /// The method of the object, or `None` when it has no such method.
    pub(super) async fn method(&self, name: &str) -> Result<Option<Self>> {
        let Some(method) = self.child(name).await? else {
            return Ok(None);
        };
        let is_callable = self.other("builtins:callable");
        let is_callable: bool = is_callable.call("", [&method]).await?;
        Ok(is_callable.then_some(method))
    }
}

/// Calls a Python function in another thread, because it works with files or with the database.
pub(super) async fn in_thread<T: DeserializeOwned>(
    call: &Call,
    function: &str,
    args: Value,
) -> Result<T> {
    in_thread_named(call, function, args, json!({})).await
}

pub(super) async fn in_thread_named<T: DeserializeOwned>(
    call: &Call,
    function: &str,
    args: Value,
    named: Value,
) -> Result<T> {
    let mut all = vec![json!(Live::name(call, function))];
    if let Value::Array(args) = args {
        all.extend(args);
    }
    let to_thread = Live::name(call, "asyncio:to_thread");
    to_thread.call_named("", all, named).await
}

/// A text in the language of the person.
pub(super) async fn translated(call: &Call, key: &str, values: Value) -> Result<String> {
    let translate = Live::name(call, "agent.i18n:t");
    translate.call_named("", json!([key]), values).await
}

/// How a value looks in a line of the log.
pub(super) fn shown(value: &Value) -> String {
    text_of(value)
}
