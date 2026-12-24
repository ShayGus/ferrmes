//! The small functions of Hermes that have no name (`lambda`) and that a class holds. Each one makes the first value of a
//! field, or it is the function of a `property`. The number in the name is the line in the file of Hermes, as in
//! `test-kit/snapshot.py`.

use serde_json::{Value, json};

use crate::rules::{
    Rule,
    live::Live,
    macros::{inner, plain},
    values::{Tuple, is_true},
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

/// A `property` that shows a field of the same object. With `is there` it says whether the field has a value.
macro_rules! view {
    ($class:literal, $line:literal, $field:literal) => {
        inner!(concat!($class, ".<lambda>:", $line), |call| async {
            Live::argument(call, "self").field::<Value>($field).await
        })
    };
    ($class:literal, $line:literal, $field:literal is there) => {
        inner!(concat!($class, ".<lambda>:", $line), |call| async {
            let value = Live::argument(call, "self").field::<Value>($field).await?;
            Ok(!value.is_null())
        })
    };
}

/// What an event of the answer gives to the function that writes it: the event itself.
macro_rules! same {
    ($line:literal) => {
        inner!(
            concat!(
                "gateway.platforms.api_server_openai_routes:_ResponsesStream.<lambda>:",
                $line
            ),
            |call| async { Ok(Live::argument(call, "p")) }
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
    view!("gateway.run:GatewayRunner", 3312, "_exit_cleanly"),
    view!("gateway.run:GatewayRunner", 3313, "_exit_with_failure"),
    view!("gateway.run:GatewayRunner", 3314, "_exit_reason"),
    view!("gateway.run:GatewayRunner", 3315, "_exit_code"),
    view!(
        "gateway.stream_consumer:GatewayStreamConsumer",
        288,
        "_already_sent"
    ),
    view!(
        "gateway.stream_consumer:GatewayStreamConsumer",
        289,
        "_final_response_sent"
    ),
    view!(
        "gateway.stream_consumer:GatewayStreamConsumer",
        290,
        "_message_id"
    ),
    view!(
        "gateway.stream_consumer:GatewayStreamConsumer",
        291,
        "_final_content_delivered"
    ),
    view!(
        "gateway.stream_consumer:GatewayStreamConsumer",
        292,
        "_delivery_uncertain"
    ),
    view!("gateway.streaming_tts_consumer:StreamingTTSConsumer", 57, "_streamer" is there),
    view!(
        "gateway.streaming_tts_consumer:StreamingTTSConsumer",
        58,
        "_completed"
    ),
    view!(
        "gateway.streaming_tts_consumer:StreamingTTSConsumer",
        59,
        "_partial"
    ),
    inner!(
        "gateway.streaming_tts_consumer:StreamingTTSConsumer.<lambda>:60",
        |call| async {
            let handle = Live::argument(call, "self").child("_handle").await?;
            let Some(handle) = handle else {
                return Ok(false);
            };
            Ok(handle.is_true().await? && is_true(&handle.field("audible").await?))
        }
    ),
    view!(
        "gateway.streaming_tts_consumer:StreamingTTSConsumer",
        61,
        "_dropped"
    ),
    view!(
        "gateway.streaming_tts_consumer:StreamingTTSConsumer",
        62,
        "_suppress_whole_file"
    ),
    inner!(
        "gateway.streaming_tts_consumer:StreamingTTSConsumer.<lambda>:63",
        |call| async {
            let task = Live::argument(call, "self").child("_task").await?;
            let Some(task) = task else {
                return Ok(false);
            };
            task.call("done", ()).await
        }
    ),
    inner!(
        "gateway.systemd_notify:SystemdWatchdog.<lambda>:55",
        |call| async {
            let this = Live::argument(call, "self");
            let is_on: Value = this.field("_config_enabled").await?;
            if !is_true(&is_on) {
                return Ok(is_on);
            }
            let every: Value = this.field("interval_seconds").await?;
            Ok(json!(!every.is_null()))
        }
    ),
    view!("gateway.systemd_notify:SystemdWatchdog", 56, "_unhealthy"),
    inner!(
        "gateway.systemd_notify:SystemdWatchdog.<lambda>:57",
        |call| async { Live::argument(call, "self").child("_task").await }
    ),
    view!("gateway.session_authority:LiveSession", 84, "pause_notified_at" is there),
    inner!(
        "gateway.session_authority:LiveSession.<lambda>:84:2",
        |call| async {
            let told: Value = call.get("told").unwrap_or_default();
            let this = Live::argument(call, "self");
            let now: Option<f64> = if is_true(&told) {
                Some(this.function("time:monotonic", ()).await?)
            } else {
                None
            };
            this.set("pause_notified_at", now).await
        }
    ),
    view!("gateway.platforms.base:BasePlatformAdapter", 1948, "_fatal_error_message" is there),
    view!(
        "gateway.platforms.base:BasePlatformAdapter",
        1949,
        "_fatal_error_message"
    ),
    view!(
        "gateway.platforms.base:BasePlatformAdapter",
        1950,
        "_fatal_error_code"
    ),
    view!(
        "gateway.platforms.base:BasePlatformAdapter",
        1951,
        "_fatal_error_retryable"
    ),
    same!(550),
    same!(551),
    inner!(
        "gateway.platforms.api_server_openai_routes:_ResponsesStream.<lambda>:552",
        |call| async {
            Live::argument(call, "p")
                .call::<Value>("__getitem__", ["text"])
                .await
        }
    ),
    same!(553),
    same!(554),
];
