//! How an answer gets to a chat app: live text, parts, buttons, files and voice.

mod chunks;
mod directives;
mod fences;
mod filters;
mod live;
mod pattern;
mod python_text;
mod secrets;
mod values;

use super::rules::Rule;

#[cfg(test)]
pub(super) use secrets::prepare;

pub(super) const RULES: &[&[Rule]] = &[
    chunks::RULES,
    directives::RULES,
    fences::RULES,
    filters::RULES,
    live::RULES[0],
    live::RULES[1],
    live::RULES[2],
    live::RULES[3],
    live::RULES[4],
    secrets::RULES,
];
