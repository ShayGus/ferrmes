//! What other parts of the gateway want to do right after an answer, for example to show a warning under it.

use serde_json::{Value, json};

use super::{Result, caught, is_true};
use crate::gateway::{
    python::whole_number,
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Object, Tuple},
    },
};

const CHAIN: &str = "gateway.platforms.base:BasePlatformAdapter._chain_callbacks.<locals>._chained";
const LONGEST_WAIT: &str = ":_POST_DELIVERY_CALLBACK_TIMEOUT_SECONDS";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.platforms.base:BasePlatformAdapter.register_post_delivery_callback",
        &[],
        |call, session_key: Value, callback: Value, generation: Value| async {
            let this = Live::argument(call, "self");
            if is_true(&session_key) && is_callable(&this, &callback).await? {
                add(&this, &session_key, callback, &generation).await?;
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._chain_callbacks",
        &[],
        |call| async {
            let known = json!({"callbacks": Object::argument("callbacks")});
            let callbacks = Live::argument(call, "callbacks");
            callbacks.callback(CHAIN, known, &[]).await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._chain_callbacks.<locals>._chained",
        &[],
        |call| async {
            for callback in Live::argument(call, "callbacks").items().await? {
                // `run` also waits for the result when it is an `async` one.
                if caught(callback.run("", ()).await)?.is_err() {
                    tracing::debug!("Post-delivery callback failed");
                }
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter.pop_post_delivery_callback",
        &[],
        |call, session_key: Value, generation: Value| async {
            let this = Live::argument(call, "self");
            if !is_true(&session_key) {
                return Ok(Value::Null);
            }
            let callbacks = this.part("_post_delivery_callbacks").await?;
            let entry: Value = callbacks.call("get", [&session_key]).await?;
            let (known, callback) = parts(entry);
            if callback.is_null()
                || (!generation.is_null()
                    && (known.is_null() || integer(&known)? != integer(&generation)?))
            {
                return Ok(Value::Null);
            }
            callbacks.run("pop", (session_key, ())).await?;
            Ok(if is_callable(&this, &callback).await? {
                callback
            } else {
                Value::Null
            })
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._fire_post_delivery_callback",
        &[LONGEST_WAIT],
        |call, session_key: Value, generation: Value| async {
            let this = Live::argument(call, "self");
            let named = json!({"generation": generation});
            let callback = this
                .make_named("pop_post_delivery_callback", [session_key], named)
                .await?;
            let wait: Value = call.need(LONGEST_WAIT).unwrap_or_default();
            let run = "gateway.platforms.base:run_post_delivery_callback";
            this.other(run).run("", (callback, wait)).await
        }
    ),
    plain!(
        "gateway.platforms.base_post_delivery:turn_run_generation",
        &[".event._hermes_run_generation"],
        |call| {
            let number: Option<Value> = call.maybe(".event._hermes_run_generation").ok()?;
            number.filter(|number| number.is_i64() || number.is_u64())
        }
    ),
    flow!(
        "gateway.platforms.base_post_delivery:run_post_delivery_callback",
        &[],
        |call, callback: Value, timeout: Value| async {
            let function = Live::argument(call, "callback");
            if !is_callable(&function, &callback).await? {
                return Ok(());
            }
            let work = async {
                let Some(result) = function.later("", ()).await? else {
                    return Ok(());
                };
                let does_wait: bool = function.function("inspect:isawaitable", [&result]).await?;
                if does_wait {
                    let wait = function.other("asyncio:wait_for");
                    let named = json!({"timeout": timeout});
                    wait.run_named("", [result], named).await?;
                }
                Ok(())
            };
            caught(work.await).map(drop)
        }
    ),
];

async fn is_callable(any: &Live<'_>, value: &Value) -> Result<bool> {
    if value.is_null() {
        return Ok(false);
    }
    any.function("builtins:callable", [value]).await
}

/// The number of the turn and the function. An old entry has only the function.
fn parts(entry: Value) -> (Value, Value) {
    match serde_json::from_value::<Tuple<(Value, Value)>>(entry.clone()) {
        Ok(entry) => entry.items,
        Err(_) => (Value::Null, entry),
    }
}

fn integer(number: &Value) -> Result<i64> {
    whole_number(number).ok_or_else(|| {
        let text = "the number of a turn must be a whole number";
        HermesError::new("builtins:TypeError", text)
    })
}

/// Two parts of the gateway can wait for the same answer. Then both functions run. An older turn never takes the place
/// of a newer one.
async fn add(this: &Live<'_>, key: &Value, callback: Value, turn: &Value) -> Result<()> {
    let callbacks = this.part("_post_delivery_callbacks").await?;
    let mut new = callback;
    let entry: Value = callbacks.call("get", [key]).await?;
    if !entry.is_null() {
        let (known, old) = parts(entry);
        let numbers = if known.is_null() || turn.is_null() {
            None
        } else {
            Some((integer(&known)?, integer(turn)?))
        };
        if numbers.is_some_and(|(known, turn)| turn < known) {
            return Ok(());
        }
        let is_same_turn = numbers.is_none_or(|(known, turn)| known == turn);
        if is_same_turn && is_callable(this, &old).await? {
            new = json!(this.make("_chain_callbacks", (old, new)).await?);
        }
    }
    let entry = if turn.is_null() {
        new
    } else {
        json!(Tuple {
            items: (integer(turn)?, new)
        })
    };
    callbacks.run("__setitem__", (key, entry)).await
}
