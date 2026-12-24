//! Sends a message to any chat, not only as an answer in the same chat. Timed jobs, the command `hermes send` and the
//! board of tasks use it. It is the folder `gateway/outbound` of Hermes.

mod parts;
mod routes;
mod senders;
mod slack;
mod targets;
mod tool;

use serde_json::{Map, Value, json};

use super::{Result, caught, objects::shown, values::is_true};
use crate::gateway::rules::{Rule, live::Live, values::Dict};

pub(in crate::gateway) use parts::{caption, without_passwords};

pub(super) const RULES: [&[Rule]; 6] = [
    parts::RULES,
    routes::RULES,
    senders::RULES,
    slack::RULES,
    targets::RULES,
    tool::RULES,
];

const NOTHING_LEFT: &str = "No deliverable text or media remained after processing MEDIA tags";

/// What a sender gives back: a dictionary in most cases, or an object of an adapter.
enum Outcome<'a> {
    Fields(Map<String, Value>),
    Other(Option<Live<'a>>),
}

impl<'a> Outcome<'a> {
    async fn of(result: Option<Live<'a>>) -> Result<Self> {
        if let Some(object) = &result
            && object.is_one_of(&["builtins:dict"]).await?
        {
            let Dict(fields) = object.field("").await?;
            return Ok(Self::Fields(fields));
        }
        Ok(Self::Other(result))
    }

    fn get(&self, name: &str) -> Option<&Value> {
        match self {
            Self::Fields(fields) => fields.get(name).filter(|value| is_true(value)),
            Self::Other(_) => None,
        }
    }

    fn has_error(&self) -> bool {
        self.get("error").is_some()
    }

    fn value(self) -> Value {
        match self {
            Self::Fields(fields) => fields.into(),
            Self::Other(object) => json!(object),
        }
    }
}

/// An answer that says why nothing went out.
fn refused<'a>(text: impl Into<String>) -> Outcome<'a> {
    let mut fields = Map::new();
    fields.insert("error".to_owned(), text.into().into());
    Outcome::Fields(fields)
}

/// The text of an error without passwords.
async fn clean(any: &Live<'_>, text: &str) -> Result<String> {
    any.function("gateway.outbound.senders:_sanitize_error_text", [text])
        .await
}

/// The same answer, but without passwords in the text.
async fn refused_clean<'a>(any: &Live<'_>, text: &str) -> Result<Outcome<'a>> {
    Ok(refused(clean(any, text).await?))
}

/// What the plugins say about an app.
async fn entry<'a>(any: &Live<'a>, app: &str) -> Result<Option<Live<'a>>> {
    let registry = any.other("gateway.platform_registry:platform_registry");
    registry.make("get", [app]).await
}

/// The same. A new process has not looked for the plugins yet.
async fn found_entry<'a>(any: &Live<'a>, app: &str) -> Result<Option<Live<'a>>> {
    let registry = any.other("gateway.platform_registry:platform_registry");
    if !registry.says("is_registered", [app]).await? {
        find_plugins(any).await?;
    }
    entry(any, app).await
}

async fn find_plugins(any: &Live<'_>) -> Result<()> {
    let find = any.other("hermes_cli.plugins:discover_plugins");
    find.run("", ()).await
}

/// Whether an app is one that the settings of Hermes know by name.
async fn is_known(any: &Live<'_>, app: &str) -> Result<bool> {
    let all = any.other("gateway.config:Platform").items().await?;
    for one in all {
        if one.field::<Value>("value").await? == app {
            return Ok(true);
        }
    }
    Ok(false)
}
