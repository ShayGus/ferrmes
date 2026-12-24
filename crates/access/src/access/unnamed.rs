//! The small functions of Hermes that have no name (`lambda`). Each one makes the first value of a field: of
//! `GatewayConfig`, of `RoutingIndexState` and of `TurnContext`. The number in the name is the line in the file of
//! Hermes, as in `test-kit/snapshot.py`.

use serde_json::{Value, json};

use crate::rules::{
    Rule,
    live::Live,
    macros::{inner, plain},
    values::Tuple,
};

/// How many locks the entries of the conversations share.
const LOCKS_OF_ENTRIES: usize = 32;

/// A list with one thing, so that all parts of a turn see a change of it.
macro_rules! place {
    ($line:literal, $first:expr) => {
        plain!(
            concat!("gateway.turn_context:TurnContext.<lambda>:", $line),
            &[],
            || json!([$first])
        )
    };
}

pub(super) const RULES: &[Rule] = &[
    plain!("gateway.config:GatewayConfig.<lambda>:699", &[], || {
        ["/new", "/reset"]
    }),
    inner!("gateway.config:GatewayConfig.<lambda>:701", |call| async {
        let near = Live::name(call, "gateway.config:GatewayConfig");
        let home = near.other("gateway.config:get_hermes_home");
        home.part_of("", ())
            .await?
            .part_of("joinpath", ["sessions"])
            .await
    }),
    inner!(
        "gateway.session_routing_state:RoutingIndexState.<lambda>:40",
        |call| async {
            let near = Live::name(call, "gateway.session_routing_state:RoutingIndexState");
            let lock = near.other("threading:Lock").part_of("", ()).await?;
            let named = near.other("gateway.session_routing_state:MemoryLock");
            named.part_of("", ("session_store", lock)).await
        }
    ),
    inner!(
        "gateway.session_routing_state:RoutingIndexState.<lambda>:44",
        |call| async {
            let new = Live::name(call, "threading:Lock");
            let mut items = Vec::new();
            for _ in 0..LOCKS_OF_ENTRIES {
                items.push(new.part_of("", ()).await?);
            }
            Ok(Tuple { items })
        }
    ),
    plain!("gateway.turn_context:TurnContext.<lambda>:24", &[], || true),
    place!(34, Value::Null),
    place!(35, Value::Null),
    place!(36, false),
    place!(37, 0),
    place!(38, false),
    place!(39, Value::Null),
    place!(86, Value::Null),
    place!(87, Value::Null),
    place!(88, Value::Null),
    place!(89, Value::Null),
    place!(91, false),
    place!(92, Value::Null),
];
