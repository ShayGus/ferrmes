//! The threads of the gateway. Each turn has a thread for its whole time, and small chores share a few others.

use serde_json::{Value, json};

use super::super::tools::{each_of, tell};
use crate::gateway::{
    access::ask::{Done, is_a, must},
    busy::{NONE, made, partial},
    python::number,
    rules::{HermesError, Rule, live::Live, macros::flow, values::Object},
};

const POOL: &str = "gateway.run:GatewayRunner._get_or_create_pool";
const STOP: &str = "gateway.run:GatewayRunner._stop_pool";

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    flow!(
        "gateway.run:GatewayRunner._run_in_executor_with_context",
        |call| async { in_pool(&Live::argument(call, "self"), "_get_executor").await }
    )
    .keeps(&["args"]),
    flow!(
        "gateway.run:GatewayRunner._run_housekeeping_in_executor",
        |call| async { in_pool(&Live::argument(call, "self"), "_get_housekeeping_executor").await }
    )
    .keeps(&["args"]),
    flow!(POOL, |call, attr: String| async {
        let run = Live::argument(call, "self");
        if run.child("_executor_lock").await?.is_none() {
            let lock = made("threading:Lock", &NONE);
            run.set("_executor_lock", lock).await?;
        }
        run.hold("_executor_lock", async {
            if run.is_on("_executor_closing").await? {
                return Err(HermesError::new(
                    "builtins:RuntimeError",
                    "Gateway is shutting down; executor unavailable",
                ));
            }
            if let Some(pool) = run.child(&attr).await?
                && !pool.is_on("_shutdown").await?
            {
                return Ok(pool);
            }
            let pool = must(run.given("make_pool").make("", ()).await?)?;
            run.set(&attr, &pool).await?;
            Ok(pool)
        })
        .await
    }),
    flow!("gateway.run:GatewayRunner._get_executor", |call| async {
        // A turn that waits for a free thread would look like a gateway that does not answer, so there is no limit.
        let run = Live::argument(call, "self");
        let new = run.other("gateway.run:_UnboundedThreadExecutor");
        let named = json!({"thread_name_prefix": "hermes-gateway"});
        pool_of(&run, "_executor", &new, named).await
    }),
    flow!(
        "gateway.run:GatewayRunner._get_housekeeping_executor",
        |call| async {
            let run = Live::argument(call, "self");
            let new = run.other("gateway.run:concurrent.futures.ThreadPoolExecutor");
            let named = json!({
                "max_workers": Object::name("gateway.run:_HOUSEKEEPING_MAX_WORKERS"),
                "thread_name_prefix": "hermes-gateway-hk",
            });
            pool_of(&run, "_housekeeping_executor", &new, named).await
        }
    ),
    flow!(STOP, |call| async {
        let Some(pool) = Live::optional(call, "executor") else {
            return Ok(json!([]));
        };
        let now = json!({"wait": false, "cancel_futures": true});
        match pool.call_named::<Value>("shutdown", (), now).await {
            Err(error) if is_a(&pool, &error, &["builtins:TypeError"]).await? => {
                let now = json!({"wait": false});
                pool.call_named::<Value>("shutdown", (), now).await?;
            }
            result => drop(result?),
        }
        let threads = pool.child("_threads").await?;
        Ok(threads.map_or_else(|| json!([]), |threads| made("builtins:list", &[threads])))
    }),
    flow!(
        "gateway.run:GatewayRunner._shutdown_executor",
        |call, drain_timeout: Value| async {
            let run = Live::argument(call, "self");
            if run.child("_executor_lock").await?.is_none() {
                return Ok(0);
            }
            let limit = number(&drain_timeout).unwrap_or_default().max(0.0);
            let pools = run.hold("_executor_lock", async {
                run.set("_executor_closing", true).await?;
                let mut pools = Vec::new();
                for name in ["_executor", "_housekeeping_executor"] {
                    pools.push(run.child(name).await?);
                    run.set(name, Value::Null).await?;
                }
                Ok(pools)
            });
            end(&run, pools.await?, limit).await
        }
    ),
];

/// The threads with a name. The first use starts them.
async fn pool_of<'a>(
    run: &Live<'a>,
    name: &str,
    new: &Live<'a>,
    named: Value,
) -> Done<Option<Live<'a>>> {
    let new = partial(run, [new], named).await?;
    run.made_by(POOL, (run, name, new)).await
}

/// Does work that blocks in another thread. It keeps the values that belong to the chat.
async fn in_pool<'a>(run: &Live<'a>, pool: &str) -> Done<Option<Live<'a>>> {
    let context = made("contextvars:copy_context", &NONE);
    let enter = made("builtins:getattr", &(context, "run"));
    let pool = run.part_of(pool, ()).await?;
    let mut args = vec![json!(pool), enter, json!(Object::argument("func"))];
    args.extend(each_of(&run.given("args")).await?);
    let near = run.other("asyncio:get_running_loop");
    near.part_of("", ())
        .await?
        .make("run_in_executor", args)
        .await
}

/// Ends the threads and waits for them until the limit. The result is how many still work.
async fn end(run: &Live<'_>, pools: Vec<Option<Live<'_>>>, limit: f64) -> Done<usize> {
    let mut workers = Vec::new();
    for pool in pools {
        let threads = run.other(STOP).part_of("", [json!(pool)]).await?;
        workers.extend(threads.items().await?);
    }
    let clock = async || {
        let clock = "gateway.run:time.monotonic";
        run.function::<f64>(clock, ()).await
    };
    let last = clock().await? + limit;
    for worker in &workers {
        let left = last - clock().await?;
        if left <= 0.0 {
            break;
        }
        tell(worker, "join", [left]).await?;
    }
    let mut count = 0;
    for worker in &workers {
        count += usize::from(worker.says("is_alive", ()).await?);
    }
    Ok(count)
}
