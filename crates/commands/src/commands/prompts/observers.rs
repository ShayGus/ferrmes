//! Tells the plugins that a question for a person opened, and that it closed. A thread runs the plugins one after the
//! other, so a slow or a broken one never holds a question. They see the question without its secrets, and never the
//! answer.

use serde::de::IgnoredAny;
use serde_json::{Map, Value, json};

use super::super::{
    loose::is_text,
    step::{Step, except, read},
};
use crate::rules::{
    HermesError, Rule,
    live::Live,
    macros::inner,
    values::{Tuple, is_true, members},
};

pub(super) const RULES: &[Rule] = &[
    function!("gateway.session_prompt_hooks:control_opened", |call| {
        let authority = Live::argument(&call, "authority");
        let controls = Live::argument(&call, "controls");
        let (chat, id): (Value, Value) = (call.get("session_id")?, call.get("prompt_id")?);
        let told = opened(&authority, &chat, &controls, &id).await;
        told.map(|()| Value::Null)
    }),
    function!("gateway.session_prompt_hooks:request_opened", |call| {
        let events = Live::argument(&call, "events");
        let request = Request {
            chat: call.get("session_id")?,
            id: call.get("request_id")?,
            method: call.get("method")?,
            params: call.get("params")?,
        };
        let is_shown_again = is_true(&call.get("replay")?);
        let opened = asked(&events, request, is_shown_again).await;
        opened.map(|opened| json!(opened))
    }),
    function!("gateway.session_prompt_hooks:request_settled", |call| {
        let opened = Live::optional(&call, "opened");
        let settled = settled(opened, call.get("reason")?).await;
        settled.map(|()| Value::Null)
    }),
    function!("gateway.session_prompt_hooks:_settle", |call| {
        let opened = Live::optional(&call, "opened");
        let settled = settled(opened, call.get("reason")?).await;
        settled.map(|()| Value::Null)
    }),
    function!("gateway.session_prompt_hooks:_frame_owner", |call| {
        let events = Live::argument(&call, "events");
        let owner = owner(&events, &call.get("session_id")?).await;
        owner.map(|owner| json!(owner))
    }),
    function!(TELL, |call| {
        let any = Live::name(&call, "contextvars:copy_context");
        let args = json!([
            any.given("hook_name"),
            Live::optional(&call, "authority"),
            any.given("payload")
        ]);
        tell_later(&any, args).await.map(|()| Value::Null)
    }),
    inner!("gateway.session_prompt_hooks:_drain", |call| async {
        work(&Live::name(call, "gateway.session_prompt_hooks:_calls")).await
    }),
    function!(RUN, |call| {
        let any = Live::name(&call, "hermes_cli.lifecycle:invoke_hook");
        let (hook, payload): (String, _) = (call.get("hook_name")?, call.get("payload")?);
        let run = run(&any, Live::optional(&call, "authority"), &hook, payload).await;
        match run {
            Err(error) if error.class_name() == "ConfigBackendUnavailable" => {
                failed(&hook, &error);
                Ok(Value::Null)
            }
            run => except(run).map(|run| {
                if let Err(error) = run {
                    failed(&hook, &error);
                }
                Value::Null
            }),
        }
    }),
    function!("gateway.session_prompt_hooks:_redacted", |call| {
        let any = Live::name(&call, "agent.redact:redact_approval_display");
        without_secrets(&any, call.get("value")?).await
    }),
];

/// The work of the thread: it runs the plugins, one call after the other.
async fn work(calls: &Live<'_>) -> Step<()> {
    loop {
        let next = calls.part_of("get", ()).await?;
        let place = next.part_of("__getitem__", [0]).await?;
        let args = (
            calls.other(RUN),
            next.item(1).await?,
            next.item(2).await?,
            next.item(3).await?,
        );
        place.call::<IgnoredAny>("run", args).await?;
    }
}

const TELL: &str = "gateway.session_prompt_hooks:_enqueue";
const RUN: &str = "gateway.session_prompt_hooks:_dispatch";
const OPENED: &str = "on_session_prompt";
const SETTLED: &str = "on_session_prompt_settled";
/// The requests that a person answers. The client answers all others by itself.
const PERSON: [&str; 6] = [
    "sudo",
    "secret",
    "clarify",
    "vault.unlock_prompt",
    "vault.code",
    "vault.save_login",
];

async fn tell(hook: &str, opened: &Live<'_>, more: (&str, Value)) -> Step<()> {
    let names = ["session_id", "kind", "prompt_id", "execution_generation"];
    let Tuple { items }: Tuple<Vec<Value>> = read(opened, &names).await?;
    let mut payload: Map<_, _> = names.map(str::to_owned).into_iter().zip(items).collect();
    payload.insert(more.0.to_owned(), more.1);
    let args = (hook, opened.child("authority").await?, payload);
    opened.function::<Value>(TELL, args).await.map(|_| ())
}

/// The clients see the question already.
pub(super) async fn opened(
    authority: &Live<'_>,
    chat: &Value,
    controls: &Live<'_>,
    id: &Value,
) -> Step<()> {
    let open = controls.part("pending").await?;
    let Some(held) = open.make("get", [id]).await? else {
        return Ok(());
    };
    let known = open.part("observed").await?;
    if known.call("__contains__", [id]).await? {
        return Ok(());
    }
    let question: Map<String, Value> = held.value(1).await?;
    let turn = question.get("execution_generation");
    let args = (authority, chat, &question["kind"], id, turn);
    let opened = authority.other("gateway.session_prompt_hooks:_Opened");
    let opened = opened.part_of("", args).await?;
    known.call::<Value>("__setitem__", (id, &opened)).await?;
    tell(OPENED, &opened, ("params", question.into())).await
}

