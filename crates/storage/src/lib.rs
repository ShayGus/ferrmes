//! The database of a Hermes home: `state.db`, in the form of Hermes v1.0.8.
//!
//! The Python programs of Hermes read what this package writes, and this package reads what they wrote. The rules
//! are those of Hermes, also where they look strange. The tests compare them with Hermes.
//!
//! [`open_small`] opens the other databases of a home, whose tables belong to the packages that use them.
//!
//! Today the package saves a chat with its messages, and reads it back:
//!
//! ```
//! use ferrmes_storage::{Store, StoreOptions};
//! use ferrmes_types::{NewSession, SessionId, Source, UserMessage};
//!
//! # let home = tempfile::tempdir()?;
//! let mut store = Store::open(&home.path().join("state.db"), StoreOptions::default())?;
//! let id = SessionId::new("chat-1")?;
//! store.create_session(&NewSession::new(id.clone(), Source::new("cli")?))?;
//! store.append(&id, &UserMessage::new("Hello").into())?;
//! assert_eq!(store.messages(&id)?[0].body, UserMessage::new("Hello").into());
//! # Ok::<_, Box<dyn std::error::Error>>(())
//! ```

mod admin;
pub mod backup;
mod columns;
pub mod deliveries;
pub mod disk_space;
mod error;
mod files;
mod hermes_format;
mod holders;
mod journal;
mod maintenance;
mod messages;
mod notices;
mod options;
pub mod profile_lock;
pub mod profiles;
mod recovery;
mod refusals;
mod repair;
mod schema;
mod search;
mod search_index;
mod sessions;
mod small;
pub mod startup_progress;
mod store;
#[cfg(test)]
mod testing;

pub use admin::{Health, Journal, JournalError, Repair, Statistics, StoreAdmin, WaitingRebuild};
pub use error::{SqliteProblem, StoreError, says_disk_full};
pub use files::folder::make as make_profile_dir;
pub use hermes_format::{os_error, repr::str_repr};
pub use messages::archives::archives_in;
pub use messages::{
    Appended, BatchError, BatchUids, CanonicalRow, RowDisposition,
    author::{is_paraphrased_summary, is_summary as is_compaction_summary},
    client::client_message,
    cursor::{CursorError, PageCursor},
    links::{OpenCalls, call_id, call_id_forms, result_id_forms},
    pages::{MessagePage, PageRequest},
    rewind::{RewindError, Rewound},
    tool_rows::ToolRowChange,
    turn::TurnQuestion,
    view::{ShownMessage, has_notes},
};
pub use notices::{Notices, StorageFailure, cause_in, failure_details};
pub use options::{DatabaseSettings, StoreOptions, expand_texts, expand_variables, profile_option};
pub use recovery::{
    CopyProgress, Recovery, RecoveryError, RecoveryReport, inspect_for_recovery, recover,
    with_user_home,
};
pub use search::{MessageSearch, SearchContext, SearchHit, SearchOrder};
pub use search_index::renewal::{FileSize, Renewal, RenewalStep, RenewalWatch, Unfinished};
pub use sessions::agent::ChosenServer;
pub use sessions::api::{API_PRINCIPAL, ApiTarget, NewApiBinding, api_generation_id};
pub use sessions::exclusive::{NewChatOfProgram, NoNewChat};
pub use sessions::listing::ChatList;
pub use sessions::local::{LocalChat, NewReceipt, NextPart, TurnUsage, iso_local, iso_local_in};
pub use sessions::orphans::{Donor, Orphan};
pub use sessions::removal::{LeftFile, NoRemoval};
pub use sessions::routing::{ChannelOpen, OpenedChannel, RoutingEntry, parse_iso_epoch};
pub use sessions::titles::{BOT_CHAT, SavedTitle, TitleError, TitleSource, clean_title};
pub use sessions::topics::{Bound, Topic, TopicOwner, TopicTarget, UnlinkedChat};
pub use sessions::turns::{
    ADMISSION_QUEUE_MAX, ADMISSION_STEERING, AdmissionError, AdmissionIntent, AdmissionRow,
    AdmissionStatus, ClaimOutcome, ExpectedHead, LostTurn, MediaRef, NewAdmission, SettleAdmission,
    TurnInput, TurnOutcome, UnknownBoundary,
};
pub use sessions::webhooks::Origin;
pub use small::{make_private_first, make_small_private, open_small, open_small_in_memory};
pub use store::{
    ClearedMarks, SmallValue, StorageProbe, Store,
    reader::{ReadOptions, Reader},
};
