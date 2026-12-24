//! The helpers of Hermes that the gateway shares with the agent. A script writes most of them from the Python code, and
//! `ferrmes-helpers` has those that need less time or less memory in Rust than in Python.

mod by_hand;
mod ported;

use ferrmes_objects::Names;

/// All names, for the store.
pub fn names() -> impl Iterator<Item = Names> {
    ported::NAMES.iter().copied().chain([by_hand::NAMES])
}
