//! What a chat used, for the clients that show it: also for a chat that sleeps, after a summary, and for the account of
//! the person.

use serde_json::{Value, json};

use super::{
    super::{
        loose::whole,
        step::{Step, except, is_a, new},
    },
    Params,
    context::{newest, saved_route},
    in_thread,
    keep::store,
    meter::{fields, frame, of_account, of_plan, of_row, of_terminal, rounded, stats, warm_until},
};
use crate::gateway::rules::{
    Rule,
    live::Live,
    values::{Tuple, is_true},
};

pub(super) const RULES: &[Rule] = &[
    function!("gateway.session_usage:stored_warm_until", |call| {
        let authority = Live::argument(&call, "authority");
        stored_warm_until(&authority, &Live::argument(&call, "ref")).await
    }),
    function!("gateway.session_usage:carried_compression_count", |call| {
        let live = Live::optional(&call, "live");
        let agent = Live::optional(&call, "agent");
        let any = Live::name(&call, "builtins:list");
        summaries(&any, live.as_ref(), agent.as_ref()).await
    }),
    function!("gateway.session_usage:note_compression", |call| {
        let authority = Live::argument(&call, "authority");
        let chat = Live::argument(&call, "ref");
        let live = Live::argument(&call, "live");
        let agent = Live::optional(&call, "agent");
        let count = count_summary(&authority, &chat, &live, agent).await;
        count.map(|_| Value::Null)
    }),
    function!("gateway.session_usage:_transcript_mark", |call| {
        let authority = Live::argument(&call, "authority");
        let mark = mark(&authority, &Live::argument(&call, "ref")).await;
        mark.map(|mark| json!(mark))
    }),
    function!(AFTER_SUMMARY, |call| {
        let authority = Live::argument(&call, "authority");
        let chat = Live::argument(&call, "ref");
        let live = Live::optional(&call, "live");
        let agent = Live::optional(&call, "agent");
        after_summary(&authority, &chat, live.as_ref(), agent.as_ref()).await
    }),
    function!("gateway.session_usage:seed_compression_count", |call| {
        let live = Live::optional(&call, "live");
        let agent = Live::optional(&call, "agent");
        let seed = async {
            if let (Some(live), Some(agent)) = (live, agent)
                && let Some(compressor) = agent.child("context_compressor").await?
            {
                let count = summaries(&live, Some(&live), Some(&agent)).await?;
                // Some agents have no field for it.
                except(compressor.set("compression_count", count).await)?.ok();
            }
            Ok(Value::Null)
        };
        seed.await
    }),
    function!("gateway.session_usage:publish_usage", |call| {
        let turn = Live::argument(&call, "turn");
        let is_end = call.get("record").unwrap_or_default();
        let publish = async {
            if let Some(agent) = Live::optional(&call, "agent") {
                // A client without the numbers is no reason to stop the turn.
                except(show(&turn, &agent, is_end).await)?.ok();
            }
            Ok(Value::Null)
        };
        publish.await
    }),
    function!("gateway.session_usage:idle_usage_publisher", |call| {
        let owner = Live::optional(&call, "owner");
        let agent = Live::argument(&call, "agent");
        let make = async {
            let Some(owner) = owner else {
                return Ok(Value::Null);
            };
            let known = json!({
                "authority": owner.item(0).await?, "session_id": owner.value::<Value>(1).await?, "agent": agent,
            });
            Ok(json!(agent.callback(SHOW_IDLE, known, &[]).await?))
        };
        make.await
    }),
    function!(SHOW_IDLE, |call| {
        let authority = Live::argument(&call, "authority");
        let agent = Live::argument(&call, "agent");
        show_idle(&authority, &agent, &call.get("session_id")?).await
    }),
    function!("gateway.session_usage:publish_cold_cache", |call| {
        let live = Live::argument(&call, "live");
        let id: Value = call.get("session_id")?;
        let publish = async {
            // What the clients showed after the last summary is old now.
            live.set("compacted_context", Value::Null).await?;
            let frame = json!({"prompt_cache_warm_until": 0.0});
            send(&live, &id, frame).await
        };
        publish.await
    }),
    function!("gateway.session_usage:publish_compacted_context", |call| {
        let summary = Summary {
            runner: Live::argument(&call, "runner"),
            key: call.get("session_key")?,
            id: call.get("compacted_id")?,
            by: Live::optional(&call, "compacting_agent"),
            messages: Live::optional(&call, "messages"),
            own: Live::optional(&call, "session_agent"),
        };
        let show = except(summary.show().await);
        // The summary itself is done, so an error here only means that the clients learn it later.
        show.map(|show| json!(show.ok().flatten()))
    }),
    function!(TELL, |call| {
        let live = Live::argument(&call, "live");
        send(&live, &call.get("owner")?, call.get("frame")?).await
    }),
    function!("gateway.session_usage:snapshot_usage", |call| {
        let authority = Live::argument(&call, "authority");
        let chat = Live::argument(&call, "ref");
        snapshot(&authority, &chat, Live::optional(&call, "agent").as_ref()).await
    }),
    function!("gateway.session_usage:account_usage", |call| {
        let client = Live::argument(&call, "connection");
        account(&client, &Live::argument(&call, "ref")).await
    })
    .in_step(),
    function!(FETCH, |call| {
        let authority = Live::argument(&call, "authority");
        let route = Live::argument(&call, "runtime");
        let credits = Live::optional(&call, "credits_state");
        fetch(&authority, &route, credits.as_ref()).await
    }),
    function!("gateway.session_usage:stats", |call| {
        let client = Live::argument(&call, "connection");
        let chat = Live::argument(&call, "ref");
        of_chat(&client, &chat, &call.get("params")?).await
    })
    .in_step(),
];

