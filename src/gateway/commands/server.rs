//! The requests of a terminal that only the older server answers: `/skills`, `/plugins`, `/tools`, `/browser`, the
//! bill, the pet, the connected apps and some small ones. They do not belong to a chat.

mod billing;
mod browser;
mod connectors;
mod facts;
mod keys;
mod manage;
mod mcp;
mod oauth;
mod pets;
mod plugins;
mod recent;
mod small;
mod trees;

use serde::Serialize;
use serde_json::{Map, Value, json};

use super::step::Step;
use crate::gateway::{
    python,
    rules::{
        Call, HermesError, Rule,
        live::Live,
        values::{Plain, is_true},
    },
};

pub(super) const OF_BILLING: &[Rule] = billing::RULES;
pub(super) const OF_BROWSER: &[Rule] = browser::RULES;
pub(super) const OF_CONNECTORS: &[Rule] = connectors::RULES;
pub(super) const OF_FACTS: &[Rule] = facts::RULES;
pub(super) const OF_KEYS: &[Rule] = keys::RULES;
pub(super) const OF_MANAGE: &[Rule] = manage::RULES;
pub(super) const OF_MCP: &[Rule] = mcp::RULES;
pub(super) const OF_OAUTH: &[Rule] = oauth::RULES;
pub(super) const OF_PETS: &[Rule] = pets::RULES;
pub(super) const OF_PLUGINS: &[Rule] = plugins::RULES;
pub(super) const OF_RECENT: &[Rule] = recent::RULES;
pub(super) const OF_SMALL: &[Rule] = small::RULES;
pub(super) const OF_TREES: &[Rule] = trees::RULES;

/// A request of a terminal.
pub(in crate::gateway) struct Request<'a> {
    pub(in crate::gateway) any: Live<'a>,
    pub(in crate::gateway) id: Value,
    params: Map<String, Value>,
}

impl<'a> Request<'a> {
    pub(in crate::gateway) fn of(call: &'a Call) -> Option<Self> {
        let Plain(Value::Object(params)) = call.get("params")? else {
            return None;
        };
        let id = call.get("rid")?;
        let any = Live::argument(call, "params");
        Some(Self { any, id, params })
    }

    pub(in crate::gateway) fn get(&self, name: &str) -> &Value {
        self.params.get(name).unwrap_or(&Value::Null)
    }

    /// `params.get(name, other)`.
    pub(in crate::gateway) fn field_or(&self, name: &str, other: impl Into<Value>) -> Value {
        let value = self.params.get(name).cloned();
        value.unwrap_or_else(|| other.into())
    }

    /// The field in the form for Python.
    pub(in crate::gateway) fn given(&self, name: &str) -> Option<Value> {
        self.params
            .get(name)
            .map(|value| Plain(value.clone()).into())
    }

    /// The text without the space around it, and an empty one where there is none.
    pub(in crate::gateway) fn text(&self, name: &str) -> String {
        let value = self.get(name);
        let value = if is_true(value) {
            python::str_of(value)
        } else {
            String::new()
        };
        python::strip(&value).to_owned()
    }

    pub(in crate::gateway) fn is_set(&self, name: &str) -> bool {
        is_true(self.get(name))
    }

    /// The whole number in the request, or `other` if it is empty or 0.
    pub(in crate::gateway) fn number(&self, name: &str, other: i64) -> Step<i64> {
        let value = self.get(name);
        if is_true(value) {
            whole(value)
        } else {
            Ok(other)
        }
    }

    pub(in crate::gateway) fn server(&self, name: &str) -> Live<'a> {
        self.any.other(&format!("tui_gateway.server:{name}"))
    }

    pub(in crate::gateway) fn ok(&self, result: impl Serialize) -> Value {
        json!({"jsonrpc": "2.0", "id": self.id, "result": json!(result)})
    }

    pub(in crate::gateway) fn no(&self, code: i64, text: impl Into<Value>) -> Value {
        json!({"jsonrpc": "2.0", "id": self.id, "error": {"code": code, "message": text.into()}})
    }
}

/// `int(value)`.
fn whole(value: &Value) -> Step<i64> {
    python::whole_number(value).ok_or_else(|| {
        let text = python::repr(value);
        let error = format!("invalid literal for int() with base 10: {text}");
        HermesError::new("builtins:ValueError", error)
    })
}
