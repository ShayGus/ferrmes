//! Where a message comes from: the chat app, the chat and the person. It is `SessionSource` of Hermes, with what the
//! gateway noted about the bot that got the message.

use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error as _};
use serde_json::{Map, Value, json};

use crate::gateway::{
    python::strip,
    rules::{
        Call, HermesError,
        values::{HermesPath, Member, Object, Truth},
    },
};

/// The needs of a rule that calls [`Source::of`] with the same name. Other needs can follow the name.
macro_rules! source_needs {
    ($name:literal $(, $more:expr)* $(,)?) => {
        &[
            concat!($name, ".platform"),
            concat!($name, ".chat_id"),
            concat!($name, ".chat_name"),
            concat!($name, ".chat_type"),
            concat!($name, ".user_id"),
            concat!($name, ".user_name"),
            concat!($name, ".thread_id"),
            concat!($name, ".user_id_alt"),
            concat!($name, ".is_bot"),
            concat!($name, ".scope_id"),
            concat!($name, ".parent_chat_id"),
            concat!($name, ".role_authorized"),
            concat!($name, ".profile"),
            concat!($name, ".profile_route_rejected"),
            concat!($name, ".prospective_thread_id"),
            concat!($name, ".shared_session"),
            concat!($name, ".delivered_via_upstream_relay"),
            concat!($name, ".detached_route"),
            concat!($name, "._identity"),
            concat!($name, "._authorization_profile_home"),
            $($more),*
        ]
    };
}
pub(super) use source_needs;

/// The fields of [`Source`], with a dot before each one.
const FIELDS: &[&str] = source_needs!("");

/// The sender of a message and the chat. A field is `None` when the app or the object does not have it.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub(in crate::gateway) struct Source {
    pub(in crate::gateway) platform: Option<App>,
    pub(in crate::gateway) chat_id: Option<String>,
    pub(in crate::gateway) chat_name: Option<String>,
    pub(in crate::gateway) chat_type: Option<String>,
    pub(in crate::gateway) user_id: Option<String>,
    pub(in crate::gateway) user_name: Option<String>,
    pub(in crate::gateway) thread_id: Option<String>,
    /// A second id of the person that stays the same, for example in Signal.
    pub(in crate::gateway) user_id_alt: Option<String>,
    pub(in crate::gateway) is_bot: Truth,
    /// The server or the workspace with the chat.
    pub(in crate::gateway) scope_id: Option<String>,
    /// The channel with this thread.
    pub(in crate::gateway) parent_chat_id: Option<String>,
    /// The app proved that a role gives this person the right to write.
    pub(in crate::gateway) role_authorized: Certain,
    /// The profile that answers.
    pub(in crate::gateway) profile: Option<String>,
    pub(in crate::gateway) profile_route_rejected: Certain,
    /// The thread that the answer will open.
    pub(in crate::gateway) prospective_thread_id: Option<String>,
    /// All people of the chat share one conversation.
    pub(in crate::gateway) shared_session: Truth,
    /// The message came through the relay, which checked the sender.
    pub(in crate::gateway) delivered_via_upstream_relay: Certain,
    /// The key of a conversation that its chat left.
    pub(in crate::gateway) detached_route: Option<String>,
    #[serde(rename = "_identity", deserialize_with = "known_identity")]
    pub(in crate::gateway) identity: Option<Identity>,
    #[serde(rename = "_authorization_profile_home", deserialize_with = "any_path")]
    receiver_home: Option<HermesPath>,
}

impl Source {
    /// `name` is the need with the source, such as `.source`. `None` is an object that is no real source.
    pub(in crate::gateway) fn of(call: &Call, name: &str) -> Option<Self> {
        let field = |field: &&str| {
            let value: Value = call.need(&format!("{name}{field}"))?;
            Some((field.trim_start_matches('.').to_owned(), value))
        };
        let fields: Map<_, _> = FIELDS.iter().filter_map(field).collect();
        serde_json::from_value(fields.into()).ok()
    }

    /// The name of the app. It is empty when it is not known.
    pub(in crate::gateway) fn app(&self) -> &str {
        self.platform.as_ref().map_or("", |App(name)| name)
    }

