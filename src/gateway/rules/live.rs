//! The objects of the running Python program, for a function in Rust that still needs them.

use serde::{
    Serialize, Serializer,
    de::{DeserializeOwned, IgnoredAny},
};
use serde_json::{Value, json};

use super::{
    Call, HermesError, next_number,
    values::{Object, Tuple},
};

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

    /// The same for an argument that can be `None`.
    pub(in crate::gateway) fn optional(call: &'a Call, name: &str) -> Option<Self> {
        let value: Value = call.get(name)?;
        (!value.is_null()).then(|| Self::argument(call, name))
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

    /// Another argument of the same call.
    pub(in crate::gateway) fn given(&self, name: &str) -> Self {
        Self::argument(self.call, name)
    }

    /// The same for an argument that can be `None`.
    pub(in crate::gateway) fn given_or_none(&self, name: &str) -> Option<Self> {
        Self::optional(self.call, name)
    }

    /// Calls a function of a module, such as `agent.i18n:t`.
    pub(in crate::gateway) async fn function<T: DeserializeOwned>(
        &self,
        name: &str,
        args: impl Serialize,
    ) -> Result<T, HermesError> {
        self.other(name).call("", args).await
    }

    /// Calls a function of a module that makes an object, and leaves the object in Python.
    pub(in crate::gateway) async fn made_by(
        &self,
        name: &str,
        args: impl Serialize,
    ) -> Result<Option<Self>, HermesError> {
        self.other(name).make("", args).await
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

    /// The object in a field that must be there.
    pub(in crate::gateway) async fn part(&self, path: &str) -> Result<Self, HermesError> {
        let part = self.child(path).await?;
        part.ok_or_else(|| {
            HermesError::new("builtins:AttributeError", format!("there is no {path}"))
        })
    }

    /// `object.path = value`.
    pub(in crate::gateway) async fn set(
        &self,
        path: &str,
        value: impl Serialize,
    ) -> Result<(), HermesError> {
        let (object, field) = path.rsplit_once('.').unwrap_or(("", path));
        let set = if object.is_empty() {
            "__setattr__"
        } else {
            &format!("{object}.__setattr__")
        };
        self.call(set, (field, value)).await
    }

    /// `object.path[key] = value`. An empty path is the object itself.
    pub(in crate::gateway) async fn put(
        &self,
        path: &str,
        key: impl Serialize,
        value: impl Serialize,
    ) -> Result<(), HermesError> {
        let set = if path.is_empty() {
            "__setitem__"
        } else {
            &format!("{path}.__setitem__")
        };
        self.call(set, (key, value)).await
    }

    /// Calls a method, or with an empty name the object itself. It waits for an `async` function. `args` is a tuple or
    /// a list.
    pub(in crate::gateway) async fn call<T: DeserializeOwned>(
        &self,
        method: &str,
        args: impl Serialize,
    ) -> Result<T, HermesError> {
        self.call_named(method, args, json!({})).await
    }

    /// The same with arguments that have a name.
    pub(in crate::gateway) async fn call_named<T: DeserializeOwned>(
        &self,
        method: &str,
        args: impl Serialize,
        named: Value,
    ) -> Result<T, HermesError> {
        let request = json!({"on": self.object, "do": method, "args": list(args)?, "named": named});
        self.call.ask(method, request).await.0
    }

    /// The object that a method makes and that must be there.
    pub(in crate::gateway) async fn part_of(
        &self,
        method: &str,
        args: impl Serialize,
    ) -> Result<Self, HermesError> {
        self.part_of_named(method, args, json!({})).await
    }

    /// The same with arguments that have a name.
    pub(in crate::gateway) async fn part_of_named(
        &self,
        method: &str,
        args: impl Serialize,
        named: Value,
    ) -> Result<Self, HermesError> {
        let part = self.make_named(method, args, named).await?;
        part.ok_or_else(|| {
            HermesError::new("builtins:AttributeError", format!("{method} gave nothing"))
        })
    }

    /// Calls a method that makes an object, and leaves the object in Python.
    pub(in crate::gateway) async fn make(
        &self,
        method: &str,
        args: impl Serialize,
    ) -> Result<Option<Self>, HermesError> {
        self.make_named(method, args, json!({})).await
    }

    /// The same with arguments that have a name.
    pub(in crate::gateway) async fn make_named(
        &self,
        method: &str,
        args: impl Serialize,
        named: Value,
    ) -> Result<Option<Self>, HermesError> {
        let request = json!({
            "on": self.object, "do": method, "args": list(args)?, "named": named, "as": "ref",
        });
        self.object(method, request).await
    }

    /// Starts an `async` method and leaves its work in Python, as `self.method(args)` without `await`.
    pub(in crate::gateway) async fn later(
        &self,
        method: &str,
        args: impl Serialize,
    ) -> Result<Option<Self>, HermesError> {
        self.later_named(method, args, json!({})).await
    }

    /// The same with arguments that have a name.
    pub(in crate::gateway) async fn later_named(
        &self,
        method: &str,
        args: impl Serialize,
        named: Value,
    ) -> Result<Option<Self>, HermesError> {
        let request = json!({
            "on": self.object, "do": method, "args": list(args)?, "named": named, "as": "later",
        });
        self.object(method, request).await
    }

    /// A function of Rust that Python can call, for example at the end of a commit. `name` is the name of the function
    /// in a function of Hermes, such as `gateway.session_mutations:write_mutation.<locals>.commit`. `known` has the
    /// arguments that Rust gives it now, and `parameters` has the names of those that Python gives it.
    pub(in crate::gateway) async fn callback(
        &self,
        name: &str,
        known: Value,
        parameters: &[&str],
    ) -> Result<Option<Self>, HermesError> {
        self.made_by("ferrmes_rules:RULES.inner", (name, known, parameters))
            .await
    }

    /// Does the work while a scope in a field is entered, as `with self.lock:` does in Python. An empty path is the
    /// object itself.
    pub(in crate::gateway) fn hold<'b, T: 'b>(
        &'b self,
        path: &'b str,
        work: impl Future<Output = Result<T, HermesError>> + 'b,
    ) -> impl Future<Output = Result<T, HermesError>> + 'b {
        let request = json!({"on": self.object, "do": path, "as": "scope"});
        self.scoped(path, request, Box::pin(work))
    }

    /// Does the work in a scope, as `with self.method(args):` does in Python. An error of the work goes to the scope
    /// too.
    pub(in crate::gateway) fn within<'b, T: 'b>(
        &'b self,
        method: &'b str,
        args: impl Serialize + 'b,
        work: impl Future<Output = Result<T, HermesError>> + 'b,
    ) -> impl Future<Output = Result<T, HermesError>> + 'b {
        self.within_named(method, args, json!({}), work)
    }

    /// The same with arguments that have a name.
    pub(in crate::gateway) fn within_named<'b, T: 'b>(
        &'b self,
        method: &'b str,
        args: impl Serialize + 'b,
        named: Value,
        work: impl Future<Output = Result<T, HermesError>> + 'b,
    ) -> impl Future<Output = Result<T, HermesError>> + 'b {
        // The work can be large, and this way each scope around it stays small.
        let work = Box::pin(work);
        async move {
            let request = json!({
                "on": self.object, "do": method, "args": list(args)?, "named": named, "as": "scope",
            });
            self.scoped(method, request, work).await
        }
    }

    async fn scoped<T>(
        &self,
        what: &str,
        request: Value,
        work: impl Future<Output = Result<T, HermesError>>,
    ) -> Result<T, HermesError> {
        let scope = self.enter(what, request).await?;
        scope.leave(work.await).await
    }

    /// Enters a scope that gives an object, as `with self.method(args) as object:` does in Python. The work with
    /// [`Scope::object`] ends with [`Scope::leave`].
    pub(in crate::gateway) async fn open(
        &self,
        method: &str,
        args: impl Serialize,
        named: Value,
    ) -> Result<Scope<'a>, HermesError> {
        let request = json!({
            "on": self.object, "do": method, "args": list(args)?, "named": named, "as": "scope",
        });
        self.enter(method, request).await
    }

    async fn enter(&self, what: &str, request: Value) -> Result<Scope<'a>, HermesError> {
        let (call, number) = (self.call, next_number());
        let (object, _) = call.ask_as::<Option<Object>>(number, what, request).await;
        let object = object?;
        Ok(Scope {
            call,
            number,
            object,
        })
    }

    /// Whether both are the same object, as with `is`.
    pub(in crate::gateway) async fn same(&self, other: &Self) -> Result<bool, HermesError> {
        self.function("operator:is_", (self, other)).await
    }

    /// Whether it is an object of one of these classes, such as `builtins:dict`.
    pub(in crate::gateway) async fn is_one_of(
        &self,
        classes: &[&str],
    ) -> Result<bool, HermesError> {
        let items: Vec<_> = classes.iter().map(|class| self.other(class)).collect();
        self.function("builtins:isinstance", (self, Tuple { items }))
            .await
    }

    /// Whether Python takes it for true, as in `if value:`.
    pub(in crate::gateway) async fn is_true(&self) -> Result<bool, HermesError> {
        self.function("builtins:bool", [self]).await
    }

    /// The number of the things in a list.
    pub(in crate::gateway) async fn length(&self) -> Result<usize, HermesError> {
        self.call("__len__", ()).await
    }

    /// A thing in a list or in a tuple, as an object. A task stays a task.
    pub(in crate::gateway) async fn item(&self, index: usize) -> Result<Option<Self>, HermesError> {
        self.later("__getitem__", [index]).await
    }

    /// The value of a thing in a list or in a tuple.
    pub(in crate::gateway) async fn value<T: DeserializeOwned>(
        &self,
        index: usize,
    ) -> Result<T, HermesError> {
        self.call("__getitem__", [index]).await
    }

    async fn object(&self, what: &str, request: Value) -> Result<Option<Self>, HermesError> {
        let call = self.call;
        let object: Option<Object> = call.ask(what, request).await.0?;
        Ok(object.map(|object| Self { call, object }))
    }
}

