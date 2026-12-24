//! Telegram.

mod addresses;
mod code;
mod latex;
mod markdown;
mod rich;
mod stars;

use crate::gateway::rules::Rule;

pub(in crate::gateway) const RULES: &[&[Rule]] = &[code::RULES, markdown::RULES, rich::RULES];
