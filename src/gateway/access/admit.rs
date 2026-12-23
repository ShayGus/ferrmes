//! The checks of a message before Hermes works on it: a known profile, a channel that the bot reads, a person who may
//! write, and no pause of all work. It is a part of `gateway/run_inbound.py` of Hermes.

use serde_json::{Value, json};

use super::{
    adapters::{Gateway, flag, text},
    ask::{Done, except, is_a},
};
use crate::gateway::rules::{
    Rule,
    live::Live,
    values::{Truth, Tuple, is_true},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "gateway.run_inbound:GatewayInboundMixin._hm_admit_event",
        &[],
        |call| {
            let event = Live::argument(&call, "event");
            let admitted = Gateway::of(&call).admit(event).await;
            admitted.map(|admitted| json!(admitted.map(|items| Tuple { items })))
        }
    ),
    function!(
        "gateway.run_inbound:GatewayInboundMixin._hm_estop_turn_allowed",
        &[],
        |call| {
            let [event, source] = ["event", "source"].map(|name| Live::argument(&call, name));
            Gateway::of(&call).works_in_a_pause(&event, &source).await
        }
    ),
    function!(
        "gateway.run_inbound:GatewayInboundMixin._hm_estop_gate",
        &[],
        |call| {
            let [event, source] = ["event", "source"].map(|name| Live::argument(&call, name));
            let Truth(is_internal) = call.get("is_internal")?;
            if is_internal {
                Ok(Value::Null)
            } else {
                Gateway::of(&call).pause(&event, &source).await
            }
        }
    ),
];

/// The event, where it comes from, and whether Hermes itself made it.
type Admitted<'a> = Option<(Live<'a>, Live<'a>, bool)>;

