//! What the steps of the message intake share.

use serde::Serialize;
use serde_json::{Value, json};

use super::{adapters::Gateway, ask::Done};
use crate::gateway::rules::{
    live::Live,
    values::{Truth, Tuple},
};

/// The turn that has the conversation but does not have its agent yet.
const PENDING: &str = "gateway.run:_AGENT_PENDING_SENTINEL";

/// The answer of a step: whether it took the message, and the text for the person.
pub(in crate::gateway) fn pair(taken: Option<Value>) -> Value {
    json!(Tuple {
        items: (taken.is_some(), taken)
    })
}

/// The same for a step that a person sees as an answer. A text with a time to live stays an object of Python.
pub(in crate::gateway) async fn reply(
    object: &Live<'_>,
    method: &str,
    args: impl Serialize,
) -> Done<Value> {
    Ok(json!(object.make(method, args).await?))
}

/// The value of a member of an enumeration, such as `photo` of `MessageType.PHOTO`. A text is its own value, because a
/// `StrEnum` of Python is equal to its text.
pub(in crate::gateway) async fn member(object: &Live<'_>, field: &str) -> Done<String> {
    let member: Value = object.known_field(field).await?.unwrap_or_default();
    let value = member.get("v").unwrap_or(&member);
    Ok(value.as_str().unwrap_or_default().to_owned())
}

impl<'a> Gateway<'a> {
    /// A text in the language of the person.
    pub(in crate::gateway) async fn say(&self, key: &str, named: Value) -> Done<Value> {
        let say = self.name("gateway.run_inbound:t");
        say.call_named("", [key], named).await
    }

    /// Calls a step that gives a [`pair`]. `None` means that the message goes on.
    pub(in crate::gateway) async fn step(
        &self,
        method: &str,
        args: impl Serialize,
    ) -> Done<Option<Value>> {
        let step = self.this.part_of(method, args).await?;
        let Truth(is_taken) = step.value(0).await?;
        let reply = step.item(1).await?;
        Ok(is_taken.then(|| json!(reply)))
    }

    /// What Hermes knows about a conversation that is in use.
    pub(in crate::gateway) async fn state(&self, key: &Value) -> Done<Option<Live<'a>>> {
        self.this.make("_peek_session_state", [key]).await
    }

    /// The agent that works in the conversation.
    pub(in crate::gateway) async fn agent(&self, key: &Value) -> Done<Option<Live<'a>>> {
        match self.state(key).await? {
            Some(state) => state.child("turn.agent").await,
            None => Ok(None),
        }
    }

    /// Whether the turn still waits for its agent.
    pub(in crate::gateway) async fn is_pending(&self, agent: Option<&Live<'_>>) -> Done<bool> {
        match agent {
            Some(agent) => agent.same(&self.name(PENDING)).await,
            None => Ok(false),
        }
    }
}
