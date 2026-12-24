//! `llm.oneshot`: one question to a model, for example for the text of a commit. No chat has a line of it.
//!
//! The model can need a long time, so a task writes the answer later, and the next request of the client does not wait.
//! Each profile has its own few threads for these questions. A question past their number is refused.

use serde_json::{Value, json};

use super::{
    super::{
        server::whole,
        step::{Explain, Step, except, log_error, new, refusal, wrong},
    },
    Params, bound,
};
use crate::{
    python::strip,
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::inner,
        values::{Plain, Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!("gateway.session_llm_oneshot:handlers", |call| {
        let client = Live::argument(&call, "connection");
        Ok(bound(&client, &[("llm.oneshot", ASK)]))
    }),
    function!("gateway.session_llm_oneshot:_Pool.__init__", |call| {
        let make = |class: &str| new(class, (), json!({}));
        let fields = json!({
            "lock": make("threading:Lock"), "calls": make("builtins:set"), "queue": {}, "threads": 0,
            "answers": {}, "closed": false, "stopping": make("asyncio:Event"),
        });
        Live::argument(&call, "self")
            .call::<()>("__dict__.update", [fields])
            .await
    }),
    function!("gateway.session_llm_oneshot:_Pool.submit", |call| {
        let pool = Pool(Live::argument(&call, "self"));
        pool.submit(&Live::argument(&call, "work")).await
    }),
    function!("gateway.session_llm_oneshot:_Pool.release", |call| {
        let pool = Pool(Live::argument(&call, "self"));
        pool.release(&Live::argument(&call, "call")).await
    }),
    function!("gateway.session_llm_oneshot:_Pool.drain", |call| {
        Pool(Live::argument(&call, "self")).drain().await
    }),
    inner!("gateway.session_llm_oneshot:_pool", |call| async {
        let pool = Pool::of(&Live::argument(call, "authority")).await?;
        Ok(pool.0)
    }),
    function!("gateway.session_llm_oneshot:forget", |call| {
        forget(&Live::argument(&call, "connection")).await
    }),
    inner!("gateway.session_llm_oneshot:stop", |call| async {
        let pool = Pool::of(&Live::argument(call, "authority")).await?;
        pool.stop().await
    }),
    function!(
        "gateway.session_llm_oneshot:DeferredReply.__init__",
        |call| {
            let work = Live::argument(&call, "work");
            Live::argument(&call, "self").set("work", work).await
        }
    ),
    function!("gateway.session_llm_oneshot:DeferredReply.start", |call| {
        start(&call).await
    }),
    inner!(SETTLED, |call| async {
        let answers = Live::argument(call, "answers");
        let done = Live::argument(call, "done");
        answers.call::<Value>("pop", (&done, Value::Null)).await?;
        if done.call("cancelled", ()).await? {
            // It is still in the queue, and never runs.
            Live::argument(call, "call")
                .call::<Value>("cancel", ())
                .await?;
        }
        Ok(())
    }),
    function!("gateway.session_llm_oneshot:_answer", |call| {
        let answer = Answering {
            pool: Live::argument(&call, "pool"),
            client: Live::argument(&call, "transport"),
            id: call.get::<Plain>("rid")?.into(),
        };
        let work = Live::argument(&call, "call");
        answer.write(&work, Live::optional(&call, "check")).await
    })
    .in_step(),
    function!("gateway.session_llm_oneshot:_validate", |call| {
        let any = Live::argument(&call, "params");
        check(&any, &call.get("params")?).await
    }),
    function!("gateway.session_llm_oneshot:_session_runtime", |call| {
        let authority = Live::argument(&call, "authority");
        route(&authority, &Live::argument(&call, "ref")).await
    }),
    function!(KNOWN_ROUTE, |call| {
        Step::Ok(Live::optional(&call, "runtime"))
    }),
    function!(FIND_ROUTE, |call| {
        find_route(
            &Live::argument(&call, "authority"),
            &Live::argument(&call, "policy"),
        )
        .await
    }),
    function!(ASK, |call| {
        let client = Live::argument(&call, "connection");
        let chat = Live::argument(&call, "ref");
        ask(&client, &chat, &call.get("params")?).await
    })
    .in_step(),
    function!(WORK, |call| {
        let authority = Live::argument(&call, "authority");
        let route = Live::argument(&call, "runtime");
        let scope = authority.other("gateway.session_authorities:owner_scope");
        let params = call.get("params")?;
        let work = generate(&authority, &route, &params);
        scope.within("", [&authority], work).await
    }),
];

const ASK: &str = "gateway.session_llm_oneshot:oneshot";
const WORK: &str = "gateway.session_llm_oneshot:oneshot.<locals>.work";
const SETTLED: &str = "gateway.session_llm_oneshot:DeferredReply.start.<locals>.settled";
const KNOWN_ROUTE: &str = "gateway.session_llm_oneshot:_session_runtime.<locals>.<lambda>";
const FIND_ROUTE: &str = "gateway.session_llm_oneshot:_session_runtime.<locals>.resolve";

/// The questions of one profile. It has its own queue and not a `ThreadPoolExecutor`: that one keeps a cancelled
/// question with all of its text until a thread is free, and a client that connects again and again could fill it.
struct Pool<'a>(Live<'a>);

