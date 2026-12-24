//! `/refine` in a chat of this computer: another agent reads the saved messages and keeps what is good to know. The
//! agent of the chat can be gone, so the review has one of its own.

use serde_json::{Value, json};

use super::{
    super::{
        discard::storage,
        loose::text,
        step::{Step, except, is_a, new},
    },
    side::{Asked, Side, new_holder},
};
use crate::gateway::rules::{
    Rule,
    live::Live,
    values::{Tuple, is_true},
};

pub(super) const RULES: &[Rule] = &[
    function!(FIND, |call| {
        let runner = Live::argument(&call, "runner");
        let source = Live::optional(&call, "source");
        let find = async {
            let Some(source) = source else {
                return Ok(None);
            };
            let app = source.child("platform").await?;
            let local = runner.other("gateway.config:Platform.LOCAL");
            let is_local = match app {
                Some(app) => is_true(&runner.function("operator:eq", (app, local)).await?),
                None => false,
            };
            if !is_local {
                return Ok(None);
            }
            let find = "gateway.session_setting_commands:local_authority_live";
            runner.made_by(find, (&runner, source)).await
        };
        let items = (Value::Null, Value::Null);
        let none = json!(Tuple { items });
        find.await.map(|found| found.map_or(none, |it| json!(it)))
    }),
    function!("gateway.session_refine:refine_local_session", |call| {
        let runner = Live::argument(&call, "runner");
        let wish = Wish {
            source: Live::optional(&call, "source"),
            focus: call.get("focus")?,
            text: call.get("focus_text").unwrap_or_default(),
            media: call.get("media").unwrap_or_default(),
            on_start: Live::optional(&call, "on_start"),
        };
        refine(&runner, wish).await
    })
    .in_step(),
    function!(LOAD, |call| {
        let authority = Live::argument(&call, "authority");
        let chat = Live::argument(&call, "ref");
        load(&authority, &chat).await
    }),
    function!(PUBLISH, |call| {
        let authority = Live::argument(&call, "authority");
        let (id, said): (Value, Value) = (call.get("session_id")?, call.get("message")?);
        let publish = async {
            if let Some(live) = authority.make("sessions.get", [&id]).await? {
                let named = json!({"event_type": "review.summary"});
                let args = (id, json!({"text": text(&said)}));
                let publish = "event_stream.publish";
                live.call_named::<Value>(publish, args, named).await?;
            }
            Step::Ok(Value::Null)
        };
        publish.await
    }),
    function!(REVIEW, |call| {
        let review = Review {
            side: Side::given(&call)?,
            chat: Live::argument(&call, "ref"),
            run: Live::argument(&call, "run"),
            media: call.get("media")?,
        };
        let checked = Live::argument(&call, "checked");
        review.start(&checked, &Live::argument(&call, "loop")).await
    }),
];

const FIND: &str = "gateway.session_refine:_local_session";
const LOAD: &str = "gateway.session_refine:refine_local_session.<locals>.load";
const PUBLISH: &str = "gateway.session_refine:refine_local_session.<locals>.publish";
const REVIEW: &str = "gateway.session_refine:refine_local_session.<locals>.body";
const FINISH: &str = "agent.background_review:finish_background_review_run";

/// What the person asks for.
struct Wish<'a> {
    source: Option<Live<'a>>,
    /// The words after the command, for the answer.
    focus: Value,
    /// The same with the content of the files in it, for the agent.
    text: Value,
    media: Value,
    on_start: Option<Live<'a>>,
}

/// The place of the messages, and the messages as a model reads them.
async fn load(authority: &Live<'_>, chat: &Live<'_>) -> Step<Value> {
    let target = "gateway.session_local_recovery:transcript_target";
    let target: Value = authority.function(target, (authority, chat)).await?;
    let store = storage(authority).await?;
    let wish = "persistence.conversation.messages:ConversationRequest";
    let wish = new(wish, (), json!({"include_lineage": true}));
    let rows = store.make("messages.read_conversation", (&target, wish));
    let shape = new("operator:methodcaller", ["as_openai_message"], json!({}));
    let all = new("builtins:map", (shape, rows.await?), json!({}));
    let list = authority.other("builtins:list");
    let items = (target, list.part_of("", [all]).await?);
    Ok(json!(Tuple { items }))
}

