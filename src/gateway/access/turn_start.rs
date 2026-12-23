//! From a message to a turn of the agent. A message can answer an open question, join a turn that runs, wait in the
//! queue, or start a new turn. It is a part of `gateway/run_inbound.py` of Hermes.

use serde::Serialize;
use serde_json::{Value, json};

use super::{
    adapters::{Gateway, flag, text},
    ask::{Done, except},
    steps::{pair, reply},
};
use crate::gateway::rules::{
    HermesError, Rule,
    live::Live,
    values::{Object, Truth, Tuple, is_true},
};

const REFUSAL: &str = "persistence.core.errors:AuthorityRefusal";
const LEASE_LOST: &str = "gateway.run_inbound:TurnLeaseTimeoutError";
/// The model reads this in the next turn. The turn before had another model.
const MODEL_IS_BACK: &str = "[Note: the one-turn model override has ended. The temporary model no longer applies; use \
                             the current model and provider in your instructions.]";

/// A step for one message: the event, its source and the key of the conversation.
macro_rules! step {
    ($name:literal, |$turn:ident| $work:expr) => {
        function!($name, &[], |call| {
            let $turn = Turn {
                gateway: Gateway::of(&call),
                event: Live::argument(&call, "event"),
                source: Live::argument(&call, "source"),
                key: call.get("_quick_key")?,
                is_internal: call
                    .get("is_internal")
                    .is_some_and(|Truth(is_internal)| is_internal),
            };
            $work
        })
    };
}

pub(super) const RULES: &[Rule] = &[
    step!(
        "gateway.run_inbound:GatewayInboundMixin._hm_pending_reply_intercepts",
        |turn| turn.answer_question().await
    ),
    step!(
        "gateway.run_inbound:GatewayInboundMixin._hm_pre_turn_intercepts",
        |turn| turn.end_before_a_turn().await.map(pair)
    ),
    step!(
        "gateway.run_inbound:GatewayInboundMixin._hm_rescue_orphaned_fifo",
        |turn| {
            let (event, source, is_internal) = (&turn.event, &turn.source, turn.is_internal);
            let same = json!(Tuple {
                items: (event, source, is_internal)
            });
            match except(turn.take_forgotten().await) {
                Ok(Ok(forgotten)) => Ok(forgotten.unwrap_or(same)),
                Ok(Err(_)) => text(event, &turn.key).await.map(|key| {
                    tracing::debug!("FIFO orphan rescue pre-claim failed for {key}");
                    same
                }),
                Err(cancel) => Err(cancel),
            }
        }
    ),
    step!(
        "gateway.run_inbound:GatewayInboundMixin._hm_authority_admission",
        |turn| turn.offer_to_owner().await.map(pair)
    ),
    step!(
        "gateway.run_inbound:GatewayInboundMixin._hm_admit_to_fifo",
        |turn| {
            let owner = turn.event.given("authority");
            let Truth(is_busy) = turn.gateway.call.get("busy")?;
            turn.enter_queue(&owner, is_busy)
                .await
                .map(|answer| pair(Some(answer)))
        }
    ),
    function!(
        "gateway.run_inbound:GatewayInboundMixin._handle_message",
        &[],
        |call| Gateway::of(&call).handle_message().await
    ),
    function!(
        "gateway.run_inbound:GatewayInboundMixin._restore_pending_one_turn_model_override",
        &[],
        |call| {
            let [key, turn]: [Value; 2] = [call.get("session_key")?, call.get("run_generation")?];
            match except(Gateway::of(&call).restore_model(&key, &turn).await) {
                Ok(Ok(())) => Ok(()),
                Ok(Err(_)) => {
                    tracing::debug!("Failed to restore one-turn model override");
                    Ok(())
                }
                Err(cancel) => Err(cancel),
            }
        }
    ),
];

/// A message on its way to a turn.
struct Turn<'a> {
    gateway: Gateway<'a>,
    event: Live<'a>,
    source: Live<'a>,
    key: Value,
    /// Hermes wrote it, for example when a program in the background ended.
    is_internal: bool,
}

impl<'a> Turn<'a> {
    async fn call(&self, method: &str, args: impl Serialize) -> Done<Value> {
        self.gateway.this.call(method, args).await
    }

