//! Short ways to use the objects of Python.

use serde::{Serialize, de::IgnoredAny};
use serde_json::{Value, json};

use super::{HermesError, live::Live};
use crate::python::is_true;

type Result<T> = std::result::Result<T, HermesError>;

impl Live<'_> {
    /// The method of the object, or `None` when it has no such method.
    pub async fn method(&self, name: &str) -> Result<Option<Self>> {
        let Some(method) = self.child(name).await? else {
            return Ok(None);
        };
        let is_callable = self.other("builtins:callable");
        let is_callable: bool = is_callable.call("", [&method]).await?;
        Ok(is_callable.then_some(method))
    }

    /// `bool(getattr(self, path, None))`.
    pub async fn is_on(&self, path: &str) -> Result<bool> {
        let value: Option<Value> = self.known_field(path).await?;
        Ok(value.is_some_and(|value| is_true(&value)))
    }

    /// Calls a method, or the object itself, and does not look at its answer.
    pub async fn run(&self, method: &str, args: impl Serialize) -> Result<()> {
        self.run_named(method, args, json!({})).await
    }

    /// The same with arguments that have a name.
    pub async fn run_named(&self, method: &str, args: impl Serialize, named: Value) -> Result<()> {
        let answer = self.call_named::<IgnoredAny>(method, args, named);
        answer.await.map(drop)
    }

    /// Whether the answer of a method, or of the object itself, counts as true.
    pub async fn says(&self, method: &str, args: impl Serialize) -> Result<bool> {
        Ok(is_true(&self.call(method, args).await?))
    }

    /// The things of a list, or of anything else that a `for` takes.
    pub async fn items(&self) -> Result<Vec<Self>> {
        let mut items = Vec::new();
        if let Some(list) = self.made_by("builtins:list", [self]).await? {
            for index in 0..list.length().await? {
                items.extend(list.item(index).await?);
            }
        }
        Ok(items)
    }
}

impl Live<'_> {
    /// `object[key]`.
    pub async fn value_of(&self, key: &str) -> Result<Value> {
        self.call("__getitem__", [key]).await
    }
}
