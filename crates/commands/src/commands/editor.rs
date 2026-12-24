//! What an editor such as Zed gives to a chat: its tool servers (MCP), and its question before each edit of a file.
//!
//! The program of the chats owns the connections to these servers, and an editor only asks for them. The database has a
//! digest of the list and the tools that the chat works with, but never the list: a command line can hold a password.
//! The tools are a part of the prompt, so they change only between two answers.

mod borrow;
mod check;
mod consent;
mod held;
mod tools;

use crate::rules::Rule;

pub(super) const OF_BORROW: &[Rule] = borrow::RULES;
pub(super) const OF_CHECK: &[Rule] = check::RULES;
pub(super) const OF_CONSENT: &[Rule] = consent::RULES;
pub(super) const OF_HELD: &[Rule] = held::RULES;
pub(super) const OF_TOOLS: &[Rule] = tools::RULES;
