//! A call of the storage. All calls of the rooms have the same shape: the values that Rust checked, and the database.

use serde_json::Value;

use super::checks::clock;
use crate::gateway::{
    access::{ask::Done, dictionary::Dictionary},
    rules::{Call, live::Live},
};

/// The database that a function works in.
pub(super) fn placement(call: &Call) -> Value {
    call.get("placement").unwrap_or_default()
}

/// A call of the storage.
pub(super) struct Verb<'a> {
    pub(super) store: Live<'a>,
    /// The part of the storage and its function, such as `hosted_rooms.create_room`.
    path: String,
    args: Vec<Value>,
    named: Dictionary,
}

impl<'a> Verb<'a> {
    pub(super) fn new(call: &'a Call, part: &str, name: &str) -> Self {
        Self::of(
            Live::argument(call, "store"),
            placement(call),
            format!("{part}.{name}"),
        )
    }

    /// The same for a store that is not an argument.
    pub(super) fn of(store: Live<'a>, placement: Value, path: String) -> Self {
        let mut named = Dictionary::default();
        named.put("placement", placement);
        Self {
            store,
            path,
            args: Vec::new(),
            named,
        }
    }

    /// The next argument without a name.
    pub(super) fn on(mut self, value: impl Into<Value>) -> Self {
        self.args.push(value.into());
        self
    }

    pub(super) fn with(mut self, name: &str, value: impl Into<Value>) -> Self {
        self.named.put(name, value);
        self
    }

    pub(super) async fn with_time(self, now: &Value) -> Done<Self> {
        let now = clock(&self.store, now).await?;
        Ok(self.with("now", now))
    }

    pub(super) async fn run(self) -> Done<Option<Live<'a>>> {
        let named = self.named.into();
        self.store.make_named(&self.path, self.args, named).await
    }
}
