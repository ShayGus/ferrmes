//! The names of `aiohttp`, `httpx`, `http.server`, `websockets`, `ssl` and `urllib` that Hermes uses, for the store of live objects.
//!
//! [`ferrmes_net`] does the work. Here are only the arguments, the fields, the methods and the errors that these
//! libraries have in Python.

mod aiohttp;
mod asgi;
mod boundary;
mod common;
mod errors;
mod headers;
mod http_server;
mod httpx;
mod reader;
mod record;
mod short;
pub mod ssl;
mod starlette;
mod streams;
#[cfg(test)]
mod tests;
mod url_safety;
mod urllib;
mod web;
mod websockets;

use ferrmes_net::environment;
use ferrmes_objects::Names;
use ferrmes_stdlib::environ;

/// The lists for [`ferrmes_objects::World::new`].
pub fn names() -> impl Iterator<Item = Names> {
    environment::read_with(environ::get);
    [
        aiohttp::NAMES,
        asgi::NAMES,
        boundary::NAMES,
        http_server::NAMES,
        httpx::NAMES,
        short::NAMES,
        ssl::NAMES,
        starlette::NAMES,
        streams::NAMES,
        url_safety::NAMES,
        urllib::NAMES,
        web::NAMES,
        websockets::NAMES,
    ]
    .into_iter()
    .chain(errors::NAMES)
}
