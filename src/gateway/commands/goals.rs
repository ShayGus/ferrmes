//! `/goal`, `/loop`, `/refine` and `/review`: the agent works on its own for a while.

use serde_json::{Map, Value, json};

use super::{
    command::{Place, text},
    loose::text as text_of,
    status::{UNREADABLE, unreadable},
    step::{Step, except, is_a},
};
use crate::gateway::{
    python::strip,
    rules::{
        Rule,
        live::Live,
        values::{Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    command!(
        "gateway.slash_commands_goals:GatewayGoalCommandsMixin._handle_goal_command",
        goal
    ),
    function!(DISPATCH, |call| {
        change_goal(&Live::argument(&call, "self")).await
    }),
    function!(MAY_ADD_GATE, |call| {
        refuse_gate(&Live::argument(&call, "self")).await
    }),
    function!(SHOW, |call| {
        let any = Live::name(&call, "agent.i18n:t");
        let key: String = call.get("key")?;
        // From the function of Hermes they come as one dictionary.
        let values = call.get("values");
        let values = values.unwrap_or_else(|| call.others(&["key", "default"]));
        text(&any, &key, values.into()).await
    }),
    function!(
        "gateway.slash_commands_goals:GatewayGoalCommandsMixin._enqueue_goal_turn",
        |call| {
            let turn = Turn {
                gateway: Live::argument(&call, "self"),
                event: Live::argument(&call, "event"),
                text: call.get("text")?,
                is_first: call.get("kickoff")?,
            };
            let label: String = call.get("label")?;
            turn.queue(&label).await.map(|()| Value::Null)
        }
    ),
    command!(
        "gateway.slash_commands_goals:GatewayGoalCommandsMixin._handle_refine_command",
        refine
    ),
    function!(FILES_ARE_USED, |call| {
        let any = Live::name(&call, "gateway.session_command_sink:active_sink");
        let used = files_are_used(&any, call.get("carried")?).await;
        used.map(|()| Value::Null)
    }),
    command!(
        "gateway.slash_commands_goals:GatewayGoalCommandsMixin._handle_review_command",
        review
    ),
    function!(START_REVIEW, |call| {
        start_review(&Live::argument(&call, "self")).await
    }),
    command!(
        "gateway.slash_commands_goals:GatewayGoalCommandsMixin._handle_loop_command",
        repeat
    ),
];

/// It reads the database and can ask a model, so it runs in another thread.
const DISPATCH: &str =
    "gateway.slash_commands_goals:GatewayGoalCommandsMixin._handle_goal_command.<locals>.dispatch";
const MAY_ADD_GATE: &str = "gateway.slash_commands_goals:GatewayGoalCommandsMixin._handle_goal_command.<locals>.authorize_gate";
const SHOW: &str = "gateway.slash_commands_goals:GatewayGoalCommandsMixin._handle_goal_command.<locals>.dispatch.<locals>.<lambda>";
const FILES_ARE_USED: &str = "gateway.slash_commands_goals:GatewayGoalCommandsMixin._handle_refine_command.<locals>.<lambda>";
const START_REVIEW: &str = "gateway.slash_commands_goals:GatewayGoalCommandsMixin._handle_review_command.<locals>._dispatch";

/// The text after the name of the command, as the person wrote it.
async fn raw_args(event: &Live<'_>) -> Step<String> {
    let args: Value = event.call("get_command_args", ()).await?;
    Ok(text_of(&args))
}

async fn goal(place: &Place<'_>) -> Step<Value> {
    let (gateway, event) = (&place.gateway, place.event());
    let source = event.child("source").await?;
    if let Some(source) = &source {
        let is_part = "hermes_cli.goal_command:is_subgoal_form";
        let is_part: Value = place.function(is_part, [raw_args(&event).await?]).await?;
        if is_true(&is_part) {
            let refusal: Value = place
                .ask("_check_slash_access", (source, "goal-add"))
                .await?;
            if is_true(&refusal) {
                return Ok(refusal);
            }
        }
    }
    let manager = "_get_goal_manager_for_event";
    let manager = gateway.part_of(manager, [&event]).await?;
    let Some(manager) = manager.item(0).await? else {
        let none = place.text("gateway.goal.unavailable", json!({}));
        return Ok(none.await?.into());
    };
    let known = json!({"self": gateway, "event": event, "mgr": manager});
    let work = gateway.callback(DISPATCH, known, &[]).await?;
    let run = "_run_in_executor_with_context";
    let result = gateway.part_of(run, [work]).await?;
    let ended: Value = result.field("clear_pending").await?;
    if is_true(&ended) {
        let forget = async {
            let (app, key) = app_and_key(gateway, &event).await?;
            if let Some(app) = app
                && is_true(&key)
            {
                let forget = "_clear_goal_pending_continuations";
                gateway.call::<Value>(forget, (key, app)).await?;
            }
            Ok(())
        };
        if let Err(error) = except(forget.await)? {
            tracing::debug!(
                "goal {}: pending continuation cleanup failed: {}",
                text_of(&ended),
                error.text()
            );
        }
    }
    let prompt: Value = result.field("prompt").await?;
    if is_true(&prompt) {
        let named = json!({
            "label": "command enqueue", "kickoff": result.field::<Value>("kickoff").await?,
            "state": manager.child("state").await?,
        });
        gateway
            .call_named::<Value>("_enqueue_goal_turn", (event, prompt), named)
            .await?;
    }
    result.field("output").await
}

/// Reads the command and changes the goal.
async fn change_goal(gateway: &Live<'_>) -> Step<Value> {
    let (event, manager) = (gateway.given("event"), gateway.given("mgr"));
    let id: Option<Value> = manager.known_field("session_id").await?;
    let last = "hermes_cli.goals:last_user_message_from_db";
    let last: Value = gateway.function(last, [id]).await?;
    let known = json!({"self": gateway, "event": event});
    let named = json!({
        "authorize_gate": gateway.callback(MAY_ADD_GATE, known, &[]).await?,
        "render": gateway.callback(SHOW, json!({}), &["key", "default"]).await?,
        "last_user_message": last,
    });
    let result = gateway
        .other("hermes_cli.goal_command:dispatch_goal_command")
        .make_named("", (manager, raw_args(&event).await?), named)
        .await?;
    Ok(json!(result))
}

/// A gate runs a command on the computer, so only an administrator can add one. The owner of this computer is one.
async fn refuse_gate(gateway: &Live<'_>) -> Step<Option<String>> {
    let source = gateway.given("event").child("source").await?;
    if let Some(source) = &source {
        let is_owner = "gateway.session_local:authorize_local_source";
        let is_owner: Value = gateway.function(is_owner, (gateway, source)).await?;
        if is_owner == true {
            return Ok(None);
        }
    }
    let is_admin: Value = gateway.call("_resume_caller_is_admin", [source]).await?;
    if is_true(&is_admin) {
        return Ok(None);
    }
    let refusal = text(gateway, "gateway.goal.gate_add_admin_only", json!({}));
    refusal.await.map(Some)
}

/// The bot that answers this message, and the key of its chat.
async fn app_and_key<'a>(gateway: &Live<'a>, event: &Live<'a>) -> Step<(Option<Live<'a>>, Value)> {
    let found = gateway.part_of("_adapter_and_key_for", [event]).await?;
    Ok((found.item(0).await?, found.value(1).await?))
}

/// The next message for the agent, that the goal makes.
struct Turn<'a> {
    gateway: Live<'a>,
    event: Live<'a>,
    text: Value,
    /// Whether the goal is new. Then the message takes the place of the one with the command.
    is_first: Value,
}