impl<'a> Pool<'a> {
    /// The most threads, and the most questions that run or wait.
    const THREADS: i64 = 4;
    const MOST: usize = 16;

    async fn known(owner: &Live<'a>) -> Step<Option<Self>> {
        let pool = owner.child("_oneshot_pool").await?;
        let Some(pool) = pool else { return Ok(None) };
        let is_one = pool
            .is_one_of(&["gateway.session_llm_oneshot:_Pool"])
            .await?;
        Ok(is_one.then_some(Self(pool)))
    }

    async fn of(owner: &Live<'a>) -> Step<Self> {
        if let Some(pool) = Self::known(owner).await? {
            return Ok(pool);
        }
        let pool = owner
            .other("gateway.session_llm_oneshot:_Pool")
            .part_of("", ())
            .await?;
        owner.set("_oneshot_pool", &pool).await?;
        Ok(Self(pool))
    }

    async fn submit(&self, work: &Live<'a>) -> Step<Live<'a>> {
        let Self(pool) = self;
        let call = pool
            .other("concurrent.futures:Future")
            .part_of("", ())
            .await?;
        let admit = async {
            if pool.field("closed").await? {
                return Err(refusal("runtime_draining"));
            }
            if pool.part("calls").await?.length().await? >= Self::MOST {
                let why = format!("{} one-shot generations already in flight", Self::MOST);
                return Err(refusal("oneshot_busy").explain(why));
            }
            pool.call::<()>("calls.add", [&call]).await?;
            pool.put("queue", &call, work).await?;
            let threads: i64 = pool.field("threads").await?;
            let is_new = threads < Self::THREADS;
            if is_new {
                pool.set("threads", threads + 1).await?;
            }
            Ok(is_new)
        };
        let is_new = pool.hold("lock", admit).await?;
        call.call::<()>("add_done_callback", [pool.part("release").await?])
            .await?;
        if is_new && let Err(error) = self.start_thread().await {
            if !error.is("builtins:RuntimeError") {
                return Err(error);
            }
            // There is no place for a thread. Another one does the work. Without one, the question goes away.
            let give_back = async {
                let threads: i64 = pool.field("threads").await?;
                pool.set("threads", threads - 1).await?;
                Ok(threads == 1)
            };
            if pool.hold("lock", give_back).await? && call.call("cancel", ()).await? {
                return Err(error);
            }
        }
        Ok(call)
    }

    async fn start_thread(&self) -> Step<()> {
        let named = json!({"name": "hermes-oneshot"});
        let make = self.0.other("agent.memory_provider:spawn_context_thread");
        let thread = make
            .part_of_named("", [self.0.part("drain").await?], named)
            .await?;
        thread.call("start", ()).await
    }

    async fn release(&self, call: &Live<'_>) -> Step<()> {
        let release = async {
            self.0.call::<()>("calls.discard", [call]).await?;
            self.0.call::<Value>("queue.pop", (call, Value::Null)).await
        };
        self.0.hold("lock", release).await.map(drop)
    }

    /// The oldest question that waits. Without one, this thread ends.
    async fn next(&self) -> Step<Option<(Live<'a>, Live<'a>)>> {
        let Self(pool) = self;
        let take = async {
            let queue = pool.part("queue").await?;
            if queue.length().await? == 0 {
                let threads: i64 = pool.field("threads").await?;
                pool.set("threads", threads - 1).await?;
                return Ok(None);
            }
            let first = new("builtins:iter", [&queue], json!({}));
            let call = pool.other("builtins:next").part_of("", [first]).await?;
            let work = queue.part_of("pop", [&call]).await?;
            Ok(Some((call, work)))
        };
        pool.hold("lock", take).await
    }

    async fn drain(&self) -> Step<()> {
        while let Some((call, work)) = self.next().await? {
            if !call.call("set_running_or_notify_cancel", ()).await? {
                continue;
            }
            match work.make("", ()).await {
                Ok(answer) => call.call::<()>("set_result", [answer]).await?,
                Err(error) => call.call::<()>("set_exception", [error]).await?,
            }
        }
        Ok(())
    }

    /// The end of the profile. A question that waits never runs. The answer of one that runs goes nowhere.
    async fn stop(&self) -> Step<()> {
        let Self(pool) = self;
        let close = async {
            pool.set("closed", true).await?;
            pool.other("builtins:list")
                .part_of("", [pool.part("queue").await?])
                .await
        };
        let waiting = pool.hold("lock", close).await?;
        pool.call::<()>("stopping.set", ()).await?;
        for at in 0..waiting.length().await? {
            if let Some(call) = waiting.item(at).await? {
                call.call::<Value>("cancel", ()).await?;
            }
        }
        Ok(())
    }
}

/// The connection of the client is closed. Its questions go out of the queue. One that runs keeps its place to the end.
async fn forget(client: &Live<'_>) -> Step<()> {
    let Some(Pool(pool)) = Pool::known(&client.part("authority").await?).await? else {
        return Ok(());
    };
    let all = pool
        .other("builtins:list")
        .part_of("", [pool.part_of("answers.items", ()).await?])
        .await?;
    for at in 0..all.length().await? {
        let Some(pair) = all.item(at).await? else {
            continue;
        };
        if let (Some(task), Some(owner)) = (pair.item(0).await?, pair.item(1).await?)
            && owner.same(client).await?
        {
            task.call::<Value>("cancel", ()).await?;
        }
    }
    Ok(())
}

/// Takes the question in, or refuses it. A task writes the answer.
async fn start(call: &Call) -> Step<()> {
    let client = Live::argument(call, "connection");
    let Pool(pool) = Pool::of(&client.part("authority").await?).await?;
    // The thread works in the context of the request, with its profile and its secrets.
    let context = client
        .other("contextvars:copy_context")
        .part_of("", ())
        .await?;
    let work = Live::argument(call, "self").part("work").await?;
    let work = new(
        "functools:partial",
        (context.part("run").await?, work),
        json!({}),
    );
    let asked = pool.part_of("submit", [work]).await?;
    let id = Live::given_or_none(&client, "rid");
    let check = Live::given_or_none(&client, "check");
    let answer = client.other("gateway.session_llm_oneshot:_answer");
    let args = (&pool, client.part("transport").await?, id, &asked, check);
    let answer = answer.later("", args).await?;
    let now = client
        .other("asyncio:get_running_loop")
        .part_of("", ())
        .await?;
    let task = now.later("create_task", [answer]).await?;
    let Some(task) = task else { return Ok(()) };
    pool.put("answers", &task, &client).await?;
    let known = json!({"answers": pool.part("answers").await?, "call": asked});
    let settled = client.callback(SETTLED, known, &["done"]).await?;
    task.call("add_done_callback", [settled]).await
}

struct Answering<'a> {
    pool: Live<'a>,
    client: Live<'a>,
    /// The number of the request.
    id: Value,
}

