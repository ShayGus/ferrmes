//! The connection to Matrix, in place of the library `mautrix` for Python.
//!
//! [`NAMES`] has the names of `mautrix` that Hermes uses. The library `matrix-sdk` of the Matrix project does the
//! encryption, and `matrix-sdk-sqlite` keeps the keys. Hermes reads the plain answers of `/sync`, which `matrix-sdk` does
//! not show, and it wants no encryption keys on the server while its encryption is off. So the plain requests go through
//! the web session of Hermes, and `matrix-sdk` starts only with the encryption. It then gets a copy of each answer.

mod api;
mod client;
mod content;
mod errors;
mod events;
mod files;
mod machine;
mod old_store;
mod recovery;
mod state;
mod store;
mod types;

use ferrmes_objects::Names;

/// All names of this package.
pub const NAMES: &[Names] = &[
    api::NAMES,
    client::NAMES,
    errors::NAMES[0],
    errors::NAMES[1],
    files::NAMES,
    machine::NAMES,
    state::NAMES,
    store::NAMES,
    types::NAMES,
    types::IN_HERMES,
];
