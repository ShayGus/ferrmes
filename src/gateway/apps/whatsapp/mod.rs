//! WhatsApp. `gateway/platforms/whatsapp_common.py` of Hermes has the rules for both ways to WhatsApp: a phone that the
//! owner connects to a bridge in Node.js (`plugins/platforms/whatsapp`), and the service of Meta for companies
//! (`plugins/platforms/whatsapp_cloud`, see [`super::whatsapp_cloud`]).

pub(super) mod bridge;
pub(super) mod format;
pub(super) mod gate;
pub(super) mod incoming;
pub(super) mod outgoing;
pub(super) mod standalone;
pub(super) mod version;
