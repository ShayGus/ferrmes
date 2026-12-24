//! When the relay calls the connector again after the line broke. A connector that starts again loses all of its
//! gateways at once, so each gateway waits a random time.

use serde_json::Value;

use crate::gateway::{
    commands::step::Step,
    rules::{
        Rule,
        live::Live,
        macros::{flow, for_python, plain},
        values::Tuple,
    },
};

macro_rules! backoff {
    ($name:literal, |$own:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        flow!(
            concat!("gateway.relay.redial_backoff:RedialBackoff.", $name),
            |call $(, $param: $type)*| async move {
                let $own = &Live::argument(call, "self");
                $work.await
            }
        )
    };
}

/// The server asks for less traffic with this number.
const TRY_LATER: i64 = 1013;

pub(in crate::gateway) const RULES: &[Rule] = &[
    plain!(
        "gateway.relay.redial_backoff:RedialBackoff.window",
        &["first_window_s", "max_window_s", "attempt"],
        |call| {
            let first: f64 = call.need("first_window_s")?;
            let steps: i32 = call.need("attempt")?;
            let most: f64 = call.need("max_window_s")?;
            most.min(first * 2_f64.powi(steps.min(30)))
        }
    ),
    backoff!("next_delay", |own| async {
        let window: Value = own.call("window", ()).await?;
        let delay: Value = own.call("_rng.uniform", (0.0, window)).await?;
        climb(own).await?;
        Ok(delay)
    }),
    backoff!("connection_up", |own, connection: Value| async {
        let is_known = match known_line(own).await? {
            Some((known, _)) => is_same(&known, &connection)?,
            None => false,
        };
        if !is_known {
            let now: Value = own.call("_clock", ()).await?;
            let items = (connection, now);
            own.set("_up", Tuple { items }).await?;
        }
        Ok(())
    }),
    backoff!(
        "connection_down",
        |own, connection: Value, close_code: Value| async {
            if let Some((known, since)) = known_line(own).await? {
                if !is_same(&known, &connection)? {
                    return Ok(());
                }
                own.set("_up", Value::Null).await?;
                let now: f64 = own.call("_clock", ()).await?;
                if now - since >= own.field::<f64>("stable_after_s").await? {
                    own.set("attempt", 0).await?;
                }
            }
            if close_code == TRY_LATER {
                climb(own).await?;
            }
            Ok(())
        }
    ),
];

async fn climb(own: &Live<'_>) -> Step<()> {
    let step: i64 = own.field("attempt").await?;
    own.set("attempt", step + 1).await
}

/// The line that works now, and since when.
async fn known_line(own: &Live<'_>) -> Step<Option<(Value, f64)>> {
    let line: Option<Tuple<(Value, f64)>> = own.field("_up").await?;
    Ok(line.map(|line| line.items))
}

/// The name of a line is a number. Only Python can compare other things.
fn is_same(left: &Value, right: &Value) -> Step<bool> {
    if left.is_object() || right.is_object() {
        return Err(for_python());
    }
    Ok(left == right)
}
