//! What all chat apps have in common. It is `gateway/platforms/base.py` of Hermes.
//!
//! The code of each app takes the class `BasePlatformAdapter` of Hermes and changes some of its functions. So a function
//! here calls the others by their Python names. Then the one of the app answers, if it has its own.

mod answers;
mod batches;
mod callbacks;
mod cards;
mod extras;
mod files;
mod history;
mod identity;
mod intake;
mod network;
mod pending;
mod session_command;
mod sessions;
mod setup;
mod state;
mod turns;
mod typing;
mod voice;

pub(in crate::gateway) use pending::with_caption;
use serde_json::{Value, json};

use super::{
    Result, caught,
    live::text_of,
    objects::{self, shown},
    values::is_true,
};
use crate::gateway::rules::values::NEW;
use crate::gateway::rules::{Call, HermesError, Rule, live::Live, values::Object};

pub(super) const RULES: &[&[Rule]] = &[
    answers::RULES,
    batches::RULES,
    callbacks::RULES,
    cards::RULES,
    extras::RULES,
    files::RULES,
    history::RULES,
    identity::RULES,
    intake::RULES,
    network::RULES,
    pending::RULES,
    session_command::RULES,
    sessions::RULES,
    setup::RULES,
    state::RULES,
    turns::RULES,
    typing::RULES,
    voice::RULES,
];

/// The name of the app in a line of the log, such as `[Telegram]`.
async fn tag(this: &Live<'_>) -> Result<String> {
    let name: Value = this.field("name").await?;
    Ok(format!("[{}]", text_of(&name)))
}

/// Gives fields of `self` new values, all at the same time.
async fn change(call: &Call, fields: Value) -> Result<()> {
    let Value::Object(fields) = fields else {
        return Ok(());
    };
    let fields = fields.into_iter();
    let set = fields.map(|(name, value)| (format!("self.{name}"), value));
    let nothing = Object::name("builtins:bool");
    let (done, _) = call
        .python_with::<bool>(set.collect(), &nothing, "", json!([]), json!({}))
        .await;
    done.map(drop)
}

/// The dictionary or the set in a field. A test can make an adapter without it, and then the field gets a new one.
async fn kept<'a>(owner: &Live<'a>, field: &str, class: &str) -> Result<Live<'a>> {
    if let Some(value) = owner.child(field).await? {
        return Ok(value);
    }
    let value = owner.other(class).part_of("", ()).await?;
    owner.set(field, &value).await?;
    Ok(value)
}

/// `a is b`, where both can be `None`.
async fn are_same(a: Option<&Live<'_>>, b: Option<&Live<'_>>) -> Result<bool> {
    match (a, b) {
        (Some(a), Some(b)) => a.same(b).await,
        (a, b) => Ok(a.is_none() && b.is_none()),
    }
}

/// `type(value).__name__`.
pub(super) async fn class_name(any: &Live<'_>, value: &Value) -> Result<String> {
    let class = any.other("builtins:type").part_of("", [value]).await?;
    class.field("__name__").await
}

/// `except asyncio.CancelledError`.
fn is_cancelled(error: &HermesError) -> bool {
    error.class_name() == "CancelledError"
}

/// `SendResult(success=False, error=...)`.
fn refused(problem: &str) -> Value {
    json!({
        (NEW.as_str()): "gateway.platforms.base:SendResult", "args": [], "named": {"success": false, "error": problem},
    })
}

/// The answer of an app that cannot do it.
fn not_supported() -> Value {
    refused("Not supported")
}
