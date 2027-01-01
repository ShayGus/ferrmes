//! Channel functions exposed only to the gateway test bridge.
//! The conversion of test values belongs here or in the bridge.

pub use crate::platform_lock::LockProfiles;
pub use crate::relay::{
    event::{
        context as relay_context, message_kind as relay_message_kind, relay_event, slack_parent,
    },
    http::media_base as relay_media_base,
    provision::provision_url as relay_provision_url,
};
pub use crate::telegram::markdown::{plain as telegram_plain, rich::split as telegram_split_rich};
pub use crate::webhooks::{
    delivery::validate_builtin_destination,
    settings::{usable as usable_secret, validate_batch_config},
};
pub use crate::whatsapp::{
    format::message as whatsapp_message, settings::list as whatsapp_allow_list,
};
pub use crate::{a2a::test_kit as a2a, email::test_kit as email, whatsapp::test_kit as whatsapp};
