//! The storage of Hermes: chats, messages, routes and work in one `SQLite` file, and the rules of a chat that it needs.

mod admin;
mod authority;
mod base;
mod by_hand;
mod conversations;
mod gateway;
mod rules;
mod workers;

use ferrmes_objects::Names;

/// The lists of all names.
pub fn names() -> impl Iterator<Item = Names> {
    [
        admin::NAMES,
        authority::NAMES,
        base::NAMES,
        conversations::NAMES,
        gateway::NAMES,
        workers::NAMES,
        rules::NAMES,
        by_hand::NAMES,
    ]
    .into_iter()
    .flatten()
    .copied()
}
