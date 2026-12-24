//! The questions of the agent for a person: may it run a command, and which of these answers is right.

mod answers;
mod ledger;
mod observers;
mod pin;

use crate::gateway::rules::Rule;

pub(super) const OF_ANSWERS: &[Rule] = answers::RULES;
pub(super) const OF_LEDGER: &[Rule] = ledger::RULES;
pub(super) const OF_OBSERVERS: &[Rule] = observers::RULES;
pub(super) const OF_PIN: &[Rule] = pin::RULES;
