//! Which conversation a message belongs to: the key of a chat, such as `agent:main:telegram:dm:42`. It is a part of
//! `gateway/session.py` of Hermes.
//!
//! All parts of Hermes find a conversation by this key, also after a restart. So another version must write each key in
//! the same way.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value};

use super::{
    identity::namespace,
    prompt::safe_name,
    source::{Source, source_needs},
    whatsapp::{self, Names, NotAName},
};
use crate::gateway::{
    python::pattern,
    rules::{Answer, Call, HermesError, Rule, values::Truth},
};

pub(super) const RULES: &[Rule] = &[
    Rule::plain("gateway.session:_session_key_namespace", &[], |call| {
        let profile: Option<String> = call.get("profile")?;
        Some(namespace(profile.as_deref()).into())
    }),
    Rule::plain(
        "gateway.session:is_shared_multi_user_session",
        source_needs!(".source"),
        |call| {
            let source = Source::of(call, ".source")?;
            Some(Sharing::of(call)?.is_shared(&source).into())
        },
    ),
    Rule::plain(
        "gateway.session:label_shared_sender",
        source_needs!(".source"),
        |call| {
            let (source, text): (_, String) = (Source::of(call, ".source")?, call.get("text")?);
            Some(Sharing::of(call)?.with_sender(&source, text).into())
        },
    ),
    Rule::plain(
        "gateway.session:_canonical_participant",
        source_needs!(
            ".source",
            whatsapp::FOLDERS,
            whatsapp::HOME,
            whatsapp::LAUNCH_HOME,
        ),
        |call| {
            let source = Source::of(call, ".source")?;
            let person = Sender::of(call, &source)?.person();
            Some(Answer::result(person.map_err(HermesError::from)))
        },
    ),
    Rule::plain(
        "gateway.session:is_single_principal_session",
        source_needs!(
            ".source",
            whatsapp::FOLDERS,
            whatsapp::HOME,
            whatsapp::LAUNCH_HOME,
        ),
        |call| {
            let source = Source::of(call, ".source")?;
            source.platform.as_ref()?;
            let is_alone = Sharing::of(call)?.is_alone(&Sender::of(call, &source)?);
            Some(Answer::result(is_alone.map_err(HermesError::from)))
        },
    ),
    Rule::plain(
        "gateway.session:build_session_key",
        source_needs!(
            ".source",
            whatsapp::FOLDERS,
            whatsapp::HOME,
            whatsapp::LAUNCH_HOME,
        ),
        |call| {
            let source = Source::of(call, ".source")?;
            let profile: Option<String> = call.get("profile")?;
            if let Some(key) = source.detached_route.as_ref().filter(|key| !key.is_empty()) {
                return Some(key.clone().into());
            }
            source.platform.as_ref()?;
            let sender = Sender::of(call, &source)?;
            let key = Sharing::of(call)?.key(&sender, profile.as_deref());
            Some(Answer::result(key.map_err(HermesError::from)))
        },
    ),
    Rule::plain("gateway.session:parse_session_key", &[], |call| {
        let key: String = call.get("session_key")?;
        Some(read(&key).map_or(Value::Null, Value::Object).into())
    }),
];

/// Whether each person of a group or of a thread has a conversation of their own.
#[derive(Clone, Copy, Debug)]
pub(super) struct Sharing {
    pub(super) by_person_in_groups: bool,
    pub(super) by_person_in_threads: bool,
}

/// The sender of a message, with the other names of a person in `WhatsApp`.
struct Sender<'a> {
    source: &'a Source,
    names: Option<Names>,
}

impl<'a> Sender<'a> {
    fn of(call: &Call, source: &'a Source) -> Option<Self> {
        let names = if source.app() == "whatsapp" {
            Some(Names::of(call, source.receiver_home())?)
        } else {
            None
        };
        Some(Self { source, names })
    }

    /// The id of the person. `WhatsApp` has several ids for one person, and each one must give the same key.
    fn person(&self) -> Result<Option<String>, NotAName> {
        let Source {
            user_id,
            user_id_alt,
            ..
        } = self.source;
        let id = user_id_alt.as_ref().filter(|id| !id.is_empty());
        let id = id.or(user_id.as_ref()).cloned();
        match (&self.names, &id) {
            (Some(names), Some(name)) if !name.is_empty() => {
                let main = names.main(name)?;
                Ok(Some(main).filter(|main| !main.is_empty()).or(id))
            }
            _ => Ok(id),
        }
    }

    /// The id of the private chat. In `WhatsApp` it is the id of the person.
    fn private_chat(&self) -> Result<Option<String>, NotAName> {
        let chat = self.source.chat_id.clone();
        match &self.names {
            Some(names) => names.main(&chat.unwrap_or_default()).map(Some),
            None => Ok(chat),
        }
    }
}

