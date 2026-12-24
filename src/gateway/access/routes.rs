//! Which profile answers which chat. It is `gateway/profile_routing.py` of Hermes.
//!
//! `profile_routes` in the settings sends a chat, a thread, a server or a person to a profile. The route that says
//! most about the message wins. A route belongs to the bot of one profile: a message to another bot does not follow it.

use std::cmp::Reverse;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{
    people::is_whatsapp,
    whatsapp::{self, Names},
};
use crate::gateway::{
    python::{known_repr, strip},
    rules::{
        Answer, Call, HermesError, Rule,
        values::{Object, Record, Tuple, is_true, to_text},
    },
};

const NAMES: &[&str] = &[whatsapp::FOLDERS, whatsapp::HOME, whatsapp::LAUNCH_HOME];

pub(super) const RULES: &[Rule] = &[
    Rule::plain(
        "gateway.profile_routing:ProfileRouteRejected.profile",
        &["args"],
        |call| {
            let Tuple { items } = call.need::<Tuple<Vec<Value>>>("args")?;
            Some(items.into_iter().nth(1).unwrap_or_default().into())
        },
    ),
    Rule::plain(
        "gateway.profile_routing:ProfileRouteRejected.__str__",
        &["args"],
        |call| {
            let Tuple { items } = call.need::<Tuple<Vec<Value>>>("args")?;
            Some(
                items
                    .first()
                    .map_or_else(|| Some(String::new()), to_text)?
                    .into(),
            )
        },
    )
    .keeps(&["self"]), // Rust gets an error with its text, and this makes the text
    Rule::plain(
        "gateway.profile_routing:ProfileRoute.specificity",
        &[],
        |call| {
            let Record { fields: route, .. } = call.get::<Record<Route>>("self")?;
            Some(route.weight().into())
        },
    ),
    Rule::plain(
        "gateway.profile_routing:ProfileRoute.matches",
        NAMES,
        |call| {
            let Record { fields: route, .. } = call.get::<Record<Route>>("self")?;
            Some(Place::of(call)?.fits(&route).into())
        },
    ),
    Rule::flow(
        "gateway.profile_routing:parse_profile_routes",
        &[],
        |call| Box::pin(async move { parse(&call, call.get("raw")?).await }),
    ),
    Rule::plain(
        "gateway.profile_routing:match_profile_route",
        NAMES,
        |call| {
            let routes: Vec<Record<Route>> = call.get("routes")?;
            let place = Place::of(call)?;
            let route = routes.iter().find(|route| place.fits(&route.fields));
            Answer::of(&route)
        },
    ),
];

/// One entry of `profile_routes`.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub(super) struct Route {
    /// Only for the log.
    name: Value,
    pub(super) platform: String,
    pub(super) profile: String,
    guild_id: Option<String>,
    pub(super) chat_id: Option<String>,
    pub(super) thread_id: Option<String>,
    enabled: Value,
    /// The profile with the bot. `None` is the bot of the default profile.
    bot_profile: Option<String>,
    user_id: Option<String>,
}

impl Route {
    pub(super) fn is_for_default_bot(&self) -> bool {
        is_true(&self.enabled) && self.bot_profile.is_none()
    }

    /// The route as Python knows it.
    pub(super) fn record(&self) -> Record<&Self> {
        let class = "gateway.profile_routing:ProfileRoute".to_owned();
        Record {
            class,
            fields: self,
        }
    }

    /// More is more exact: a person says more than a thread, and a thread more than a chat.
    fn weight(&self) -> u8 {
        let is_set = |id: &Option<String>| u8::from(id.as_ref().is_some_and(|id| !id.is_empty()));
        2 * is_set(&self.guild_id)
            + 4 * is_set(&self.chat_id)
            + 8 * is_set(&self.thread_id)
            + 16 * is_set(&self.user_id)
    }
}

/// Where a message comes from, as far as a route cares.
#[derive(Default)]
pub(super) struct Place<'a> {
    pub(super) app: String,
    pub(super) guild: Option<String>,
    pub(super) chat: Option<String>,
    pub(super) thread: Option<String>,
    /// The channel with the thread.
    pub(super) parent: Option<String>,
    /// The profile whose bot got the message.
    pub(super) bot: Option<String>,
    pub(super) person: Option<String>,
    /// For the other names of a person in `WhatsApp`.
    pub(super) call: Option<&'a Call>,
}

