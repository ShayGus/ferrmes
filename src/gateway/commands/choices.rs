//! The question of a plugin command to a person, such as "which account?". It looks the same as a question of the agent.

use serde_json::{Value, json};
use uuid::Uuid;

use super::{
    loose::is_local,
    step::{Step, refusal},
};
use crate::gateway::rules::{Rule, live::Live, values::is_true};

pub(super) const RULES: &[Rule] = &[
    function!("gateway.plugin_command_choice:chat_choices", |call| {
        let runner = Live::argument(&call, "runner");
        let asks = for_chat(&runner, call.get("session_key")?).await;
        asks.map(|asks| json!(asks))
    }),
    function!(ASK_CHAT, |call| {
        let runner = Live::argument(&call, "runner");
        let question = json!({
            "question": runner.given("question"), "choices": runner.given("labels"),
            "session_key": runner.given("session_key"),
        });
        ask_chat(&runner, question).await
    }),
    function!(TEXT, |call| {
        let app = Live::argument(&call, "adapter");
        let send = async {
            let text = "gateway.run_turn_runner_clarify_delivery:text_fallback_coro";
            let send: Value = app.given("send").field("").await?;
            let text = app.other(text).later_named("", [&app], send).await?;
            match text {
                Some(text) => start(&app, text).await.map(Some),
                None => Ok(None),
            }
        };
        send.await.map(|sent| json!(sent))
    }),
    function!("gateway.plugin_command_choice:viewer_choices", |call| {
        let live = Live::argument(&call, "live");
        let asks = async {
            let args = (live.other(ASK_CLIENTS), &live, live.given("session_id"));
            let owner = json!({"owner": live.given("owner")});
            let ask = live.other("functools:partial");
            let ask = ask.part_of_named("", args, owner).await?;
            live.made_by(BIND, [ask]).await
        };
        asks.await.map(|asks| json!(asks))
    }),
    function!(ASK_CLIENTS, |call| {
        let live = Live::argument(&call, "live");
        let (question, labels) = (call.get("question")?, call.get("labels")?);
        ask_clients(&live, question, labels, call.get("owner")?).await
    }),
];

const ASK_CHAT: &str = "gateway.plugin_command_choice:_ask_chat";
const ASK_CLIENTS: &str = "gateway.plugin_command_choice:_ask_viewers";
const TEXT: &str = "gateway.plugin_command_choice:_ask_chat.<locals>.fallback";
const BIND: &str = "hermes_cli.plugin_choices:bind_asker";

/// The questions of this command go to the chat of the command. A chat of this computer has its own way.
async fn for_chat<'a>(runner: &Live<'a>, key: Value) -> Step<Option<Live<'a>>> {
    let source = runner.given("source");
    let is_bound = "hermes_cli.plugin_choices:asker_bound";
    let is_bound = is_true(&runner.function(is_bound, ()).await?);
    if is_bound || is_local(&source.field("platform").await?) {
        return runner.made_by("contextlib:nullcontext", ()).await;
    }
    let events = runner.made_by("asyncio:get_running_loop", ()).await?;
    let args = (runner.other(ASK_CHAT), runner, source, key, events);
    let ask = runner.made_by("functools:partial", args).await?;
    runner.made_by(BIND, [ask]).await
}

/// Starts work of the main thread, from the thread of the command.
async fn start<'a>(any: &Live<'a>, work: Live<'a>) -> Step<Live<'a>> {
    let start = any.other("asyncio:run_coroutine_threadsafe");
    let started = start.later("", (work, any.given("loop"))).await?;
    started.ok_or_else(|| refusal("runtime_draining"))
}

/// Shows the question with buttons, and waits for the answer. A chat app without buttons shows a list with numbers.
async fn ask_chat(runner: &Live<'_>, mut send: Value) -> Step<Value> {
    let source = runner.given("source");
    let app = runner.make("_delivery_adapter_for", [&source]).await?;
    let Some(app) = app else {
        return Ok(Value::Null);
    };
    let mut id = Uuid::new_v4().simple().to_string();
    id.truncate(10);
    let place = runner
        .make("_thread_metadata_for_source", [&source])
        .await?;
    send["chat_id"] = source.field("chat_id").await?;
    send["clarify_id"] = id.clone().into();
    send["metadata"] = json!(place);
    let person = async |name: &str| -> Step<Value> {
        let value: Value = source.field(name).await?;
        Ok(if is_true(&value) { value } else { "".into() })
    };
    let person = (
        person("user_id").await?,
        person("user_name").await?,
        person("chat_type").await?,
    );
    // The person who wrote the command answers the question.
    let asker = "approval.context:prompt_authority";
    let asker = runner.made_by(asker, person).await?;
    let register = runner.other("approval.clarify_gateway:register");
    let args = (
        &id,
        &send["session_key"],
        &send["question"],
        &send["choices"],
    );
    let named = json!({"authority": asker});
    register.call_named::<Value>("", args, named).await?;
    let known = json!({"adapter": app, "send": send, "loop": runner.given("loop")});
    let fallback = runner.callback(TEXT, known, &[]).await?;
    let card = app.later_named("send_clarify", (), send.clone()).await?;
    let card = card.ok_or_else(|| refusal("runtime_draining"))?;
    let card = start(runner, card).await?;
    let wait = "gateway.run_turn_runner_clarify_delivery:_clarify_send_then_wait";
    let named = json!({
        "clarify_id": id, "session_key": send["session_key"],
        "clarify_mod": runner.other("approval:clarify_gateway"), "fallback": fallback,
    });
    let answer = runner.other(wait).part_of_named("", [card], named).await?;
    if is_true(&answer.value(1).await?) {
        return answer.value(0).await;
    }
    // Buttons that stay in the chat must not look as if they still worked.
    let kind = runner.other("builtins:type").part_of("", [&app]).await?;
    if let Some(retire) = kind.child("retire_clarify_card").await?
        && is_true(&runner.function("builtins:callable", [&retire]).await?)
    {
        let notice = "gateway.run_turn_runner:_clarify_expired_notice";
        let notice: Value = runner.function(notice, ()).await?;
        if let Some(retire) = retire.later("", (app, id, notice)).await? {
            start(runner, retire).await?;
        }
    }
    Ok(Value::Null)
}

/// Asks the clients that have the chat open. `owner` is the token of the command, and only the command gets the answer.
async fn ask_clients(live: &Live<'_>, question: Value, labels: Value, owner: Value) -> Step<Value> {
    let limit = "approval.clarify_gateway:get_clarify_timeout";
    let limit: Value = live.function(limit, ()).await?;
    let limit = limit.as_f64().filter(|limit| *limit > 0.0).map(|_| limit);
    let mut params = json!({"questions": [{
        "qid": "q0", "question": question, "choices": labels, "multi_select": false,
    }]});
    if is_true(&owner) {
        params["owner"] = owner;
    }
    let ask = live.other("gateway.session_server_requests:ask_viewer_result");
    let args = (
        live.child("event_stream").await?,
        live.given("session_id"),
        "clarify",
        params,
    );
    let named = json!({"timeout": limit, "qids": ["q0"]});
    let reply: Value = ask.call_named("", args, named).await?;
    let answer = reply.pointer("/answers/q0").cloned();
    Ok(answer.filter(Value::is_string).unwrap_or_default())
}