/// An open scope of Python. It ends with [`Scope::leave`], or when the function ends.
pub(in crate::gateway) struct Scope<'a> {
    call: &'a Call,
    number: u64,
    object: Option<Object>,
}

impl<'a> Scope<'a> {
    /// What Python has after the word `as`.
    pub(in crate::gateway) fn object(&self) -> Result<Live<'a>, HermesError> {
        let call = self.call;
        let object = self.object.clone();
        let object = object.map(|object| Live { call, object });
        object.ok_or_else(|| HermesError::new("builtins:AttributeError", "the scope gave nothing"))
    }

    /// Ends the scope with the result of the work. An error of the work goes to the scope too.
    pub(in crate::gateway) async fn leave<T>(
        self,
        done: Result<T, HermesError>,
    ) -> Result<T, HermesError> {
        let request = json!({"leave": self.number, "error": done.as_ref().err()});
        let what = "the end of a scope";
        let (left, _) = self.call.ask::<IgnoredAny>(what, request).await;
        left?;
        done
    }
}

/// The arguments of a call. `()` is an empty list.
fn list(args: impl Serialize) -> Result<Value, HermesError> {
    match serde_json::to_value(args) {
        Ok(Value::Null) => Ok(json!([])),
        Ok(args) => Ok(args),
        Err(error) => Err(HermesError::new("builtins:TypeError", error.to_string())),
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