    async fn is(&self, method: &str, args: impl Serialize) -> Done<bool> {
        let Truth(is_so) = self.gateway.this.call(method, args).await?;
        Ok(is_so)
    }

    fn name(&self, name: &str) -> Live<'a> {
        self.gateway.name(name)
    }

    async fn is_command(&self) -> Done<bool> {
        Ok(is_true(&self.event.call("get_command", ()).await?))
    }

    /// Whether the queue of the conversation already has this message.
    async fn is_from_queue(&self) -> Done<bool> {
        let turn = self.name("gateway.session_ingress:executing_admission");
        let Truth(is_from_queue) = turn.call("get", ()).await?;
        Ok(is_from_queue)
    }

    /// Takes the answer to something that Hermes waits for. The result is `None` for any other message.
    async fn answer_question(&self) -> Done<Value> {
        if !is_true(&self.event.field("allow_gateway_control").await?)
            || flag(&self.event, "_fifo_only").await?
            || self.is_from_queue().await?
        {
            return Ok(Value::Null);
        }
        let this = &self.gateway.this;
        let args = (&self.event, &self.key);
        let answer = reply(this, "_hm_update_prompt_reply", args).await?;
        if !answer.is_null() {
            return Ok(answer);
        }
        let place = (&self.event, &self.source, &self.key);
        let answer = reply(this, "_hm_clarify_reply", place).await?;
        if !answer.is_null() {
            return Ok(answer);
        }
        reply(this, "_hm_slash_confirm_reply", args).await
    }

    /// A message ends here when it answers a question, or when the person muted the chat.
    async fn end_before_a_turn(&self) -> Done<Option<Value>> {
        if self.is_internal {
            return Ok(None);
        }
        let args = (&self.event, &self.source, &self.key);
        let answer = reply(&self.gateway.this, "_hm_pending_reply_intercepts", args).await?;
        if !answer.is_null() {
            return Ok(Some(answer));
        }
        if !self.is("_mute_drops", [&self.event]).await? {
            return Ok(None);
        }
        if self.is("_is_session_running", [&self.key]).await? {
            // A "yes" to a dangerous command still counts, or the turn waits forever.
            let answer = "_route_plaintext_approval_while_busy";
            self.call(answer, (&self.event, &self.key)).await?;
        }
        Ok(Some(Value::Null))
    }

    /// A message can still wait from an earlier turn. Then it goes first, and the new one waits behind it.
    async fn take_forgotten(&self) -> Done<Option<Value>> {
        let this = &self.gateway.this;
        let bot = this.make("_delivery_adapter_for", [&self.source]).await?;
        let Some(bot) = bot else {
            return Ok(None);
        };
        if flag(&self.event, "internal").await? || self.is_command().await? {
            return Ok(None);
        }
        let forgotten = this
            .make("_rescue_orphaned_overflow", (&self.key, &bot))
            .await?;
        let Some(forgotten) = forgotten else {
            return Ok(None);
        };
        self.call("_enqueue_fifo", (&self.key, &self.event, bot))
            .await?;
        let source = forgotten.child("source").await?;
        let is_internal = flag(&forgotten, "internal").await?;
        let source = source.unwrap_or_else(|| self.source.clone());
        let items = (forgotten, source, is_internal);
        Ok(Some(json!(Tuple { items })))
    }

    /// The owner of the conversations of a profile has a queue on disk. `None` means that this message starts its turn
    /// here.
    async fn offer_to_owner(&self) -> Done<Option<Value>> {
        let this = &self.gateway.this;
        let find = self.name("gateway.session_authorities:active_authority");
        let owner = find.make("", [this]).await?;
        if self.is_internal || self.is_command().await? {
            return Ok(None);
        }
        let Some(owner) = owner else {
            if this.child("session_authority").await?.is_some() {
                // This program does not serve the profile. The queue of another profile must not get the message.
                return Err(HermesError::new(REFUSAL, "profile_mismatch")
                    .with("reason", "profile_mismatch")
                    .with("field", Value::Null)
                    .with("detail", Value::Null));
            }
            return Ok(None);
        };
        if self.is_from_queue().await? {
            return Ok(None);
        }
        let is_busy = self.is("_is_session_running", [&self.key]).await?
            && !flag(&self.event, "_fifo_only").await?;
        if is_busy {
            let bot = this.make("_delivery_adapter_for", [&self.source]).await?;
            let stamp = self.name("gateway.run_inbound:stamp_busy_arrival");
            stamp.call::<Value>("", (bot, &self.event)).await?;
        }
        let args = (owner, &self.event, &self.source, &self.key, is_busy);
        let done = self.gateway.step("_hm_admit_to_fifo", args).await;
        let settle = self.name("gateway.run_inbound:settle_busy_arrival");
        settle.call::<Value>("", [&self.event]).await?;
        done
    }

    /// Puts the message in the queue and waits for its turn. A message that joins the running turn does not wait.
    async fn enter_queue(&self, owner: &Live<'_>, is_busy: bool) -> Done<Value> {
        let place = (&self.event, &self.source, &self.key);
        if is_busy {
            let answer = "_route_plaintext_approval_while_busy";
            if self.is(answer, (&self.event, &self.key)).await?
                || self.is("_hm_busy_preempt", place).await?
            {
                return Ok(Value::Null);
            }
        }
        if let Some(answer) = self
            .gateway
            .step("_hm_post_admission_consume", place)
            .await?
        {
            return Ok(answer);
        }
        // A `/stop` or a `/new` that came after the message drops it.
        if flag(&self.event, "_fifo_only").await? {
            let epoch: Value = self.event.field("_stop_epoch").await?;
            if epoch != self.call("_route_stop_epoch", [&self.key]).await? {
                return Ok(Value::Null);
            }
        }
        if is_busy && flag(&self.event, "_gateway_pending_stt_clips").await? {
            let give = self.name("gateway.run_inbound_transcription:hand_prepared_voice_to_turn");
            let thread = self.name("asyncio:to_thread");
            thread.call::<Value>("", (give, &self.event)).await?;
        }
        let epoch: Option<Value> = self.event.known_field("_burst_stop_epoch").await?;
        if let Some(epoch) = epoch.filter(|epoch| !epoch.is_null())
            && epoch != self.call("_route_stop_epoch", [&self.key]).await?
        {
            return Ok(Value::Null);
        }
        let note = self.name("gateway.run_inbound:note_busy_admitting");
        note.call::<Value>("", [&self.event]).await?;
        let mut notice = None;
        if is_busy {
            let write = self.name("gateway.run_inbound:pending_setup_busy_notice");
            notice = write
                .make("", (&self.gateway.this, &self.key, &self.source))
                .await?;
        }
        let admit = self.name("gateway.session_ingress:admit_message");
        let Some(notice) = notice else {
            return reply(&admit, "", (owner, &self.event)).await;
        };
        // The message must have its place in the queue first. The note to the person goes out in that time, and not
        // later than the answer.
        let bot = self
            .gateway
            .this
            .make("_delivery_adapter_for", [&self.source])
            .await?;
        let args = (&self.event, bot, notice);
        let send = self
            .gateway
            .this
            .later("_send_busy_ack_reply", args)
            .await?;
        let task = self.name("asyncio:create_task").later("", [send]).await?;
        let answer = reply(&admit, "", (owner, &self.event)).await;
        if let Some(task) = task {
            task.call::<Value>("cancel", ()).await?;
            let wait = self.name("asyncio:gather");
            let named = json!({"return_exceptions": true});
            wait.make_named("", [&task], named).await?;
        }
        answer
    }

    /// The conversation belongs to this turn. The steps after the turn also run after an error and after a cancel.
    async fn run(&self) -> Done<Value> {
        let this = &self.gateway.this;
        let turn: Value = self
            .call("_begin_session_run_generation", [&self.key])
            .await?;
        let epoch: Value = self.call("_route_stop_epoch", [&self.key]).await?;
        let answer = self.ask_agent(&turn, &epoch).await;
        let clean = async {
            let restore = "_restore_pending_one_turn_model_override";
            self.call(restore, (&self.key, &turn)).await?;
            // The adapter can take over the mark of the turn. It removes the mark when the answer is saved.
            if !flag(&self.event, "_turn_marker_handoff").await? {
                self.call("_clear_durable_active_turn", [&self.event])
                    .await?;
            }
            // Another turn can have the conversation by now, and it must keep it.
            let named = json!({"run_generation": turn});
            let release = "_release_running_agent_state";
            this.call_named::<Value>(release, [&self.key], named)
                .await?;
            self.call("_release_turn_lease", (&self.key, &turn)).await
        };
        clean.await?;
        answer
    }

    async fn ask_agent(&self, turn: &Value, epoch: &Value) -> Done<Value> {
        let this = &self.gateway.this;
        let arm = self.name("gateway.session_moa_turn:arm_admitted_moa");
        arm.call::<Value>("", (this, &self.key, &self.event))
            .await?;
        let args = (&self.event, &self.source, &self.key, self.is_internal, turn);
        if let Some(answer) = self.gateway.step("_hm_before_turn", args).await? {
            return Ok(answer);
        }
        let args = (&self.event, &self.source, &self.key, turn);
        let result = match this.make("_handle_message_with_agent", args).await {
            Err(error) if self.is_lease_lost(&error).await? => {
                let key = text(&self.event, &self.key).await?;
                let id = text(&self.event, error.field("session_id")).await?;
                tracing::error!(
                    "Rejecting turn for routing key {key} on session {id} after turn-lease timeout; transcript load \
                     was not started and the user must resend"
                );
                return self
                    .gateway
                    .say("gateway.busy.another_turn_running", json!({}))
                    .await;
            }
            result => result?,
        };
        let named = json!({
            "agent_result": result, "source": self.source, "is_internal": self.is_internal, "event": self.event,
            "stop_epoch": epoch,
        });
        let after = this
            .call_named::<Value>("_run_post_turn_hooks", (), named)
            .await;
        if let Err(error) = except(after)? {
            let error = text(&self.event, &json!(error)).await?;
            tracing::debug!("post-turn hook failed: {error}");
        }
        Ok(json!(result))
    }

    /// Another turn kept the conversation for too long. The person must send the message again.
    async fn is_lease_lost(&self, error: &HermesError) -> Done<bool> {
        let class = self.name(LEASE_LOST);
        self.event
            .function("builtins:isinstance", (error, class))
            .await
    }
}

