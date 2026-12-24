//! The projects of the app: which folders belong together, and the tree with the chats of each project.

mod build;
mod paging;
mod paths;
mod policy;
mod requests;
mod tree;

use serde::Serialize;
use serde_json::{Value, json};

use super::server::Request;
use crate::rules::{Rule, values::Plain};

pub(super) const OF_PAGING: &[Rule] = paging::RULES;
pub(super) const OF_POLICY: &[Rule] = policy::RULES;
pub(super) const OF_REQUESTS: &[Rule] = requests::RULES;
pub(super) const OF_TREE: &[Rule] = tree::RULES;

/// Data with texts of a person, in the form for Python.
fn plain(value: impl Serialize) -> Value {
    Plain(json!(value)).into()
}