impl<'a> Place<'a> {
    fn of(call: &'a Call) -> Option<Self> {
        // A route has only texts, so an id of another kind never fits. Its form here is no id either.
        let id = |name| {
            let id: Value = call.get(name)?;
            Some(match id {
                Value::Null => None,
                Value::String(id) => Some(id),
                id => Some(id.to_string()),
            })
        };
        Some(Self {
            app: call.get("platform")?,
            guild: id("guild_id")?,
            chat: id("chat_id")?,
            thread: id("thread_id")?,
            parent: id("parent_chat_id")?,
            bot: call.get("adapter_profile")?,
            person: id("user_id")?,
            call: Some(call),
        })
    }

    /// Everything that the route names must be right.
    pub(super) fn fits(&self, route: &Route) -> bool {
        let is_any = |id: &Option<String>| id.as_ref().is_none_or(String::is_empty);
        let is_person = |person: &String| {
            // A route with an empty person is a mistake, and it must not take the messages of all people.
            !strip(person).is_empty() && Some(person) == self.person.as_ref()
        };
        is_true(&route.enabled)
            && route.platform == self.app
            && bot_name(route.bot_profile.as_deref()) == bot_name(self.bot.as_deref())
            && route.user_id.as_ref().is_none_or(is_person)
            && (is_any(&route.thread_id) || route.thread_id == self.thread)
            && (is_any(&route.chat_id) || self.is_chat(route.chat_id.as_deref()))
            && (is_any(&route.guild_id) || route.guild_id == self.guild)
    }

    fn is_chat(&self, id: Option<&str>) -> bool {
        let chats = [self.chat.as_deref(), self.parent.as_deref()];
        chats.contains(&id)
            || (is_whatsapp(&self.app) && chats.iter().any(|chat| self.is_same_person(id, *chat)))
    }

    /// The private chat of a person in `WhatsApp` has the same names as the person.
    /// It is `gateway.profile_routing:_is_whatsapp_non_user_chat` of Hermes and
    /// `gateway.profile_routing:_whatsapp_user_chat_ids_match` of Hermes.
    fn is_same_person(&self, one: Option<&str>, other: Option<&str>) -> bool {
        let is_person = |chat: &&str| {
            let chat = strip(chat).to_lowercase();
            let is_group = ["@g.us", "@broadcast", "@newsletter"]
                .iter()
                .any(|ending| chat.ends_with(ending));
            !chat.is_empty() && !is_group
        };
        let (Some(one), Some(other)) = (one.filter(is_person), other.filter(is_person)) else {
            return false;
        };
        let names = self.call.and_then(|call| Names::of(call, None));
        names.is_some_and(|names| !names.all(one).is_disjoint(&names.all(other)))
    }
}

/// `None` is the bot of the default profile.
/// It is `gateway.profile_routing:_bot_profile_key` of Hermes.
fn bot_name(profile: Option<&str>) -> Option<&str> {
    let profile = strip(profile.unwrap_or_default());
    (!profile.is_empty() && profile != "default").then_some(profile)
}

/// Reads `profile_routes` of the settings. The most exact route comes first. An entry that makes no sense is left out.
async fn parse(call: &Call, raw: Value) -> Option<Answer> {
    if !is_true(&raw) {
        return Some(Value::Array(Vec::new()).into());
    }
    let Value::Array(entries) = raw else {
        return None;
    };
    // Python must do the whole list or nothing, because each line of the log must come one time.
    let is_known = |entry: &Value| {
        ["platform", "bot_profile"]
            .iter()
            .all(|name| matches!(entry.get(name), None | Some(Value::Null | Value::String(_))))
            && ["guild_id", "chat_id", "thread_id", "user_id", "name"]
                .iter()
                .all(|name| {
                    entry
                        .get(name)
                        .is_none_or(|value| known_repr(value).is_some())
                })
    };
    if !entries.iter().all(is_known) {
        return None;
    }
    let mut routes = Vec::new();
    for entry in entries {
        match route(call, &entry).await {
            Ok(route) => routes.extend(route),
            Err(error) => return Some(Answer::raises(error)),
        }
    }
    routes.sort_by_key(|route| Reverse(route.weight()));
    tracing::debug!(
        "Loaded {} profile routes (most-specific-first)",
        routes.len()
    );
    Answer::of(&routes.iter().map(Route::record).collect::<Vec<_>>())
}

