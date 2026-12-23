//! Whether a chat belongs to the person who wants to open it.
//!
//! The number or the title of a chat gives no right to it. A person can list and open only the chats of the same
//! place: the same app, chat and thread, and the same person where each person has a chat. What is not known is no.

use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::{
    loose::{optional_text, text, truth},
    step::Step,
};
use crate::gateway::rules::values::is_true;
use crate::gateway::rules::{
    Call, HermesError, Rule,
    live::Live,
    values::{Member, Record},
};

pub(super) const RULES: &[Rule] = &[
    Rule::plain(
        "gateway.slash_commands_session:GatewaySessionCommandsMixin._same_matrix_room",
        &[],
        |call| {
            let (current, origin) = both(call)?;
            Some(
                origin
                    .is_some_and(|origin| current.same_matrix_room(&origin))
                    .into(),
            )
        },
    ),
    Rule::plain(
        "gateway.slash_commands_session:GatewaySessionCommandsMixin._same_origin_chat",
        SHARING,
        |call| {
            let (current, origin) = both(call)?;
            let sharing = Sharing::of(call);
            Some(
                origin
                    .is_some_and(|origin| sharing.is_same_chat(&current, &origin))
                    .into(),
            )
        },
    ),
    Rule::plain(
        "gateway.slash_commands_session:GatewaySessionCommandsMixin._same_non_dm_origin",
        SHARING,
        |call| {
            let (current, origin) = both(call)?;
            Some(Sharing::of(call).is_same_group(&current, &origin?).into())
        },
    ),
    Rule::plain(
        "gateway.slash_commands_session:GatewaySessionCommandsMixin._is_shared_session_source",
        SHARING,
        |call| {
            Some(
                Sharing::of(call)
                    .is_shared(&Source::argument(call, "source")?)
                    .into(),
            )
        },
    ),
    Rule::plain(
        "gateway.slash_commands_session:GatewaySessionCommandsMixin._row_is_shared_session",
        SHARING,
        |call| {
            let source = Source::argument(call, "source")?;
            let row: Row = call.get("row")?;
            Some(Sharing::of(call).is_shared_row(&source, &row).into())
        },
    ),
    Rule::plain(
        "gateway.slash_commands_session:GatewaySessionCommandsMixin._persisted_row_proves_owner",
        SHARING,
        |call| {
            let source = Source::argument(call, "source")?;
            let row: Row = call.get("row")?;
            Some(Sharing::of(call).owns(&source, &row).into())
        },
    ),
];

/// The settings that say who shares a chat, from the settings of the gateway.
pub(super) const SHARING: &[&str] = &[
    "config.group_sessions_per_user",
    "config.thread_sessions_per_user",
];

/// The source of the message, and the source of the other chat.
fn both(call: &Call) -> Option<(Source, Option<Source>)> {
    let origin = match call.get::<Value>("origin")? {
        Value::Null => None,
        _ => Some(Source::argument(call, "origin")?),
    };
    Some((Source::argument(call, "current")?, origin))
}

/// Where a message comes from: the fields of `SessionSource` that the commands use.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub(super) struct Source {
    pub(super) platform: Option<Member<String>>,
    #[serde(deserialize_with = "optional_text")]
    pub(super) chat_id: Option<String>,
    #[serde(deserialize_with = "optional_text")]
    pub(super) chat_name: Option<String>,
    #[serde(deserialize_with = "optional_text")]
    pub(super) chat_type: Option<String>,
    #[serde(deserialize_with = "optional_text")]
    pub(super) user_id: Option<String>,
    #[serde(deserialize_with = "optional_text")]
    user_id_alt: Option<String>,
    #[serde(deserialize_with = "optional_text")]
    pub(super) thread_id: Option<String>,
    #[serde(deserialize_with = "optional_text")]
    pub(super) parent_chat_id: Option<String>,
    #[serde(deserialize_with = "optional_text")]
    pub(super) scope_id: Option<String>,
    #[serde(deserialize_with = "optional_text")]
    pub(super) message_id: Option<String>,
    #[serde(deserialize_with = "optional_text")]
    pub(super) profile: Option<String>,
    #[serde(deserialize_with = "truth")]
    shared_session: bool,
    #[serde(deserialize_with = "truth")]
    pub(super) delivered_via_upstream_relay: bool,
}

