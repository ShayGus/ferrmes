//! The fields of the Python object. Each name is the one of Hermes without the first `_`.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::{
    delivery::values::is_true,
    rules::{Call, Needs, values::Tuple},
};

/// A `set` with the numbers of messages. Most are texts, but a chat app can use other values.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
pub(super) struct Ids {
    #[serde(rename = "$set")]
    pub(super) items: Vec<Value>,
    #[serde(default)]
    frozen: bool,
}

impl Ids {
    pub(super) fn add(&mut self, id: Value) {
        if !self.items.contains(&id) {
            self.items.push(id);
        }
    }

    pub(super) fn remove(&mut self, ids: &[Value]) {
        self.items.retain(|id| !ids.contains(id));
    }

    pub(super) fn from(ids: Vec<Value>) -> Self {
        let mut all = Self::default();
        for id in ids {
            all.add(id);
        }
        all
    }
}

/// The number and the start time of the last finished message, its text, and all messages that it replaced.
pub(super) type LastSegment = Tuple<(Value, Option<f64>, String, Ids)>;

/// The names of the state that a new object does not have.
const NOT_OF_A_NEW_OBJECT: [&str; 5] = [
    "_MAX_FLOOD_STRIKES",
    "_MIN_NEW_MSG_CHARS",
    "_draft_id_counter",
    "_len_fn",
    "_safe_limit",
];