async fn route(call: &Call, entry: &Value) -> Result<Option<Route>, HermesError> {
    let Value::Object(entry) = entry else {
        return Ok(None);
    };
    let field = |name| entry.get(name).cloned();
    let name = field("name").unwrap_or_else(|| "".into());
    let shown = match &name {
        Value::String(name) => name.clone(),
        name => known_repr(name).unwrap_or_default(),
    };
    let platform = field("platform").filter(is_true);
    let profile = field("profile").filter(is_true);
    let (Some(Value::String(platform)), Some(profile)) = (platform, profile) else {
        tracing::warn!("Skipping profile route {shown}: missing platform or profile");
        return Ok(None);
    };
    // The name becomes a part of a path, so it must be a real name of a profile.
    let Some(profile) = profile_name(call, &profile).await? else {
        // `%r` shows the name in its last form.
        let profile = match &profile {
            Value::String(name) if !strip(name).is_empty() => {
                known_repr(&strip(name).to_lowercase().into())
            }
            other => known_repr(other),
        };
        let profile = profile.unwrap_or_default();
        tracing::warn!("Skipping profile route {shown}: invalid profile name {profile}");
        return Ok(None);
    };
    let person = field("user_id");
    let is_empty = |person: &Value| match person {
        Value::Null => true,
        Value::String(person) => strip(person).is_empty(),
        _ => false,
    };
    if person.as_ref().is_some_and(is_empty) {
        tracing::warn!("Skipping profile route {shown}: user_id cannot be null or empty");
        return Ok(None);
    }
    let bot = field("bot_profile");
    let bot = bot_name(bot.as_ref().and_then(Value::as_str)).map(str::to_owned);
    Ok(Some(Route {
        name,
        platform,
        profile,
        guild_id: id(field("guild_id")),
        chat_id: id(field("chat_id")),
        thread_id: id(field("thread_id")),
        user_id: id(person),
        enabled: field("enabled").unwrap_or(Value::Bool(true)),
        bot_profile: bot,
    }))
}

/// `None` is no name of a profile.
async fn profile_name(call: &Call, name: &Value) -> Result<Option<String>, HermesError> {
    let ask = async |function: &str, name: &Value| {
        let function = Object::name(function);
        let answer = call.python::<Value>(&function, "", json!([name]), json!({}));
        match answer.await {
            Err(error)
                if ["ValueError", "ImportError", "ModuleNotFoundError"]
                    .contains(&error.class_name()) =>
            {
                Ok(None)
            }
            answer => answer.map(Some),
        }
    };
    let Some(name) = ask("hermes_cli.profiles:normalize_profile_name", name).await? else {
        return Ok(None);
    };
    let is_right = ask("hermes_cli.profiles:validate_profile_name", &name).await?;
    Ok(is_right.and_then(|_| name.as_str().map(str::to_owned)))
}

/// The ids of a message are texts, and YAML reads an id without quotes as a number.
/// It is `gateway.profile_routing:_coerce_route_id` of Hermes.
fn id(value: Option<Value>) -> Option<String> {
    let value = value?;
    match &value {
        Value::Null => return None,
        Value::String(id) => return Some(id.clone()),
        Value::Number(number) if !number.is_f64() => return Some(number.to_string()),
        _ => {}
    }
    let kind = match &value {
        Value::Bool(_) => "bool",
        Value::Number(_) => "float",
        Value::Array(_) => "list",
        value if value.get("$tuple").is_some() => "tuple",
        _ => "dict",
    };
    let text = known_repr(&value).unwrap_or_default();
    tracing::warn!(
        "Profile route discriminator {text} (type {kind}) can never match an inbound id — quote it in config.yaml \
         (e.g. chat_id: \"{text}\")."
    );
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn route(fields: &Value) -> Route {
        let mut route = json!({
            "name": "", "platform": "telegram", "profile": "work", "enabled": true, "guild_id": null, "chat_id": null,
            "thread_id": null, "bot_profile": null, "user_id": null,
        });
        route
            .as_object_mut()
            .unwrap()
            .extend(fields.as_object().unwrap().clone());
        serde_json::from_value(route).unwrap()
    }

    fn place() -> Place<'static> {
        Place {
            app: "telegram".to_owned(),
            chat: Some("1".to_owned()),
            parent: Some("9".to_owned()),
            person: Some("5".to_owned()),
            ..Place::default()
        }
    }

    #[test]
    fn everything_that_a_route_names_must_be_right() {
        for (fields, fits) in [
            (json!({}), true),
            (json!({"chat_id": "1"}), true),
            (json!({"chat_id": "9"}), true),
            (json!({"chat_id": "2"}), false),
            (json!({"chat_id": "1", "thread_id": "3"}), false),
            (json!({"user_id": " "}), false),
            (json!({"user_id": "5"}), true),
            (json!({"guild_id": "7"}), false),
            (json!({"bot_profile": "work"}), false),
            (json!({"bot_profile": " default "}), true),
            (json!({"enabled": false}), false),
        ] {
            assert_eq!(place().fits(&route(&fields)), fits, "{fields}");
        }
    }
}