impl Answering<'_> {
    /// Writes the only answer to the request. When the connection closes, this task is cancelled and writes nothing.
    async fn write(&self, work: &Live<'_>, check: Option<Live<'_>>) -> Step<()> {
        let pool = &self.pool;
        let there =
            |found: Option<_>| found.ok_or_else(|| HermesError::new("builtins:TypeError", ()));
        let answer = there(pool.other("asyncio:wrap_future").later("", [work]).await?)?;
        let stop = pool.later("stopping.wait", ()).await?;
        let stop = there(
            pool.other("asyncio:ensure_future")
                .later("", [stop])
                .await?,
        )?;
        let first = json!({"return_when": pool.other("asyncio:FIRST_COMPLETED")});
        let both = Tuple {
            items: (&answer, &stop),
        };
        let wait = pool.other("asyncio:wait");
        let ended = wait.make_named("", [both], first).await;
        if ended.as_ref().is_err_and(HermesError::is_cancel) {
            answer.call::<Value>("cancel", ()).await?;
        }
        stop.call::<Value>("cancel", ()).await?;
        ended?;
        let is_over = pool.call("stopping.is_set", ()).await?
            || !answer.call::<bool>("done", ()).await?
            || answer.call("cancelled", ()).await?;
        let mut frame = json!({"jsonrpc": "2.0", "id": self.id});
        if is_over {
            // The result of a question that runs is not written any more, and nobody logs its error.
            if !answer.call::<bool>("cancel", ()).await?
                && !answer.call::<bool>("cancelled", ()).await?
            {
                answer.call::<Value>("exception", ()).await?;
            }
            let why = "runtime_draining";
            frame["error"] = json!({"code": 4001, "message": why, "data": {"reason": why}});
        } else {
            let result = async {
                let result = answer.make("result", ()).await?;
                if let Some(check) = check {
                    check.call::<Value>("", [&result]).await?;
                }
                Ok(result)
            };
            match except(result.await)? {
                Ok(result) => frame["result"] = json!(result),
                Err(error) => {
                    let why = error.text();
                    let module = "gateway.session_llm_oneshot";
                    let line = format!("llm.oneshot failed: {why}");
                    log_error(pool, module, "warning", &line, &error).await?;
                    let why = format!("one-shot generation failed: {why}");
                    frame["error"] = json!({"code": 5030, "message": why});
                }
            }
        }
        self.client.call("write_async", [frame]).await
    }
}

