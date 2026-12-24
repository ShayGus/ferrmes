//! What the gateway asks about this chat app before it starts.

use serde_json::Value;

use crate::gateway::{
    apps::kit::is_set,
    rules::{
        Rule,
        live::Live,
        macros::{flow, plain},
    },
};

pub(in crate::gateway) const RULES: &[Rule] = &[
    // It needs no other library.
    plain!("plugins.platforms.a2a:check_requirements", &[], |_call| {
        true
    }),
    plain!("plugins.platforms.a2a:validate_config", &[], |_call| true),
    flow!("plugins.platforms.a2a:is_connected", |call| async {
        let config = Live::argument(call, "config");
        let extra: Option<Value> = config.known_field("extra").await?;
        let extra = extra.as_ref().and_then(Value::as_object);
        if extra.is_some_and(|extra| is_set(extra, "enabled")) {
            return Ok(true);
        }
        // The port of another profile does not count.
        let check = config.other("gateway.platforms._shared:env_is_connected");
        check
            .part_of("", ["A2A_PORT"])
            .await?
            .call("", [&config])
            .await
    }),
];
