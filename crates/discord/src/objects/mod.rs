//! The types of this package as live objects of the gateway, with the names of `discord.py`.

mod errors;

use ferrmes_objects::Error;

/// The error of Python for a method that an object does not have.
fn no_method(class: &str, name: &str) -> Error {
    let class = class.rsplit([':', '.']).next().unwrap_or(class);
    Error::new(
        "builtins:AttributeError",
        format!("'{class}' object has no attribute '{name}'"),
    )
}
