//! The channels of ferrmes. Each one connects a chat app with the gateway, as in Hermes Agent v1.0.8.
//!
//! A channel gives each message to [`Gateway::handle_message`]. The gateway answers with the methods of [`Channel`].

mod channel;
mod connect;
mod event;
mod file_cache;
mod listener;
mod netrc;
mod notices;
mod proxies;
mod python;
mod retry;
mod seen;
mod send;
mod sms;
#[cfg(test)]
mod testing;
#[cfg(test)]
mod tests;
mod text;
mod url;
mod web_client;

pub use channel::{
    ApprovalAnswer, Channel, ChannelSettings, ChatInfo, CommandApproval, Gateway, Image, Question,
    SlashConfirm,
};
pub use connect::{ConnectError, Connected};
pub use event::{
    Attachment, ChatKind, MessageEvent, MessageKind, Platform, RawMessage, RepliedMessage,
    SessionSource,
};
pub use file_cache::{CacheError, CachedFile, CloseFolder, FileCache, FileHint, FileKind};
pub use listener::ListenError;
pub use notices::Notices;
pub use proxies::Proxies;
pub use retry::send_with_retry;
pub use seen::SeenMessages;
pub use send::{Delivered, Recipient, SendError, SendErrorKind, SendResult, Sent};
pub use sms::{PortError, SmsChannel, SmsSettings};
pub use text::{TextUnit, split, without_markdown};