macro_rules! state {
    ($($(#[$comment:meta])* $name:ident: $type:ty = $python:literal,)*) => {
        #[derive(Clone, Debug, Default, PartialEq)]
        pub(super) struct State {
            $($(#[$comment])* pub(super) $name: $type,)*
        }

        pub(super) const NEEDS: &[&str] = &[
            $($python,)*
            "__class__.__mro__",
            "agent.redact:_PREFIX_SUBSTRINGS",
            "builtins:len",
            "builtins:list",
            "builtins:setattr",
            "builtins:str",
            "gateway.platforms.base:BasePlatformAdapter",
            "gateway.platforms.base:utf16_len",
            "plugins.platforms.matrix.adapter:_utf8_len",
            "gateway.stream_consumer:asyncio",
            "gateway.stream_consumer:time",
            "gateway.stream_consumer:_DONE",
            "gateway.stream_consumer:_NEW_SEGMENT",
            "gateway.stream_consumer:_COMMENTARY",
            "gateway.stream_consumer:_TOOL_PROGRESS",
            "gateway.stream_consumer:_FINAL_TEXT",
            "gateway.stream_consumer:_FLUSH",
            "gateway.stream_consumer:_APPROVAL_BOUNDARY",
            "gateway.stream_consumer:_REOPEN_SEED",
            "gateway.stream_consumer_ceiling:send_reply_as_file",
            "gateway.stream_consumer_redact:redact_for_egress",
            "gateway.stream_consumer_transport:inspect",
            "gateway.stream_consumer_transport:time",
            "hermes_cli.observability.shared_metrics_gateway:stop_reply_clock",
        ];

        impl State {
            /// `None` means that a field has a value that Rust does not know, such as an object of a test.
            pub(super) fn of(call: &Call) -> Option<Self> {
                Some(Self { $($name: {
                    let unknown = |_: &_| tracing::debug!(field = $python, "Rust does not know this value");
                    call.maybe($python).inspect_err(unknown).ok()?.unwrap_or_default()
                },)* })
            }

            /// The fields that are not the same as in `old`.
            #[expect(clippy::float_cmp, reason = "a number that nobody changed is exactly the same")]
            pub(super) fn changes(&self, old: &Self) -> Map<String, Value> {
                let mut changes = Map::new();
                $(if self.$name != old.$name {
                    changes.insert(concat!("self.", $python).to_owned(), json!(self.$name));
                })*
                changes
            }

            /// The fields of the object itself. The others belong to its class or to its settings, or come later.
            pub(super) fn fields(&self) -> Map<String, Value> {
                let mut fields = Map::new();
                $(if !NOT_OF_A_NEW_OBJECT.contains(&$python) && !$python.starts_with("cfg.") {
                    fields.insert($python.to_owned(), json!(self.$name));
                })*
                fields
            }

            /// Takes the fields that Python changed.
            pub(super) fn update(&mut self, needs: &Needs) {
                $(if let Some(value) = needs.get($python) {
                    match serde_json::from_str(value.get()) {
                        Ok(value) => self.$name = value,
                        Err(error) => tracing::warn!("Unknown value of {}: {error}", $python),
                    }
                })*
            }
        }
    };
}

state! {
    chat_id: Value = "chat_id",
    /// The thread of the chat and other things that the adapter needs.
    metadata: Value = "metadata",
    initial_reply_to_id: Value = "_initial_reply_to_id",
    turn_id: Value = "_turn_id",
    on_new_message: Value = "_on_new_message",
    on_before_finalize: Value = "_on_before_finalize",
    run_still_current: Value = "_run_still_current",
    // The settings.
    buffer_threshold: i64 = "cfg.buffer_threshold",
    cursor: String = "cfg.cursor",
    /// Shows nothing before the answer is complete.
    buffer_only: bool = "cfg.buffer_only",
    /// After so many seconds, a new message replaces the live one. Then its time is that of the end.
    fresh_final_after_seconds: Option<f64> = "cfg.fresh_final_after_seconds",
    transport: Option<String> = "cfg.transport",
    chat_type: Option<String> = "cfg.chat_type",
    adapter_requires_finalize: bool = "_adapter_requires_finalize",
    max_flood_retry_seconds: f64 = "_max_fallback_flood_retry_seconds",
    max_flood_strikes: i64 = "_MAX_FLOOD_STRIKES",
    min_new_message: usize = "_MIN_NEW_MSG_CHARS",
    len_fn: Value = "_len_fn",
    /// The longest message, with room for the cursor.
    safe_limit: i64 = "_safe_limit",
    // The message now.
    message_id: Value = "_message_id",
    message_created_ts: Option<f64> = "_message_created_ts",
    /// The text of the message. After a cut, it is only the text after the cut.
    accumulated: String = "_accumulated",
    /// All text of this part of the answer.
    stream_ledger: String = "_stream_ledger",
    /// The start of the text that cannot become a secret any more, see `secrets.rs`.
    redacted_prefix: String = "_redacted_prefix",
    settled_for: String = "_settled_for",
    last_sent_text: String = "_last_sent_text",
    /// Edits do not work any more. The rest goes out as a new message.
    fallback_final_send: bool = "_fallback_final_send",
    fallback_prefix: String = "_fallback_prefix",
    fallback_preserve_partial: bool = "_fallback_preserve_partial_messages",
    segment_message_ids: Ids = "_segment_preview_message_ids",
    preview_uncertain: bool = "_preview_uncertain",
    tool_progress_lines: Vec<String> = "_tool_progress_lines",
    tool_progress_active: bool = "_tool_progress_active",
    // What the gateway reads after the end.
    final_response_sent: bool = "_final_response_sent",
    final_content_delivered: bool = "_final_content_delivered",
    delivered_final_text: Option<String> = "_delivered_final_text",
    turn_split_delivery: bool = "_turn_split_delivery",
    delivery_ambiguous: bool = "_delivery_ambiguous",
    delivery_uncertain: bool = "_delivery_uncertain",
    // The whole turn.
    preview_message_ids: Ids = "_preview_message_ids",
    already_sent: bool = "_already_sent",
    edit_supported: bool = "_edit_supported",
    last_edit_time: f64 = "_last_edit_time",
    last_edit_overflowed: bool = "_last_edit_overflowed",
    flood_strikes: i64 = "_flood_strikes",
    current_edit_interval: f64 = "_current_edit_interval",
    delivered_commentary: Vec<String> = "_delivered_commentary_texts",
    delivered_segments: Vec<String> = "_delivered_segment_texts",
    last_segment: Option<LastSegment> = "_last_segment_delivery",
    superseded_reply_ids: Ids = "_superseded_reply_ids",
    in_think_block: bool = "_in_think_block",
    think_buffer: String = "_think_buffer",
    before_finalize_notified: bool = "_before_finalize_notified",
    // The transports: a draft that the chat app animates, or a stream of its own.
    use_draft_streaming: bool = "_use_draft_streaming",
    draft_id: Value = "_draft_id",
    draft_id_counter: i64 = "_draft_id_counter",
    draft_failures: i64 = "_draft_failures",
    draft_retry_until: f64 = "_draft_retry_until",
    /// The connector may not write to this chat, so this turn sends nothing more.
    egress_declined: bool = "_egress_declined",
    use_native_streaming: bool = "_use_native_streaming",
    native_stream_opened: bool = "_native_stream_opened",
    native_last_pushed_len: usize = "_native_last_pushed_len",
    boundary_placeholder: Option<String> = "_boundary_placeholder",
    boundary_reason: Option<String> = "_boundary_reason",
    boundary_reopen: bool = "_boundary_reopen",
    awaiting_reopen: bool = "_awaiting_reopen_after_boundary",
    reopen_seeded_eagerly: bool = "_reopen_seeded_eagerly",
    // A very long answer goes out as a file.
    ceiling_ids: Option<Ids> = "_ceiling_ids",
    ceiling_unknown: usize = "_ceiling_unknown",
    ceiling_hit: bool = "_ceiling_hit",
    handoff_failed: bool = "_handoff_failed",
    handoff_final: Option<String> = "_handoff_final",
    handoff_consumed: i64 = "_handoff_consumed",
    handoff_live: Option<Tuple<(Value, String)>> = "_handoff_live",
    handoff_due: bool = "_handoff_due",
}

impl State {
    /// Starts a new message.
    /// It is `gateway.stream_consumer:GatewayStreamConsumer._reset_message_state` of Hermes.
    pub(super) fn reset_message(&mut self) {
        self.message_id = Value::Null;
        self.message_created_ts = None;
        self.accumulated.clear();
        self.stream_ledger.clear();
        self.redacted_prefix.clear();
        self.settled_for.clear();
        self.last_sent_text.clear();
        self.fallback_final_send = false;
        self.fallback_prefix.clear();
        self.fallback_preserve_partial = false;
        self.segment_message_ids = Ids::default();
        self.preview_uncertain = false;
        self.tool_progress_lines.clear();
        self.tool_progress_active = false;
        self.clear_final();
        self.reset_ceiling();
    }

    /// The answer is not in the chat yet.
    /// It is `gateway.stream_consumer:GatewayStreamConsumer._clear_turn_final_flags` of Hermes.
    pub(super) fn clear_final(&mut self) {
        self.final_response_sent = false;
        self.final_content_delivered = false;
        self.delivered_final_text = None;
        self.turn_split_delivery = false;
        self.delivery_ambiguous = false;
        self.delivery_uncertain = false;
    }

    /// It is `gateway.stream_consumer_ceiling:StreamCeilingMixin._reset_ceiling` of Hermes.
    fn reset_ceiling(&mut self) {
        self.ceiling_ids = Some(Ids::default());
        self.ceiling_unknown = 0;
        self.ceiling_hit = false;
        self.handoff_failed = false;
        self.handoff_final = None;
        self.handoff_consumed = 0;
        self.handoff_live = Some(Tuple {
            items: (Value::Null, String::new()),
        });
        self.handoff_due = false;
    }

    /// The numbers of the messages that the final text replaces.
    /// It is `gateway.stream_consumer_transport:StreamTransportMixin._stale_preview_ids` of Hermes.
    pub(super) fn old_messages(&self, is_segment_only: bool) -> Ids {
        let (mut ids, id) = if is_segment_only {
            let id = Value::from(super::text_of(&self.message_id));
            (self.segment_message_ids.clone(), id)
        } else {
            (self.preview_message_ids.clone(), self.message_id.clone())
        };
        if super::is_real_id(&self.message_id) {
            ids.add(id);
        }
        ids
    }

    /// The chat has a new message for this text.
    /// It is `gateway.stream_consumer_transport:StreamTransportMixin._track_preview_id` of Hermes.
    pub(super) fn track(&mut self, id: &Value) {
        if super::is_real_id(id) {
            let id = Value::from(super::text_of(id));
            self.preview_message_ids.add(id.clone());
            self.segment_message_ids.add(id);
        }
    }

    /// No edits any more: at the end, a new message gets the text that is missing.
    /// It is `gateway.stream_consumer_transport:StreamTransportMixin._enter_fallback_mode` of Hermes.
    pub(super) fn stop_edits(&mut self, shown: String) {
        self.fallback_prefix = shown;
        self.fallback_final_send = true;
        self.edit_supported = false;
        self.already_sent = true;
    }

    /// It is `gateway.stream_consumer_transport:StreamTransportMixin._close_native_state` of Hermes.
    pub(super) fn close_native(&mut self) {
        self.native_stream_opened = false;
        self.native_last_pushed_len = 0;
    }

    /// The rest of the answer goes out as one message.
    /// It is `gateway.stream_consumer_transport:StreamTransportMixin._degrade_native_to_buffered_send` of Hermes.
    pub(super) fn leave_native(&mut self) {
        self.use_native_streaming = false;
        self.close_native();
        self.buffer_only = true;
    }

    /// It is `gateway.stream_consumer:GatewayStreamConsumer._reopen_seed_pending` of Hermes.
    pub(super) fn may_reopen(&self) -> bool {
        self.use_native_streaming && self.awaiting_reopen && !self.native_stream_opened
    }

    pub(super) fn has_reply(&self) -> bool {
        is_true(&self.initial_reply_to_id)
    }
}

/// The methods that Rust calls inside. When a test replaces one of them, Python does the work.
pub(super) const METHODS: &[&str] = &[
    "_abandon_native_stream",
    "_adopt_final_text",
    "_clean_for_display",
    "_continuation_text",
    "_deliver_commentary",
    "_edit_existing",
    "_edit_message",
    "_end_segment",
    "_finalize_turn",
    "_first_send",
    "_notify_new_message",
    "_push_update",
    "_send_commentary",
    "_send_empty_fallback_final",
    "_send_fallback_final",
    "_send_or_edit",
    "_split_first_send",
    "_split_text_chunks",
    "_start_transports",
    "_truncate_for_stream",
    "_try_fresh_final",
    "_visible_prefix",
];
