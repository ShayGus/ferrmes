//! The names of `aiohttp`, `httpx`, `websockets`, `ssl` and `urllib` that Hermes uses, for the store of live objects.
//!
//! [`ferrmes_net`] does the work. Here are only the arguments, the fields, the methods and the errors that these
//! libraries have in Python.

mod aiohttp;
mod common;
mod errors;
mod headers;
mod httpx;
mod reader;
mod record;
pub mod ssl;
#[cfg(test)]
mod tests;
mod urllib;
mod web;
mod websockets;

use ferrmes_objects::Names;

/// The lists for [`ferrmes_objects::World::new`].
pub fn names() -> impl Iterator<Item = Names> {
    [
        aiohttp::NAMES,
        httpx::NAMES,
        ssl::NAMES,
        urllib::NAMES,
        web::NAMES,
        websockets::NAMES,
    ]
    .into_iter()
    .chain(errors::NAMES)
}
