//! A message for a conversation whose agent still works. The settings say what happens: the message stops the agent,
//! or it waits, or the agent reads it on the way. It is a part of `gateway/run_inbound.py` of Hermes.

use serde_json::{Value, json};

use super::{
    adapters::{Gateway, flag, method, text},
    ask::{Done, except, is_a, things},
    steps::{member, pair, reply},
};
use crate::gateway::{
    python::strip,
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Object, Set, Truth, is_true},
    },
};

const GRACE: &str = "HERMES_TELEGRAM_FOLLOWUP_GRACE_SECONDS";
const LONGEST_TURN: &str = "HERMES_AGENT_TIMEOUT";
const EVICT: &str = "_hm_evict_running_agent";
const QUEUE: &str = "_queue_or_replace_pending_event";
const REFUSAL: &str = "persistence.core.errors:AuthorityRefusal";
const UNAVAILABLE: &str = "persistence.core.errors:StoreUnavailable";

/// A step for one message: the event, its source and the key of the conversation.
macro_rules! step {
    ($name:literal, |$message:ident| $work:expr) => {
        function!($name, &[], |call| {
            let $message = Message {
                gateway: Gateway::of(&call),
                event: Live::argument(&call, "event"),
                source: Object::argument("source"),
                key: call.get("_quick_key")?,
            };
            $work
        })
    };
}

pub(super) const RULES: &[Rule] = &[
    function!(
        "gateway.run_inbound:GatewayInboundMixin._hm_evict_idle_stale_agent",
        &[],
        |call| {
            let key: Value = call.get("_quick_key")?;
            Gateway::of(&call).end_silent_agent(&key).await
        }
    ),
    function!(
        "gateway.run_inbound:GatewayInboundMixin._hm_evict_reaped_agent",
        &[],
        |call| {
            let this = Live::argument(&call, "self");
            let key: Value = call.get("_quick_key")?;
            async {
                let ended = "gateway.run_inbound:reaped_session_id";
                let ended: Value = this.function(ended, (&this, &key)).await?;
                let evict = "gateway.run_inbound:evict_if_reaped";
                this.function::<Value>(evict, (&this, &key, ended)).await
            }
            .await
        }
    ),
    function!(
        "gateway.run_inbound:GatewayInboundMixin._hm_evict_running_agent",
        &[],
        |call| {
            let args: [Value; 2] = [call.get("_quick_key")?, call.get("reason")?];
            Gateway::of(&call).end_agent(args).await
        }
    ),
    function!(
        "gateway.run_inbound:GatewayInboundMixin._hm_merge_pending_for_source",
        &[],
        |call| {
            let gateway = Gateway::of(&call);
            let adapter = gateway
                .this
                .make("_delivery_adapter_for", [Object::argument("source")]);
            async {
                let Some(adapter) = adapter.await? else {
                    return Ok(Value::Null);
                };
                let merge = gateway.name("gateway.platforms.base:merge_pending_message_event");
                let waiting = adapter.child("_pending_messages").await?;
                let [key, event] = ["_quick_key", "event"].map(Object::argument);
                let named = json!({"merge_text": Object::argument("merge_text")});
                merge.call_named("", (waiting, key, event), named).await
            }
            .await
        }
    ),
    step!(
        "gateway.run_inbound:GatewayInboundMixin._hm_busy_slash_or_photo",
        |message| message.command_or_photo().await.map(pair)
    ),
    function!(
        "gateway.run_inbound:GatewayInboundMixin._hm_drop_held_input",
        &[],
        |call| {
            let this = Live::argument(&call, "self");
            let event = Live::argument(&call, "event");
            async {
                let source = event.child("source").await?;
                if let Some(adapter) = this.make("_intake_adapter_for", [source]).await? {
                    let key = adapter.make("_event_session_key", [&event]).await?;
                    adapter
                        .call::<Value>("_discard_text_debounce", [key])
                        .await?;
                }
                Ok(Value::Null)
            }
            .await
        }
    ),
    function!(
        "gateway.run_inbound:GatewayInboundMixin._hm_stop_owner_turn",
        &[],
        |call| {
            let key: Value = call.get("_quick_key")?;
            let arrival: Value = call.get("arrival")?;
            Gateway::of(&call)
                .stop_turn_of_the_owner(&key, &arrival)
                .await
        }
    ),
    step!(
        "gateway.run_inbound:GatewayInboundMixin._hm_in_telegram_grace",
        |message| message.is_right_after_the_start().await
    ),
    function!(
        "gateway.run_inbound:GatewayInboundMixin._hm_busy_telegram_grace_queue",
        &[],
        |call| {
            let mode: String = call.get("effective_busy_input_mode")?;
            let message = Message {
                gateway: Gateway::of(&call),
                event: Live::argument(&call, "event"),
                source: Object::argument("source"),
                key: call.get("_quick_key")?,
            };
            message.wait_right_after_the_start(&mode).await
        }
    ),
    function!(
        "gateway.run_inbound:GatewayInboundMixin._hm_text_only",
        &[],
        |call| is_text_only(&Live::argument(&call, "event")).await
    ),
    step!(
        "gateway.run_inbound:GatewayInboundMixin._hm_busy_steer",
        |message| message.steer().await
    ),
    step!(
        "gateway.run_inbound:GatewayInboundMixin._hm_busy_interrupt",
        |message| message.interrupt().await
    ),
    step!(
        "gateway.run_inbound:GatewayInboundMixin._clarify_takeover",
        |message| message.takes_over().await
    ),
    step!(
        "gateway.run_inbound:GatewayInboundMixin._hm_busy_preempt",
        |message| message.join_or_stop().await
    ),
    step!(
        "gateway.run_inbound:GatewayInboundMixin._hm_handle_running_session_message",
        |message| message.handle().await
    ),
    function!(
        "gateway.run_inbound_reaped:reaped_session_id",
        &[],
        |call| {
            let runner = Live::argument(&call, "runner");
            let key: Value = call.get("session_key")?;
            let ended = except(ended_conversation(&runner, &key).await);
            ended.map(|ended| {
                ended.unwrap_or_else(|_| {
                    tracing::debug!("reaped-session staleness check failed");
                    Value::Null
                })
            })
        }
    ),
    function!("gateway.run_inbound_reaped:evict_if_reaped", &[], |call| {
        let runner = Live::argument(&call, "runner");
        let [key, id]: [Value; 2] = [call.get("session_key")?, call.get("reaped_sid")?];
        evict_ended(&runner, &key, &id).await
    }),
    function!(
        "gateway.run_inbound_reaped:evict_reaped_agent_off_loop",
        &[],
        |call| {
            let runner = Live::argument(&call, "runner");
            let key: Value = call.get("session_key")?;
            check_ended(&runner, &key).await
        }
    ),
];

