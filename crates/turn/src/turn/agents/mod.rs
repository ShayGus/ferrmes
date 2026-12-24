//! An agent stays in the memory after its turn, so that the next message of the chat does not start from zero.

pub(super) mod bounds;
pub(super) mod chosen;
pub(super) mod count;
pub(super) mod evict;
pub(super) mod pins;
pub(super) mod pressure;
pub(super) mod signature;
pub(super) mod slot;
pub(super) mod stop;