const AFTER_SUMMARY: &str = "gateway.session_usage:compacted_context";
const SHOW_IDLE: &str = "gateway.session_usage:idle_usage_publisher.<locals>.publish";
const TELL: &str = "gateway.session_usage:publish_compacted_context.<locals>.<lambda>";
const FETCH: &str = "gateway.session_usage:account_usage.<locals>.fetch";
const STORED_WARM_UNTIL: &str = "gateway.session_usage:stored_warm_until";

/// The state of the messages that a number belongs to: the newest part of the chat, its newest line, and the number of
/// the requests.
type Mark = Tuple<(Value, Option<f64>, Option<i64>)>;

/// The time at which the provider forgets a chat without an agent, from the storage.
async fn stored_warm_until(authority: &Live<'_>, chat: &Live<'_>) -> Step<Option<f64>> {
    let read = async {
        let store = store(authority).await?;
        let id = newest(authority, chat).await?;
        let Some(row) = store.make("sessions.get", [&id]).await? else {
            return Ok(None);
        };
        let generation = "agent.prompt_cache_clock:current_generation";
        let usage = store.part("usage").await?;
        let generation: Value = store.function(generation, (usage, &id)).await?;
        let route = saved_route(Some(&row)).await?;
        let named = json!({"session_id": id, "generation": generation, "saved_route": route});
        let clock = row.child("prompt_cache_clock").await?;
        let end = store.other("agent.prompt_cache_clock:stored_prompt_cache_warm_until");
        end.call_named::<Option<f64>>("", [clock], named).await
    };
    let end = except(read.await)?.unwrap_or_default();
    Ok(end.map(|end| rounded(end, 3)))
}

/// How many summaries the chat has. The agent counts them, but a summary takes the agent away, so the chat counts too.
async fn summaries(any: &Live<'_>, live: Option<&Live<'_>>, agent: Option<&Live<'_>>) -> Step<i64> {
    let own = match agent {
        Some(agent) => agent.child("context_compressor").await?,
        None => None,
    };
    let [own] = fields(any, own.as_ref(), ["compression_count"]).await?;
    let [carried] = fields(any, live, ["compression_count"]).await?;
    let number = |value: Value| value.as_i64().unwrap_or_default();
    Ok(number(own).max(number(carried)))
}

