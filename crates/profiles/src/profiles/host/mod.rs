//! One gateway serves all profiles of a user of this computer. Here a second one finds the first.

pub(super) mod decide;
pub(super) mod ends;
pub(super) mod files;
pub(super) mod lock;
pub(super) mod owner;
pub(super) mod record;
pub(super) mod running;
pub(super) mod topology;

/// A name of the module that finds the gateway of this computer.
macro_rules! attach {
    ($name:literal) => {
        concat!("gateway.host_attach:", $name)
    };
}
/// A name of the module with the record and the lock of the gateway of this computer.
macro_rules! meeting {
    ($name:literal) => {
        concat!("gateway.host_rendezvous:", $name)
    };
}
use attach;
use meeting;

/// The role of the gateway in its record. There are other roles for a program that only serves the web app.
const GATEWAY: &str = "gateway";
/// The home of the first profile, below which the other profiles are.
const ROOT: &str = "hermes_constants:get_default_hermes_root";
