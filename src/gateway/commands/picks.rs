//! What a person changes in a chat that is open in a terminal or in the desktop app: the model, the level, the folder,
//! and `/compress`. For a chat of a chat app, the change goes to that chat.

mod chat;
mod chat_compress;
mod compact;
mod later;
mod model;
mod policy;

pub(super) use policy::{BIND, of_policy};

use crate::gateway::rules::Rule;

pub(super) const OF_CHAT: &[Rule] = chat::RULES;
pub(super) const OF_CHAT_COMPRESS: &[Rule] = chat_compress::RULES;
pub(super) const OF_COMPACT: &[Rule] = compact::RULES;
pub(super) const OF_ENGINE: &[Rule] = compact::OF_ENGINE;
pub(super) const OF_LATER: &[Rule] = later::RULES;
pub(super) const OF_MODEL: &[Rule] = model::RULES;
pub(super) const OF_POLICY: &[Rule] = policy::RULES;
pub(super) const OF_PROVIDER: &[Rule] = model::OF_PROVIDER;
