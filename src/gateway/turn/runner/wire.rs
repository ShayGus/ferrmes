//! What the agent tells the chat during a turn: its notices, its steps and its remarks.

use serde_json::{Value, json};

use super::super::tools::{attributes, or_nothing, set_all, some, tell};
use crate::gateway::{
    access::{
        ask::{Done, except, must},
        dictionary::Dictionary,
    },
    rules::{
        Call, HermesError, Rule,
        live::Live,
        values::{Object, Tuple, is_true, is_word},
    },
};

const NOTICE: &str = "gateway.run_turn_runner:TurnRunner._notice_callback_sync.<locals>.present";
const RELEASE: &str =
    "gateway.run_turn_runner:TurnRunner._make_bg_review_callbacks.<locals>.release";
const SEND: &str = "gateway.run_turn_runner:TurnRunner._make_bg_review_callbacks.<locals>.send";
const REVIEW: &[&str] = &["self", "context", "gate", "lock", "waiting"];

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    turn!(
        "gateway.run_turn_runner:TurnRunner.__init__",
        |call| async {
            let [run, runner, context] =
                ["self", "runner", "ctx"].map(|name| Live::argument(call, name));
            run.set("_runner", &runner).await?;
            run.set("_ctx", &context).await?;
            match owner(&runner, &context).await? {
                Some(owner) => run.set("_approval_owner", owner).await,
                None => Ok(()),
            }
        }
    )
    .keeps(&["runner", "ctx"]),
    turn!(
        "gateway.run_turn_runner:TurnRunner._publish_execution",
        |call, event_type: Value| async {
            let Some(owner) = Owner::of(&Live::argument(call, "self")).await? else {
                return Ok(Value::from(false));
            };
            let content = Object::argument("payload");
            let args = (&owner.session, &owner.generation, event_type, content);
            owner.authority.call("publish_execution", args).await
        }
    )
    .keeps(&["payload"]),
    turn!(
        "gateway.run_turn_runner:TurnRunner._publish_api_tool",
        |call, event_type: Value, call_id: Value, tool_name: Value| async {
            let Some(owner) = Owner::of(&Live::argument(call, "self")).await? else {
                return Ok(());
            };
            let name = some(&tool_name).map_or_else(|| "tool".to_owned(), or_nothing);
            let args = (
                &owner.authority,
                &owner.session,
                &owner.generation,
                event_type,
                or_nothing(&call_id),
                name,
                Object::argument("args"),
                Object::argument("result"),
            );
            let publish = "gateway.session_api_turn:publish_api_tool_event";
            owner.authority.function(publish, args).await
        }
    )
    .keeps(&["args", "result"]),
    turn!(
        "gateway.run_turn_runner:TurnRunner._notice_callback_sync",
        |call| async { notice(call).await }
    )
    .keeps(&["notice"]),
    inner!(NOTICE, |call, key: String| async {
        let [run, notice] = ["self", "notice"].map(|name| Live::argument(call, name));
        let Ok(line) = except(line_of(&notice, &key).await)? else {
            tracing::debug!("render_notice_line failed");
            return Ok(());
        };
        if !is_true(&line) {
            return Ok(());
        }
        let runner = run.given("self._runner");
        let source = Object::argument("self._ctx.source");
        let work = runner
            .later("_deliver_platform_notice", (source, line))
            .await?;
        let failed = "notice_callback delivery scheduling error";
        run.make("_schedule", (work, failed)).await.map(drop)
    })
    .keeps(&["notice"]),
    turn!(
        "gateway.run_turn_runner:TurnRunner._make_bg_review_callbacks",
        |call| async {
            let run = Live::argument(call, "self");
            let known = json!({
                "self": run,
                "context": run.given("self._ctx"),
                "gate": run.made_by("gateway.run_turn_runner:threading.Event", ()).await?,
                "lock": run.made_by("gateway.run_turn_runner:threading.Lock", ()).await?,
                "waiting": run.made_by("builtins:list", ()).await?,
            });
            let send = run.callback(SEND, known.clone(), &["message"]).await?;
            let release = run.callback(RELEASE, known, &[]).await?;
            Ok(Tuple {
                items: (send, release),
            })
        }
    ),
    inner!(RELEASE, |call| async { Review::of(call).release().await }).keeps(REVIEW),
    inner!(SEND, |call, message: Value| async {
        Review::of(call).send(&message).await
    })
    .keeps(REVIEW),
    turn!(
        "gateway.run_turn_runner:TurnRunner._merge_turn_request_overrides",
        |call, turn_route: Dictionary| async {
            const OLD: &str = "_gateway_turn_request_overrides";
            let agent = Live::argument(call, "agent");
            let [all, old] = attributes(&agent, ["request_overrides", OLD]).await?;
            let mut all = Dictionary::or_empty(Some(&all));
            // The values of the last turn end with that turn.
            for (key, value) in Dictionary::or_empty(Some(&old)).0 {
                if all.get(&key) == Some(&value) {
                    all.remove(&key);
                }
            }
            let new = Dictionary::or_empty(turn_route.some("request_overrides"));
            all.update(new.clone());
            set_all(
                &agent,
                &[("request_overrides", all.into()), (OLD, new.into())],
            )
            .await
        }
    ),
    turn!(
        "gateway.run_turn_runner:TurnRunner._wire_turn_agent_callbacks",
        |call, want_interim_messages: Value| async {
            let run = Live::argument(call, "self");
            let agent = Live::argument(call, "agent");
            let context = run.given("self._ctx");
            let wires = Wires {
                is_owned: run.child("_approval_owner").await?.is_some(),
                runner: run.given("self._runner"),
                run,
                agent,
                context,
                has_remarks: is_true(&want_interim_messages),
            };
            Box::pin(wires.connect()).await
        }
    )
    .keeps(&[
        "agent",
        "turn_route",
        "reasoning_config",
        "stream_delta_cb",
        "interim_assistant_cb",
    ]),
];