impl Turn<'_> {
    async fn queue(self, label: &str) -> Step<()> {
        let (gateway, event) = (&self.gateway, &self.event);
        let sink = "gateway.session_command_sink:active_sink";
        // A client of this computer gets the message back and sends it itself.
        if let Some(sink) = gateway.made_by(sink, ()).await? {
            sink.set("prompt", &self.text).await?;
            if !is_true(&self.is_first) {
                let token = "hermes_cli.goal_command:resume_token";
                let args = (gateway.given("state"), &self.text);
                let token: Value = gateway.function(token, args).await?;
                sink.set("goal_resume", token).await?;
                let args = raw_args(event).await?;
                let args = Some(strip(&args)).filter(|args| !args.is_empty());
                let shown = format!("/goal {}", args.unwrap_or("resume"));
                sink.set("display", shown).await?;
            }
            return Ok(());
        }
        if let Err(error) = except(self.send().await)? {
            tracing::debug!("goal {label} failed: {}", error.text());
        }
        Ok(())
    }

    async fn send(&self) -> Step<()> {
        let (gateway, event) = (&self.gateway, &self.event);
        let (app, key) = app_and_key(gateway, event).await?;
        let Some(app) = app else {
            return Ok(());
        };
        if !is_true(&self.text) || !is_true(&key) {
            return Ok(());
        }
        let mut turn = json!({
            "text": self.text, "source": event.child("source").await?,
            "message_type": gateway.other("gateway.platforms.event:MessageType.TEXT"),
            "inherit_channel_pin": !is_true(&self.is_first),
        });
        if is_true(&self.is_first) {
            for name in [
                "message_id",
                "edit_revision",
                "channel_prompt",
                "auto_skill",
            ] {
                turn[name] = json!(event.child(name).await?);
            }
            // The files of the message go with it.
            if is_true(&event.field("media_urls").await?) {
                turn["message_type"] = json!(event.child("message_type").await?);
                for name in [
                    "media_urls",
                    "media_types",
                    "media_text_inlined",
                    "media_filenames",
                ] {
                    let copy = gateway.made_by("builtins:list", [event.child(name).await?]);
                    turn[name] = json!(copy.await?);
                }
            }
        }
        let turn = gateway
            .other("gateway.platforms.event:MessageEvent")
            .make_named("", (), turn)
            .await?;
        gateway
            .call::<Value>("_enqueue_fifo", (key, turn, app))
            .await?;
        Ok(())
    }
}