impl Gateway<'_> {
    /// The way of each message through the gateway.
    async fn handle_message(&self) -> Done<Value> {
        let this = &self.this;
        let args = [Object::argument("event")];
        let Some(admitted) = this.make("_hm_admit_event", args).await? else {
            return Ok(Value::Null);
        };
        let Truth(is_internal) = admitted.value(2).await?;
        let (event, source) = (admitted.item(0).await?, admitted.item(1).await?);
        let (Some(event), Some(source)) = (event, source) else {
            return Ok(Value::Null);
        };
        if !is_internal {
            let count =
                "hermes_cli.observability.shared_metrics_events:record_gateway_slash_command";
            event.function::<Value>(count, [&event]).await?;
        }
        let notice: Value = this
            .call("_hm_estop_gate", (&event, &source, is_internal))
            .await?;
        if !notice.is_null() {
            return Ok(notice);
        }
        let key: Value = this.call("_session_key_for_source", [&source]).await?;
        let place = (&event, &source, &key);
        for step in ["_hm_pre_turn_intercepts", "_hm_authority_admission"] {
            let args = (&event, &source, &key, is_internal);
            if let Some(answer) = self.step(step, args).await? {
                return Ok(answer);
            }
        }
        this.call::<Value>("_hm_evict_idle_stale_agent", [&key])
            .await?;
        let is_running = async || {
            let Truth(is_running) = this.call("_is_session_running", [&key]).await?;
            Ok::<_, HermesError>(is_running)
        };
        if is_running().await? {
            let check = "gateway.run_inbound:evict_reaped_agent_off_loop";
            event.function::<Value>(check, (this, &key)).await?;
        }
        if is_running().await? {
            return reply(this, "_hm_handle_running_session_message", place).await;
        }
        if let Some(answer) = self.step("_hm_dispatch_idle_commands", place).await? {
            return Ok(answer);
        }
        if !is_internal && let Some(answer) = self.refuse_new_turn(&source, &key).await? {
            return Ok(answer);
        }
        let claim = this
            .part_of("_claim_active_session_slot", (&key, &source))
            .await?;
        let limit: Value = claim.value(1).await?;
        if !limit.is_null() {
            let key = text(&event, &key).await?;
            tracing::info!("Rejecting new active session {key}: max_concurrent_sessions reached");
            return Ok(limit);
        }
        let lease = claim.item(0).await?;
        let args = (&event, &source, is_internal, &key);
        let first = this.part_of("_hm_rescue_orphaned_fifo", args).await?;
        let Truth(is_internal) = first.value(2).await?;
        let turn = Turn {
            gateway: Gateway::of(self.call),
            event: first.item(0).await?.unwrap_or(event),
            source: first.item(1).await?.unwrap_or(source),
            key,
            is_internal,
        };
        self.claim(&turn, lease).await?;
        turn.run().await
    }

    /// Why a new turn cannot start now. An empty answer says nothing to the person.
    async fn refuse_new_turn(&self, source: &Live<'_>, key: &Value) -> Done<Option<Value>> {
        let this = &self.this;
        let check = this.part("_is_telegram_topic_root_lobby").await?;
        let thread = self.name("asyncio:to_thread");
        let Truth(is_lobby) = thread.call("", (check, source)).await?;
        if is_lobby {
            let remind = "_should_send_telegram_lobby_reminder";
            let Truth(reminds) = this.call(remind, [source]).await?;
            if !reminds {
                return Ok(Some(Value::Null));
            }
            return this
                .call("_telegram_topic_root_lobby_message", ())
                .await
                .map(Some);
        }
        if flag(this, "_external_drain_active").await? {
            let key = text(source, key).await?;
            tracing::info!("Refusing new turn for session {key} — external drain active.");
            let notice = self
                .say("gateway.busy.draining_maintenance", json!({}))
                .await?;
            return Ok(Some(notice));
        }
        Ok(None)
    }

    /// Takes the conversation before the agent is there. A second message in this time must not start another agent.
    async fn claim(&self, turn: &Turn<'_>, lease: Option<Live<'_>>) -> Done<()> {
        let this = &self.this;
        let state = this
            .part_of("_session_state", [&turn.key])
            .await?
            .part("turn")
            .await?;
        if lease.is_some() {
            state.set("lease", lease).await?;
        }
        state
            .set("agent", self.name("gateway.run:_AGENT_PENDING_SENTINEL"))
            .await?;
        state.set("event", &turn.event).await?;
        let now: f64 = self.name("time:time").call("", ()).await?;
        state.set("started_ts", now).await?;
        let clock = "hermes_cli.observability.shared_metrics_gateway:start_reply_clock";
        let named = json!({"internal": turn.is_internal});
        self.name(clock)
            .call_named::<Value>("", [&turn.source], named)
            .await?;
        this.call::<Value>("_persist_active_agents", ())
            .await
            .map(drop)
    }

    /// Gives the conversation its own model back after `/model --once` or `/moa`. With a turn, only when that turn
    /// still has the conversation.
    async fn restore_model(&self, key: &Value, turn: &Value) -> Done<()> {
        if !is_true(key) {
            return Ok(());
        }
        let Some(state) = self.state(key).await? else {
            return Ok(());
        };
        let conversation = state.part("conversation").await?;
        let Some(saved) = conversation.child("one_turn_restore").await? else {
            return Ok(());
        };
        if !saved.is_true().await? {
            return Ok(());
        }
        if !turn.is_null() {
            let Truth(is_current) = self
                .this
                .call("_is_session_run_current", (key, turn))
                .await?;
            if !is_current {
                return Ok(());
            }
        }
        conversation.set("one_turn_restore", Value::Null).await?;
        self.this
            .call::<Value>("_restore_session_model_override", (key, saved))
            .await?;
        let field = "_pending_model_notes";
        if let Some(notes) = self.this.child(field).await?
            && notes.is_one_of(&["builtins:dict"]).await?
        {
            let args = (key, MODEL_IS_BACK);
            return notes.call::<Value>("__setitem__", args).await.map(drop);
        }
        let notes = self.name("builtins:dict").part_of("", ()).await?;
        self.this.set(field, &notes).await?;
        notes
            .call::<Value>("__setitem__", (key, MODEL_IS_BACK))
            .await
            .map(drop)
    }
}