/// The id of the conversation when the database says that it ended. A test has a store without real answers.
async fn ended_conversation(runner: &Live<'_>, key: &Value) -> Done<Value> {
    let store = runner.child("session_store").await?;
    let find = method(store.as_ref(), "peek_session_id").await?;
    let ended = method(store.as_ref(), "_is_session_ended_in_db").await?;
    let Some(find) = find else {
        return Ok(Value::Null);
    };
    let id: Value = find.call("", [key]).await?;
    let is_id = id.as_str().is_some_and(|id| !id.is_empty());
    let Some(ended) = ended.filter(|_| is_id) else {
        return Ok(Value::Null);
    };
    let has_ended: Value = ended.call("", [&id]).await?;
    Ok(if has_ended == true { id } else { Value::Null })
}

async fn evict_ended(runner: &Live<'_>, key: &Value, id: &Value) -> Done<()> {
    if !is_true(id) {
        return Ok(());
    }
    let done = async {
        let [name, id] = [text(runner, key).await?, text(runner, id).await?];
        tracing::warn!(
            "Evicting stale _running_agents entry for {name} — durable session {id} is ended (reaped) in state.db; \
             healing routing on next message (#99106)"
        );
        runner
            .call::<Value>(EVICT, (key, "reaped_session_eviction"))
            .await
    };
    if except(done.await)?.is_err() {
        tracing::debug!("reaped-session eviction failed");
    }
    Ok(())
}