/// The agent of the chat for `/refine` and `/review`.
#[derive(Default)]
struct Idle<'a> {
    key: Value,
    agent: Option<Live<'a>>,
    /// Why there is no agent that can be used now.
    problem: Option<String>,
    is_running: bool,
}

impl<'a> Idle<'a> {
    async fn of(place: &Place<'a>, command: &str) -> Step<Self> {
        let gateway = &place.gateway;
        let answer = async |key: String, values| place.text(&key, values).await.map(Some);
        let mut idle = Self::default();
        if place.event().child("source").await?.is_some() {
            idle.key = place.chat_key().await?;
        }
        if !is_true(&idle.key) {
            idle.key = Value::Null;
            let key = format!("gateway.{command}.unavailable");
            idle.problem = answer(key, json!({})).await?;
            return Ok(idle);
        }
        let running = "_running_agents.__contains__";
        idle.is_running = gateway.call(running, [&idle.key]).await?;
        if idle.is_running {
            let key = "gateway.shared.agent_running_retry_later".to_owned();
            idle.problem = answer(key, json!({"command": command})).await?;
            return Ok(idle);
        }
        idle.agent = gateway.make("_cached_agent_for", [&idle.key]).await?;
        if idle.agent.is_none() {
            let key = format!("gateway.{command}.nothing_yet");
            idle.problem = answer(key, json!({})).await?;
        }
        Ok(idle)
    }

    /// A copy of the messages that the agent has in memory.
    async fn messages(&self) -> Step<Option<Live<'a>>> {
        let Some(agent) = &self.agent else {
            return Ok(None);
        };
        let Some(messages) = agent.child("_session_messages").await? else {
            return Ok(None);
        };
        filled(agent.made_by("builtins:list", [messages]).await?).await
    }

    /// Whether the messages must come from the database: the agent is gone or has none.
    fn is_away(&self) -> bool {
        is_true(&self.key) && !self.is_running
    }
}