/// The chat that this turn answers, if this gateway has it open.
pub(super) struct Owner<'a> {
    pub(super) authority: Live<'a>,
    pub(super) session: Value,
    pub(super) generation: Value,
}

impl<'a> Owner<'a> {
    pub(super) async fn of(run: &Live<'a>) -> Done<Option<Self>> {
        let Some(owner) = run.child("_approval_owner").await? else {
            return Ok(None);
        };
        Ok(Some(Self {
            authority: must(owner.item(0).await?)?,
            session: owner.value(1).await?,
            generation: owner.value(2).await?,
        }))
    }
}

/// Finds the chat of a new turn. A chat that is open without its row in the database ends the turn.
async fn owner(runner: &Live<'_>, context: &Live<'_>) -> Done<Option<Value>> {
    let active = "gateway.session_authorities:active_authority";
    let Some(authority) = runner.made_by(active, [runner]).await? else {
        return Ok(None);
    };
    let platform: Option<Value> = context.known_field("source.platform").await?;
    let id: Value = if platform.is_some_and(|platform| is_word(&platform, "local")) {
        context.field("source.chat_id").await?
    } else {
        let session: Value = context.field("session_id").await?;
        authority.call("logical_owner", [session]).await?
    };
    if !authority.says("sessions.__contains__", [&id]).await? {
        return Ok(None);
    }
    let find = "gateway.session_persistence:authority_persistence";
    let Some(store) = runner.made_by(find, [&authority]).await? else {
        let profile: Value = authority.field("profile_id").await?;
        let text = format!("no storage handle for {}", or_nothing(&profile));
        let class = "persistence.core.errors:StoreUnavailable";
        return Err(HermesError::new(class, text));
    };
    let row = must(store.make("sessions.get", [&id]).await?)?;
    let generation: Value = row.field("runtime_generation").await?;
    Ok(Some(json!(Tuple {
        items: (authority, id, generation),
    })))
}

/// A message of the agent about the account, for example that its budget is almost empty.
async fn notice(call: &Call) -> Done<()> {
    let [run, notice] = ["self", "notice"].map(|name| Live::argument(call, name));
    let source = Object::argument("self._ctx.source");
    let may_notify = "gateway.bot_peer_notices:automatic_notices_allowed";
    if run.is_on("_ctx.mute_notification_reply").await?
        || !run.says("_status_live", ()).await?
        || !run.other(may_notify).says("", [&source]).await?
    {
        return Ok(());
    }
    let [key] = attributes(&notice, ["key"]).await?;
    let key = or_nothing(&key);
    // The answer of the turn says the same, and it has the button for it.
    if key == "credits.window_limit" || key.starts_with("credits.window.") {
        return Ok(());
    }
    let is_diagnostic = "gateway.warning_notifications:is_diagnostic_notice";
    let is_diagnostic: Value = run.function(is_diagnostic, [&notice]).await?;
    let known = json!({"self": run, "notice": notice, "key": key});
    let present = run.callback(NOTICE, known, &[]).await?;
    let named = json!({
        "platform": Object::argument("self._ctx.source.platform"),
        "user_config": Object::argument("self._ctx.user_config"),
        "diagnostic": is_diagnostic,
    });
    let render = run.other("gateway.warning_notifications:render_notification");
    render.make_named("", [present], named).await.map(drop)
}

