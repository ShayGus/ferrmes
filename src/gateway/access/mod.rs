//! Who may write to the gateway, and which chat a message belongs to.

mod layout;
mod mute;
mod whatsapp;

use super::rules::Rule;

pub(super) const RULES: &[&[Rule]] = &[mute::RULES, whatsapp::RULES];