/// A text of the request without the spaces around it.
fn said<'a>(params: &'a Params, name: &str) -> &'a str {
    params
        .get(name)
        .and_then(Value::as_str)
        .map(strip)
        .unwrap_or_default()
}

async fn check(any: &Live<'_>, params: &Params) -> Step<()> {
    const TEXTS: [&str; 5] = ["template", "instructions", "input", "task", "session_id"];
    let is_right = params.iter().all(|(name, value)| match name.as_str() {
        "profile" => true,
        "variables" => value.is_object() || !is_true(value),
        "temperature" | "max_tokens" => value.is_null() || value.is_number(),
        name => TEXTS.contains(&name) && (value.is_null() || value.is_string()),
    });
    if !is_right {
        return Err(refusal("invalid_params"));
    }
    let template = said(params, "template");
    if template.is_empty() {
        if said(params, "instructions").is_empty() && said(params, "input").is_empty() {
            return Err(wrong("input").explain("needs a template or instructions/input"));
        }
        return Ok(());
    }
    let all = any.other("agent.oneshot:PROMPT_TEMPLATES");
    if all.call("__contains__", [template]).await? {
        Ok(())
    } else {
        Err(wrong("template").explain("unknown one-shot template"))
    }
}

/// A function that gives the model of the chat: the one that its agent uses now, or the one of its next turn.
async fn route<'a>(authority: &Live<'a>, chat: &Live<'a>) -> Step<Option<Live<'a>>> {
    if let Some(agent) = authority.make("agent", [chat]).await? {
        let find = "tui_gateway.session_registry:_main_runtime_from_agent";
        let known = authority.made_by(find, [agent]).await?;
        return authority
            .callback(KNOWN_ROUTE, json!({"runtime": known}), &[])
            .await;
    }
    let id: Value = chat.field("session_id").await?;
    let live = authority.part_of("sessions.__getitem__", [id]).await?;
    let runner = authority.child("runner").await?;
    let args = (runner, live.child("source").await?);
    let policy = authority
        .made_by("gateway.session_policy:policy_for_source", args)
        .await?;
    match policy {
        Some(policy) => {
            let known = json!({"authority": authority, "policy": policy});
            authority.callback(FIND_ROUTE, known, &[]).await
        }
        None => {
            authority
                .callback(KNOWN_ROUTE, json!({"runtime": null}), &[])
                .await
        }
    }
}