async fn line_of(notice: &Live<'_>, key: &str) -> Done<Value> {
    let render = "gateway.run:render_notice_line";
    let line: Value = notice.function(render, [notice]).await?;
    if key.starts_with("credits.") {
        let wording = "agent.plan_limits:portal_wording";
        return notice.function(wording, [line]).await;
    }
    Ok(line)
}

/// The messages of the agent that looks at a turn after its end, such as "Memory updated". They come after the answer.
struct Review<'a> {
    run: Live<'a>,
    context: Live<'a>,
    /// It is open when the chat has the answer.
    gate: Live<'a>,
    waiting: Live<'a>,
}

impl<'a> Review<'a> {
    fn of(call: &'a Call) -> Self {
        let [run, context, gate, waiting] =
            ["self", "context", "gate", "waiting"].map(|name| Live::argument(call, name));
        Self {
            run,
            context,
            gate,
            waiting,
        }
    }

    /// The chat of an app on this computer.
    async fn local(&self) -> Done<Option<Owner<'a>>> {
        let platform: Option<Value> = self.context.known_field("source.platform").await?;
        if !platform.is_some_and(|platform| is_word(&platform, "local")) {
            return Ok(None);
        }
        Owner::of(&self.run).await
    }

    async fn deliver(&self, message: &Value) -> Done<()> {
        let run = &self.run;
        if let Some(owner) = self.local().await? {
            // The turn has ended, so this message has its own way to the app.
            let live = owner.authority.make("sessions.get", [&owner.session]);
            if let Some(live) = live.await? {
                let text: String = run.function("builtins:str", [message]).await?;
                let args = (&owner.session, json!({"text": text}));
                let named = json!({"event_type": "review.summary"});
                let publish = "event_stream.publish";
                live.make_named(publish, args, named).await?;
            }
            return Ok(());
        }
        if !run.says("_status_live", ()).await? {
            return Ok(());
        }
        let place = Object::argument("context._status_thread_metadata");
        let named = json!({"platform": Object::argument("context.source.platform")});
        let mark = run.other("gateway.run:_non_conversational_metadata");
        let place = mark.make_named("", [place], named).await?;
        let place = run
            .made_by("gateway.run:_interim_metadata", [place])
            .await?;
        let failed = "background_review_callback scheduling error";
        tell(run, "_send_status_text", (message, place, failed)).await
    }

    /// The chat has the answer, so all messages that wait go out.
    async fn release(&self) -> Done<()> {
        self.gate.make("set", ()).await?;
        let lock = self.run.given("lock");
        let take = async {
            let all: Vec<Value> = self.run.function("builtins:list", [&self.waiting]).await?;
            tell(&self.waiting, "clear", ()).await?;
            Ok(all)
        };
        for message in lock.hold("", take).await? {
            self.deliver(&message).await?;
        }
        Ok(())
    }

    async fn send(&self, message: &Value) -> Done<()> {
        if let Some(owner) = self.local().await? {
            self.wait_for_answer(&owner).await?;
            return self.deliver(message).await;
        }
        if !self.run.says("_status_live", ()).await? {
            return Ok(());
        }
        if !self.gate.says("is_set", ()).await? {
            let lock = self.run.given("lock");
            let wait = async {
                let is_open = self.gate.says("is_set", ()).await?;
                if !is_open {
                    tell(&self.waiting, "append", [message]).await?;
                }
                Ok(!is_open)
            };
            if lock.hold("", wait).await? {
                return Ok(());
            }
        }
        self.deliver(message).await
    }

    /// The app gets the end of the turn first. The work runs in its own thread, so it can wait here.
    async fn wait_for_answer(&self, owner: &Owner<'_>) -> Done<()> {
        let live = owner.authority.make("sessions.get", [&owner.session]);
        let Some(live) = live.await? else {
            return Ok(());
        };
        let clock = "gateway.run_turn_runner:time.monotonic";
        let start: f64 = self.run.function(clock, ()).await?;
        while self.run.function::<f64>(clock, ()).await? < start + 120.0 {
            let turn = "event_stream.execution.get";
            let turn: Value = live.call(turn, ["execution_generation"]).await?;
            if turn != owner.generation {
                break;
            }
            let rest = "gateway.run_turn_runner:time.sleep";
            self.run.function::<()>(rest, [0.05]).await?;
        }
        Ok(())
    }
}

