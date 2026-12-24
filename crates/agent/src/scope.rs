//! The state of `hermes_scope`: the home, the passwords and the rights of the profile that the current work is for.
//!
//! Both programs have it in a context variable, and both read it very often. The value is a chain of changes, and a
//! token removes its own change again. So each program keeps its chain. The other one gets a node with the same state
//! at the bottom of a chain of its own, and this node leads back to the first one.

use std::sync::Arc;

use ferrmes_objects::{Args, Error, Object, Record, RecordKind, Result, Val, World};
use futures_util::future::BoxFuture;
use serde_json::{Value, json};

use crate::values::Writer;

pub(crate) const NODE: &str = "hermes_scope:_Node";

/// The change of a node that came from Python. It is a `_Change` that nobody can remove here.
struct Foreign {
    node: Val,
    fields: Val,
}

impl Object for Foreign {
    fn class(&self) -> &'static str {
        "hermes_scope:_Change"
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "fields" => Some(self.fields.clone()),
            "owner" => Some(Val::None),
            _ => None,
        }
    }

    fn has(&self, name: &str) -> bool {
        name == "resettable"
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, _: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match name {
                // Else `hermes_scope` would put another change into this one.
                "resettable" => Ok(true.into()),
                _ => Err(Error::no_field(self.class(), name)),
            }
        })
    }
}

/// A node from Python with its state.
pub(crate) fn read(node: Val, state: Val, world: &World) -> Val {
    let fields = world.record(&state).map(|state| state.fields);
    let fields = fields.unwrap_or_default().into_iter().collect();
    let change = Val::object(Foreign { node, fields });
    let fields = [("state", state), ("change", change), ("parent", Val::None)];
    world.make_record(Record {
        kind: RecordKind::Tuple,
        class: NODE.to_owned(),
        is_frozen: true,
        fields: fields.map(|(name, value)| (name.to_owned(), value)).into(),
    })
}

/// What Python gets for a node. `keep` gives an object that stays here.
pub(crate) fn write(
    node: Record,
    writer: &mut Writer<'_>,
    keep: impl FnOnce(&mut Writer<'_>) -> Value,
) -> Value {
    let mut fields = node.fields.into_iter().map(|(_, value)| value);
    let (state, change) = (fields.next(), fields.next());
    if let Some(foreign) = change.and_then(|change| change.as_object::<Foreign>()) {
        return writer.value(&foreign.node);
    }
    let mut parts = keep(writer);
    parts["state"] = state.map_or(json!(null), |state| writer.value(&state));
    parts
}
