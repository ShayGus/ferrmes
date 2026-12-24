//! The address where the gateway listens for its own programs and for the web app in a browser.

pub(super) mod address;
pub(super) mod runtime;
pub(super) mod settings;
pub(super) mod start;
pub(super) mod token;
pub(super) mod verbs;

/// A name of the module of the web app.
macro_rules! webapp {
    ($name:literal) => {
        concat!("gateway.webapp_listener:", $name)
    };
}
use webapp;