/// One more summary. An agent that the caller has already can be gone from the gateway.
async fn count_summary(
    authority: &Live<'_>,
    chat: &Live<'_>,
    live: &Live<'_>,
    mut agent: Option<Live<'_>>,
) -> Step<i64> {
    if agent.is_none() {
        let none = ["builtins:AttributeError", "builtins:KeyError"];
        agent = match authority.make("agent", [chat]).await {
            Err(error) if is_a(authority, &error, &none).await? => None,
            agent => agent?,
        };
    }
    let count = summaries(authority, Some(live), agent.as_ref()).await? + 1;
    live.set("compression_count", count).await?;
    Ok(count)
}

async fn mark(authority: &Live<'_>, chat: &Live<'_>) -> Step<Mark> {
    let store = store(authority).await?;
    let id = newest(authority, chat).await?;
    let count = match store.make("sessions.get", [&id]).await? {
        Some(row) => {
            let row: Params = row.call("as_session_row", ()).await?;
            Some(row.get("api_call_count").map_or(0, whole))
        }
        None => None,
    };
    let last = store.part_of("messages.active_watermark", [&id]).await?;
    let last = last.field("last_active").await?;
    Ok(Tuple {
        items: (id, last, count),
    })
}

/// The size of the chat after a summary, as long as nobody wrote in it since then. It is empty when an agent has a
/// better number.
async fn after_summary(
    authority: &Live<'_>,
    chat: &Live<'_>,
    live: Option<&Live<'_>>,
    agent: Option<&Live<'_>>,
) -> Step<Params> {
    let none = Params::new();
    let Some(live) = live else {
        return Ok(none);
    };
    let Some(record) = live.child("compacted_context").await? else {
        return Ok(none);
    };
    let [requests] = fields(authority, agent, ["session_api_calls"]).await?;
    if is_true(&requests) {
        return Ok(none);
    }
    let compare = async {
        let now = mark(authority, chat).await?.items;
        let then: Mark = record.call("__getitem__", ["mark"]).await?;
        let then = then.items;
        let is_same = now.0 == then.0 && now.2 == then.2;
        if is_same && now.1.zip(then.1).is_some_and(|(now, then)| now >= then) {
            return record.call("__getitem__", ["stats"]).await;
        }
        Ok(Value::Null)
    };
    if let Ok(Value::Object(stats)) = except(compare.await)? {
        return Ok(stats);
    }
    // A newer summary can have its own record by now, and that one stays.
    if let Some(now) = live.child("compacted_context").await?
        && now.same(&record).await?
    {
        live.set("compacted_context", Value::Null).await?;
    }
    Ok(none)
}

/// Sends numbers to each client of the chat.
async fn send(live: &Live<'_>, id: &Value, frame: Value) -> Step<Value> {
    let named = json!({"event_type": "session.usage"});
    let publish = "event_stream.publish";
    live.call_named(publish, (id, frame), named).await
}

/// The clients get the new numbers in a turn. At its end the result of the turn has them too.
async fn show(turn: &Live<'_>, agent: &Live<'_>, is_end: bool) -> Step<()> {
    let stats = stats(agent, Some(agent)).await?;
    let args = ("session.usage", frame(&stats));
    turn.call::<Value>("_publish_execution", args).await?;
    if is_end {
        let result = turn.other("gateway.session_results:execution_result");
        if let Some(result) = result.make("get", ()).await? {
            let args = ("session_usage", stats);
            result.call::<Value>("__setitem__", args).await?;
        }
    }
    Ok(())
}

/// The same between two turns. An agent that the chat does not have any more tells nothing.
async fn show_idle(authority: &Live<'_>, agent: &Live<'_>, id: &Value) -> Step<Value> {
    let Some(live) = authority.make("sessions.get", [id]).await? else {
        return Ok(Value::Null);
    };
    let profile: Value = authority.field("profile_id").await?;
    let chat = new(
        "gateway.session_contract:SessionRef",
        (profile, id),
        json!({}),
    );
    if let Some(now) = authority.make("agent", [chat]).await?
        && now.same(agent).await?
    {
        let stats = stats(agent, Some(agent)).await?;
        send(&live, id, frame(&stats)).await?;
    }
    Ok(Value::Null)
}

