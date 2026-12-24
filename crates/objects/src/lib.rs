//! The live objects of the gateway: chats, connections, queues, locks and tasks.
//!
//! The functions of Hermes in Rust work on objects: they read a field, call a method, or give an object to another
//! function ([`ferrmes_base::rules::live`]). These objects are here, and no Python program is needed for them. An
//! object of a class of Hermes has its fields in a table, and its methods are the rules. An object of a library, such as
//! a connection to Telegram, is a Rust type with [`Object`].

mod above;
mod asyncio;
mod builtins;
mod calls;
mod classes;
mod code;
pub mod codec;
mod context;
mod enumeration;
mod error;
mod format;
mod frame;
mod function;
mod hermes;
mod mixins;
mod modules;
pub mod moment;
mod object;
mod path;
mod percent;
mod records;
mod steps;
mod table;
mod task;
mod threads;
mod types;
mod value;
mod world;

pub use calls::{frame, handled, handling};
pub use classes::is_method_of_data;
pub use code::{Body, Locals, Param, Shared};
pub use context::{Context, NAMES as CONTEXT_NAMES, Variable};
pub use error::Error;
pub use moment::DateTime;
pub use object::{Args, Names, Native, Object, Result};
pub use path::Path;
pub use table::{Key, Table};
pub use threads::{Place, on_a_thread};
pub use value::{Dict, List, Set, Val};
pub use world::{Caller, Form, Outside, Record, RecordKind, World};
