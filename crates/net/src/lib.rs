//! HTTP and web sockets, in the place of `aiohttp`, `httpx` and `websockets` of Python.
//!
//! [`client::Options`] makes a [`client::Client`] with the defaults of one of these libraries. The other modules are the
//! parts of it. Nothing here knows Hermes, so that each chat app can use it.
//!
//! ```no_run
//! # async fn example() -> Result<(), Box<dyn std::error::Error>> {
//! use ferrmes_net::{client::{Options, Timeouts}, error::Library, proxy::Proxies};
//!
//! let options = Options { proxies: Proxies::Environment, ..Options::new(Library::Httpx) };
//! let client = options.build();
//! let request = client.post("https://example.org/send").header("Authorization", "Bearer x");
//! let mut reply = request.json(&serde_json::json!({"text": "hi"})).send().await?;
//! println!("{} {}", reply.status(), reply.text().await?);
//!
//! let mut socket = client.socket("wss://example.org/live").open().await?;
//! socket.send_text("hello").await?;
//! while let Some(frame) = socket.next().await {
//!     println!("{frame:?}");
//! }
//! println!("{}", socket.closed().await);
//! # Ok(())
//! # }
//! ```
//!
//! In a debug build, `FERRMES_FALSE_HOSTS={"slack.com": "http://127.0.0.1:1234"}` sends the traffic of a host to a false
//! server.

mod activity;
pub mod address;
pub mod body;
pub mod client;
pub mod connect;
mod deflate;
pub mod environment;
pub mod error;
mod frames;
mod handshake;
mod plain;
pub mod proxy;
pub mod reply;
pub mod server;
pub mod socket;
pub mod trust;
pub mod unix;
pub mod upgrade;

#[cfg(test)]
mod tests;
