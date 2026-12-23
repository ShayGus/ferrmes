//! The commands of a person and of a client: they show, change and end the chats.

mod change;
mod command;
mod discard;
mod loose;
mod origin;
mod quoting;
mod resume;

use super::rules::Rule;

pub(super) const RULES: &[&[Rule]] = &[change::RULES, discard::RULES, origin::RULES, resume::RULES];