/// Reads the database in a thread. Another turn can take the conversation in that time, and it must stay.
async fn check_ended(runner: &Live<'_>, key: &Value) -> Done<()> {
    let peek = "_peek_session_state";
    let Some(state) = runner.make(peek, [key]).await? else {
        return Ok(());
    };
    let Some(agent) = state.child("turn.agent").await? else {
        return Ok(());
    };
    let turn: Value = runner
        .call("_current_session_run_generation", [key])
        .await?;
    let find = runner.other("gateway.run_inbound_reaped:reaped_session_id");
    let id: Value = runner
        .function("asyncio:to_thread", (find, runner, key))
        .await?;
    if !is_true(&id) {
        return Ok(());
    }
    let is_same = async {
        let Some(now) = runner.make(peek, [key]).await? else {
            return Ok(false);
        };
        let Some(worker) = state.child("turn.agent").await? else {
            return Ok(false);
        };
        if !now.same(&state).await? || !worker.same(&agent).await? {
            return Ok(false);
        }
        let Truth(is_current) = runner.call("_is_session_run_current", (key, turn)).await?;
        Ok::<_, HermesError>(is_current)
    };
    if is_same.await? {
        let evict = "gateway.run_inbound_reaped:evict_if_reaped";
        runner.function::<Value>(evict, (runner, key, id)).await?;
    }
    Ok(())
}

/// A message with a text and no file.
async fn is_text_only(event: &Live<'_>) -> Done<bool> {
    Ok(member(event, "message_type").await? == "text"
        && !flag(event, "media_urls").await?
        && !flag(event, "media_types").await?)
}

/// What the agent of a turn says about its last work.
struct Activity {
    /// Seconds without any work.
    idle: f64,
    is_known: bool,
    /// The end of the log line.
    words: String,
}