/// `None` in place of an empty list.
async fn filled(list: Option<Live<'_>>) -> Step<Option<Live<'_>>> {
    Ok(match list {
        Some(list) if list.length().await? > 0 => Some(list),
        _ => None,
    })
}

/// What the agent of a command reads.
struct Given {
    text: String,
    /// The files that go to the model as they are.
    files: Vec<Value>,
    /// Whether there is more than the text of the person.
    has_more: bool,
}

/// Which files a model gets as they are. All others are only named in the text, with their path.
#[derive(Clone, Copy, PartialEq)]
enum Direct {
    Images,
    /// The agent of `/refine` has no tools to look at a file.
    AllMedia,
}

impl Given {
    /// Reads the text and the files of the message. It gives the refusal when a reference in the text cannot be used.
    async fn of(
        place: &Place<'_>,
        key: &Value,
        args: &str,
        direct: Direct,
    ) -> Step<Result<Self, Value>> {
        let (gateway, event) = (&place.gateway, place.event());
        let list = async |name: &str| match event.child(name).await? {
            Some(list) => gateway.function("builtins:list", [list]).await,
            None => Ok(Vec::<Value>::new()),
        };
        let (urls, types) = (list("media_urls").await?, list("media_types").await?);
        let types = types.iter().map(|kind| text_of(kind).to_lowercase());
        let all: Vec<_> = urls.into_iter().zip(types).collect();
        let is_direct = |kind: &str| match direct {
            Direct::Images => kind.starts_with("image/"),
            Direct::AllMedia => {
                let group = kind.split('/').next().unwrap_or_default();
                ["image", "audio", "video"].contains(&group)
            }
        };
        let (mut files, mut direct_urls) = (Vec::new(), Vec::new());
        for (url, kind) in all.iter().filter(|(_, kind)| is_direct(kind)) {
            direct_urls.push(url);
            files.push(match direct {
                Direct::Images => url.clone(),
                Direct::AllMedia => json!(Tuple { items: (url, kind) }),
            });
        }
        let named = all.iter().filter(|(url, _)| !direct_urls.contains(&url));
        let (urls, types): (Vec<_>, Vec<_>) = named.map(|(url, kind)| (url, kind)).unzip();
        let mut text = args.to_owned();
        if args.contains('@') && place.from.app() == "local" {
            let read = "gateway.session_context_refs:inbound_references";
            let args = (gateway, &place.source, key, args);
            let found = gateway.other(read).part_of("", args).await?;
            let refusal: Value = found.value(1).await?;
            if !refusal.is_null() {
                return Ok(Err(refusal));
            }
            text = found.value(0).await?;
        }
        if !urls.is_empty() {
            let name = "gateway.session_busy_controls:steer_media_text";
            text = gateway.function(name, (text, urls, types)).await?;
        }
        let has_more = !all.is_empty() || text != args;
        Ok(Ok(Self {
            text,
            files,
            has_more,
        }))
    }
}

/// Tells a client of this computer that the agent of the command took the files.
async fn files_are_used(any: &Live<'_>, has_more: bool) -> Step<()> {
    if has_more {
        let sink = "gateway.session_command_sink:active_sink";
        if let Some(sink) = any.made_by(sink, ()).await? {
            sink.set("attachments_used", true).await?;
        }
    }
    Ok(())
}

/// An agent reads the chat in the background and keeps what is of use later. The chat itself stays as it is.
async fn refine(place: &Place<'_>) -> Step<Value> {
    let gateway = &place.gateway;
    let args = raw_args(&place.event()).await?;
    let args = strip(&args);
    let mut idle = Idle::of(place, "refine").await?;
    let mut messages = idle.messages().await?;
    let given = match Given::of(place, &idle.key, args, Direct::AllMedia).await? {
        Ok(given) => given,
        Err(refusal) => return Ok(refusal),
    };
    let mut id = Value::Null;
    if messages.is_none() && idle.is_away() {
        // The messages of a client of this computer are only in the database.
        let known = json!({"carried": given.has_more});
        let named = json!({
            "focus_text": given.text, "media": given.files,
            "on_start": gateway.callback(FILES_ARE_USED, known, &[]).await?,
        });
        let answer: Value = gateway
            .other("gateway.session_refine:refine_local_session")
            .call_named("", (gateway, &place.source, args), named)
            .await?;
        if !answer.is_null() {
            return Ok(answer);
        }
        // The gateway drops an agent after a while. The chat is still there.
        let read = "gateway.session_cold_review:stored_transcript";
        let found = gateway.other(read).part_of("", (gateway, &idle.key)).await;
        let found = match found {
            Err(error) if is_a(gateway, &error, &[UNREADABLE]).await? => {
                return Ok(unreadable(gateway).await?.into());
            }
            found => found?,
        };
        id = found.value(0).await?;
        messages = filled(found.item(1).await?).await?;
        if messages.is_some() {
            idle.problem = None;
        }
    }
    if let Some(problem) = idle.problem {
        return Ok(problem.into());
    }
    let Some(messages) = messages else {
        let empty = place.text("gateway.refine.empty", json!({}));
        return Ok(empty.await?.into());
    };
    let start = async {
        let Some(agent) = &idle.agent else {
            let start = "gateway.session_cold_review:start_cold_refine";
            let start = gateway.other(start);
            let args = (gateway, &place.source, &idle.key, id, &messages, given.text);
            let named = json!({"media": given.files});
            start.call_named::<Value>("", args, named).await?;
            let is_on = "tools.context:host_feature_enabled";
            let is_used =
                given.has_more && is_true(&gateway.function(is_on, ["background_review"]).await?);
            return files_are_used(gateway, is_used).await;
        };
        let is_new = start_refine(agent, &messages, given.text, given.files).await?;
        files_are_used(gateway, given.has_more && is_new).await
    };
    if let Err(error) = except(start.await)? {
        let values = json!({"error": error});
        let failed = place.text("gateway.refine.start_failed", values);
        return Ok(failed.await?.into());
    }
    let mut focus = String::new();
    if !args.is_empty() {
        let values = json!({"focus": args});
        focus = place.text("gateway.refine.focus_suffix", values).await?;
    }
    let values = json!({"focus_suffix": focus});
    let started = place.text("gateway.refine.started", values);
    Ok(started.await?.into())
}

/// Starts the work with the agent of the chat. It gives `false` when the same work already runs. Then nobody reads the
/// new text.
async fn start_refine(
    agent: &Live<'_>,
    messages: &Live<'_>,
    focus: String,
    files: Vec<Value>,
) -> Step<bool> {
    let tools = agent.child("valid_tool_names").await?;
    let has_skills = match tools {
        Some(tools) => {
            agent
                .function("operator:contains", (tools, "skill_manage"))
                .await?
        }
        None => false,
    };
    let mut named = json!({
        "messages_snapshot": messages, "review_memory": true, "review_skills": has_skills,
        "focus": Some(focus).filter(|focus| !focus.is_empty()), "explicit": true,
    });
    if !files.is_empty() {
        let read = "agent.background_review:prepare_review_media";
        let read = (agent.other(read), agent, files);
        let files = agent.made_by("asyncio:to_thread", read).await?;
        if let Some(files) = files
            && files.is_true().await?
        {
            named["media"] = json!(files);
        }
    }
    let before = agent.child("_background_review_run").await?;
    agent
        .call_named::<Value>("_spawn_background_review", (), named)
        .await?;
    let after = agent.child("_background_review_run").await?;
    Ok(match (before, after) {
        (Some(before), Some(after)) => !before.same(&after).await?,
        (None, None) => false,
        _ => true,
    })
}

/// Another agent reads the work and says what is wrong with it.
async fn review(place: &Place<'_>) -> Step<Value> {
    let gateway = &place.gateway;
    let args = raw_args(&place.event()).await?;
    let args = strip(&args);
    let mut idle = Idle::of(place, "review").await?;
    let mut messages = idle.messages().await?;
    let mut id = Value::Null;
    if idle.agent.is_none() && idle.is_away() {
        // The gateway drops an agent after a while. The chat is still there.
        let read = "gateway.session_cold_review:cold_review_history";
        let found = gateway.other(read);
        let found = match found.part_of("", (gateway, &place.source)).await {
            Err(error) if is_a(gateway, &error, &[UNREADABLE]).await? => {
                return Ok(unreadable(gateway).await?.into());
            }
            found => found?,
        };
        id = found.value(0).await?;
        messages = found.item(1).await?;
        idle.problem = None;
    }
    if let Some(problem) = idle.problem {
        return Ok(problem.into());
    }
    let given = match Given::of(place, &idle.key, args, Direct::Images).await? {
        Ok(given) => given,
        Err(refusal) => return Ok(refusal),
    };
    let messages = match messages {
        Some(messages) => json!(messages),
        None => json!([]),
    };
    let known = json!({
        "self": gateway, "event": place.event(), "quick_key": idle.key, "agent": idle.agent,
        "cold_session_id": id, "snapshot": messages, "instructions": given.text,
        "images": given.files,
    });
    let start = async {
        let start = gateway.callback(START_REVIEW, known, &[]).await?;
        let run = "_run_in_executor_with_context";
        gateway.call::<Value>(run, [start]).await
    };
    let result = match except(start.await)? {
        Ok(result) => result,
        Err(error) if is_a(gateway, &error, &["builtins:ValueError"]).await? => {
            return Ok(error.text().into());
        }
        Err(error) => {
            let values = json!({"error": error});
            let failed = place.text("gateway.review.start_failed", values);
            return Ok(failed.await?.into());
        }
    };
    files_are_used(gateway, given.has_more).await?;
    let show = "agent.review_engine:format_dispatch_note";
    place.function(show, (result, args)).await
}

/// Starts the agent of `/review`. The key of the chat must be set in this thread, or the result has no way back.
async fn start_review(gateway: &Live<'_>) -> Step<Value> {
    let key = gateway.given("quick_key");
    let set = "approval.context:set_current_session_key";
    let token = gateway.made_by(set, [&key]).await?;
    let start = async |agent: &Live<'_>| {
        let args = (
            agent,
            gateway.given("snapshot"),
            gateway.given("instructions"),
        );
        let named = json!({"images": gateway.given("images")});
        gateway
            .other("agent.review_engine:start_review")
            .call_named::<Value>("", args, named)
            .await
    };
    let work = async {
        let id: Value = gateway.given("cold_session_id").field("").await?;
        if id.is_null() {
            return start(&gateway.given("agent")).await;
        }
        let source = gateway.given("event").child("source").await?;
        let make = gateway.other("gateway.session_cold_review:cold_review_parent");
        let args = (gateway, source, &key, id);
        let scope = make.open("", args, json!({})).await?;
        let done = start(&scope.object()?).await;
        scope.leave(done).await
    };
    let done = work.await;
    let reset = "approval.context:reset_current_session_key";
    gateway.function::<Value>(reset, [token]).await?;
    done
}