/// A summary that no turn of a terminal made, for example that of `/compress` in a chat app.
struct Summary<'a> {
    runner: Live<'a>,
    key: Value,
    /// The id of the chat before the summary. The key can belong to another chat by now.
    id: Value,
    /// The agent that made the summary. It has other tools than the chat.
    by: Option<Live<'a>>,
    messages: Option<Live<'a>>,
    own: Option<Live<'a>>,
}

impl<'a> Summary<'a> {
    /// Keeps the new size of the chat, and gives the function that tells the clients.
    async fn show(&self) -> Step<Option<Live<'a>>> {
        let runner = &self.runner;
        let find = "gateway.session_detached:_route_authority";
        let args = (runner, runner.child("session_store").await?, &self.key);
        let Some(authority) = runner.made_by(find, args).await? else {
            return Ok(None);
        };
        let owner: Value = authority.call("logical_owner", [&self.id]).await?;
        let Some(live) = authority.make("sessions.get", [&owner]).await? else {
            return Ok(None);
        };
        let profile: Value = authority.field("profile_id").await?;
        let chat = runner.other("gateway.session_contract:SessionRef");
        let chat = chat.part_of("", (profile, &owner)).await?;
        let own = match &self.own {
            Some(own) => Some(own.clone()),
            None => authority.make("agent", [&chat]).await?,
        };
        let agent = own.as_ref().or(self.by.as_ref());
        let count = count_summary(&authority, &chat, &live, own.clone()).await?;
        let mut frame = json!({"prompt_cache_warm_until": 0.0, "compression_count": count});
        let tokens = "agent.conversation_compression_manual:estimate_request_tokens";
        let tokens: i64 = runner.function(tokens, (agent, &self.messages)).await?;
        let compressor = match agent {
            Some(agent) => Some(agent.part("context_compressor").await?),
            None => None,
        };
        let [size] = fields(runner, compressor.as_ref(), ["context_length"]).await?;
        let size = whole(&size).max(0);
        let mut stats = Params::new();
        if tokens > 0 {
            let shown = if size == 0 { tokens } else { tokens.min(size) };
            for name in ["last_prompt_tokens", "context_tokens"] {
                stats.insert(name.to_owned(), shown.into());
            }
            stats.insert("context_source".to_owned(), "local_estimate".into());
        }
        if size != 0 {
            stats.insert("context_length".to_owned(), size.into());
        }
        for (name, value) in &stats {
            frame[name] = value.clone();
        }
        live.set("compacted_context", Value::Null).await?;
        if let Ok(mark) = except(mark(&authority, &chat).await)? {
            let record = json!({"mark": mark, "stats": stats});
            live.set("compacted_context", record).await?;
        }
        let known = json!({"live": live, "owner": owner, "frame": frame});
        runner.callback(TELL, known, &[]).await
    }
}

/// The numbers that a client gets when it opens the chat. Without an agent they come from the storage.
async fn snapshot(authority: &Live<'_>, chat: &Live<'_>, agent: Option<&Live<'_>>) -> Step<Value> {
    let id: Value = chat.field("session_id").await?;
    let [requests] = fields(authority, agent, ["session_api_calls"]).await?;
    if is_true(&requests) {
        let mut found = stats(authority, agent).await?;
        let live = authority.make("sessions.get", [id]).await?;
        let count = summaries(authority, live.as_ref(), agent).await?;
        found.insert("compression_count".to_owned(), count.into());
        return Ok(of_terminal(&found).into());
    }
    let row = store(authority).await?;
    let Some(row) = row.make("sessions.get", [&id]).await? else {
        return Ok(Value::Null);
    };
    let live = authority.make("sessions.get", [id]).await?;
    let mut found = of_row(&row.call("as_session_row", ()).await?);
    found.extend(after_summary(authority, chat, live.as_ref(), agent).await?);
    let count = summaries(authority, live.as_ref(), agent).await?;
    found.insert("compression_count".to_owned(), count.into());
    let mut plan = of_plan(agent).await?;
    if plan.is_null() {
        plan = of_account(authority).await?;
    }
    if !plan.is_null() {
        found.insert("plan_gauge".to_owned(), plan);
    }
    let mut usage = of_terminal(&found);
    let end = match agent {
        Some(_) => warm_until(agent).await?,
        None => stored_warm_until(authority, chat).await?,
    };
    if let Some(end) = end {
        usage.insert("cache_warm_until".to_owned(), end.into());
    }
    Ok(usage.into())
}