impl Gateway<'_> {
    async fn seconds(&self, name: &str, default: f64) -> Done<f64> {
        let read = self.name("gateway.run:_float_env");
        read.call("", (name, default)).await
    }

    /// Ends an agent that did no work for a long time. A turn that still works can take hours. An agent that says
    /// nothing about its work ends after a very long time.
    async fn end_silent_agent(&self, key: &Value) -> Done<()> {
        let limit = self.seconds(LONGEST_TURN, 1800.0).await?;
        let Some(state) = self.state(key).await? else {
            return Ok(());
        };
        let Some(agent) = state.child("turn.agent").await? else {
            return Ok(());
        };
        let started: f64 = state
            .field::<Option<f64>>("turn.started_ts")
            .await?
            .unwrap_or_default();
        if started == 0.0 {
            return Ok(());
        }
        let age = self.now().await? - started;
        let mut activity = Activity {
            idle: f64::INFINITY,
            is_known: false,
            words: String::new(),
        };
        // What the agent said before an error still counts.
        except(self.ask_agent(&state, &agent, &mut activity).await)?.ok();
        if self.is_pending(Some(&agent)).await? {
            return Ok(());
        }
        let longest = if limit > 0.0 {
            (limit * 10.0).max(7200.0)
        } else {
            f64::INFINITY
        };
        let is_over = if activity.is_known {
            limit > 0.0 && activity.idle >= limit
        } else {
            age > longest
        };
        if is_over {
            let name = text(&state, key).await?;
            let Activity { idle, words, .. } = activity;
            tracing::warn!(
                "Evicting stale _running_agents entry for {name} (age: {age:.0}s, idle: {idle:.0}s, timeout: \
                 {limit:.0}s){words}"
            );
            self.this
                .call::<Value>(EVICT, (key, "stale_running_agent_eviction"))
                .await?;
        }
        Ok(())
    }

    async fn now(&self) -> Done<f64> {
        self.name("time:time").call("", ()).await
    }

    async fn ask_agent(
        &self,
        state: &Live<'_>,
        agent: &Live<'_>,
        found: &mut Activity,
    ) -> Done<()> {
        let ask = "get_activity_summary";
        if !agent.is_true().await? || agent.child(ask).await?.is_none() {
            return Ok(());
        }
        let answer = agent.make(ask, ()).await?;
        let mut summary = None;
        if let Some(answer) = answer
            && answer.is_one_of(&["builtins:dict"]).await?
        {
            summary = Some(answer);
        }
        let resolve = "gateway.session_stall:resolve_session_idle_seconds_from_activity";
        let named = json!({"now": self.now().await?});
        let idle: Option<f64> = self.name(resolve).call_named("", [&summary], named).await?;
        if let Some(idle) = idle {
            found.idle = idle;
            found.is_known = true;
            // The time that the computer slept does not count.
            if let Some(clock) = state.child("turn.ctx.awake_idle").await? {
                found.idle = clock.call("measure", [idle]).await?;
            }
        }
        let read = async |name: &str, default: Value| match &summary {
            Some(summary) => text(agent, &summary.call("get", (name, default)).await?).await,
            None => text(agent, &default).await,
        };
        found.words = format!(
            " | last_activity={} ({:.0}s ago) | iteration={}/{}",
            read("last_activity_desc", "unknown".into()).await?,
            found.idle,
            read("api_call_count", 0.into()).await?,
            read("max_iterations", 0.into()).await?
        );
        Ok(())
    }

    async fn end_agent(&self, [key, reason]: [Value; 2]) -> Done<()> {
        let named = json!({
            "interrupt_reason": Object::name("gateway.run:_INTERRUPT_REASON_EVICTED"),
            "invalidation_reason": reason,
            "tool_reason": Object::name("gateway.run:_INTERRUPT_TOOL_REASON_EVICTED"),
        });
        let turn: Value = self
            .this
            .call_named("_interrupt_running_turn", [&key], named)
            .await?;
        let named = json!({"run_generation": turn});
        self.this
            .call_named::<Value>("_drop_turn_slot", [key], named)
            .await
            .map(drop)
    }

    /// `/stop` and `/new` end the turn that the queue of the conversation started, and take back what waits there.
    async fn stop_turn_of_the_owner(&self, key: &Value, arrival: &Value) -> Done<()> {
        let find = self.name("gateway.session_authorities:active_authority");
        let Some(owner) = find.make("", [&self.this]).await? else {
            return Ok(());
        };
        let id: Value = self
            .this
            .call("session_store.peek_session_id", [key])
            .await?;
        let id: Value = owner.call("logical_owner", [id]).await?;
        if !is_true(&id) || !owner.call::<bool>("sessions.__contains__", [&id]).await? {
            // The first message of a chat is not saved yet, and it never will be.
            owner.call::<Value>("fence_route", (key, arrival)).await?;
            return Ok(());
        }
        let profile: Value = owner.field("profile_id").await?;
        let conversation = self.name("gateway.session_contract:SessionRef");
        let conversation = conversation.part_of("", (&profile, &id)).await?;
        let rights = Set {
            items: vec!["session:submit", "session:control"],
            is_frozen: true,
        };
        let actor = ("messaging-control", &profile, rights, "busy-command");
        let actor = self
            .name("gateway.session_contract:SessionActor")
            .part_of("", actor)
            .await?;
        let store = self.name("gateway.session_persistence:authority_persistence");
        let Some(store) = store.make("", [&owner]).await? else {
            let profile = text(&owner, &profile).await?;
            let problem = format!("no storage handle for {profile}");
            return Err(HermesError::new(UNAVAILABLE, problem));
        };
        let list = store.part("admissions.list").await?;
        let rows = async || {
            let named = json!({"session_id": id});
            let rows = self
                .name("asyncio:to_thread")
                .make_named("", [&list], named)
                .await?;
            things(&owner, json!(rows)).await
        };
        // A person must look at a turn with an unknown end. What waits behind it stays there.
        for row in rows().await? {
            if row.field::<Value>("status").await? == "unknown" {
                return self.interrupt_owner(&owner, &actor, &conversation).await;
            }
        }
        owner.call::<Value>("fence_route", (key, arrival)).await?;
        let mut order = owner.child("_ordered_writes").await?;
        if order.is_none() {
            order = self.name("asyncio:Lock").make("", ()).await?;
            owner.set("_ordered_writes", &order).await?;
        }
        let rows = match order {
            Some(order) => order.hold("", rows()).await?,
            None => rows().await?,
        };
        for row in rows {
            if !self.is_of_this_chat(&row, key).await? {
                continue;
            }
            let number: Value = row.field("admission_id").await?;
            if !arrival.is_null() {
                let is_newer = "queued_after_relay_command";
                let Truth(is_newer) = owner.call(is_newer, (&number, arrival)).await?;
                if is_newer {
                    continue;
                }
            }
            let cancel = owner.call::<Value>("cancel_queued", (&actor, &conversation, number));
            unless_refused(&owner, cancel.await).await?;
        }
        self.interrupt_owner(&owner, &actor, &conversation).await
    }

    /// A message that waits, or a reminder of a goal of this chat.
    async fn is_of_this_chat(&self, row: &Live<'_>, key: &Value) -> Done<bool> {
        if row.field::<Value>("status").await? != "queued" {
            return Ok(false);
        }
        let sender: String = row.field("principal_id").await?;
        if sender.starts_with("messaging:") {
            return Ok(true);
        }
        if sender != format!("automation:{}", text(row, key).await?) {
            return Ok(false);
        }
        let read = self.name("gateway.session_automation:goal_wake_round");
        let round = read
            .part_of("", [row.field::<Value>("request_id").await?])
            .await?;
        let Truth(is_goal) = round.value(0).await?;
        Ok(is_goal)
    }

    async fn interrupt_owner(
        &self,
        owner: &Live<'_>,
        actor: &Live<'_>,
        conversation: &Live<'_>,
    ) -> Done<()> {
        let handle = owner.part_of("_handle", [conversation]).await?;
        if handle.field::<Value>("execution_state").await? != "running" {
            return Ok(());
        }
        let turn: Value = handle.field("execution_generation").await?;
        let stop = owner.call::<Value>("interrupt", (actor, conversation, turn));
        unless_refused(owner, stop.await).await
    }
}