async fn say(any: &Live<'_>, key: &str, named: Value) -> Step<Value> {
    let say = any.other("gateway.session_refine:t");
    say.call_named("", [key], named).await
}

/// The answer of the command. A chat that is not of this computer has none here.
async fn refine(runner: &Live<'_>, wish: Wish<'_>) -> Step<Value> {
    let find = runner.other(FIND);
    let found = find.part_of("", (runner, &wish.source)).await?;
    let (Some(authority), Some(live)) = (found.item(0).await?, found.item(1).await?) else {
        return Ok(Value::Null);
    };
    let Some(source) = &wish.source else {
        return Ok(Value::Null);
    };
    let policy = "gateway.session_policy:policy_for_source";
    let args = (runner, live.child("source").await?);
    let Some(policy) = runner.made_by(policy, args).await? else {
        return Ok(Value::Null);
    };
    let profile: Value = authority.field("profile_id").await?;
    let id: Value = source.field("chat_id").await?;
    let chat = runner.other("gateway.session_contract:SessionRef");
    let chat = chat.part_of("", (profile, &id)).await?;
    let known = json!({"authority": authority, "ref": chat});
    let load = runner.callback(LOAD, known, &[]).await?;
    let thread = runner.other("asyncio:to_thread");
    let loaded = thread.part_of("", [load]).await?;
    let lines = loaded.item(1).await?;
    let has_lines = match &lines {
        Some(lines) => lines.is_true().await?,
        None => false,
    };
    if !has_lines {
        return say(runner, "gateway.refine.nothing_yet", json!({})).await;
    }
    let guard = live.child("review").await?;
    // The review that runs takes this wish too.
    let begin = "agent.background_review:prepare_background_review_run";
    let run = runner.made_by(begin, [&guard]).await?;
    let tail = if is_true(&wish.focus) {
        let named = json!({"focus": wish.focus});
        say(runner, "gateway.refine.focus_suffix", named).await?
    } else {
        "".into()
    };
    let started = || json!({"focus_suffix": tail});
    let Some(run) = run else {
        return say(runner, "gateway.refine.started", started()).await;
    };
    let task = uuid::Uuid::new_v4().simple().to_string();
    let side = Asked {
        authority,
        live: Some(live),
        policy: Some(policy),
        task: format!("refine_{}", &task[..6]),
        text: String::new(),
    };
    let holder = new_holder(runner, Value::Null).await?;
    let checked = runner.other("concurrent.futures:Future");
    let checked = checked.part_of("", ()).await?;
    let events = runner.other("asyncio:get_running_loop");
    let mut known = side.known();
    let focus = if wish.text.is_null() {
        &wish.focus
    } else {
        &wish.text
    };
    let more = json!({
        "ref": chat, "run": run, "target": loaded.value::<Value>(0).await?, "history": lines, "holder": holder,
        "checked": checked, "loop": events.part_of("", ()).await?, "focus": focus, "media": wish.media,
        "session_id": id,
    });
    for (name, value) in more.as_object().into_iter().flatten() {
        known[name] = value.clone();
    }
    let body = runner.callback(REVIEW, known, &[]).await?;
    let failed =
        async |why: Value| say(runner, "gateway.refine.start_failed", json!({"error": why})).await;
    let named = json!({"holder": holder});
    match side.start(&chat, "review.summary", body, named).await {
        Err(error) if is_a(runner, &error, &["builtins:RuntimeError"]).await? => {
            // The computer has no thread for it.
            runner.function::<Value>(FINISH, (guard, run)).await?;
            return failed(json!(error)).await;
        }
        started => drop(started?),
    }
    if is_true(&wish.media) {
        // The files stay with the message until the agent can really see them.
        let wait = runner.other("asyncio:wrap_future");
        let why: Value = wait.call("", [checked]).await?;
        if !why.is_null() {
            return failed(why).await;
        }
    }
    if let Some(on_start) = wish.on_start {
        on_start.call::<Value>("", ()).await?;
    }
    say(runner, "gateway.refine.started", started()).await
}

