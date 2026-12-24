//! The thread of the clock, which starts again when it breaks: `cron/scheduler_thread.py`.

use ferrmes_access::access::ask::Done;
use ferrmes_base::rules::{
    Rule,
    live::Live,
    macros::{flow, inner},
    values::{Dict, Tuple},
};
use serde_json::{Value, json};

macro_rules! ticker {
    ($name:literal) => {
        concat!("cron.scheduler_thread:SupervisedTickerThread.", $name)
    };
}

/// `_spawn()`.
async fn spawn<'a>(this: &Live<'a>) -> Done<Live<'a>> {
    this.set("_crashed", false).await?;
    let how = json!({
        "target": this.child("_run").await?, "daemon": true, "name": this.child("_name").await?,
    });
    this.other("cron.scheduler_thread:threading.Thread")
        .part_of_named("", (), how)
        .await
}

/// `restart_if_dead()`.
async fn restart(this: &Live<'_>) -> Done<bool> {
    let is_over = this.call::<bool>("_stop_event.is_set", ()).await?
        || this.call::<bool>("_thread.is_alive", ()).await?
        || !this.field::<bool>("_crashed").await?;
    if is_over {
        return Ok(false);
    }
    let count = this.field::<i64>("restarts").await? + 1;
    this.set("restarts", count).await?;
    let name = ferrmes_base::python::quoted(&this.field::<String>("_name").await?);
    tracing::error!(
        "Cron ticker thread {name} died without a stop request; restarting (restart #{count}). Scheduled jobs did not \
         fire while it was down — check errors.log for the escaping exception."
    );
    let thread = this.part_of("_spawn", ()).await?;
    this.set("_thread", &thread).await?;
    thread.call::<Value>("start", ()).await?;
    Ok(true)
}

pub static RULES: &[Rule] = &[
    flow!(ticker!("__init__"), |call, kwargs: Option<Value>| async {
        let this = Live::argument(call, "self");
        for (field, name) in [
            ("_target", "target"),
            ("_args", "args"),
            ("_stop_event", "stop_event"),
            ("_name", "name"),
        ] {
            this.set(field, Live::argument(call, name)).await?;
        }
        let kwargs = match kwargs {
            Some(_) => json!(
                this.other("builtins:dict")
                    .part_of("", [Live::argument(call, "kwargs")])
                    .await?
            ),
            None => json!({}),
        };
        this.set("_kwargs", kwargs).await?;
        this.set("_crashed", false).await?;
        this.set("_thread", this.part_of("_spawn", ()).await?)
            .await?;
        this.set("restarts", 0).await
    }),
    inner!(ticker!("_run"), |call| async {
        let this = Live::argument(call, "self");
        let Tuple::<Vec<Value>> { items } = this.field("_args").await?;
        let Dict(named) = this.field("_kwargs").await?;
        let done = this
            .call_named::<Value>("_target", items, Value::Object(named))
            .await;
        if done.is_err() {
            this.set("_crashed", true).await?;
        }
        done.map(drop)
    }),
    flow!(ticker!("_spawn"), |call| async {
        spawn(&Live::argument(call, "self")).await
    }),
    flow!(ticker!("start"), |call| async {
        Live::argument(call, "self")
            .call::<Value>("_thread.start", ())
            .await
            .map(drop)
    }),
    flow!(ticker!("is_alive"), |call| async {
        Live::argument(call, "self")
            .call::<bool>("_thread.is_alive", ())
            .await
    }),
    flow!(ticker!("join"), |call, timeout: Option<f64>| async {
        Live::argument(call, "self")
            .call::<Value>("_thread.join", [timeout])
            .await
            .map(drop)
    }),
    flow!(ticker!("restart_if_dead"), |call| async {
        restart(&Live::argument(call, "self")).await
    }),
];