/// Only the first route of the chat, without its fallbacks: a walk through those sets the note for the next turn.
async fn find_route(authority: &Live<'_>, policy: &Live<'_>) -> Step<Value> {
    let find = authority.other("gateway.run_turn_prepare:_resolve_policy_agent_runtime");
    let args = (authority.child("runner").await?, policy);
    let found = find
        .part_of_named("", args, json!({"fallback": false}))
        .await?;
    let (model, known): (Value, Params) = (found.value(0).await?, found.value(1).await?);
    let mut route = Params::new();
    for name in ["provider", "base_url", "api_key", "api_mode"] {
        if let Some(value) = known.get(name).filter(|value| is_true(value)) {
            route.insert(name.to_owned(), value.clone());
        }
    }
    if is_true(&model) {
        route.insert("model".to_owned(), model);
    }
    Ok(if route.is_empty() {
        Value::Null
    } else {
        route.into()
    })
}

async fn ask(client: &Live<'_>, chat: &Live<'_>, params: &Params) -> Step<Value> {
    check(client, params).await?;
    let authority = client.part("authority").await?;
    let route = if is_true(&chat.field("session_id").await?) {
        let allow = "gateway.session_busy_controls:authorize";
        let args = (client, chat, Plain(json!(params)), "session:read");
        client.function::<Value>(allow, args).await?;
        route(&authority, chat).await?
    } else {
        let is_open = "gateway.session_authorities:require_serving";
        client.function::<Value>(is_open, [&authority]).await?;
        if !client
            .call::<bool>("actor.capabilities.__contains__", ["session:read"])
            .await?
        {
            return Err(refusal("permission_denied"));
        }
        if let Some(profile) = params.get("profile").filter(|profile| is_true(profile)) {
            let home: Value = authority.field("profile_id").await?;
            let home = new("pathlib:Path", [home], json!({}));
            let is_same = "hermes_cli.profiles:profile_matches_home";
            let profile = Plain(profile.clone());
            if !client.function::<bool>(is_same, (profile, home)).await? {
                return Err(refusal("profile_mismatch"));
            }
        }
        authority
            .callback(KNOWN_ROUTE, json!({"runtime": null}), &[])
            .await?
    };
    let known = json!({"authority": authority, "params": Plain(json!(params)), "runtime": route});
    let work = authority.callback(WORK, known, &[]).await?;
    Ok(new(
        "gateway.session_llm_oneshot:DeferredReply",
        [work],
        json!({}),
    ))
}

async fn generate(any: &Live<'_>, route: &Live<'_>, params: &Params) -> Step<Value> {
    let get = |name: &str| params.get(name).filter(|value| is_true(value));
    let text = |name: &str| get(name).cloned().unwrap_or_else(|| "".into());
    let (template, task) = (said(params, "template"), said(params, "task"));
    let temperature = params.get("temperature").and_then(Value::as_f64);
    let named = json!({
        "instructions": text("instructions"), "user_input": text("input"),
        "template": Some(template).filter(|template| !template.is_empty()),
        "variables": Plain(get("variables").cloned().unwrap_or_else(|| json!({}))),
        "task": if task.is_empty() { "title_generation" } else { task },
        "max_tokens": get("max_tokens").map_or(Ok(1024), whole)?,
        "temperature": temperature.unwrap_or(0.3), "main_runtime": route.make("", ()).await?,
    });
    let text: Value = any
        .other("agent.oneshot:run_oneshot")
        .call_named("", (), named)
        .await?;
    Ok(json!({"text": text}))
}
