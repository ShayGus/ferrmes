//! The connection to Matrix, in place of the library `mautrix` for Python.
//!
//! [`NAMES`] has the names of `mautrix` that Hermes uses. The libraries `matrix-sdk-crypto` and `matrix-sdk-sqlite` of
//! the Matrix project do the encryption and keep the keys, and `ruma` has the requests for the keys. The big client of
//! that project, `matrix-sdk`, does not fit: it hides the plain answer of `/sync` that Hermes reads, and it gives the
//! server keys for encryption also when Hermes has encryption off.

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
];
