//! The live objects of the gateway: chats, connections, queues, locks and tasks.
//!
//! The functions of Hermes in Rust work on objects: they read a field, call a method, or give an object to another
//! function ([`ferrmes_base::rules::live`]). These objects are here, and no Python program is needed for them. An
//! object of a class of Hermes has its fields in a table, and its methods are the rules. An object of a library, such as
//! a connection to Telegram, is a Rust type with [`Object`].

mod context;
mod error;
pub mod moment;
mod object;
mod path;
mod table;
mod task;
mod value;
mod world;

pub use context::{Context, NAMES as CONTEXT_NAMES, Variable};
pub use error::Error;
pub use moment::DateTime;
pub use object::{Args, Names, Native, Object, Result};
pub use path::Path;
pub use table::{Key, Table};
pub use value::{Dict, List, Set, Val};
pub use world::World;