/// The turn can end before the order arrives. Then the queue refuses the order, and that is fine.
async fn unless_refused(owner: &Live<'_>, done: Done<Value>) -> Done<()> {
    match done {
        Err(error) if !is_a(owner, &error, &[REFUSAL]).await? => Err(error),
        _ => Ok(()),
    }
}

/// A message for a conversation that works.
struct Message<'a> {
    gateway: Gateway<'a>,
    event: Live<'a>,
    source: Object,
    key: Value,
}

impl Message<'_> {
    async fn name(&self) -> Done<String> {
        text(&self.event, &self.key).await
    }

    async fn command(&self) -> Done<Value> {
        self.event.call("get_command", ()).await
    }

    /// The message becomes the next turn.
    async fn queue(&self) -> Done<()> {
        let args = (&self.key, &self.event);
        self.gateway.this.call::<Value>(QUEUE, args).await.map(drop)
    }

    /// The message waits in the app until the turn ends.
    async fn merge(&self, named: Value) -> Done<()> {
        let args = (&self.source, &self.key, &self.event);
        let merge = "_hm_merge_pending_for_source";
        let this = &self.gateway.this;
        this.call_named::<Value>(merge, args, named).await.map(drop)
    }

    /// A command says itself what it does during a turn. Photos that a person sent together come one after the other.
    async fn command_or_photo(&self) -> Done<Option<Value>> {
        let (gateway, event) = (&self.gateway, &self.event);
        let this = &gateway.this;
        let typed = self.command().await?;
        let mut command = None;
        if is_true(&typed) {
            let find = gateway.name("hermes_cli.commands:resolve_command");
            command = find.make("", [&typed]).await?;
        }
        let Some(command) = command else {
            let old = gateway.name("hermes_cli.commands:retired_command_notice");
            let old: Value = old.call("", [&typed]).await?;
            if is_true(&old) {
                return Ok(Some(old));
            }
            let args = (event, &self.source, typed);
            if let Some(answer) = gateway.step("_hm_busy_plugin_command", args).await? {
                return Ok(Some(answer));
            }
            if member(event, "message_type").await? != "photo" {
                return Ok(None);
            }
            let name = self.name().await?;
            tracing::debug!(
                "PRIORITY photo follow-up for session {name} — queueing without interrupt"
            );
            self.merge(json!({})).await?;
            return Ok(Some(Value::Null));
        };
        let name: String = command.field("name").await?;
        match name.as_str() {
            "status" => {
                return reply(this, "_handle_status_command", [event])
                    .await
                    .map(Some);
            }
            "context" => {
                return reply(this, "_handle_context_command", [event])
                    .await
                    .map(Some);
            }
            _ => (),
        }
        let words: Value = event.call("get_command_args", ()).await?;
        let words = if is_true(&words) { words } else { "".into() };
        let refusal = reply(this, "_slash_access_reply", (&self.source, &name, words)).await?;
        if !refusal.is_null() {
            return Ok(Some(refusal));
        }
        if name == "stop" {
            this.call::<Value>("_revoke_slash_confirm_for_stop", (event, &self.key))
                .await?;
        }
        if name == "stop" || name == "new" {
            // A part of a message that arrives later must not become a turn.
            this.call::<Value>("_hm_drop_held_input", [event]).await?;
            let arrival: Option<Value> = event.known_field("_relay_arrival").await?;
            let named = json!({"arrival": arrival});
            this.call_named::<Value>("_hm_stop_owner_turn", [&self.key], named)
                .await?;
        }
        let args = (event, command, &self.key, &self.source);
        reply(this, "_dispatch_busy_slash_command", args)
            .await
            .map(Some)
    }

    /// A Telegram message that comes a few seconds after the start of a turn. A person often writes one thought in
    /// two messages, so the second one must not stop the first.
    async fn is_right_after_the_start(&self) -> Done<bool> {
        let (gateway, event) = (&self.gateway, &self.event);
        let grace = gateway.seconds(GRACE, 3.0).await?;
        let started = match gateway.state(&self.key).await? {
            Some(state) => state.field::<Option<f64>>("turn.started_ts").await?,
            None => None,
        };
        let started = started.unwrap_or_default();
        let arrived = self.sent_at().await?;
        let source = Live::argument(gateway.call, "source");
        let kind = member(event, "message_type").await?;
        let after = arrived - started;
        if member(&source, "platform").await? != "telegram"
            || !matches!(kind.as_str(), "text" | "voice")
            || grace <= 0.0
            || started == 0.0
            || !(-1.0..=grace).contains(&after)
        {
            return Ok(false);
        }
        let name = self.name().await?;
        tracing::debug!(
            "Telegram follow-up arrived {after:.2}s after run start for {name} — queueing without interrupt"
        );
        Ok(true)
    }

    /// When the person sent the message, or changed it.
    async fn sent_at(&self) -> Done<f64> {
        let event = &self.event;
        if let Some(raw) = event.child("raw_message").await?
            && raw.is_true().await?
        {
            let mut sent = event.child("timestamp").await?;
            if let Some(edit) = raw.child("edit_date").await? {
                let class = event.made_by("builtins:type", [&sent]).await?;
                if event
                    .function("builtins:isinstance", (&edit, class))
                    .await?
                {
                    sent = Some(edit);
                }
            }
            if let Some(sent) = sent
                && sent.child("timestamp").await?.is_some()
            {
                return sent.call("timestamp", ()).await;
            }
        }
        self.gateway.now().await
    }

    async fn wait_right_after_the_start(&self, mode: &str) -> Done<bool> {
        let this = &self.gateway.this;
        let args = (&self.event, &self.source, &self.key);
        let Truth(waits) = this.call("_hm_in_telegram_grace", args).await?;
        if !waits {
            return Ok(false);
        }
        if mode != "queue" {
            self.merge(json!({"merge_text": true})).await?;
        } else if let Some(bot) = this.make("_delivery_adapter_for", [&self.source]).await? {
            this.call::<Value>("_enqueue_fifo", (&self.key, &self.event, bot))
                .await?;
        }
        Ok(true)
    }

    /// The agent reads the message during its work. When it cannot, the message waits.
    async fn steer(&self) -> Done<()> {
        let this = &self.gateway.this;
        let agent = Live::argument(self.gateway.call, "running_agent");
        let words: Option<String> = self.event.field("text").await?;
        let words = words.unwrap_or_default();
        let words = strip(&words);
        let name = self.name().await?;
        let mut reads = false;
        if is_text_only(&self.event).await?
            && !words.is_empty()
            && agent.child("steer").await?.is_some()
        {
            let steer = async {
                let words: Value = this
                    .call("_steer_text_with_origin", (words, &self.event))
                    .await?;
                let Truth(reads) = this.call("_steer_running_agent", (&agent, words)).await?;
                Ok(reads)
            };
            match except(steer.await)? {
                Ok(done) => reads = done,
                Err(error) => {
                    let error = text(&agent, &json!(error)).await?;
                    tracing::warn!("PRIORITY steer failed for session {name}: {error}");
                }
            }
        }
        if reads {
            let args = (&agent, &self.key, &self.event);
            this.call::<Value>("_fold_into_running_turn", args).await?;
            tracing::debug!("PRIORITY steer for session {name}");
            return Ok(());
        }
        tracing::debug!("PRIORITY steer-fallback-to-queue for session {name}");
        self.queue().await
    }

    /// Stops the agent for this message. When it can, the agent goes on with the new words instead.
    async fn interrupt(&self) -> Done<()> {
        let this = &self.gateway.this;
        let agent = Live::argument(self.gateway.call, "running_agent");
        let name = self.name().await?;
        let can_turn: Option<Value> = agent.known_field("_supports_active_turn_redirect").await?;
        if can_turn == Some(true.into())
            && is_text_only(&self.event).await?
            && agent.child("redirect").await?.is_some()
        {
            let words: Option<String> = self.event.field("text").await?;
            let words = words.unwrap_or_default();
            let args = (&agent, strip(&words), &self.key, &self.event);
            let Truth(turns) = this.call("_redirect_active_turn", args).await?;
            if turns {
                tracing::debug!("PRIORITY redirect for session {name}");
                return Ok(());
            }
        }
        tracing::debug!("PRIORITY interrupt for session {name}");
        let Truth(has_voice) = this
            .call("_pending_event_audio_paths", [&self.event])
            .await?;
        if has_voice {
            // The next turn makes the text of the voice message, so nobody waits for that here.
            self.queue().await?;
        }
        let words: Value = this.call("_busy_interrupt_text", [&self.event]).await?;
        agent.call::<Value>("interrupt", [words]).await.map(drop)
    }

    /// The message took back the question of this turn, and the turn still has the conversation.
    async fn takes_over(&self) -> Done<bool> {
        let turn: Option<Value> = self.event.known_field("_clarify_superseded").await?;
        let Some(turn) = turn.filter(|turn| !turn.is_null()) else {
            return Ok(false);
        };
        let this = &self.gateway.this;
        let now: Value = this
            .call("_current_session_run_generation", [&self.key])
            .await?;
        Ok(turn == now)
    }

    async fn mode(&self) -> Done<String> {
        let this = &self.gateway.this;
        let Truth(takes_over) = this
            .call("_clarify_takeover", (&self.event, &self.key))
            .await?;
        if takes_over {
            return Ok("interrupt".to_owned());
        }
        this.call("_effective_busy_input_mode", [&self.source])
            .await
    }

    /// A message that the queue will get. `true` means that the running turn already has its text.
    async fn join_or_stop(&self) -> Done<bool> {
        let (this, event) = (&self.gateway.this, &self.event);
        let Truth(takes_over) = this.call("_clarify_takeover", (event, &self.key)).await?;
        let mode: String = if takes_over {
            "interrupt".to_owned()
        } else {
            this.call("_effective_busy_input_mode", [&self.source])
                .await?
        };
        let kind = member(event, "message_type").await?;
        if mode == "interrupt"
            && !takes_over
            && !flag(event, "internal").await?
            && !is_true(&self.command().await?)
            && (is_text_only(event).await? || kind == "voice")
        {
            let args = (event, &self.source, &self.key);
            let Truth(waits) = this.call("_hm_in_telegram_grace", args).await?;
            if waits {
                return Ok(false);
            }
        }
        let state = self.gateway.state(&self.key).await?;
        let agent = match &state {
            Some(state) => state.child("turn.agent").await?,
            None => None,
        };
        let bot = this.make("_delivery_adapter_for", [&self.source]).await?;
        if flag(this, "_draining").await?
            || bot.is_none()
            || agent.is_none()
            || self.gateway.is_pending(agent.as_ref()).await?
        {
            return Ok(false);
        }
        if kind == "text" && mode != "steer" && !takes_over {
            let mode: Value = this
                .call("_effective_busy_text_mode", [&self.source])
                .await?;
            if mode == "queue" {
                return Ok(false);
            }
        }
        let args = (event, &self.key, mode, &agent);
        let outcome = this
            .part_of("_resolve_busy_steer_or_redirect", args)
            .await?;
        let note = self.gateway.name("gateway.run_inbound:note_busy_outcome");
        note.call::<Value>("", (event, &outcome)).await?;
        let args = (event, &self.key, bot, state, agent, &outcome);
        this.call::<Value>("_busy_interrupt_and_ack", args).await?;
        Ok(flag(&outcome, "steered").await? || flag(&outcome, "redirected").await?)
    }

    /// Decides what happens to a message while the agent works. The result is the answer for the person.
    async fn handle(&self) -> Done<Value> {
        let (this, event) = (&self.gateway.this, &self.event);
        if flag(event, "internal").await? && !is_true(&self.command().await?) {
            // A note of Hermes itself never stops a turn.
            self.queue().await?;
            return Ok(Value::Null);
        }
        for step in ["_hm_busy_slash_or_photo", "_busy_skill_turn"] {
            let args = (event, &self.source, &self.key);
            if let Some(answer) = self.gateway.step(step, args).await? {
                return Ok(answer);
            }
        }
        let mode = self.mode().await?;
        let args = (event, &self.source, &self.key, &mode);
        let Truth(waits) = this.call("_hm_busy_telegram_grace_queue", args).await?;
        if waits {
            return Ok(Value::Null);
        }
        let agent = self.gateway.agent(&self.key).await?;
        if self.gateway.is_pending(agent.as_ref()).await? {
            return self.handle_before_the_agent().await;
        }
        let name = self.name().await?;
        if flag(this, "_draining").await? {
            let Truth(waits) = this.call("_queue_during_drain_enabled", [&mode]).await?;
            if waits {
                self.queue().await?;
            }
            let action: Value = this.call("_status_action_gerund", ()).await?;
            let end = if waits { "queued" } else { "rejected" };
            let key = format!("gateway.busy.drain_{end}");
            return self.gateway.say(&key, json!({"action": action})).await;
        }
        match mode.as_str() {
            "queue" => {
                tracing::debug!("PRIORITY queue follow-up for session {name}");
                self.queue().await?;
                return Ok(Value::Null);
            }
            "steer" => {
                this.call::<Value>("_hm_busy_steer", (event, agent, &self.key))
                    .await?;
                return Ok(Value::Null);
            }
            _ => (),
        }
        // To stop the agent would also stop its helpers, or split the conversation while Hermes makes it shorter.
        let Truth(has_helpers) = this.call("_agent_has_active_subagents", [&agent]).await?;
        let why = if has_helpers {
            "because the running agent has active subagents (#30170)"
        } else {
            let is_shrinking = "_session_has_compression_in_flight";
            let Truth(is_shrinking) = this.call(is_shrinking, [&self.key]).await?;
            if !is_shrinking {
                let args = (event, &self.source, agent, &self.key);
                this.call::<Value>("_hm_busy_interrupt", args).await?;
                return Ok(Value::Null);
            }
            "because context compression is in flight (#56391)"
        };
        tracing::info!("PRIORITY interrupt demoted to queue for session {name} {why}");
        self.queue().await?;
        Ok(Value::Null)
    }

    /// The turn has the conversation but not its agent. `/stop` gives the conversation back.
    async fn handle_before_the_agent(&self) -> Done<Value> {
        let gateway = &self.gateway;
        let name = |name: &str| gateway.name(name);
        if self.command().await? != "stop" {
            self.merge(json!({"merge_text": true})).await?;
            let notice = name("gateway.run_inbound:pending_setup_busy_notice");
            return reply(&notice, "", (&gateway.this, &self.key, &self.source)).await;
        }
        let cancel = name("gateway.run_inbound:cancel_preagent_setup");
        cancel.call::<Value>("", (&gateway.this, &self.key)).await?;
        gateway
            .this
            .call::<Value>("_release_running_agent_state", [&self.key])
            .await?;
        let key = self.name().await?;
        tracing::info!("HARD STOP (pending) for session {key} — sentinel cleared");
        let keys = Set {
            items: vec![&self.key],
            is_frozen: false,
        };
        // Nothing waits between these calls, so the programs are not of a later turn.
        let programs = name("gateway.stop_processes:chat_process_ids")
            .make("", [keys])
            .await?;
        let stop = name("gateway.stop_processes:stop_chat_processes");
        let stopped = stop.make("", [programs]).await?;
        let words = name("gateway.stop_processes:stopped_reply");
        reply(&words, "", ("gateway.stop.force_stopped_pending", stopped)).await
    }
}