/// `None` for an empty text.
fn known(id: Option<&String>) -> Option<&String> {
    id.filter(|id| !id.is_empty())
}

impl Sharing {
    fn of(call: &Call) -> Option<Self> {
        Some(Self {
            by_person_in_groups: call.get::<Truth>("group_sessions_per_user")?.0,
            by_person_in_threads: call.get::<Truth>("thread_sessions_per_user")?.0,
        })
    }

    /// Whether several people share the conversation.
    pub(super) fn is_shared(self, source: &Source) -> bool {
        let is_by_person = if known(source.thread_id.as_ref()).is_some() {
            self.by_person_in_threads
        } else {
            self.by_person_in_groups
        };
        source.chat_type.as_deref() != Some("dm") && (source.shared_session.0 || !is_by_person)
    }

    /// The text with the name of the person before it, if several people share the conversation. The person chose the
    /// name, so it must not look like a part of the text. Slack has an id that nobody can choose.
    fn with_sender(self, source: &Source, text: String) -> String {
        let Some(name) = known(source.user_name.as_ref()).filter(|_| self.is_shared(source)) else {
            return text;
        };
        let name = safe_name(name);
        match known(source.user_id.as_ref()) {
            Some(id) if source.app() == "slack" => {
                format!("[{name} | Slack user <@{id}>] {text}")
            }
            _ => format!("[{name}] {text}"),
        }
    }

    /// Whether the conversation belongs to one person. A right for the conversation is then a right for this person.
    fn is_alone(self, sender: &Sender<'_>) -> Result<bool, NotAName> {
        let source = sender.source;
        let kind = source.chat_type.as_deref();
        if source.shared_session.0 || kind == Some("webhook") {
            return Ok(false);
        }
        let has_person = known(sender.person()?.as_ref()).is_some();
        if kind == Some("dm") {
            // These look like a private chat, but everybody who knows the name can write there.
            let is_open = ["ntfy", "raft", "a2a"].contains(&source.app());
            return Ok(!is_open && (known(source.chat_id.as_ref()).is_some() || has_person));
        }
        let thread = known(source.thread_id.as_ref());
        let thread = thread.or(known(source.prospective_thread_id.as_ref()));
        Ok(has_person
            && self.by_person_in_groups
            && (self.by_person_in_threads || thread.is_none()))
    }

    /// The key: the profile, the app, the kind of the chat, the workspace of Slack, the chat, the thread and the
    /// person. Parts that do not matter are left out.
    fn key(self, sender: &Sender<'_>, profile: Option<&str>) -> Result<String, NotAName> {
        let source = sender.source;
        let kind = source.chat_type.as_deref().unwrap_or("None");
        let is_private = kind == "dm";
        let chat = if is_private {
            sender.private_chat()?
        } else {
            source.chat_id.clone()
        };
        let chat = known(chat.as_ref());
        let own_thread = known(source.thread_id.as_ref());
        // The answer to a message in a channel can open a thread. Then the message belongs to this thread already.
        let next_thread = known(source.prospective_thread_id.as_ref()).filter(|_| !is_private);
        let thread = own_thread.or(next_thread);
        let kind = if thread.is_some() && own_thread.is_none() {
            "thread"
        } else {
            kind
        };
        let is_by_person = if is_private {
            // Without a chat, the person must keep the private chats apart.
            chat.is_none()
        } else {
            self.by_person_in_groups
                && (thread.is_none() || self.by_person_in_threads)
                && !source.shared_session.0
        };
        let person = if is_by_person { sender.person()? } else { None };
        let person = known(person.as_ref());
        let workspace = known(source.scope_id.as_ref()).filter(|_| source.app() == "slack");

        let first = namespace(profile);
        let last = if is_private {
            [person, thread]
        } else {
            [thread, person]
        };
        let rest = [workspace, chat].into_iter().chain(last).flatten();
        let parts = [&first, source.app(), kind].into_iter();
        Ok(parts
            .chain(rest.map(String::as_str))
            .collect::<Vec<_>>()
            .join(":"))
    }
}

/// Whether the text is an id of Slack with one of these first letters. As in Python, a line can end after it.
fn is_slack_id(text: &str, first: &str) -> bool {
    let text = text.strip_suffix('\n').unwrap_or(text);
    let is_plain = |letter: char| letter.is_ascii_uppercase() || letter.is_ascii_digit();
    text.len() >= 3
        && text.starts_with(|letter| first.contains(letter))
        && text.chars().all(is_plain)
}

