//! The commands of a person and of a client: they show, change and end the chats.

mod change;
mod command;
mod loose;
mod origin;

use super::rules::Rule;

pub(super) const RULES: &[&[Rule]] = &[change::RULES, origin::RULES];