    /// The kind of the chat, such as `dm` or `group`. It is empty when nobody knows it.
    pub(in crate::gateway) fn kind(&self) -> String {
        strip(self.chat_type.as_deref().unwrap_or_default()).to_lowercase()
    }

    /// Whether the intake noted the home of the bot. An identity says more.
    pub(super) fn has_receiver_home(&self) -> bool {
        self.receiver_home.is_some()
    }

    /// The home of the profile whose bot got the message, if several profiles share the gateway. The files of the bot
    /// are there, and not in the home of the profile that answers.
    pub(in crate::gateway) fn receiver_home(&self) -> Option<HermesPath> {
        match &self.identity {
            Some(identity) => identity
                .multiplexed
                .then(|| identity.authorization_home.clone()),
            None => self.receiver_home.clone(),
        }
    }
}

/// A chat app, such as `telegram`: a member of `Platform`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(in crate::gateway) struct App(pub(in crate::gateway) String);

const PLATFORM: &str = "gateway.config:Platform";

/// The apps that Hermes knows without a plugin.
const BUILT_IN: [&str; 16] = [
    "local",
    "telegram",
    "discord",
    "whatsapp",
    "whatsapp_cloud",
    "slack",
    "signal",
    "mattermost",
    "matrix",
    "email",
    "sms",
    "api_server",
    "webhook",
    "msgraph_webhook",
    "bluebubbles",
    "relay",
];

impl App {
    /// The app with this name. Python knows the apps of the plugins, and it raises an error for all other names.
    pub(super) async fn named(call: &Call, name: &Value) -> Result<Self, HermesError> {
        if let Some(name) = name.as_str().filter(|name| BUILT_IN.contains(name)) {
            return Ok(Self(name.to_owned()));
        }
        let apps = Object::name(PLATFORM);
        call.python(&apps, "", json!([name]), json!({})).await
    }
}

impl<'de> Deserialize<'de> for App {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let Member { class, value } = Member::deserialize(deserializer)?;
        if class == PLATFORM {
            Ok(Self(value))
        } else {
            Err(D::Error::custom("it is no chat app"))
        }
    }
}

impl Serialize for App {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let class = PLATFORM.to_owned();
        let value = &self.0;
        Member { class, value }.serialize(serializer)
    }
}

/// Something that counts only when it is `True`. A right must not come from another value that Python takes for true.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::gateway) struct Certain(pub(in crate::gateway) bool);

impl<'de> Deserialize<'de> for Certain {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(Self(Value::deserialize(deserializer)? == Value::Bool(true)))
    }
}

/// Which bot got a message, and which profile answers it. The gateway decides it one time, when the message comes.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub(in crate::gateway) struct Identity {
    /// The profile with the bot.
    pub(in crate::gateway) transport_profile: String,
    /// The profile that answers.
    pub(in crate::gateway) runtime_profile: String,
    /// The home with the list of the people who may write.
    pub(in crate::gateway) authorization_home: HermesPath,
    pub(in crate::gateway) runtime_home: HermesPath,
    /// Several profiles share this gateway.
    pub(in crate::gateway) multiplexed: bool,
    /// A weak reference to the adapter that got the message.
    pub(in crate::gateway) transport: Option<Object>,
    /// Nothing named the bot, so `transport_profile` is only a guess.
    pub(in crate::gateway) transport_inferred: bool,
}

impl Identity {
    pub(super) const CLASS: &'static str = "gateway.session_identity:RoutingIdentity";

    /// `None` is something else, as with `isinstance`. An identity with other fields is an error.
    fn from_value(mut value: Value) -> serde_json::Result<Option<Self>> {
        if value.get("$").and_then(Value::as_str) != Some(Self::CLASS) {
            return Ok(None);
        }
        serde_json::from_value(value["f"].take()).map(Some)
    }
}

fn known_identity<'de, D: Deserializer<'de>>(from: D) -> Result<Option<Identity>, D::Error> {
    Identity::from_value(Value::deserialize(from)?).map_err(D::Error::custom)
}

fn any_path<'de, D: Deserializer<'de>>(from: D) -> Result<Option<HermesPath>, D::Error> {
    Ok(match Value::deserialize(from)? {
        Value::Null => None,
        Value::String(path) => Some(HermesPath { path: path.into() }),
        value => serde_json::from_value(value).map_err(D::Error::custom)?,
    })
}