/// The kinds of a chat between one person and the bot.
const DIRECT: [&str; 3] = ["dm", "direct", "private"];

impl Source {
    pub(super) fn argument(call: &Call, name: &str) -> Option<Self> {
        call.get::<Record<Self>>(name).map(|record| record.fields)
    }

    /// Reads the fields one by one, from an object that is no `SessionSource`.
    pub(super) async fn read(source: &Live<'_>) -> Step<Self> {
        const NAMES: [&str; 13] = [
            "platform",
            "chat_id",
            "chat_name",
            "chat_type",
            "user_id",
            "user_id_alt",
            "thread_id",
            "scope_id",
            "message_id",
            "profile",
            "parent_chat_id",
            "shared_session",
            "delivered_via_upstream_relay",
        ];
        let mut fields = Map::new();
        for name in NAMES {
            let value: Option<Value> = source.known_field(name).await?;
            // An object is no value here.
            let value = value.filter(|value| value.get("$ref").is_none());
            fields.insert(name.to_owned(), value.unwrap_or_default());
        }
        serde_json::from_value(fields.into())
            .map_err(|error| HermesError::new("builtins:TypeError", error.to_string()))
    }

    /// The arguments of `NewSession` for a chat that is not in the database yet.
    pub(super) fn new_chat(&self, id: &Value) -> Value {
        json!({
            "session_id": id, "source": self.platform.as_ref().map_or("unknown", |app| &app.value),
            "user_id": self.user_id, "chat_id": self.chat_id, "chat_type": self.chat_type,
            "thread_id": self.thread_id,
        })
    }

    /// The name of the app, such as `telegram`. It is empty when it is not known.
    pub(super) fn app(&self) -> &str {
        self.platform
            .as_ref()
            .map_or("", |platform| &platform.value)
    }

    /// The name of the chat, or else its id.
    pub(super) fn room(&self) -> Option<&str> {
        let name = self.chat_name.as_deref().filter(|name| !name.is_empty());
        name.or(self.chat_id.as_deref())
    }

    /// The command that drops the message that a restart cut. Slack has no command of its own for it.
    pub(super) fn discard_command(&self) -> &'static str {
        if self.app() == "slack" {
            "/hermes discard"
        } else {
            "/discard"
        }
    }

    fn chat(&self) -> &str {
        self.chat_id.as_deref().unwrap_or_default()
    }

    fn thread(&self) -> &str {
        self.thread_id.as_deref().unwrap_or_default()
    }

    fn kind(&self) -> String {
        self.chat_type.as_deref().unwrap_or_default().to_lowercase()
    }

    /// The person, by the name that the key of the chat uses. Some apps have a second name that stays the same.
    fn person(&self) -> Option<&str> {
        let is_known = |name: &&str| !name.is_empty();
        let second = self.user_id_alt.as_deref().filter(is_known);
        second.or(self.user_id.as_deref().filter(is_known))
    }

    pub(super) fn same_matrix_room(&self, origin: &Self) -> bool {
        self.app() == "matrix"
            && origin.app() == "matrix"
            && self.chat_id == origin.chat_id
            && self.thread() == origin.thread()
    }

    /// The chat and the person of a private Telegram chat. All its topics belong to this person.
    fn telegram_owner(&self) -> Option<(&str, &str)> {
        telegram_owner(
            self.app(),
            &self.kind(),
            self.chat(),
            self.user_id.as_deref()?,
        )
    }

    fn is_same_direct_chat(&self, origin: &Self) -> bool {
        // The key of a direct chat names the chat. Only without one it names the person.
        !self.chat().is_empty() || (self.person().is_some() && self.person() == origin.person())
    }
}

fn telegram_owner<'a>(
    app: &str,
    kind: &str,
    chat: &'a str,
    person: &'a str,
) -> Option<(&'a str, &'a str)> {
    let is_known = app == "telegram" && kind == "dm" && !chat.is_empty() && !person.is_empty();
    is_known.then_some((chat, person))
}

/// A chat from the database that no app uses now.
#[derive(Default, Deserialize)]
#[serde(transparent)]
pub(super) struct Row(Map<String, Value>);

