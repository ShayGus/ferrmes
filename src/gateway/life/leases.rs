//! The place that a chat holds while it works. The gateway gives it back at the end of an answer. It is
//! `gateway/active_lease_io.py` of Hermes.
//!
//! The next chat can have the place at once. Only the write to the file of the places waits, on one thread of its own, so
//! that a slow disk does not stop the other chats.

use serde_json::{Value, json};

use super::objects::module;
use crate::gateway::{
    commands::step::{except, log_error},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner},
    },
};

const RELEASE: &str = "gateway.active_lease_io:_release";

pub(super) const RULES: &[Rule] = &[
    flow!("gateway.active_lease_io:release_soon", |call| async {
        let lease = Live::argument(call, "lease");
        let forget = "hermes_cli.active_sessions:mark_release_queued";
        lease.function::<Value>(forget, [&lease]).await?;
        let own = module(&lease, "gateway.active_lease_io").await?;
        let take = async {
            if let Some(pool) = own.child("_pool").await? {
                return Ok(pool);
            }
            let about = json!({"max_workers": 1, "thread_name_prefix": "active-lease-io"});
            let pool = own.other("concurrent.futures:ThreadPoolExecutor");
            let pool = pool.part_of_named("", (), about).await?;
            own.set("_pool", &pool).await?;
            Ok(pool)
        };
        let pool = own.hold("_pool_lock", take).await?;
        pool.call::<Value>("submit", (lease.other(RELEASE), &lease))
            .await?;
        Ok::<_, HermesError>(())
    }),
    inner!(RELEASE, |call| async {
        let lease = Live::argument(call, "lease");
        if let Err(error) = except(lease.call::<Value>("release", ()).await)? {
            let text = "Failed to release active session slot";
            log_error(&lease, "gateway.active_lease_io", "debug", text, &error).await?;
        }
        Ok::<_, HermesError>(())
    }),
];
