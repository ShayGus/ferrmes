//! What the listener of the webhooks remembers for a short time: the deliveries that it took, where their answers go,
//! and how many events a route got in the last minute. The lists are in Python, because other code reads them there.

use serde_json::{Value, json};

use crate::gateway::{
    access::ask::Done,
    busy::{NONE, made},
    python::str_of,
    rules::{
        Rule,
        live::Live,
        macros::{flow, plain},
        values::{Items, Object, Tuple},
    },
    turn::tools::{inside, tell},
};

macro_rules! adapter {
    ($name:literal) => {
        concat!("gateway.platforms.webhook:WebhookAdapter.", $name)
    };
}

const ADMIT: &str = adapter!("_spawn_agent_run.<locals>._admit_or_log");
const SEEN: &str = "_seen_deliveries";
const TASKS: &str = "_background_tasks";
/// How long a delivery stays in the list, in seconds.
const TIME: &str = "_idempotency_ttl";
/// The most events of a route in one minute.
const LIMIT: &str = "_rate_limit";
/// The list of the deliveries can always be this long.
const SHORT: usize = 128;

const KEPT: &[&str] = &[
    "self",
    "identity",
    "profile",
    "target_platform",
    "payload",
    "route_config",
    "superseded",
];

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    flow!(adapter!("_prune_delivery_info"), |call, now: f64| async {
        forget_answers(&Live::argument(call, "self"), now).await
    })
    .keeps(KEPT),
    flow!(adapter!("_prune_seen_deliveries"), |call, now: f64| async {
        forget_deliveries(&Live::argument(call, "self"), now).await
    })
    .keeps(KEPT),
    flow!(
        adapter!("_record_rate_limit_hit"),
        |call, route_name: Value, now: f64| async {
            count(&Live::argument(call, "self"), &route_name, now).await
        }
    )
    .keeps(KEPT),
    flow!(adapter!("_delivery_seen"), |call, now: f64| async {
        let own = Live::argument(call, "self");
        let seen = [Object::argument("identity")];
        let seen: Option<f64> = own.call(&format!("{SEEN}.get"), seen).await?;
        match seen {
            Some(seen) => Ok(now - seen < own.field::<f64>(TIME).await?),
            None => Ok(false),
        }
    })
    .keeps(KEPT),
    flow!(
        adapter!("_remember_delivery"),
        |call, accepted_at: Value, now: Value| async {
            let own = Live::argument(call, "self");
            let (seen, one) = (own.part(SEEN).await?, own.given("identity"));
            // It goes to the end of the list.
            tell(&seen, "pop", (&one, Value::Null)).await?;
            tell(&seen, "__setitem__", (&one, accepted_at)).await?;
            let limit: usize = own.field(LIMIT).await?;
            if seen.length().await? > SHORT.max(limit * 2) {
                tell(&own, "_prune_seen_deliveries", [now]).await?;
            }
            Ok(())
        }
    )
    .keeps(KEPT),
    // The bot of another profile must never write in a chat of this one.
    flow!(adapter!("_find_adapter"), |call| async {
        let own = Live::argument(call, "self");
        let bot = ["target_platform", "profile"].map(Object::argument);
        own.make("gateway_runner._authorization_adapter", bot).await
    })
    .keeps(KEPT),
    flow!(adapter!("_delivery_config"), |call| async {
        let own = Live::argument(call, "self");
        let has_name = match Live::optional(call, "profile") {
            Some(name) => name.is_one_of(&["builtins:str"]).await? && name.is_true().await?,
            None => false,
        };
        if has_name {
            own.made_by("gateway.config:load_gateway_config", ()).await
        } else {
            own.child("gateway_runner.config").await
        }
    })
    .keeps(KEPT),
    flow!(
        adapter!("_spawn_agent_run"),
        |call,
         prompt: Value,
         delivery_id: Value,
         now: Value,
         route_name: Value,
         event_type: Value| async {
            let own = Live::argument(call, "self");
            let [payload, route_config, profile, superseded] =
                ["payload", "route_config", "profile", "superseded"].map(Object::argument);
            let known = json!({
                "self": own, "payload": payload, "prompt": prompt, "delivery_id": delivery_id, "now": now,
                "route_config": route_config, "route_name": route_name, "profile": profile,
                "event_type": event_type, "superseded": superseded,
            });
            let work = own.callback(ADMIT, known, &[]).await?;
            let start = own.other("asyncio:create_task");
            let task = start.later("", [made("operator:call", &[work])]).await?;
            tell(&own, &format!("{TASKS}.add"), [&task]).await?;
            if let Some(task) = &task {
                let end = inside(&own, &format!("{TASKS}.discard"));
                tell(task, "add_done_callback", [end]).await?;
            }
            Ok(task)
        }
    )
    .keeps(KEPT),
    flow!(
        ADMIT,
        |call, delivery_id: Value, route_name: Value| async {
            let own = Live::argument(call, "self");
            let args = ["payload", "prompt", "delivery_id", "now"].map(Object::argument);
            let rest = ["route_config", "route_name", "profile", "event_type"];
            let rest: serde_json::Map<_, _> = rest
                .map(|name| (name.to_owned(), json!(Object::argument(name))))
                .into_iter()
                .collect();
            let done = own.make_named("_admit_agent_run", args, rest.into()).await?;
            if done.is_some() {
                return Ok(());
            }
            let [id, route] = [&delivery_id, &route_name].map(str_of);
            tracing::error!("[webhook] Coalesced delivery {id} on route {route} was not admitted");
            let old = own.given("superseded");
            let Items(mut all): Items<Value> = old.field("").await?;
            all.push(delivery_id);
            let give_back = (Object::argument("profile"), route_name, Tuple { items: all });
            tell(&own, "_release_deliveries", give_back).await
        }
    )
    .keeps(KEPT),
    flow!(adapter!("get_chat_info"), |_call, chat_id: Value| async {
        Ok(json!({"name": chat_id, "type": "webhook"}))
    })
    .keeps(KEPT),
    plain!(
        "gateway.platforms.webhook:check_webhook_requirements",
        &[":AIOHTTP_AVAILABLE"],
        |call| call.need::<Value>(":AIOHTTP_AVAILABLE")?
    ),
];

