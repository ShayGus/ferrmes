//! The small names of `mautrix.types`.

use std::sync::Arc;

use ferrmes_objects::{Args, Names, Native, Result, Val};

use crate::content::Content;

/// `RoomID("...")` and the like give the same text.
const TEXT: Native = Native::Function(|args, _| Box::pin(async move { same(&args) }));

fn same(args: &Args) -> Result {
    Ok(args.need(0, "object")?.to_text().into())
}

/// Hermes gives these names to its own module for Matrix.
macro_rules! in_hermes {
    ($($name:literal)*) => {
        &[$((
            concat!("plugins.platforms.matrix.adapter:", $name),
            Native::Same(concat!("mautrix.types:", $name)),
        )),*]
    };
}

pub(crate) const IN_HERMES: Names = in_hermes!(
    "ContentURI" "EventID" "RoomID" "UserID"
    "EventType.ROOM_MESSAGE" "EventType.REACTION" "EventType.ROOM_ENCRYPTED"
    "EventType.ROOM_ENCRYPTION" "EventType.ROOM_NAME"
    "PresenceState.ONLINE" "PresenceState.OFFLINE" "PresenceState.UNAVAILABLE"
    "RoomCreatePreset.PRIVATE" "RoomCreatePreset.PUBLIC" "RoomCreatePreset.TRUSTED_PRIVATE"
    "TrustState.UNVERIFIED"
);

pub(crate) const NAMES: Names = &[
    ("mautrix.types:ContentURI", TEXT),
    ("mautrix.types:EventID", TEXT),
    ("mautrix.types:RoomID", TEXT),
    ("mautrix.types:UserID", TEXT),
    (
        "mautrix.types:EventType.ROOM_MESSAGE",
        Native::Value(|| "m.room.message".into()),
    ),
    (
        "mautrix.types:EventType.REACTION",
        Native::Value(|| "m.reaction".into()),
    ),
    (
        "mautrix.types:EventType.ROOM_ENCRYPTED",
        Native::Value(|| "m.room.encrypted".into()),
    ),
    (
        "mautrix.types:EventType.ROOM_ENCRYPTION",
        Native::Value(|| "m.room.encryption".into()),
    ),
    (
        "mautrix.types:EventType.ROOM_NAME",
        Native::Value(|| "m.room.name".into()),
    ),
    (
        "mautrix.types:PresenceState.ONLINE",
        Native::Value(|| "online".into()),
    ),
    (
        "mautrix.types:PresenceState.OFFLINE",
        Native::Value(|| "offline".into()),
    ),
    (
        "mautrix.types:PresenceState.UNAVAILABLE",
        Native::Value(|| "unavailable".into()),
    ),
    (
        "mautrix.types:RoomCreatePreset.PRIVATE",
        Native::Value(|| "private_chat".into()),
    ),
    (
        "mautrix.types:RoomCreatePreset.PUBLIC",
        Native::Value(|| "public_chat".into()),
    ),
    (
        "mautrix.types:RoomCreatePreset.TRUSTED_PRIVATE",
        Native::Value(|| "trusted_private_chat".into()),
    ),
    (
        "mautrix.types:TrustState.UNVERIFIED",
        Native::Value(|| 0.into()),
    ),
    (
        "mautrix.types:RoomEncryptionStateEventContent.deserialize",
        Native::Function(|args, _| {
            Box::pin(async move {
                let fields = args.need(0, "data")?.to_json().unwrap_or_default();
                let content = Content::state("m.room.encryption", fields);
                Ok(Val::Object(Arc::new(content)))
            })
        }),
    ),
];
