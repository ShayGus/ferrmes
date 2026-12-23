//! Short ways to use the objects of Python.

use serde::{
    Serialize,
    de::{DeserializeOwned, IgnoredAny},
};
use serde_json::{Map, Value, json};

use super::{Result, live::text_of, values::is_true};
use crate::gateway::rules::{Call, live::Live, values::Tuple};

impl Live<'_> {
    /// The method of the object, or `None` when it has no such method.
    pub(in crate::gateway) async fn method(&self, name: &str) -> Result<Option<Self>> {
        let Some(method) = self.child(name).await? else {
            return Ok(None);
        };
        let is_callable = self.other("builtins:callable");
        let is_callable: bool = is_callable.call("", [&method]).await?;
        Ok(is_callable.then_some(method))
    }

    /// `bool(getattr(self, path, None))`.
    pub(in crate::gateway) async fn is_on(&self, path: &str) -> Result<bool> {
        let value: Option<Value> = self.known_field(path).await?;
        Ok(value.is_some_and(|value| is_true(&value)))
    }

    /// Calls a method, or the object itself, and does not look at its answer.
    pub(super) async fn run(&self, method: &str, args: impl Serialize) -> Result<()> {
        self.run_named(method, args, json!({})).await
    }

    /// The same with arguments that have a name.
    pub(super) async fn run_named(
        &self,
        method: &str,
        args: impl Serialize,
        named: Value,
    ) -> Result<()> {
        let answer = self.call_named::<IgnoredAny>(method, args, named);
        answer.await.map(drop)
    }

    /// Whether the answer of a method, or of the object itself, counts as true.
    pub(in crate::gateway) async fn says(
        &self,
        method: &str,
        args: impl Serialize,
    ) -> Result<bool> {
        Ok(is_true(&self.call(method, args).await?))
    }

    /// The things of a list, or of anything else that a `for` takes.
    pub(in crate::gateway) async fn items(&self) -> Result<Vec<Self>> {
        let mut items = Vec::new();
        if let Some(list) = self.made_by("builtins:list", [self]).await? {
            for index in 0..list.length().await? {
                items.extend(list.item(index).await?);
            }
        }
        Ok(items)
    }
}

/// The same fields of all things in a list, with only one look at Python.
pub(in crate::gateway) async fn fields_of<T: DeserializeOwned>(
    list: &Live<'_>,
    names: &[&str],
) -> Result<Vec<T>> {
    let fields = list.made_by("operator:attrgetter", names).await?;
    let all = list.made_by("builtins:map", (fields, list)).await?;
    let rows: Vec<Tuple<T>> = list.function("builtins:list", [all]).await?;
    Ok(rows.into_iter().map(|row| row.items).collect())
}

/// Whether an adapter says that a message did not go out. It is `gateway.run_shutdown:_send_failed` of Hermes.
pub(super) async fn is_refused(result: Option<&Live<'_>>) -> Result<bool> {
    let Some(result) = result else {
        return Ok(false);
    };
    Ok(result.known_field("success").await? == Some(Value::Bool(false)))
}

/// Why the message did not go out. It is `gateway.run_shutdown:_send_error` of Hermes.
pub(super) async fn error_of(result: &Live<'_>) -> Result<String> {
    let error: Option<Value> = result.known_field("error").await?;
    let error = error.unwrap_or_else(|| "send returned success=False".into());
    Ok(shown(&error))
}

/// Calls a Python function in another thread, because it works with files or with the database.
pub(in crate::gateway) async fn in_thread<T: DeserializeOwned>(
    call: &Call,
    function: &str,
    args: Value,
) -> Result<T> {
    in_thread_named(call, function, args, json!({})).await
}

pub(in crate::gateway) async fn in_thread_named<T: DeserializeOwned>(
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
pub(in crate::gateway) async fn translated(
    any: &Live<'_>,
    key: &str,
    values: Value,
) -> Result<String> {
    let translate = any.other("agent.i18n:t");
    translate.call_named("", [key], values).await
}

/// How a value looks in a line of the log.
pub(in crate::gateway) fn shown(value: &Value) -> String {
    text_of(value)
}

/// `await asyncio.to_thread(object.method, args)`.
pub(in crate::gateway) async fn method_in_thread<'a>(
    object: &Live<'a>,
    method: &str,
    args: Value,
) -> Result<Option<Live<'a>>> {
    let mut all = vec![json!(object.part(method).await?)];
    if let Value::Array(args) = args {
        all.extend(args);
    }
    object.made_by("asyncio:to_thread", all).await
}

/// `str(content.get(name) or "")`.
pub(super) fn said(content: &Map<String, Value>, name: &str) -> String {
    let value = content.get(name).filter(|value| is_true(value));
    value.map_or_default(shown)
}

/// `repr(value)`.
pub(in crate::gateway) async fn quoted(any: &Live<'_>, value: impl Serialize) -> Result<String> {
    any.function("builtins:repr", [json!(value)]).await
}

/// `content[name] = value`.
pub(super) async fn put(content: &Live<'_>, name: &str, value: impl Serialize) -> Result<()> {
    let item = (name, json!(value));
    content.call::<Value>("__setitem__", item).await.map(drop)
}
