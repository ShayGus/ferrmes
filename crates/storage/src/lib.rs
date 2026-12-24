//! The storage of Hermes: chats, messages, routes and work in one `SQLite` file, and the rules of a chat that it needs.
//! It is in four packages, because the compiler needs three minutes for all of it in one.

mod by_hand;

use ferrmes_objects::Names;

/// The lists of all names.
pub fn names() -> impl Iterator<Item = Names> {
    let parts = [
        ferrmes_storage_authority::NAMES,
        ferrmes_storage_base::NAMES,
        ferrmes_storage_chats::NAMES,
        ferrmes_storage_rooms::NAMES,
    ];
    let parts = parts.into_iter().flatten().copied().flatten().copied();
    parts.chain([by_hand::NAMES])
}
