//! Coalescing replaces pending events for one entity. A cron batch
//! instead keeps every distinct event and runs once for one (profile,job).

use super::{Adapter, Admission, Incoming, LOG, Route, value::text};
use indexmap::IndexMap;
use serde_json::{Value, json};
use std::{collections::HashSet, sync::Arc, time::Duration};
use tokio::time::sleep;
use tokio_util::sync::{CancellationToken, DropGuard};
use tracing::{error, info, warn};

const COALESCE: &str = "gateway.platforms.webhook_coalesce";
const BATCH: &str = "gateway.platforms.webhook_batch";

#[derive(Default)]
pub(super) struct Queues {
    groups: IndexMap<String, Group>,
    batches: IndexMap<Job, Batch>,
    running: HashSet<Job>,
}

struct Group {
    latest: Incoming,
    previous: Vec<String>,
    first: f64,
    _cancel: DropGuard,
}

#[derive(Clone, Eq, PartialEq, Hash)]
struct Job {
    profile: Option<String>,
    name: String,
}

struct Batch {
    items: Vec<Queued>,
    first: f64,
    timer: Option<DropGuard>,
    ready: bool,
}

struct Queued {
    route: Arc<Route>,
    id: String,
    event: String,
    prompt: String,
}

impl Job {
    fn new(route: &Route) -> Self {
        Self {
            profile: route.profile.clone(),
            name: text(&route.config["cron_job"]),
        }
    }
}

impl From<Incoming> for Queued {
    fn from(value: Incoming) -> Self {
        Self {
            route: value.route,
            id: value.id.id,
            event: text(&value.event),
            prompt: value.prompt,
        }
    }
}

fn context(items: &[Queued]) -> String {
    let count = items.len();
    if let [event] = items {
        return format!(
            "This run was triggered by webhook event '{}' on route '{}' (not the schedule).\n\n{}",
            event.event, event.route.name, event.prompt
        );
    }
    let mut parts = vec![format!(
        "This run was triggered by {count} webhook events (not the schedule), queued together for one run. Handle every one of them."
    )];
    for (i, item) in items.iter().enumerate() {
        parts.push(format!(
            "### Event {} of {count}: '{}' on route '{}' (delivery {})\n{}",
            i + 1,
            item.event,
            item.route.name,
            item.id,
            item.prompt
        ));
    }
    parts.join("\n\n")
}

fn wait(config: &Value, first: f64, now: f64) -> Duration {
    let window = config["window_seconds"].as_f64().unwrap_or(30.0);
    let max_wait = config["max_wait_seconds"].as_f64().unwrap_or(300.0);
    Duration::try_from_secs_f64(window.min((first + max_wait - now).max(0.0)))
        .unwrap_or(Duration::MAX)
}

impl Adapter {
    pub(super) fn coalesce(self: &Arc<Self>, key: String, arrival: Incoming) {
        let now = self.now();
        let mut state = self.memory();
        let groups = &mut state.queues.groups;
        let mut previous = Vec::new();
        let mut first = now;
        if let Some(old) = groups.get_mut(&key) {
            first = old.first;
            previous = std::mem::take(&mut old.previous);
            previous.push(old.latest.id.id.clone());
            info!(target:COALESCE,"[webhook] coalesced delivery {} superseded by {} (group={key}, {} events)",old.latest.id.id,arrival.id.id,previous.len()+1);
        }
        let delay = wait(&arrival.route.config["coalesce"], first, now);
        let stop = CancellationToken::new();
        groups.insert(
            key.clone(),
            Group {
                latest: arrival,
                previous,
                first,
                _cancel: stop.clone().drop_guard(),
            },
        );
        let weak = Arc::downgrade(self);
        self.work.spawn(async move {
            tokio::select! {
                ()=stop.cancelled()=>{},
                ()=sleep(delay)=>{
                    if let Some(adapter)=weak.upgrade(){
                        let entry={
                            let mut state=adapter.memory();
                            // A replaced timer can wake after the replacement has acquired the lock.
                            if stop.is_cancelled(){return;}
                            state.queues.groups.shift_remove(&key)
                        };
                        if let Some(group)=entry{adapter.settle_group(&key,group).await;}
                    }
                }
            }
        });
    }