/// The functions that the agent calls during this turn.
struct Wires<'a> {
    run: Live<'a>,
    runner: Live<'a>,
    agent: Live<'a>,
    context: Live<'a>,
    is_owned: bool,
    has_remarks: bool,
}

/// A field of the turn, for a list of changes.
fn of_turn(field: &str) -> Value {
    json!(Object::argument(&format!("self._ctx.{field}")))
}

impl Wires<'_> {
    async fn connect(&self) -> Done<()> {
        let (run, runner, agent) = (&self.run, &self.runner, &self.agent);
        let context = &self.context;
        let [is_muted, slack_cards] = attributes(
            context,
            ["mute_notification_reply", "_native_slack_task_cards"],
        )
        .await?;
        let is_muted = is_true(&is_muted);
        set_all(agent, &self.steps(is_true(&slack_cards), is_muted).await?).await?;
        self.local_view().await?;
        let route = Object::argument("turn_route");
        let tier = run
            .given("turn_route")
            .make("get", ["service_tier"])
            .await?;
        let source = Object::argument("self._ctx.source");
        let mut changes = vec![
            (
                "reasoning_config",
                json!(Object::argument("reasoning_config")),
            ),
            ("service_tier", json!(tier)),
        ];
        for (field, method) in [
            ("daybreak", "_load_daybreak"),
            ("daybreak_surface", "_daybreak_surface"),
        ] {
            let is_on = match runner.method(method).await? {
                Some(read) => read.call::<Value>("", [&source]).await? == true,
                None => false,
            };
            changes.push((field, is_on.into()));
        }
        set_all(agent, &changes).await?;
        tell(run, "_merge_turn_request_overrides", (agent, route)).await?;
        self.voice().await?;
        let review = run.part_of("_make_bg_review_callbacks", ()).await?;
        agent
            .set("background_review_callback", review.item(0).await?)
            .await?;
        self.after_delivery(review.item(1).await?).await?;
        let sink = "gateway.run_turn_runner_clarify_delivery:clarify_context_sink";
        let sink = if self.has_remarks {
            None
        } else {
            run.made_by(sink, [run]).await?
        };
        let mut changes = vec![
            ("memory_notifications", self.memory_notices().await?.into()),
            (
                "clarify_callback",
                json!(Object::argument("self._clarify_callback_sync")),
            ),
            (
                "clarify_context_callback",
                json!(sink.filter(|_| !is_muted)),
            ),
            ("thinking_progress", of_turn("_thinking_enabled")),
        ];
        if is_muted {
            changes.pop();
            changes.push(("thinking_progress", false.into()));
        }
        set_all(agent, &changes).await?;
        context.put("agent_holder", 0, agent).await?;
        if let Some(owner) = Owner::of(run).await? {
            let args = (&owner.session, &owner.generation, agent);
            tell(&owner.authority, "adopt_agent", args).await?;
        }
        tell(run, "_attach_session_title_callback", (agent, context)).await?;
        // `/stop` ends the programs that this turn started, and no older ones.
        let changes = [
            ("_gateway_turn_process_task_id", of_turn("process_task_id")),
            (
                "_gateway_turn_process_baseline",
                of_turn("process_baseline"),
            ),
        ];
        set_all(agent, &changes).await?;
        let tools = agent.child("tools").await?;
        context.put("tools_holder", 0, tools).await
    }

    /// The functions that show each step. A turn that nobody sees has none of them.
    async fn steps(&self, slack_cards: bool, is_muted: bool) -> Done<Vec<(&'static str, Value)>> {
        let context = &self.context;
        let holder = context.part("_voice_ack_guild").await?;
        let has_voice = !holder.value::<Value>(0).await?.is_null();
        let mut start = Value::Null;
        if self.is_owned {
            start = json!(Object::argument("self.combined_tool_start_callback"));
        } else if has_voice || slack_cards {
            let own = "native_tool_start_callback";
            start = if context.is_on(own).await? {
                of_turn(own)
            } else {
                of_turn("voice_ack_callback")
            };
        }
        let end = if self.is_owned {
            json!(Object::argument("self.combined_tool_complete_callback"))
        } else if slack_cards {
            of_turn("native_tool_complete_callback")
        } else {
            Value::Null
        };
        let has_steps = self.is_owned || context.is_on("_hooks_ref.loaded_hooks").await?;
        let given = |is_on: bool, name| is_on.then(|| Object::argument(name));
        let when_shown = |value: Value| if is_muted { Value::Null } else { value };
        Ok(vec![
            ("_notification_config", of_turn("user_config")),
            ("_notification_platform", of_turn("source.platform")),
            (
                "tool_progress_callback",
                when_shown(of_turn("progress_callback")),
            ),
            ("tool_start_callback", when_shown(start)),
            ("tool_complete_callback", when_shown(end)),
            (
                "step_callback",
                if has_steps {
                    of_turn("_step_callback_sync")
                } else {
                    Value::Null
                },
            ),
            (
                "stream_delta_callback",
                json!(given(!is_muted, "stream_delta_cb")),
            ),
            (
                "interim_assistant_callback",
                json!(given(self.has_remarks && !is_muted, "interim_assistant_cb")),
            ),
            ("status_callback", of_turn("_status_callback_sync")),
            ("reasoning_callback", Value::Null),
        ])
    }

    /// What only an app on this computer gets, and what a caller of the API gets.
    async fn local_view(&self) -> Done<()> {
        let (run, agent) = (&self.run, &self.agent);
        let is_local = run.other("gateway.run_turn_progress:local_viewer_turn");
        let is_local = is_local.says("", [run]).await?;
        let notice = if is_local {
            "self._local_notice_callback_sync"
        } else {
            "self._notice_callback_sync"
        };
        agent
            .set("notice_callback", Object::argument(notice))
            .await?;
        if self.is_owned {
            let api = "gateway.session_api_turn:api_execution.get";
            if run.made_by(api, ()).await?.is_some() {
                let wire = "gateway.session_api_turn:wire_api_observers";
                let owner = Object::argument("self._approval_owner");
                let args = (agent, owner, self.has_remarks);
                run.made_by(wire, args).await?;
            }
        }
        let clear = is_local.then(|| Object::argument("self._local_notice_clear_callback_sync"));
        let mut usage = None;
        if is_local {
            let publisher = "gateway.session_usage:idle_usage_publisher";
            let owner = Object::argument("self._approval_owner");
            usage = run.made_by(publisher, (owner, agent)).await?;
        }
        let changes = [
            ("notice_clear_callback", json!(clear)),
            ("event_callback", of_turn("_event_callback_sync")),
            ("prompt_cache_callback", json!(usage)),
        ];
        set_all(agent, &changes).await
    }

    /// A voice message can have its own model, and its answer can be spoken.
    async fn voice(&self) -> Done<()> {
        let (runner, context) = (&self.runner, &self.context);
        let key: Value = context.field("session_key").await?;
        let voice: Value = context.field("voice_turn").await?;
        let notes = runner.make("_consume_pending_turn_sidecar_notes", [key]);
        let notes = notes.await?;
        let kind = if is_true(&voice) { "voice" } else { "text" };
        let source = Object::argument("self._ctx.source");
        let is_spoken: Value = runner.call("_reply_will_be_spoken", (source, kind)).await?;
        let named = json!({"voice_turn": voice, "spoken_reply": is_spoken});
        let arm = runner.other("gateway.session_surface:arm_surface_turn");
        arm.make_named("", (&self.agent, notes), named)
            .await
            .map(drop)
    }

    /// The messages about the memory wait until the chat has the answer.
    async fn after_delivery(&self, release: Option<Live<'_>>) -> Done<()> {
        let context = &self.context;
        let key: Value = context.field("session_key").await?;
        let Some(adapter) = context.child("_status_adapter").await? else {
            return Ok(());
        };
        if !is_true(&key) || !adapter.is_true().await? {
            return Ok(());
        }
        let register = "register_post_delivery_callback";
        let class = must(adapter.made_by("builtins:type", [&adapter]).await?)?;
        if class.child(register).await?.is_some() {
            let generation: Value = context.field("run_generation").await?;
            let named = json!({"generation": generation});
            return adapter.call_named(register, (key, release), named).await;
        }
        match adapter.child("_post_delivery_callbacks").await? {
            Some(all) => all.put("", key, release).await,
            None => Ok(()),
        }
    }

    /// `display.memory_notifications`: `off`, `on` or `verbose`.
    async fn memory_notices(&self) -> Done<String> {
        let display = self.context.make("user_config.get", ["display"]).await?;
        let value: Value = match display {
            Some(display) if display.is_true().await? => {
                display.call("get", ["memory_notifications"]).await?
            }
            _ => Value::Null,
        };
        Ok(match value {
            Value::Bool(is_on) => if is_on { "on" } else { "off" }.to_owned(),
            value => match some(&value) {
                Some(value) => or_nothing(value).to_lowercase(),
                None => "on".to_owned(),
            },
        })
    }
}
