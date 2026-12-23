//! Events for a timed job wait for each other, and one run of the job gets all of them.

use std::iter;

use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::gateway::{
    profiles::http::{Halt, Reply, finish, tell},
    python::{is_true, str_of},
    rules::{
        Answer, Call, HermesError, Rule,
        values::{Object, Plain, Record, Tuple},
    },
};

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::plain("gateway.platforms.webhook_batch:batch_key", &[], |call| {
        let profile: Option<String> = call.get("profile")?;
        let items = (profile.unwrap_or_default(), call.get::<String>("job_ref")?);
        Answer::of(&Tuple { items })
    }),
    Rule::plain(
        "gateway.platforms.webhook_batch:batch_context",
        &[],
        |call| {
            let events: Vec<Record<Queued>> = call.get("events")?;
            Some(all_prompts(&events).into())
        },
    ),
    Rule::flow(
        "gateway.platforms.webhook_batch:run_cron_batch",
        &[],
        |call| Box::pin(async move { Some(Answer::result(run(&call).await?)) }),
    ),
    Rule::flow(
        "gateway.platforms.webhook_batch:queue_cron_event",
        &[],
        |call| Box::pin(async move { finish(queue(&call).await) }),
    ),
];

/// An event that waits.
#[derive(Deserialize)]
struct Queued {
    #[serde(rename = "delivery_id")]
    id: String,
    route_name: String,
    event_type: String,
    prompt: String,
}

/// The text for the job, with the oldest event first.
fn all_prompts(events: &[Record<Queued>]) -> String {
    if let [Record { fields: event, .. }] = events {
        return format!(
            "This run was triggered by webhook event '{}' on route '{}' (not the schedule).\n\n{}",
            event.event_type, event.route_name, event.prompt
        );
    }
    let count = events.len();
    let start = format!(
        "This run was triggered by {count} webhook events (not the schedule), queued together for one run. Handle \
         every one of them."
    );
    let events = (1..)
        .zip(events)
        .map(|(number, Record { fields: event, .. })| {
            format!(
                "### Event {number} of {count}: '{}' on route '{}' (delivery {})\n{}",
                event.event_type, event.route_name, event.id, event.prompt
            )
        });
    iter::once(start)
        .chain(events)
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// Starts the job with all events. If the job does not start, the service can send the events again.
async fn run(call: &Call) -> Option<Result<Value, HermesError>> {
    let events: Vec<Record<Queued>> = call.get("events")?;
    let Tuple::<(String, String)> {
        items: (profile, job),
    } = call.get("key")?;
    let profile = Some(profile).filter(|profile| !profile.is_empty());
    let first = &events.first()?.fields.route_name;
    let args = json!([job, all_prompts(&events), first, profile]);
    let result: Value = match tell(call, "adapter", "_fire_cron_job", args).await {
        Ok(result) => result,
        Err(error) => return Some(Err(error)),
    };
    if result.get("claimed").is_some_and(is_true) {
        return Some(Ok(Value::Null));
    }
    let mut routes: Vec<(&str, Vec<&str>)> = Vec::new();
    for Record { fields: event, .. } in &events {
        match routes
            .iter_mut()
            .find(|(name, _)| *name == event.route_name)
        {
            Some((_, ids)) => ids.push(&event.id),
            None => routes.push((&event.route_name, vec![&event.id])),
        }
    }
    for (route, ids) in routes {
        let args = json!([profile, route, Tuple { items: ids }]);
        if let Err(error) = tell::<Value>(call, "adapter", "_release_deliveries", args).await {
            return Some(Err(error));
        }
    }
    Some(Ok(Value::Null))
}

/// Puts an event into the queue of its job.
async fn queue(call: &Call) -> Result<Reply, Halt> {
    let get = |name: &str| call.get::<String>(name).ok_or(Halt::ForPython);
    let Some(Plain(Value::Object(settings))) = call.get("route_config") else {
        return Err(Halt::ForPython);
    };
    let (route, kind, id) = (get("route_name")?, get("event_type")?, get("delivery_id")?);
    let profile: Option<String> = call.get("profile").ok_or(Halt::ForPython)?;
    let job = settings
        .get("cron_job")
        .map(str_of)
        .ok_or(Halt::ForPython)?;
    let batch = settings.get("batch").cloned().ok_or(Halt::ForPython)?;
    let event = json!({
        "$": "gateway.platforms.webhook_batch:QueuedEvent",
        "f": {"delivery_id": id, "route_name": route, "event_type": kind, "prompt": Object::argument("prompt")},
    });
    let key = Tuple {
        items: (profile.as_deref().unwrap_or_default(), &job),
    };
    let args = json!([key, event, Plain(batch)]);
    let state: Map<String, Value> = tell(call, "adapter._batcher", "add", args).await?;
    let mut body = json!({
        "route": route, "cron_job": job, "event": kind, "delivery_id": id,
        "pending": state.get("pending"), "running": state.get("running"),
    });
    if state.get("full").is_some_and(is_true) {
        let args = json!([profile, route, Tuple { items: [&id] }]);
        tell::<Value>(call, "adapter", "_release_deliveries", args).await?;
        body["status"] = "error".into();
        body["error"] = "Batch queue is full".into();
        return Ok(Reply::new(429, body));
    }
    body["status"] = "queued".into();
    Ok(Reply::new(202, body))
}