impl<'a> Gateway<'a> {
    /// The first checks of a message. A plugin can change the message. `None` means that Hermes drops it.
    async fn admit(&self, event: Live<'a>) -> Done<Admitted<'a>> {
        let source = event.part("source").await?;
        // This task has the variables of the message that started it. They can belong to another person.
        let reset = self.name("gateway.session_context:reset_session_vars");
        if except(reset.call::<Value>("", ()).await)?.is_err() {
            tracing::debug!("reset_session_vars failed at handler entry");
        }
        if self.has_profiles().await? {
            self.this.call::<Value>("_canonicalize", [&source]).await?;
        }
        let is_rejected: Option<Value> = source.known_field("profile_route_rejected").await?;
        if is_rejected == Some(true.into()) {
            let bot = except(self.this.make("_intake_adapter_for", [&source]).await)?;
            let drop = self.name("gateway.parked_route_refusal:drop_rejected_route");
            drop.call::<Value>("", (bot.unwrap_or_default(), &source))
                .await?;
            return Ok(None);
        }
        let is_internal = flag(&event, "internal").await?;
        if !is_internal && self.is_ignored(&source).await? {
            return Ok(None);
        }
        // The queue of the conversation already has the place of a message that Hermes works on now.
        if !is_internal
            && flag(&self.this, "_startup_restore_in_progress").await?
            && !flag(&event, "_hermes_startup_restore_replay").await?
        {
            let turn = self.name("gateway.session_ingress:executing_admission");
            let Truth(has_place) = turn.call("get", ()).await?;
            if !has_place {
                self.this
                    .call::<Value>("_queue_startup_restore_event", [&event])
                    .await?;
                return Ok(None);
            }
        }
        if is_internal {
            return Ok(Some((event, source, true)));
        }
        if flag(&event, "_fifo_only").await? {
            return Ok(Some((event, source, false)));
        }
        self.this
            .call::<Value>("_scale_to_zero_note_real_inbound", ())
            .await?;
        let asked = self
            .this
            .make("_hm_pre_gateway_dispatch_hook", (event, source));
        let Some(event) = asked.await? else {
            return Ok(None);
        };
        let source = event.part("source").await?;
        // The rights come from files of the profile, and a thread reads them.
        let home: Value = self
            .this
            .call("_authorization_home_for_source", [&source])
            .await?;
        let read = self.name("gateway.profile_scope_prefetch:prefetched_profile_scopes");
        let is_welcome = self.is_welcome(&event, &source);
        let is_welcome = read.within("", [[home]], is_welcome).await?;
        Ok(is_welcome.then_some((event, source, false)))
    }

    /// A Slack channel that the settings of this bot leave out.
    async fn is_ignored(&self, source: &Live<'_>) -> Done<bool> {
        let app: Option<Value> = source.known_field("platform").await?;
        if app.is_none_or(|app| app.get("v") != Some(&json!("slack"))) {
            return Ok(false);
        }
        let bot = except(self.this.make("_intake_adapter_for", [source]).await)?;
        let chat: Option<Value> = source.known_field("chat_id").await?;
        let config = self.this.child("config").await?;
        let check = self.name("gateway.run:_is_slack_ignored_channel");
        let args = (config, &chat, bot.unwrap_or_default());
        let Truth(is_ignored) = check.call("", args).await?;
        if is_ignored {
            let chat = text(source, &chat.unwrap_or_default()).await?;
            tracing::info!("Dropping Slack message from configured ignored channel {chat}");
        }
        Ok(is_ignored)
    }

    /// Whether the sender may write to this bot. A stranger can get a code or a refusal.
    async fn is_welcome(&self, event: &Live<'_>, source: &Live<'_>) -> Done<bool> {
        let Truth(may_write) = self
            .this
            .call("_is_user_authorized_for_source", [source])
            .await?;
        if !may_write {
            self.turn_away(source).await?;
            return Ok(false);
        }
        // A message that waited behind another one already paid for its place in a talk of bots.
        if flag(event, "_bot_loop_admitted").await? {
            return Ok(true);
        }
        let Truth(is_bot_welcome) = self
            .this
            .call("_admit_bot_message_for_source", [source])
            .await?;
        if !is_bot_welcome {
            return Ok(false);
        }
        let Truth(is_chain_welcome) = self.this.call("_admit_bot_chain", [event]).await?;
        Ok(is_chain_welcome)
    }

    async fn turn_away(&self, source: &Live<'_>) -> Done<()> {
        let app = text(source, &source.field("platform.value").await?).await?;
        let person: Value = source.field("user_id").await?;
        if person.is_null() {
            // A message of the app itself or of a channel has no sender.
            tracing::debug!("Ignoring message with no user_id from {app}");
            return Ok(());
        }
        let person = text(source, &person).await?;
        // Only a person in a private chat gets an answer.
        let is_private = source.field::<Value>("chat_type").await? == "dm";
        let mut behavior = Value::Null;
        let can_answer = is_private && !flag(source, "is_bot").await?;
        if can_answer {
            let named = json!({"profile": source.field::<Value>("profile").await?});
            let platform: Value = source.field("platform").await?;
            let ask = "_get_unauthorized_dm_behavior";
            behavior = self.this.call_named(ask, [platform], named).await?;
        }
        let method = match behavior.as_str() {
            Some("pair") => "_hm_offer_pairing_code",
            Some("decline") => "_hm_send_unauthorized_decline",
            _ if can_answer => "_hm_report_ignored_dm",
            _ => "",
        };
        if method != "_hm_report_ignored_dm" {
            tracing::warn!("Unauthorized user: {person} on {app}");
        }
        if !method.is_empty() {
            self.this.call::<Value>(method, [source]).await?;
        }
        Ok(())
    }

    /// The answer to a message while the owner stopped all work. `None` means that the message goes on, and an empty
    /// text means that nobody gets an answer.
    async fn pause(&self, event: &Live<'_>, source: &Live<'_>) -> Done<Value> {
        let ask = self.name("agent.estop:paused_reply");
        let notice: Value = match ask.call("", ()).await {
            Err(error) if is_a(event, &error, &["builtins:ImportError"]).await? => Value::Null,
            notice => notice?,
        };
        if notice.is_null() {
            return Ok(notice);
        }
        let Truth(may_go) = self
            .this
            .call("_hm_estop_turn_allowed", (event, source))
            .await?;
        if may_go {
            return Ok(Value::Null);
        }
        if is_true(&self.this.call("_mute_drops", [event]).await?) {
            return Ok("".into());
        }
        if flag(event, "_heartbeat_session_id").await? {
            tracing::debug!("Heartbeat turn dropped by global emergency stop");
            return Ok("".into());
        }
        let app: Option<Value> = source.known_field("platform.value").await?;
        let app = text(source, &app.unwrap_or_else(|| "unknown".into())).await?;
        let chat: Option<Value> = source.known_field("chat_id").await?;
        let chat = chat.filter(is_true).unwrap_or_else(|| "unknown".into());
        let chat = text(source, &chat).await?;
        tracing::info!("Gateway turn paused by global emergency stop (platform={app} chat={chat})");
        Ok(notice)
    }

    /// In a pause, commands and answers for work that already runs still come through. Only new work waits.
    async fn works_in_a_pause(&self, event: &Live<'_>, source: &Live<'_>) -> Done<bool> {
        let is_command = async {
            let command: Value = event.call("get_command", ()).await?;
            let find = self.name("hermes_cli.commands:resolve_command");
            Ok(is_true(&command) && find.make("", [command]).await?.is_some())
        };
        if except(is_command.await)?.unwrap_or_default() {
            return Ok(true);
        }
        let is_waited_for = async {
            let key: Value = self.this.call("_session_key_for_source", [source]).await?;
            let state = self.this.make("_peek_session_state", [&key]).await?;
            if let Some(state) = state
                && is_true(&state.field("persistent.update_prompt_pending").await?)
                && !is_true(&self.this.call("_hm_update_reply_refused", [event]).await?)
            {
                return Ok(true);
            }
            if is_true(&self.this.call("_is_session_running", [&key]).await?) {
                return Ok(true);
            }
            let waiting = self.name("approval.slash_confirm:get_pending");
            if is_true(&waiting.call("", [&key]).await?) {
                return Ok(true);
            }
            let waiting = self.name("approval.gate:has_blocking_approval");
            let Truth(is_waiting) = waiting.call("", [&key]).await?;
            Ok(is_waiting)
        };
        Ok(except(is_waited_for.await)?.unwrap_or_default())
    }
}
