//! The events that wait for a quiet moment. Only the newest event of each thing starts the agent.

use serde_json::{Map, Value, json};

use crate::{
    access::{
        ask::{Done, except, things},
        dictionary::Dictionary,
    },
    busy::{NONE, made},
    python::{repr, str_of},
    rules::{Rule, live::Live, macros::flow, values::Tuple},
    turn::tools::{CANCELLED, all_of, fields, given, inside, sleep, spawn, tell},
};

macro_rules! coalescer {
    ($name:literal) => {
        concat!(
            "gateway.platforms.webhook_coalesce:WebhookCoalescer.",
            $name
        )
    };
}

pub(in crate::profiles) const RULES: &[Rule] = &[
    Rule::plain(coalescer!("__init__"), &[], |_| {
        fields(&[
            ("_dispatch", given("dispatch")),
            ("_render", given("render")),
            ("_pending", made("builtins:dict", &NONE)),
            ("_timers", made("builtins:dict", &NONE)),
        ])
    }),
    Rule::plain(coalescer!("pending"), &[], |_| {
        Some(given("self._pending").into())
    }),
    flow!(
        coalescer!("enqueue"),
        |call, route_name: String, coalesce: Dictionary, delivery_id: String, now: f64| async {
            let this = Live::argument(call, "self");
            let event = Event {
                route: route_name,
                id: delivery_id,
                now,
            };
            enqueue(
                &this,
                &coalesce,
                &event,
                all_of(call, "dispatch_kwargs").await?,
            )
            .await
        }
    ),
    flow!(
        coalescer!("_timer"),
        |call, group_key: String, delay: f64| async {
            let this = Live::argument(call, "self");
            if delay > 0.0
                && let Err(error) = sleep(&this, delay).await
            {
                // A newer event has a timer of its own. The event that waits stays there.
                return if error.is(CANCELLED) {
                    Ok(())
                } else {
                    Err(error)
                };
            }
            // This is the task that runs here, so a wait for it never ends.
            this.later("_timers.pop", (&group_key, Value::Null)).await?;
            let entry = this.make("_pending.pop", (&group_key, Value::Null)).await?;
            if let Some(entry) = entry {
                this.later("_settle", (&group_key, &entry)).await?;
            }
            Ok(())
        }
    ),
    flow!(coalescer!("_settle"), |call, group_key: String| async {
        let this = Live::argument(call, "self");
        settle(&this, &group_key, &this.given("entry")).await
    }),
    flow!(coalescer!("flush"), |call| async {
        flush(&Live::argument(call, "self")).await
    }),
];

/// The names of the event that comes now.
struct Event {
    route: String,
    id: String,
    now: f64,
}

