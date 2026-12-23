//! Sends the answers of timed jobs as soon as a worker has them. It is all of `gateway/run_delivery_queue_watch.py` of
//! Hermes.

use std::{fs, time::UNIX_EPOCH};

use serde_json::Value;

use super::Result;
use crate::gateway::rules::{
    Rule,
    live::Live,
    values::{HermesPath, Tuple},
};

/// The seconds between two looks at the file with the answers.
const PAUSE: f64 = 1.0;

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.run_delivery_queue_watch:DeliveryQueueWatch.__init__",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            this.set("_homes", Live::argument(call, "homes")).await?;
            this.set("drain", Live::argument(call, "drain")).await?;
            find_homes(&this).await?;
            this.set("_seen", look(&this).await?).await
        }
    ),
    flow!(
        "gateway.run_delivery_queue_watch:DeliveryQueueWatch.refresh_homes",
        &[],
        |call| async { find_homes(&Live::argument(call, "self")).await }
    ),
    flow!(
        "gateway.run_delivery_queue_watch:DeliveryQueueWatch._stamp",
        &[],
        |call| async { look(&Live::argument(call, "self")).await }
    ),
    flow!(
        "gateway.run_delivery_queue_watch:DeliveryQueueWatch.changed",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let now = look(&this).await?;
            if this.field::<Files>("_seen").await? == now {
                return Ok(false);
            }
            this.set("_seen", now).await?;
            Ok(true)
        }
    ),
    flow!(
        "gateway.run_delivery_queue_watch:wait_for_next_tick",
        &[],
        |call, interval: f64| async {
            let stop = Live::argument(call, "stop_event");
            let wait = async |seconds: f64| {
                let seconds = serde_json::json!({"timeout": seconds});
                stop.call_named::<Value>("wait", (), seconds).await
            };
            let Some(watch) = Live::optional(call, "watch") else {
                return wait(interval).await.map(drop);
            };
            watch.call::<Value>("refresh_homes", ()).await?;
            let time = Live::name(call, "gateway.run_delivery_queue_watch:time");
            let end = time.call::<f64>("monotonic", ()).await? + interval;
            loop {
                let rest = (end - time.call::<f64>("monotonic", ()).await?).max(0.0);
                if wait(rest.min(PAUSE)).await? == true {
                    return Ok(());
                }
                if watch.says("changed", ()).await? {
                    let label = "Cron durable delivery queue drain";
                    let chore = Live::argument(call, "chore");
                    let drain = watch.child("drain").await?;
                    chore.call::<Value>("", (label, drain)).await?;
                }
                if time.call::<f64>("monotonic", ()).await? >= end {
                    return Ok(());
                }
            }
        }
    ),
];

/// The files with the time of their last change and their size.
type Files = Tuple<Vec<Tuple<(String, u64, u64)>>>;

async fn find_homes(watch: &Live<'_>) -> Result<()> {
    let homes = watch.make("_homes", ()).await?;
    let homes = watch.made_by("builtins:list", [homes]).await?;
    watch.set("_served", homes).await
}

async fn look(watch: &Live<'_>) -> Result<Files> {
    let mut files = Vec::new();
    for home in watch.field::<Vec<Option<HermesPath>>>("_served").await? {
        let path = "cron.delivery_queue:queue_path";
        let HermesPath { path } = watch.function(path, [home]).await?;
        let mut log = path.clone().into_os_string();
        log.push("-wal");
        for path in [path, log.into()] {
            let Ok(about) = fs::metadata(&path) else {
                continue;
            };
            let changed = about.modified().ok();
            let changed = changed.and_then(|time| time.duration_since(UNIX_EPOCH).ok());
            let changed = changed.map(|time| u64::try_from(time.as_nanos()).unwrap_or(u64::MAX));
            files.push(Tuple {
                items: (
                    path.to_string_lossy().into_owned(),
                    changed.unwrap_or_default(),
                    about.len(),
                ),
            });
        }
    }
    Ok(Tuple { items: files })
}
