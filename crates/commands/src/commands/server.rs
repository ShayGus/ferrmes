//! The requests of a terminal that only the older server answers: `/skills`, `/plugins`, `/tools`, `/browser`, the
//! bill, the pet, the connected apps and some small ones. They do not belong to a chat.

mod around;
mod billing;
mod browser;
mod connector_rules;
mod connectors;
mod facts;
mod first_run;
mod foreign;
mod install;
mod keys;
mod manage;
mod mcp;
mod numbers;
mod oauth;
mod pet_making;
mod pets;
mod picture_making;
mod plugins;
mod program;
mod recent;
mod roster;
mod screen;
mod share;
mod small;
mod trees;
mod vault;

use serde::Serialize;
use serde_json::{Map, Value, json};

use super::step::Step;
use crate::{
    python,
    rules::{
        Call, HermesError, Rule,
        live::Live,
        values::{Plain, is_true},
    },
};

pub(super) const OF_AROUND: &[Rule] = around::RULES;
pub(super) const OF_BILLING: &[Rule] = billing::RULES;
pub(super) const OF_BROWSER: &[Rule] = browser::RULES;
pub(super) const OF_CONNECTOR_RULES: &[Rule] = connector_rules::RULES;
pub(super) const OF_CONNECTORS: &[Rule] = connectors::RULES;
pub(super) const OF_FACTS: &[Rule] = facts::RULES;
pub(super) const OF_FIRST_RUN: &[Rule] = first_run::RULES;
pub(super) const OF_FOREIGN: &[Rule] = foreign::RULES;
pub(super) const OF_KEYS: &[Rule] = keys::RULES;
pub(super) const OF_MANAGE: &[Rule] = manage::RULES;
pub(super) const OF_MCP: &[Rule] = mcp::RULES;
pub(super) const OF_NUMBERS: &[Rule] = numbers::RULES;
pub(super) const OF_OAUTH: &[Rule] = oauth::RULES;
pub(super) const OF_PET_MAKING: &[Rule] = pet_making::RULES;
pub(super) const OF_PETS: &[Rule] = pets::RULES;
pub(super) const OF_PICTURE_MAKING: &[Rule] = picture_making::RULES;
pub(super) const OF_PLUGINS: &[Rule] = plugins::RULES;
pub(super) const OF_PROGRAM: &[Rule] = program::RULES;
pub(super) const OF_RECENT: &[Rule] = recent::RULES;
pub(super) const OF_ROSTER: &[Rule] = roster::RULES;
pub(super) const OF_SCREEN: &[Rule] = screen::RULES;
pub(super) const OF_SHARE: &[Rule] = share::RULES;
pub(super) const OF_SMALL: &[Rule] = small::RULES;
pub(super) const OF_TREES: &[Rule] = trees::RULES;
pub(super) const OF_VAULT: &[Rule] = vault::RULES;

/// A request of a terminal.
pub struct Request<'a> {
    pub any: Live<'a>,
    pub id: Value,
    pub(super) params: Map<String, Value>,
}

impl<'a> Request<'a> {
    pub fn of(call: &'a Call) -> Option<Self> {
        let Plain(Value::Object(params)) = call.get("params")? else {
            return None;
        };
        let id = call.get("rid")?;
        let any = Live::argument(call, "params");
        Some(Self { any, id, params })
    }

    /// All values of the request.
    pub fn all(&self) -> &Map<String, Value> {
        &self.params
    }

    pub fn get(&self, name: &str) -> &Value {
        self.params.get(name).unwrap_or(&Value::Null)
    }

    /// `params.get(name, other)`.
    pub fn field_or(&self, name: &str, other: impl Into<Value>) -> Value {
        let value = self.params.get(name).cloned();
        value.unwrap_or_else(|| other.into())
    }

    /// The field in the form for Python.
    pub fn given(&self, name: &str) -> Option<Value> {
        self.params
            .get(name)
            .map(|value| Plain(value.clone()).into())
    }

    /// The text without the space around it, and an empty one where there is none.
    /// It is `tui_gateway.methods_tools:_str_arg` of Hermes.
    pub fn text(&self, name: &str) -> String {
        let value = self.get(name);
        let value = if is_true(value) {
            python::str_of(value)
        } else {
            String::new()
        };
        python::strip(&value).to_owned()
    }

    pub fn is_set(&self, name: &str) -> bool {
        is_true(self.get(name))
    }

    /// The whole number in the request, or `other` if it is empty or 0.
    pub fn number(&self, name: &str, other: i64) -> Step<i64> {
        let value = self.get(name);
        if is_true(value) {
            whole(value)
        } else {
            Ok(other)
        }
    }

    pub fn server(&self, name: &str) -> Live<'a> {
        self.any.other(&format!("tui_gateway.server:{name}"))
    }

    pub fn ok(&self, result: impl Serialize) -> Value {
        json!({"jsonrpc": "2.0", "id": self.id, "result": json!(result)})
    }

    pub fn no(&self, code: i64, text: impl Into<Value>) -> Value {
        json!({"jsonrpc": "2.0", "id": self.id, "error": {"code": code, "message": text.into()}})
    }
}

/// `int(value)`.
pub(super) fn whole(value: &Value) -> Step<i64> {
    python::whole_number(value).ok_or_else(|| {
        let text = python::repr(value);
        let error = format!("invalid literal for int() with base 10: {text}");
        HermesError::new("builtins:ValueError", error)
    })
}