/// The review in its own thread.
struct Review<'a> {
    side: Side<'a>,
    chat: Live<'a>,
    /// Its place in the chat. There is one review at a time.
    run: Live<'a>,
    media: Value,
}

impl Review<'_> {
    /// Does the review, and frees its place whatever happened.
    async fn start(&self, checked: &Live<'_>, events: &Live<'_>) -> Step<&'static str> {
        let ended = match self.run(checked).await {
            Err(error) if is_true(&self.media) && !is_true(&checked.call("done", ()).await?) => {
                // The answer of the command says why, and the chat gets no line.
                let why = Some(error.text()).filter(|why| !why.is_empty());
                let why = why.unwrap_or_else(|| error.class_name().to_owned());
                checked.call::<Value>("set_result", [why]).await.map(drop)
            }
            ended => ended,
        };
        self.end(events).await?;
        ended.map(|()| "")
    }

    async fn run(&self, checked: &Live<'_>) -> Step<()> {
        self.side.in_scope(self.read(checked)).await
    }

    async fn read(&self, checked: &Live<'_>) -> Step<()> {
        let any = &self.side.authority;
        // With the id of the chat, because the tokens count for the chat. The agent writes no line.
        let own = json!({"session_id": any.given("target"), "skip_memory": true});
        let agent = self.side.agent(own).await?;
        let hold = any.given("holder").call("__setitem__", (0, &agent)).await;
        let _: Value = hold?;
        // The programs and the browser belong to the agent of the chat, so they stay open.
        agent.set("_end_session_on_close", false).await?;
        let known = json!({"authority": any, "session_id": any.given("session_id")});
        let publish = any.callback(PUBLISH, known, &["message"]).await?;
        agent.set("background_review_callback", publish).await?;
        // It prints nothing: `"".format` takes all arguments and does no more.
        let quiet = new(
            "functools:partial",
            (any.other("builtins:str.format"), ""),
            json!({}),
        );
        agent.set("_print_fn", quiet).await?;
        let review = async {
            let mut media = None;
            if is_true(&self.media) {
                let prepare = "agent.background_review:prepare_review_media";
                media = any.made_by(prepare, (&agent, &self.media)).await?;
            }
            let none = [Value::Null];
            checked.call::<Value>("set_result", none).await?;
            let tools: Option<Value> = agent.known_field("valid_tool_names").await?;
            let has_skills = match tools {
                Some(_) => is_true(
                    &agent
                        .call("valid_tool_names.__contains__", ["skill_manage"])
                        .await?,
                ),
                None => false,
            };
            let copy = "agent.turn_finalizer:_clone_background_review_messages";
            let copy = new(copy, [any.given("history")], json!({}));
            let focus: Value = any.given("focus").field("").await?;
            let media = match media {
                Some(media) if media.is_true().await? => Some(media),
                _ => None,
            };
            let named = json!({
                "review_memory": true, "review_skills": has_skills, "focus": Some(focus).filter(is_true),
                "review_run": self.run, "explicit": true, "media": media,
            });
            let make = any.other("agent.background_review:spawn_background_review_thread");
            let started = make.part_of_named("", (&agent, copy), named).await?;
            if let Some(review) = started.item(0).await? {
                review.call::<Value>("", ()).await?;
            }
            Ok(())
        };
        let ended = review.await;
        // Only the connections of this agent.
        except(agent.call::<Value>("release_clients", ()).await)?.ok();
        ended
    }

    /// Frees the place of the review, and ends the chat if it waited only for this.
    async fn end(&self, events: &Live<'_>) -> Step<()> {
        let Side {
            authority, live, ..
        } = &self.side;
        let guard = live.child("review").await?;
        let done = authority.function::<Value>(FINISH, (guard, &self.run));
        done.await?;
        let retire = authority.other("gateway.session_retirement:retire_after_review");
        let args = (retire, authority, &self.chat, live);
        let later = events.call::<Value>("call_soon_threadsafe", args);
        match later.await {
            // The gateway ended before the review.
            Err(error) if is_a(authority, &error, &["builtins:RuntimeError"]).await? => Ok(()),
            later => later.map(drop),
        }
    }
}
