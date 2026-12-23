//! Who may write to the gateway, and which chat a message belongs to.

mod allowed;
mod layout;
mod mute;
mod pairing;
mod people;
mod whatsapp;

use super::rules::Rule;

pub(super) const RULES: &[&[Rule]] =
    &[allowed::RULES, mute::RULES, pairing::RULES, whatsapp::RULES];