/// `/loop`: the agent wakes up again and again.
async fn repeat(place: &Place<'_>) -> Step<Value> {
    let gateway = &place.gateway;
    let answer = async |key: &str| place.text(key, json!({})).await.map(Value::from);
    let find = "importlib:import_module";
    if let Err(error) = except(gateway.made_by(find, ["hermes_cli.loops"]).await)? {
        tracing::debug!("loops module unavailable: {}", error.text());
        return answer("gateway.loop.unavailable").await;
    }
    // Without this, the first `/loop` could be lost, and the answer would still say that it is set.
    place
        .ask::<Value>("_warm_goals_session_db", ["loop manager"])
        .await?;
    let id = match except(place.chat().await)? {
        Ok(chat) => chat.id,
        Err(_) => Value::Null,
    };
    if !is_true(&id) {
        return answer("gateway.loop.no_session").await;
    }
    let of_chat = json!({"session_id": id});
    let manager = gateway.other("hermes_cli.loops:LoopManager");
    let manager = manager.part_of_named("", (), of_chat.clone()).await?;
    let beat = gateway.other("hermes_cli.heartbeat:HeartbeatManager");
    let beat = beat.make_named("", (), of_chat).await?;
    let source = place.event().child("source").await?;
    let route = match &source {
        Some(source) => except(route(source).await)?.unwrap_or_default(),
        None => Map::new(),
    };
    let args = place.args().await?;
    let result: Value = gateway
        .other("hermes_cli.loops:dispatch_loop_command")
        .call_named(
            "",
            (&manager, args),
            json!({"route": route, "heartbeat": beat}),
        )
        .await?;
    let key = match &source {
        Some(_) => place.chat_key().await?,
        None => Value::Null,
    };
    if is_true(&key) {
        match result["heartbeat"].as_str() {
            Some("resume") => {
                let watch = "_register_heartbeat_watch";
                place.ask::<Value>(watch, (key, &source, id)).await?;
            }
            Some("stop" | "clear" | "cancel" | "off") => {
                let forget = "_unregister_heartbeat_watch";
                place.ask::<Value>(forget, [key]).await?;
            }
            _ => {}
        }
    }
    let mut output = text_of(&result["output"]);
    if is_true(&result["created"]) {
        let waits = async {
            let id: Value = manager.field("session_id").await?;
            let waits = "hermes_cli.loops:goal_blocks_loop_tick";
            place.function::<Value>(waits, [id]).await
        };
        if except(waits.await)?.is_ok_and(|waits| is_true(&waits)) {
            let note = place.text("gateway.loop.goal_defers_note", json!({}));
            output += &note.await?;
        }
    }
    Ok(output.into())
}

/// Where the message came from. So the agent can still answer there after the gateway starts again.
async fn route(source: &Live<'_>) -> Step<Map<String, Value>> {
    let mut route = Map::new();
    let app: Option<Value> = source.known_field("platform").await?;
    let app = app.unwrap_or_default();
    route.insert("platform".to_owned(), app.get("v").unwrap_or(&app).clone());
    for name in [
        "chat_id",
        "chat_type",
        "thread_id",
        "user_id",
        "user_name",
        "profile",
    ] {
        let value: Option<Value> = source.known_field(name).await?;
        let value = value.as_ref().map_or_else(String::new, text_of);
        route.insert(name.to_owned(), value.into());
    }
    route.retain(|_, value| is_true(value));
    Ok(route)
}
