//! The channels of ferrmes. Each one connects a chat app with the gateway, as in Hermes Agent v1.0.8.
//!
//! A channel gives each message to [`Gateway::handle_message`]. The gateway answers with the methods of [`Channel`].

mod a2a;
mod api_server;
mod atomic;
mod certificates;
mod channel;
mod connect;
mod email;
mod env_file;
mod event;
mod ffmpeg;
mod file_cache;
mod httpx;
mod listener;
mod log;
mod mentions;
mod netrc;
mod notices;
mod platform_lock;
mod profile_config;
mod proxies;
mod python;
mod relay;
mod retry;
mod rich_sent;
mod seen;
mod send;
mod sms;
mod telegram;
mod telegram_onboarding;
#[cfg(test)]
mod testing;
#[cfg(test)]
mod tests;
mod text;
mod unusable;
mod url;
mod url_safety;
mod web_client;
mod webhooks;
mod whatsapp;
mod whatsapp_business;
mod wire_json;

pub use a2a::{A2aChannel, A2aForward, A2aReceipt, A2aRuntime, A2aSettings};
pub use api_server::{
    ApiCall, ApiFront, ApiModelRoute, ApiProfile, ApiReservation, ApiRoute, ApiRuntime, ApiServer,
    ApiServerSettings, ApiWork, BodyError as ApiBodyError, api_bool, api_broken, api_cut_off,
    api_json, usable_api_key,
};
pub use atomic::publish_private;
pub use channel::{
    Admission, ApprovalAnswer, Channel, ChannelSettings, ChatInfo, CommandApproval, Gateway, Image,
    Picker, ProcessingOutcome, Question, RelayAnswerPolicy, RelayPromptAuthority, RelayPromptKind,
    SlashConfirm, Streaming, credential_fingerprint,
};
pub use connect::{ConnectError, Connected};
pub use email::{EmailAccounts, EmailChannel, EmailConfig, EmailSettings};
pub use env_file::{env_values, remove_env_value, save_env_value, tidy_env_file};
pub use event::{
    Attachment, AutoSkill, ChatKind, MessageEvent, MessageKind, ObservedMedia, Platform,
    RawMessage, RelaySource, RepliedMessage, SessionSource, WhatsAppMessage,
};
pub use file_cache::{CacheError, CachedFile, CloseFolder, FileCache, FileHint, FileKind};
pub use listener::ListenError;
pub use notices::Notices;
pub use platform_lock::{ScopedLockOwner, own_command};
pub use profile_config::{SettingsError, legacy_settings, warn_unusable_yaml, yaml_layers};
pub use proxies::Proxies;
pub use python::{json_str as python_text, mime::media_types, overlay, parse_int as python_int};
pub use relay::{
    RelayChannel, RelayDescriptor, RelayIdentity, RelayIdentityProvider, RelayLinkError,
    RelayProvision, RelaySettings,
};
pub use retry::send_with_retry;
pub use seen::SeenMessages;
pub use send::{Delivered, DeliveryIds, Recipient, SendError, SendErrorKind, SendResult, Sent};
pub use sms::{PortError, SmsChannel, SmsSettings};
pub use telegram::{
    TelegramChannel, TelegramRoute, TelegramSettings, TelegramTarget, TopicAbilities, wav_frames,
};
pub use telegram_onboarding::{TelegramBot, TelegramOnboarding};
pub use text::{TextUnit, command_text, split, without_markdown};
pub use unusable::UnusableChannel;
pub use url_safety::UrlPolicy;
pub use webhooks::{
    WebhookChannel, WebhookDelivery, WebhookProfile, WebhookRuntime, WebhookSettings,
    WebhookSubscription, WebhookSubscriptions, default_channel_home, is_live_profile,
    is_profile_name, live_profiles, normalize_profile, profile_layout, select_profile,
};
pub use whatsapp::{
    WhatsAppChannel, WhatsAppPeople, WhatsAppRules, WhatsAppSettings, WhatsAppTranscriber,
    legacy_or, whatsapp_id,
};
pub use whatsapp_business::{WhatsAppBusinessChannel, WhatsAppBusinessSettings};
pub use wire_json::{ascii as ascii_json, utf8 as utf8_json};

/// The gateway test bridge calls the same functions as the running channels.
#[cfg(feature = "test-kit")]
pub mod test_kit;

/// The upstream version identified by the API and gateway wire protocols.
pub const HERMES_VERSION: &str = "1.0.8";
