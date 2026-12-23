//! The objects of the running Python program, for a function in Rust that still needs them.

use serde::{
    Serialize, Serializer,
    de::{DeserializeOwned, IgnoredAny},
};
use serde_json::{Value, json};

use super::{Call, HermesError, next_number, values::Object};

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
        let request = json!({"on": self.object, "do": path});
        self.call.ask(path, request).await.0
    }

    /// The value of a field, or `None` if the object does not have it.
    pub(in crate::gateway) async fn known_field<T: DeserializeOwned>(
        &self,
        path: &str,
    ) -> Result<Option<T>, HermesError> {
        known(self.field(path).await)
    }

    /// The object in a field. It is `None` for `None`, and when there is no such field.
    pub(in crate::gateway) async fn child(&self, path: &str) -> Result<Option<Self>, HermesError> {
        let request = json!({"on": self.object, "do": path, "as": "ref"});
        known(self.object(path, request).await)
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
            json!({"on": self.object, "do": method, "args": args, "named": named, "as": "ref"});
        self.object(method, request).await
    }

    /// The same for a result that Python could wait for, such as a task. Nobody waits for it here.
    pub(in crate::gateway) async fn task(
        &self,
        method: &str,
        args: Value,
    ) -> Result<Option<Self>, HermesError> {
        let request =
            json!({"on": self.object, "do": method, "args": args, "named": {}, "as": "task"});
        self.object(method, request).await
    }

    /// Calls a method that gives a scope, and enters it as `with` does in Python. Python leaves it at
    /// [`Scope::leave`], or when the function ends for another reason, also after a cancel.
    pub(in crate::gateway) async fn enter(
        &self,
        method: &str,
        args: Value,
        named: Value,
    ) -> Result<Scope<'a>, HermesError> {
        let request =
            json!({"on": self.object, "do": method, "args": args, "named": named, "as": "scope"});
        self.scope(method, request).await
    }

    /// Enters the object itself, for example a store. See [`Live::enter`].
    pub(in crate::gateway) async fn hold(&self) -> Result<Scope<'a>, HermesError> {
        let request = json!({"on": self.object, "do": "", "as": "scope"});
        self.scope("__enter__", request).await
    }

    async fn scope(&self, method: &str, request: Value) -> Result<Scope<'a>, HermesError> {
        let (call, number) = (self.call, next_number());
        let (entered, _) = call.ask_as::<IgnoredAny>(number, method, request).await;
        entered.map(|_| Scope { call, number })
    }

    /// The number of the things in a list.
    pub(in crate::gateway) async fn length(&self) -> Result<usize, HermesError> {
        self.call("__len__", json!([]), json!({})).await
    }

    /// A thing in a list or in a tuple, as an object.
    pub(in crate::gateway) async fn item(&self, index: usize) -> Result<Option<Self>, HermesError> {
        self.make("__getitem__", json!([index]), json!({})).await
    }

    /// The value of a thing in a list or in a tuple.
    pub(in crate::gateway) async fn value<T: DeserializeOwned>(
        &self,
        index: usize,
    ) -> Result<T, HermesError> {
        self.call("__getitem__", json!([index]), json!({})).await
    }

    async fn object(&self, what: &str, request: Value) -> Result<Option<Self>, HermesError> {
        let call = self.call;
        let object: Option<Object> = call.ask(what, request).await.0?;
        Ok(object.map(|object| Self { call, object }))
    }
}

/// `None` in place of the error that says that an object does not have a field.
fn known<T>(field: Result<Option<T>, HermesError>) -> Result<Option<T>, HermesError> {
    match field {
        Err(error) if error.is("builtins:AttributeError") => Ok(None),
        field => field,
    }
}

impl Serialize for Live<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.object.serialize(serializer)
    }
}

/// A `with` of Python that Rust entered.
pub(in crate::gateway) struct Scope<'a> {
    call: &'a Call,
    number: u64,
}

impl Scope<'_> {
    pub(in crate::gateway) async fn leave(self) -> Result<(), HermesError> {
        let request = json!({"leave": self.number});
        let (left, _) = self
            .call
            .ask::<IgnoredAny>("the end of a scope", request)
            .await;
        left.map(drop)
    }
}