struct Request {
    chat: Value,
    id: Value,
    method: Value,
    params: Value,
}

/// A client gets a request of a person again after it connects again. All other requests are not for a person.
async fn asked<'a>(
    events: &Live<'a>,
    request: Request,
    is_shown_again: bool,
) -> Step<Option<Live<'a>>> {
    let method = request.method.as_str().unwrap_or_default();
    if !is_shown_again || !PERSON.contains(&method) {
        return Ok(None);
    }
    let owner = owner(events, &request.chat).await?;
    let args = (owner, request.chat, request.method, request.id, Value::Null);
    let opened = events.other("gateway.session_prompt_hooks:_Opened");
    let opened = opened.part_of("", args).await?;
    tell(OPENED, &opened, ("params", request.params)).await?;
    Ok(Some(opened))
}

async fn settled(opened: Option<Live<'_>>, reason: Value) -> Step<()> {
    match opened {
        Some(opened) => tell(SETTLED, &opened, ("reason", reason)).await,
        None => Ok(()),
    }
}

/// The owner of the chat with these events. A program without a gateway has none.
async fn owner<'a>(events: &Live<'a>, chat: &Value) -> Step<Option<Live<'a>>> {
    let modules = events.other("sys:modules");
    let Some(gateway) = modules.make("get", ["gateway.run_api"]).await? else {
        return Ok(None);
    };
    let Some(runner) = gateway.child("_ACTIVE_RUNNER").await? else {
        return Ok(None);
    };
    let owners = events.other("gateway.session_authorities:all_authorities");
    let owners = owners.part_of("", [runner]).await?;
    let owners = events.other("builtins:list").part_of("", [owners]).await?;
    for index in 0..owners.length().await? {
        let owner = owners.part_of("__getitem__", [index]).await?;
        let is_own = "gateway.session_server_requests:owned_by";
        let is_own: Value = events.function(is_own, (&owner, chat, events)).await?;
        if is_true(&is_own) {
            return Ok(Some(owner));
        }
    }
    Ok(None)
}

/// Gives the call to the thread, and starts the thread when there is none.
async fn tell_later(any: &Live<'_>, args: Value) -> Step<()> {
    let of = |name: &str| any.other(&format!("gateway.session_prompt_hooks:{name}"));
    let mut items = vec![json!(any.part_of("", ()).await?)];
    items.extend(members(&args).into_iter().flatten().cloned());
    of("_calls").call::<Value>("put", [Tuple { items }]).await?;
    let start = async {
        let module = any.other("importlib:import_module");
        let module = module.part_of("", ["gateway.session_prompt_hooks"]).await?;
        if let Some(thread) = module.child("_worker").await?
            && thread.call::<bool>("is_alive", ()).await?
        {
            return Ok(());
        }
        let named = json!({
            "target": of("_drain"), "daemon": true, "name": "session-prompt-hooks",
        });
        let thread = any.other("threading:Thread");
        let thread = thread.part_of_named("", (), named).await?;
        module.set("_worker", &thread).await?;
        thread.call::<Value>("start", ()).await.map(|_| ())
    };
    of("_worker_lock").hold("", start).await
}

fn failed(hook: &str, error: &HermesError) {
    tracing::debug!("{hook} dispatch failed: {}", error.text());
}

/// Runs the plugins with the settings of the profile that owns the chat. Its secrets go out of the question too.
async fn run(
    invoke: &Live<'_>,
    owner: Option<Live<'_>>,
    hook: &str,
    mut payload: Map<String, Value>,
) -> Step<()> {
    let run = async {
        if let Some(params) = payload.get_mut("params") {
            let hide = "gateway.session_prompt_hooks:_redacted";
            *params = invoke.function(hide, [params.take()]).await?;
        }
        let told = invoke.call_named::<Value>("", [hook], payload.into()).await;
        told.map(|_| ())
    };
    match owner {
        Some(owner) => {
            let scope = invoke.other("gateway.session_authorities:owner_scope");
            scope.within("", [owner], run).await
        }
        None => run.await,
    }
}

async fn without_secrets(hide: &Live<'_>, value: Value) -> Step<Value> {
    if is_text(&value) {
        let clean = hide.call_named("", [value], json!({"force": true})).await;
        return except(clean).map(|clean| {
            clean.unwrap_or_else(|error: HermesError| {
                // The text itself must not go out.
                tracing::debug!("session prompt hook redaction failed: {}", error.text());
                "".into()
            })
        });
    }
    if let Some(items) = members(&value) {
        let mut clean = Vec::with_capacity(items.len());
        for item in items {
            clean.push(Box::pin(without_secrets(hide, item.clone())).await?);
        }
        return Ok(clean.into());
    }
    let Value::Object(fields) = value else {
        return Ok(value);
    };
    let mut clean = Map::new();
    for (name, value) in fields {
        let value = Box::pin(without_secrets(hide, value)).await?;
        clean.insert(name, value);
    }
    Ok(clean.into())
}