    fn settle_group<'a>(
        &'a self,
        key: &str,
        mut group: Group,
    ) -> impl Future<Output = ()> + use<'a> {
        let count = group.previous.len() + 1;
        let id = group.latest.id.id.clone();
        let route = Arc::clone(&group.latest.route);
        info!(target:COALESCE,"[webhook] coalesce settled group={key} events={count} delivery={id}");
        if count > 1 {
            use std::fmt::Write as _;
            let _written = write!(
                &mut group.latest.prompt,
                "\n\n(Note: {count} webhook events for this item arrived in quick succession and were coalesced — this is the most recent one; earlier events are superseded.)"
            );
        }
        group.latest.id.previous = None;
        async move {
            if self.admit(group.latest).await == Admission::Retry {
                error!(target:LOG,"[webhook] Coalesced delivery {id} on route {} was not admitted",route.name);
                group.previous.push(id);
                self.release(&route, &group.previous).await;
            }
        }
    }

    async fn run(&self, job: &Job, items: &[Queued]) -> bool {
        let route = &items[0].route.name;
        match self
            .runtime
            .run_webhook_job(job.profile.as_deref(), route, &job.name, &context(items))
            .await
        {
            Ok(claimed) => claimed,
            Err(e) => {
                warn!(target:LOG,"[webhook] cron-trigger job={} route={route} did not complete cleanly: {e}",job.name);
                false
            }
        }
    }

    pub(super) fn trigger(self: &Arc<Self>, incoming: Incoming) -> Value {
        let job = Job::new(&incoming.route);
        let response = json!({"status":"accepted","route":incoming.route.name,"cron_job":job.name,"event":incoming.event,"delivery_id":incoming.id.id});
        let item = Queued::from(incoming);
        info!(target:LOG,"[webhook] cron-trigger event={} route={} job={} delivery={}",item.event,item.route.name,job.name,item.id);
        let adapter = Arc::clone(self);
        self.work.spawn(async move {
            adapter.run(&job, &[item]).await;
        });
        response
    }

    pub(super) fn queue(self: &Arc<Self>, incoming: Incoming) -> (Value, bool) {
        let job = Job::new(&incoming.route);
        let settings = &incoming.route.config["batch"];
        let max_events = settings["max_events"]
            .as_u64()
            .and_then(|v| usize::try_from(v).ok())
            .unwrap_or(20);
        let mut body = json!({"route":incoming.route.name,"cron_job":job.name,"event":incoming.event,"delivery_id":incoming.id.id});
        let now = self.now();
        let mut state = self.memory();
        let queues = &mut state.queues;
        let batch = queues.batches.entry(job.clone()).or_insert_with(|| Batch {
            items: Vec::new(),
            first: now,
            timer: None,
            ready: false,
        });
        let duplicate = batch
            .items
            .iter()
            .any(|item| item.id == incoming.id.id && item.route.name == incoming.route.name);
        let full = !duplicate && batch.items.len() >= max_events;
        if !full && !duplicate {
            let delay = wait(settings, batch.first, now);
            batch.items.push(incoming.into());
            if batch.items.len() >= max_events {
                self.settle_batch(queues, &job);
            } else if !batch.ready {
                batch.timer = Some(self.timer(job.clone(), delay));
            }
        }
        body["pending"] = json!(queues.batches.get(&job).map_or(0, |b| b.items.len()));
        body["running"] = json!(queues.running.contains(&job));
        if full {
            body["status"] = json!("error");
            body["error"] = json!("Batch queue is full");
        } else {
            body["status"] = json!("queued");
        }
        (body, full)
    }

    fn timer(self: &Arc<Self>, job: Job, delay: Duration) -> DropGuard {
        let cancel = CancellationToken::new();
        let guard = cancel.clone().drop_guard();
        let weak = Arc::downgrade(self);
        self.work.spawn(async move {
            tokio::select! {
                ()=cancel.cancelled()=>{},
                ()=sleep(delay)=>{
                    if let Some(adapter)=weak.upgrade(){
                        let mut state=adapter.memory();
                        if !cancel.is_cancelled(){
                            adapter.settle_batch(&mut state.queues,&job);
                        }
                    }
                }
            }
        });
        guard
    }

    fn settle_batch(self: &Arc<Self>, queues: &mut Queues, job: &Job) -> bool {
        let Some(batch) = queues.batches.get_mut(job) else {
            return false;
        };
        batch.timer = None;
        if queues.running.contains(job) {
            batch.ready = true;
            return false;
        }
        let Some(batch) = queues.batches.shift_remove(job) else {
            return false;
        };
        let ids = batch
            .items
            .iter()
            .map(|item| item.id.as_str())
            .collect::<Vec<_>>()
            .join(",");
        info!(target:BATCH,"[webhook] batch start job={} profile={} events={} deliveries={ids}",job.name,job.profile.as_deref().unwrap_or("default"),batch.items.len());
        queues.running.insert(job.clone());
        let owner = Arc::clone(self);
        let job = job.clone();
        self.work.spawn(async move {
            if !owner.run(&job, &batch.items).await {
                let mut groups: IndexMap<String, (Arc<Route>, Vec<String>)> = IndexMap::new();
                for item in batch.items {
                    groups
                        .entry(item.route.name.clone())
                        .or_insert_with(|| (item.route, Vec::new()))
                        .1
                        .push(item.id);
                }
                for (_, (route, ids)) in groups {
                    owner.release(&route, &ids).await;
                }
            }
            let mut state = owner.memory();
            state.queues.running.remove(&job);
            if state.queues.batches.get(&job).is_some_and(|b| b.ready) {
                owner.settle_batch(&mut state.queues, &job);
            }
        });
        true
    }

    pub(super) fn batch_status(self: &Arc<Self>, route: &Route, flush: bool) -> Value {
        let job = Job::new(route);
        let mut state = self.memory();
        let queues = &mut state.queues;
        let before = queues.batches.get(&job).map_or(0, |b| b.items.len());
        let started = flush && self.settle_batch(queues, &job);
        let ids: Vec<_> = queues
            .batches
            .get(&job)
            .into_iter()
            .flat_map(|batch| batch.items.iter().map(|item| &item.id))
            .collect();
        let mut response = json!({"route":route.name,"cron_job":job.name,"pending":ids.len(),"delivery_ids":ids,"running":queues.running.contains(&job)});
        if flush {
            response["flushed"] = json!(before);
            response["started"] = json!(started);
        }
        response
    }

    pub(super) async fn flush(self: &Arc<Self>) {
        let groups = std::mem::take(&mut self.memory().queues.groups);
        // Settle and log in arrival order, then let independent handoffs
        // proceed together. A slow gateway must not block the next group.
        futures_util::future::join_all(
            groups
                .into_iter()
                .map(|(key, group)| self.settle_group(&key, group)),
        )
        .await;
        let mut state = self.memory();
        let queues = &mut state.queues;
        let jobs: Vec<_> = queues.batches.keys().cloned().collect();
        for job in jobs {
            self.settle_batch(queues, &job);
        }
    }
}
