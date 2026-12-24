//! The messages between the gateway and its clients, as the classes of `pydantic` in Hermes.
//!
//! Each class says which fields a message has. `contracts.json` has these fields, and `test-kit/contracts.py` writes the
//! file from the classes of Hermes. The check here gives the same errors in the same order as `pydantic`. It is own code,
//! because the Rust part of `pydantic` works only inside a Python program.

mod check;
mod dump;
mod names;
mod problem;
mod shape;

pub use names::NAMES;
