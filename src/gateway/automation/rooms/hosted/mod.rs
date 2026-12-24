//! The rooms of a gateway that runs all bots in one program: which bots can be members, and the steps that only this
//! kind of gateway has.

pub(in crate::gateway::automation) mod away;
pub(in crate::gateway::automation) mod controls;
pub(in crate::gateway::automation) mod homes;
pub(in crate::gateway::automation) mod inputs;
pub(in crate::gateway::automation) mod members;
pub(in crate::gateway::automation) mod rpc;
pub(in crate::gateway::automation) mod seats;
pub(in crate::gateway::automation) mod start;
pub(in crate::gateway::automation) mod transport;

use serde_json::Value;

use crate::gateway::{
    access::ask::Done,
    automation::tools::refusal,
    busy::made,
    python::{NoValue, parse},
    rules::{
        HermesError,
        live::Live,
        values::{HermesPath, Plain},
    },
};

/// The names of a turn.
const IDENTITY: &str = "persistence.gateway.hosted_rooms:HostedTaskIdentity";

fn wrong(error: &serde_json::Error) -> HermesError {
    HermesError::new("builtins:ValueError", error.to_string())
}

/// The refusal for a wrong value. The text is only the cause, so the other side does not see it.
fn mismatch(text: &str) -> HermesError {
    let cause = HermesError::new("builtins:ValueError", text);
    refusal("permission_denied").because(&cause)
}

fn no_json() -> HermesError {
    HermesError::new("json.decoder:JSONDecodeError", "it is no JSON")
}

/// `json.loads(text)`.
pub(in crate::gateway::automation) async fn loads(near: &Live<'_>, text: &str) -> Done<Value> {
    match parse(text) {
        Ok(value) => Ok(Plain(value).into()),
        Err(NoValue::OnlyPython) => near.function("json:loads", [text]).await,
        Err(NoValue::Broken) => Err(no_json()),
    }
}

/// Whether the path is the real one, without a link in it: `path == path.resolve()`.
async fn is_real(near: &Live<'_>, path: &HermesPath) -> Done<bool> {
    let resolve = made("operator:methodcaller", &["resolve"]);
    let real: HermesPath = near.function("operator:call", (resolve, path)).await?;
    Ok(real == *path)
}

/// `value == true`, and nothing else that Python takes for true.
fn is_yes(value: &Value) -> bool {
    *value == Value::Bool(true)
}