/// All numbers of a chat, for a client that asks.
async fn of_chat(client: &Live<'_>, chat: &Live<'_>, params: &Params) -> Step<Value> {
    super::check_names(params, &["session_id", "profile"])?;
    let authority = client.part("authority").await?;
    let args = (client.child("actor").await?, chat);
    authority.make("resolve", args).await?;
    let agent = authority.make("agent", [chat]).await?;
    let id: Value = chat.field("session_id").await?;
    let live = authority.make("sessions.get", [id]).await?;
    let mut found = stats(client, agent.as_ref()).await?;
    let read = (client.other(AFTER_SUMMARY), &authority, chat, &live, &agent);
    found.extend(in_thread::<Params>(client, read).await?);
    let count = summaries(client, live.as_ref(), agent.as_ref()).await?;
    found.insert("compression_count".to_owned(), count.into());
    if agent.is_none() {
        let read = (client.other(STORED_WARM_UNTIL), &authority, chat);
        let end: Value = in_thread(client, read).await?;
        if !end.is_null() {
            found.insert("prompt_cache_warm_until".to_owned(), end);
        }
    }
    Ok(found.into())
}

/// The limits of the account that the chat uses, and what the person paid.
async fn account(client: &Live<'_>, chat: &Live<'_>) -> Step<Value> {
    let authority = client.part("authority").await?;
    let args = (client.child("actor").await?, chat);
    authority.make("resolve", args).await?;
    let route = "gateway.session_llm_oneshot:_session_runtime";
    let route = client.made_by(route, (&authority, chat)).await?;
    let credits = match authority.make("agent", [chat]).await? {
        Some(agent) => agent.child("_credits_state").await?,
        None => None,
    };
    let known = json!({"authority": authority, "runtime": route, "credits_state": credits});
    let fetch = client.callback(FETCH, known, &[]).await?;
    in_thread(client, [fetch]).await
}

/// It asks the provider, so it runs in another thread.
async fn fetch(authority: &Live<'_>, route: &Live<'_>, credits: Option<&Live<'_>>) -> Step<Value> {
    let read = async {
        let route: Value = match route.call("", ()).await {
            // Nobody is signed in, so there is no account.
            Err(error) if is_a(authority, &error, &["hermes_cli.auth:AuthError"]).await? => {
                Value::Null
            }
            route => route?,
        };
        let get = |name: &str| {
            let value = route.get(name).filter(|value| is_true(value));
            value.cloned().unwrap_or_else(|| "".into())
        };
        let (provider, url) = (get("provider"), get("base_url"));
        let lines = authority.other("agent.account_usage:account_limit_lines");
        let named = json!({
            "base_url": Some(&url).filter(|url| is_true(url)), "api_key": route.get("api_key"),
        });
        let lines: Value = lines.call_named("", [&provider], named).await?;
        let is_nous = "agent.billing_links:is_nous_inference_route";
        let is_nous: Value = authority.function(is_nous, (provider, url)).await?;
        let nous = authority.other("agent.account_usage_nous:nous_usage_view");
        let named = json!({"nous_route": is_nous, "credits_state": credits});
        let nous = nous.part_of_named("", (), named).await?;
        Ok((lines, is_nous, nous))
    };
    let owner = authority.other("gateway.session_authorities:owner_scope");
    let (lines, is_nous, nous) = owner.within("", [authority], read).await?;
    let money = "agent.billing_usage:usage_model_wire";
    let money: Value = authority.function(money, [nous.item(1).await?]).await?;
    let nous: Value = nous.value(0).await?;
    let mut account = json!({"lines": lines, "nous_lines": nous, "nous_route": is_nous});
    if is_true(&money) {
        account["nous_usage"] = money;
    }
    Ok(account)
}