/// Forgets where the old answers go. An event that never had an answer must not stay for ever.
async fn forget_answers(own: &Live<'_>, now: f64) -> Done<()> {
    let created = own.part("_delivery_info_created").await?;
    let mut order = own.part("_delivery_info_order").await?;
    if order.length().await? < created.length().await? {
        let rows = made("operator:call", &[inside(&created, "items")]);
        let by_time = made("operator:itemgetter", &[1]);
        let sorted = own.other("builtins:sorted");
        let rows = sorted
            .part_of_named("", [rows], json!({"key": by_time}))
            .await?;
        let rows = made(
            "builtins:map",
            &(made("operator:itemgetter", &[1, 0]), rows),
        );
        order = own.other("collections:deque").part_of("", [rows]).await?;
        own.set("_delivery_info_order", &order).await?;
    }
    let oldest = now - own.field::<f64>(TIME).await?;
    while order.is_true().await? {
        let Tuple { items: (time, key) } = order.value::<Tuple<(f64, Value)>>(0).await?;
        if time >= oldest {
            break;
        }
        tell(&order, "popleft", ()).await?;
        if created.call::<Option<f64>>("get", [&key]).await? == Some(time) {
            tell(own, "_delivery_info.pop", (&key, Value::Null)).await?;
            tell(&created, "pop", (key, Value::Null)).await?;
        }
    }
    Ok(())
}

/// Forgets old deliveries. It does not look at the whole list for each event.
async fn forget_deliveries(own: &Live<'_>, now: f64) -> Done<()> {
    const NEXT: &str = "_seen_deliveries_next_prune_at";
    if now < own.field::<f64>(NEXT).await? {
        return Ok(());
    }
    let time: f64 = own.field(TIME).await?;
    let seen = own.part(SEEN).await?;
    let again = |value: Value| made("itertools:repeat", &[value]);
    let times = made("operator:call", &[inside(&seen, "values")]);
    let is_old = Object::name("operator:gt");
    let is_old = made("builtins:map", &(is_old, again(json!(now - time)), times));
    let old = made(
        "builtins:list",
        &[made("itertools:compress", &(&seen, is_old))],
    );
    let forget = made(
        "builtins:map",
        &(inside(&seen, "pop"), old, again(Value::Null)),
    );
    own.function::<Vec<Value>>("builtins:list", [forget])
        .await?;
    own.set(NEXT, now + (time / 10.0).clamp(1.0, 60.0)).await
}

/// Counts an event of a route. The answer is no if there are too many in the last minute.
async fn count(own: &Live<'_>, route: &Value, now: f64) -> Done<bool> {
    let all = own.part("_rate_counts").await?;
    let deque = own.other("collections:deque");
    let times = match all.make("get", [route]).await? {
        Some(times) if times.is_one_of(&["collections:deque"]).await? => times,
        times => {
            let times = times.map_or_else(|| made("builtins:tuple", &NONE), |times| json!(times));
            let times = deque.part_of("", [times]).await?;
            all.put("", route, &times).await?;
            times
        }
    };
    let minute = own.other("gateway.platforms.webhook:_RATE_WINDOW_SECONDS");
    let oldest = now - minute.field::<f64>("").await?;
    let known: Vec<f64> = own.function("builtins:list", [&times]).await?;
    let old = known.iter().take_while(|time| **time < oldest).count();
    for _ in 0..old {
        tell(&times, "popleft", ()).await?;
    }
    if known.len() - old >= own.field::<usize>(LIMIT).await? {
        return Ok(false);
    }
    tell(&times, "append", [now]).await?;
    Ok(true)
}