impl Row {
    fn text(&self, name: &str) -> String {
        self.0.get(name).map_or_else(String::new, text)
    }

    /// Whether the app said that all people of the chat share it.
    fn is_marked_as_shared(&self) -> bool {
        let origin = self.0.get("origin_json").and_then(Value::as_str);
        let origin = origin.and_then(|text| serde_json::from_str::<Map<String, Value>>(text).ok());
        origin.is_some_and(|origin| origin.get("shared_session").is_some_and(is_true))
    }
}

/// Whether each person of a group or of a thread has a chat of their own.
#[derive(Clone, Copy)]
pub(super) struct Sharing {
    by_person_in_groups: bool,
    by_person_in_threads: bool,
}

impl Sharing {
    pub(super) fn of(call: &Call) -> Self {
        let setting = |name, default| {
            call.need::<Value>(name)
                .map_or(default, |value| is_true(&value))
        };
        Self {
            by_person_in_groups: setting(SHARING[0], true),
            by_person_in_threads: setting(SHARING[1], false),
        }
    }

    /// Whether all people of the group or of the thread share the chat.
    fn is_shared(self, source: &Source) -> bool {
        let by_person = if source.thread().is_empty() {
            self.by_person_in_groups
        } else {
            self.by_person_in_threads
        };
        source.chat_type.as_deref() != Some("dm") && (source.shared_session || !by_person)
    }

    /// Whether a person can open the chat of `origin`, which an app uses now.
    pub(super) fn is_same_chat(self, current: &Source, origin: &Source) -> bool {
        if origin.platform != current.platform || origin.chat_id != current.chat_id {
            return false;
        }
        if current.telegram_owner().is_some() && current.telegram_owner() == origin.telegram_owner()
        {
            return true;
        }
        if current.thread() != origin.thread() {
            return false;
        }
        let kind = current.kind();
        if DIRECT.contains(&kind.as_str()) {
            return current.is_same_direct_chat(origin);
        }
        // An empty kind can be a direct chat or a group, so both must be right.
        self.is_same_group(current, origin)
            && (!kind.trim().is_empty() || current.is_same_direct_chat(origin))
    }

    /// The same for a group. The key of the other chat decides if the group shares it.
    fn is_same_group(self, current: &Source, origin: &Source) -> bool {
        self.is_shared(origin)
            || (origin.person().is_none() && current.shared_session)
            || (current.person().is_some() && current.person() == origin.person())
    }

    /// Whether all people of the group share the chat of `row`. What the message of the person says about itself
    /// is not enough: the same group can also have chats of single people.
    fn is_shared_row(self, source: &Source, row: &Row) -> bool {
        let plain = Source {
            shared_session: false,
            ..source.clone()
        };
        self.is_shared(&plain)
            || row.is_marked_as_shared()
            || (row.text("user_id").is_empty() && source.shared_session)
    }

    /// Whether the database proves that a chat belongs to the person of `source`. Old rows do not say enough, and
    /// they never have the second name of a person.
    pub(super) fn owns(self, source: &Source, row: &Row) -> bool {
        let [app, chat, thread, person] =
            ["source", "chat_id", "thread_id", "user_id"].map(|name| row.text(name));
        let Some(caller) = source.user_id.as_deref().filter(|name| !name.is_empty()) else {
            return false;
        };
        let owner = telegram_owner(&app, &row.text("chat_type").to_lowercase(), &chat, &person);
        if owner.is_some() && owner == source.telegram_owner() {
            return true;
        }
        if app.is_empty() || app != source.app() || thread != source.thread() {
            return false;
        }
        let has_second_name = source
            .user_id_alt
            .as_deref()
            .is_some_and(|name| !name.is_empty());
        let has_both_chats = !chat.is_empty() && !source.chat().is_empty();
        let is_same_person = person == caller;
        let is_own_direct_chat =
            (!has_second_name || has_both_chats) && is_same_person && chat == source.chat();
        let kind = source.kind();
        if DIRECT.contains(&kind.as_str()) {
            return is_own_direct_chat;
        }
        (!kind.trim().is_empty() || is_own_direct_chat)
            && has_both_chats
            && chat == source.chat()
            && (self.is_shared_row(source, row) || (!has_second_name && is_same_person))
    }
}