/// Where the chat is in a key of Slack. Only Slack has the workspace before the chat, and not always.
/// It is `gateway.session:_slack_chat_slot` of Hermes.
fn slack_chat(parts: &[&str]) -> usize {
    let (Some(first), Some(second)) = (parts.get(4), parts.get(5)) else {
        return 4;
    };
    let has_workspace =
        is_slack_id(first, "TE") || (is_slack_id(second, "CDG") && !is_slack_id(first, "CDG"));
    if has_workspace { 5 } else { 4 }
}

fn is_profile(name: &str) -> bool {
    let is_plain = |letter: char| letter.is_ascii_lowercase() || letter.is_ascii_digit();
    (1..=64).contains(&name.len())
        && name.starts_with(is_plain)
        && name
            .chars()
            .all(|letter| is_plain(letter) || "_-".contains(letter))
}

/// The parts of a key. `None` is another kind of key. In a group, the part after the chat can be a person, so only a
/// part that must be a thread counts as one.
pub(super) fn read(key: &str) -> Option<Map<String, Value>> {
    static SLACK_THREAD: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\d+\.\d+\n?$"));
    let parts: Vec<_> = key.split(':').collect();
    let ["agent", profile, app, kind, _, ..] = parts[..] else {
        return None;
    };
    if profile != "main~" && !is_profile(profile) {
        return None;
    }
    let is_slack = app == "slack";
    let at = if is_slack { slack_chat(&parts) } else { 4 };
    let mut found = Map::new();
    let mut add = |name: &str, value: &str| found.insert(name.to_owned(), value.into());
    add("platform", app);
    add("chat_type", kind);
    add("chat_id", parts[at]);
    if at == 5 {
        add("scope_id", parts[4]);
    }
    match profile {
        "main" => {}
        "main~" => drop(add("profile", "main")),
        profile => drop(add("profile", profile)),
    }
    if let Some(thread) = parts.get(at + 1)
        && (["dm", "thread"].contains(&kind) || (is_slack && SLACK_THREAD.is_match(thread)))
    {
        add("thread_id", thread);
    }
    Some(found)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn key(source: Value, by_person: [bool; 2], profile: Option<&str>) -> String {
        let source: Source = serde_json::from_value(source).unwrap();
        let [by_person_in_groups, by_person_in_threads] = by_person;
        let sharing = Sharing {
            by_person_in_groups,
            by_person_in_threads,
        };
        let names = None;
        let sender = Sender {
            source: &source,
            names,
        };
        sharing.key(&sender, profile).unwrap()
    }

    fn app(name: &str) -> Value {
        json!({"$enum": "gateway.config:Platform", "v": name})
    }

    #[test]
    fn a_key_has_only_the_parts_that_matter() {
        let source = |app_name: &str, more: Value| {
            let mut source = json!({"platform": app(app_name), "chat_type": "group", "chat_id": "C1", "user_id": "U1"});
            let fields = source.as_object_mut().unwrap();
            fields.extend(more.as_object().unwrap().clone());
            source
        };
        let private = json!({"chat_type": "dm", "thread_id": "7"});
        for (source, by_person, profile, expected) in [
            (
                source("telegram", json!({})),
                [true, false],
                None,
                "agent:main:telegram:group:C1:U1",
            ),
            (
                source("telegram", json!({})),
                [false, false],
                Some("main"),
                "agent:main~:telegram:group:C1",
            ),
            (
                source("telegram", private.clone()),
                [true, false],
                Some("work"),
                "agent:work:telegram:dm:C1:7",
            ),
            (
                source(
                    "telegram",
                    json!({"chat_type": "dm", "chat_id": "", "thread_id": "7"}),
                ),
                [true, false],
                None,
                "agent:main:telegram:dm:U1:7",
            ),
            (
                source(
                    "discord",
                    json!({"prospective_thread_id": "9", "scope_id": "G1"}),
                ),
                [true, true],
                None,
                "agent:main:discord:thread:C1:9:U1",
            ),
            (
                source("slack", json!({"scope_id": "T1", "thread_id": "1.2"})),
                [true, false],
                None,
                "agent:main:slack:group:T1:C1:1.2",
            ),
        ] {
            assert_eq!(key(source, by_person, profile), expected);
        }
    }

    #[test]
    fn a_key_can_be_read_again() {
        let read = |key| read(key).map(Value::Object);
        assert_eq!(
            read("agent:main:slack:group:T012:C012:1700.0001"),
            Some(
                json!({"platform": "slack", "chat_type": "group", "chat_id": "C012", "scope_id": "T012", "thread_id": "1700.0001"})
            )
        );
        assert_eq!(
            read("agent:main~:telegram:group:-5:7"),
            Some(
                json!({"platform": "telegram", "chat_type": "group", "chat_id": "-5", "profile": "main"})
            )
        );
        for other in ["agent:main:telegram:dm", "agent:Main:a:b:c", "room:x:a:b:c"] {
            assert_eq!(read(other), None);
        }
    }
}
