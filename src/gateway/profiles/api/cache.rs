//! The answers of the last minutes in memory. A client that sends its request again gets the same answer, and the agent
//! works one time.

use serde_json::{Value, json};

use crate::gateway::{
    profiles::http::{Halt, Made, ask, finish, or_python, part_of},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Tuple},
    },
};

const WORK: &str =
    "gateway.platforms.api_server:_IdempotencyCache.get_or_set.<locals>._compute_and_store";
const END: &str =
    "gateway.platforms.api_server:_IdempotencyCache.get_or_set.<locals>._clear_inflight";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(
        "gateway.platforms.api_server:_IdempotencyCache._purge",
        &[],
        |call| Box::pin(async move { Some(Answer::result(clean(&call).await)) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server:_IdempotencyCache.get_or_set",
        &[],
        |call| Box::pin(async move { finish(get(&call).await) }),
    )
    .in_step(),
    Rule::flow(WORK, &[], |call| {
        Box::pin(async move { Some(Answer::result(work(&call).await)) })
    })
    .in_step(),
    Rule::flow(END, &[], |call| {
        Box::pin(async move { Some(Answer::result(end(&call).await)) })
    }),
];

/// Takes the old answers out, and then the oldest ones if there are too many.
async fn clean(call: &Call) -> Result<Value, HermesError> {
    let own = Live::argument(call, "self");
    let now: f64 = ask(call, "time:time", json!([])).await?;
    let longest: f64 = own.field("_ttl").await?;
    let most: usize = own.field("_max").await?;
    let count = part_of(&own, "_store.__len__");
    let count: usize = ask(call, "operator:call", json!([count])).await?;
    if count == 0 {
        return Ok(Value::Null);
    }
    let times = Made::by("operator:itemgetter", ["ts"], json!({}));
    let values = Made::by("operator:call", [part_of(&own, "_store.values")], json!({}));
    let times = Made::by("builtins:map", json!([times, values]), json!({}));
    let times: Vec<f64> = ask(call, "builtins:list", json!([times])).await?;
    let keys: Vec<Value> = ask(call, "builtins:list", json!([part_of(&own, "_store")])).await?;
    let mut rest = keys.len();
    let too_many = |rest: usize| rest > most;
    let old = |time: f64| now - time > longest;
    // The dictionary has the oldest answer first.
    let mut gone: Vec<&Value> = Vec::new();
    let mut kept: Vec<&Value> = Vec::new();
    for (key, time) in keys.iter().zip(times) {
        if old(time) {
            gone.push(key);
            rest -= 1;
        } else {
            kept.push(key);
        }
    }
    for key in kept {
        if !too_many(rest) {
            break;
        }
        gone.push(key);
        rest -= 1;
    }
    for key in gone {
        own.call::<Value>("_store.pop", json!([key, null])).await?;
    }
    Ok(Value::Null)
}

async fn get(call: &Call) -> Result<Value, Halt> {
    let own = Live::argument(call, "self");
    let key: Value = or_python(call.get("key"))?;
    let print: Value = or_python(call.get("fingerprint"))?;
    own.call::<Value>("_purge", ()).await?;
    if let Some(old) = own.make("_store.get", [&key]).await? {
        let old_print: Value = old.call("get", ["fp"]).await?;
        if old_print == print {
            return Ok(json!(old.make("get", ["resp"]).await?));
        }
    }
    let place = json!(Tuple {
        items: (&key, &print)
    });
    let mut task = own.later("_inflight.get", [&place]).await?;
    if task.is_none() {
        let known = json!({
            "self": own, "key": key, "fingerprint": print, "compute_coro": Object::argument("compute_coro"),
        });
        let work = own.callback(WORK, known, &[]).await?;
        let work = Made::by("operator:call", [work], json!({}));
        let start = Live::name(call, "asyncio:create_task");
        let new = start.later("", [work]).await?;
        own.call::<Value>("_inflight.__setitem__", json!([place, new]))
            .await?;
        let known = json!({"self": own, "inflight_key": place});
        let end = own.callback(END, known, &["done_task"]).await?;
        if let Some(new) = &new {
            new.call::<Value>("add_done_callback", [end]).await?;
        }
        task = new;
    }
    // A client that goes away does not end the work for the other ones.
    let answer = Live::name(call, "asyncio:shield").make("", [task]).await?;
    Ok(json!(answer))
}

async fn work(call: &Call) -> Result<Value, HermesError> {
    let own = Live::argument(call, "self");
    let answer = Live::argument(call, "compute_coro").make("", ()).await?;
    let now = Made::by("time:time", json!([]), json!({}));
    let new = json!({"resp": answer, "fp": Object::argument("fingerprint"), "ts": now});
    own.call::<Value>("_store.__setitem__", json!([Object::argument("key"), new]))
        .await?;
    own.call::<Value>("_purge", ()).await?;
    Ok(json!(answer))
}

async fn end(call: &Call) -> Result<Value, HermesError> {
    let own = Live::argument(call, "self");
    let place = Object::argument("inflight_key");
    let known = own.later("_inflight.get", [&place]).await?;
    let done = Live::argument(call, "done_task");
    if let Some(known) = known
        && known.same(&done).await?
    {
        own.call::<Value>("_inflight.pop", json!([place, null]))
            .await?;
    }
    Ok(Value::Null)
}
