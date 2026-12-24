//! WhatsApp. `gateway/platforms/whatsapp_common.py` of Hermes has the rules for both ways to WhatsApp: a phone that the
//! owner connects to a bridge in Node.js (`plugins/platforms/whatsapp`), and the service of Meta for companies
//! (`plugins/platforms/whatsapp_cloud`, see [`super::whatsapp_cloud`]).

mod begin;
pub(super) mod bridge;
mod format;
mod gate;
mod incoming;
mod outgoing;
mod standalone;
mod version;

use crate::rules::Rule;

pub static RULES: &[&[Rule]] = &[
    begin::RULES,
    bridge::ports::RULES,
    bridge::process::RULES,
    bridge::start::RULES,
    bridge::state::RULES,
    bridge::token::RULES,
    format::RULES,
    gate::RULES,
    incoming::RULES,
    outgoing::RULES,
    standalone::RULES,
    version::RULES,
];