/// Holds an event. The answer is `false` when the event has no name for its thing, and then it starts the agent at once.
async fn enqueue(
    this: &Live<'_>,
    settings: &Dictionary,
    event: &Event,
    mut more: Dictionary,
) -> Done<bool> {
    let Event { route, id, now } = event;
    let key = settings.value("key");
    let names = (route, &key, given("payload"), given("event_type"));
    let Some(group) = this.call::<Option<String>>("group_key", names).await? else {
        let key = repr(&key);
        tracing::info!(
            "[webhook] coalesce key {key} unresolved for delivery {id} on route {route} — dispatching immediately"
        );
        return Ok(false);
    };
    let window = seconds(this, settings, "window_seconds", 30.0).await?;
    let longest = seconds(this, settings, "max_wait_seconds", 300.0).await?;
    let old = this.make("_pending.get", [&group]).await?;
    let (mut first, mut count, mut replaced) = (*now, 1, Vec::<Value>::new());
    let mut old_id = Value::Null;
    if let Some(old) = &old {
        first = old.field("first_at").await?;
        count = old.field::<u64>("count").await? + 1;
        replaced = old.field::<Tuple<Vec<Value>>>("superseded").await?.items;
        old_id = old.field("delivery_id").await?;
        replaced.push(old_id.clone());
    }
    more.put("route_name", given("route_name"));
    more.put("event_type", given("event_type"));
    let entry = json!({
        "payload": given("payload"), "prompt": given("prompt"), "delivery_id": given("delivery_id"),
        "first_at": first, "count": count, "dispatch_kwargs": more, "superseded": Tuple { items: replaced },
    });
    let new = this.other("gateway.platforms.webhook_coalesce:PendingEvent");
    let new = new.part_of_named("", (), entry).await?;
    this.put("_pending", &group, &new).await?;
    if old.is_some() {
        let old_id = str_of(&old_id);
        tracing::info!(
            "[webhook] coalesced delivery {old_id} superseded by {id} (group={group}, {count} events)"
        );
    }
    let timer = this.other("operator:call");
    let timer = timer.later("", (inside(this, "_timers.pop"), &group, Value::Null));
    if let Some(timer) = timer.await?
        && !timer.call::<bool>("done", ()).await?
    {
        tell(&timer, "cancel", ()).await?;
    }
    // The quiet time starts now. It ends at the latest `longest` seconds after the first event of the group.
    let delay = window.min((first + longest - now).max(0.0));
    let timer = spawn(this, "_timer", (&group, delay)).await?;
    this.put("_timers", &group, &timer).await?;
    Ok(true)
}

/// A time in the settings of the route.
async fn seconds(this: &Live<'_>, settings: &Dictionary, name: &str, default: f64) -> Done<f64> {
    match settings.named(name) {
        Some(value) => this.function("builtins:float", [value]).await,
        None => Ok(default),
    }
}

/// Starts the agent with the newest event of a group. The answer is the task of the adapter, and nobody waits for it here.
async fn settle<'a>(this: &Live<'a>, group: &str, entry: &Live<'_>) -> Done<Option<Live<'a>>> {
    let count: Value = entry.field("count").await?;
    let id: Value = entry.field("delivery_id").await?;
    let id = str_of(&id);
    tracing::info!("[webhook] coalesce settled group={group} events={count} delivery={id}");
    let text: Value = entry.call("prompt_with_note", ()).await?;
    let now: Value = this.function("time:time", ()).await?;
    let mut named = Map::new();
    let more = entry.part("dispatch_kwargs").await?;
    for name in this
        .function::<Vec<String>>("builtins:list", [&more])
        .await?
    {
        let value = made("operator:getitem", &(&more, &name));
        named.insert(name, value);
    }
    named.insert("superseded".to_owned(), inside(entry, "superseded"));
    let args = (
        inside(entry, "payload"),
        text,
        inside(entry, "delivery_id"),
        now,
    );
    this.later_named("_dispatch", args, named.into()).await
}

/// Starts every group now and waits until the runner has each one. So a new connection of the adapter loses nothing.
async fn flush(this: &Live<'_>) -> Done<()> {
    for timer in things(
        this,
        made("operator:call", &[inside(this, "_timers.values")]),
    )
    .await?
    {
        if !timer.call::<bool>("done", ()).await? {
            tell(&timer, "cancel", ()).await?;
        }
    }
    tell(this, "_timers.clear", ()).await?;
    let pending = this.part("_pending").await?;
    this.set("_pending", made("builtins:dict", &NONE)).await?;
    let mut started = Vec::new();
    for group in this
        .function::<Vec<String>>("builtins:list", [&pending])
        .await?
    {
        let entry = made("operator:getitem", &(&pending, &group));
        match except(this.later("_settle", (&group, entry)).await)? {
            Ok(Some(task)) if task.is_one_of(&["asyncio:Future"]).await? => started.push(task),
            Ok(_) => {}
            Err(error) => {
                tracing::error!("[webhook] failed to flush coalesced group {group}: {error}");
            }
        }
    }
    if !started.is_empty() {
        let wait = this.other("asyncio:gather");
        wait.call_named::<()>("", started, json!({"return_exceptions": true}))
            .await?;
    }
    Ok(())
}
