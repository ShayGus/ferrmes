//! The commands of a person and of a client: they show, change and end the chats.

mod change;
mod command;
mod discard;
mod loose;
mod origin;
mod picker;
mod quoting;
mod resume;
mod step;

use super::rules::Rule;

pub(super) const RULES: &[&[Rule]] = &[
    change::RULES,
    discard::RULES,
    origin::RULES,
    picker::RULES,
    resume::RULES,
];
