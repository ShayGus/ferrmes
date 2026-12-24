//! The database of a Hermes home: `state.db`, in the form of Hermes v1.0.8.
//!
//! The Python programs of Hermes read what this package writes, and this package reads what they wrote. The rules
//! are those of Hermes, also where they look strange. The tests compare them with Hermes.
//!
//! Today the package saves a chat with its messages, and reads it back:
//!
//! ```
//! use ferrmes_storage::{NewMessage, NewSession, Role, SessionId, Source, Store};
//!
//! # let home = tempfile::tempdir()?;
//! let mut store = Store::open(&home.path().join("state.db"), Some("default"))?;
//! let id = SessionId::new("chat-1")?;
//! store.create_session(&NewSession::new(id.clone(), Source::new("cli")?))?;
//! store.append(&id, NewMessage::new(Role::USER, "Hello"))?;
//! assert_eq!(store.messages(&id)?[0].content, "Hello");
//! # Ok::<_, Box<dyn std::error::Error>>(())
//! ```

mod checkpoints;
mod error;
mod identity;
mod messages;
mod names;
mod python;
mod sessions;
mod store;
mod time;
mod tool_calls;

pub use error::StoreError;
pub use messages::{Appended, Message, NewMessage, RowId};
pub use names::{EmptyName, Role, SessionId, Source};
pub use sessions::{ModelConfig, NewSession, Session};
pub use store::Store;
pub use tool_calls::{CallUid, ToolCallUids};
