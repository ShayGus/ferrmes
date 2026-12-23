//! The objects of the running Python program, for a function in Rust that still needs them.

use serde::{Serialize, Serializer, de::DeserializeOwned};
use serde_json::{Value, json};

use super::{Call, HermesError, values::Object};

/// An object that stays in Python. Rust can read its fields, change them and call its methods.
#[derive(Clone)]
pub(in crate::gateway) struct Live<'a> {
    call: &'a Call,
    object: Object,
}

impl<'a> Live<'a> {
    /// What the function got as this argument, or a field of it, such as `event.source`.
    pub(in crate::gateway) fn argument(call: &'a Call, name: &str) -> Self {
        let object = Object::argument(name);
        Self { call, object }
    }

    /// A name of a module, such as `agent.i18n:t`. A test of Hermes can replace it.
    pub(in crate::gateway) fn name(call: &'a Call, name: &str) -> Self {
        let object = Object::name(name);
        Self { call, object }
    }

    /// Another name of a module, for the same call.
    pub(in crate::gateway) fn other(&self, name: &str) -> Self {
        Self::name(self.call, name)
    }

    /// The value of a field. The path can have dots, and an empty one is the object itself.
    pub(in crate::gateway) async fn field<T: DeserializeOwned>(
        &self,
        path: &str,
    ) -> Result<T, HermesError> {
        self.call.ask(json!({"on": self.object, "do": path})).await
    }

    /// The value of a field, or `None` if the object does not have it.
    pub(in crate::gateway) async fn known_field<T: DeserializeOwned>(
        &self,
        path: &str,
    ) -> Result<Option<T>, HermesError> {
        match self.field(path).await {
            Err(error) if error.is("builtins:AttributeError") => Ok(None),
            value => value,
        }
    }

    /// The object in a field. It is `None` for `None`, and when there is no such field.
    pub(in crate::gateway) async fn child(&self, path: &str) -> Result<Option<Self>, HermesError> {
        let object = self
            .call
            .ask::<Option<Object>>(json!({"on": self.object, "do": path, "keep": true}))
            .await;
        match object {
            Err(error) if error.is("builtins:AttributeError") => Ok(None),
            object => Ok(self.with(object?)),
        }
    }

    pub(in crate::gateway) async fn set(
        &self,
        field: &str,
        value: impl Serialize,
    ) -> Result<(), HermesError> {
        self.call("__setattr__", json!([field, value]), json!({}))
            .await
    }

    /// Calls a method, or with an empty name the object itself. It waits for an `async` function. `args` is a list,
    /// and `named` is an object with the arguments that have a name.
    pub(in crate::gateway) async fn call<T: DeserializeOwned>(
        &self,
        method: &str,
        args: Value,
        named: Value,
    ) -> Result<T, HermesError> {
        self.call.python(&self.object, method, args, named).await
    }

    /// Calls a method that makes an object, and leaves the object in Python.
    pub(in crate::gateway) async fn make(
        &self,
        method: &str,
        args: Value,
        named: Value,
    ) -> Result<Option<Self>, HermesError> {
        let request =
            json!({"on": self.object, "do": method, "args": args, "named": named, "keep": true});
        Ok(self.with(self.call.ask(request).await?))
    }

    fn with(&self, object: Option<Object>) -> Option<Self> {
        let call = self.call;
        object.map(|object| Self { call, object })
    }
}

impl Serialize for Live<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.object.serialize(serializer)
    }
}
