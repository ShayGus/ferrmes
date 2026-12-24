//! The question "may I run this command?", as a card with buttons or as a text. It is all of
//! `gateway/platforms/base_exec_approval.py` of Hermes.
//!
//! A person must see the whole command to say yes. When the card cuts it and the full command cannot go out before
//! the card, only "Deny" is possible.

use serde_json::{Map, Value, json};

use super::{
    Result,
    objects::translated,
    values::{dictionary, is_true},
};
use crate::gateway::rules::{
    Call, Rule,
    live::Live,
    values::{AnyText, Dict, Tuple},
};

/// The function that a test of Hermes replaces to have a short time.
const TIMEOUT: &str = "gateway.platforms.base_exec_approval:approval_timeout_seconds";

macro_rules! text {
    ($name:literal, $key:literal) => {
        flow!(
            concat!("gateway.platforms.base_exec_approval:", $name),
            &[],
            |call| own_text(call, $key, json!({}))
        )
    };
}

pub(super) const RULES: &[Rule] = &[
    text!("ea_header_text", "header"),
    text!("ea_reason_label_text", "reason_label"),
    text!("ea_smart_deny_line_text", "smart_deny_line"),
    text!("ea_default_reason_text", "default_reason"),
    flow!(
        "gateway.platforms.base_exec_approval:ea_action_labels",
        &[],
        |call| async {
            let mut labels = Map::new();
            for choice in ["once", "session", "always", "deny"] {
                let label = own_text(call, &format!("action_{choice}"), json!({})).await?;
                labels.insert(choice.to_owned(), label.into());
            }
            Ok(labels)
        }
    ),
    flow!(
        "gateway.platforms.base_exec_approval:approval_timed_out_notice",
        &[],
        |call, window: Value| own_text(call, "timed_out_notice", json!({"window": window}))
    ),
    flow!(
        "gateway.platforms.base_exec_approval:approval_timeout_seconds",
        &[],
        |call| async {
            let timeout = Live::name(call, "approval.context:_get_approval_timeout");
            timeout.call::<Value>("", json!([])).await
        }
    ),
    flow!(
        "gateway.platforms.base_exec_approval:format_approval_window",
        &[],
        |call, seconds: Value| window(call, seconds)
    ),
    flow!(
        "gateway.platforms.base_exec_approval:format_approval_deadline_line",
        &[],
        |call, timeout_s: Value| deadline(call, timeout_s)
    ),
    flow!(
        "gateway.platforms.base_exec_approval:format_approval_timed_out_notice",
        &[],
        |call, timeout_s: Value| timed_out(call, timeout_s)
    ),
    plain!(
        "gateway.platforms.base_exec_approval:code_fence",
        &[],
        |_call, command: String| fence(&command)
    ),
    flow!(
        "gateway.platforms.base_exec_approval:fit_fenced",
        &[],
        |call, command: String| async {
            let fit = Live::argument(call, "fit");
            let mut search = FenceSearch::of(&command);
            while let Some(fence) = search.next() {
                let start: String = fit.call("", [fence]).await?;
                search.note(&start);
            }
            let shown: String = fit.call("", [search.last()]).await?;
            let fence = fence(&shown);
            Ok(Tuple {
                items: (shown, fence),
            })
        }
    ),
    flow!(
        "gateway.platforms.base_exec_approval:exec_approval_cmd_budget",
        &[],
        |call, description: String, smart_denied: Value| async {
            let card = Card::of(call, "adapter").await?;
            card.room(&description, is_true(&smart_denied)).await
        }
    ),
    flow!(
        "gateway.platforms.base_exec_approval:render_exec_approval",
        &[],
        |call,
         command: String,
         description: AnyText,
         smart_denied: Value,
         full_command_shown: Value| async {
            let card = Card::of(call, "adapter").await?;
            let (is_risky, is_shown) = (is_true(&smart_denied), is_true(&full_command_shown));
            let card = card.write(&command, description.0, is_risky, is_shown);
            Ok(Tuple { items: card.await? })
        }
    ),
    flow!(
        "gateway.platforms.base_exec_approval:card_shows_whole_command",
        &[],
        |call,
         chat_id: Value,
         session_key: Value,
         request_id: Value,
         command: String,
         metadata: Option<Dict>,
         truncated: Value| async {
            let request = json!([session_key, request_id]);
            let metadata = metadata.unwrap_or_default().0;
            Card::of(call, "adapter")
                .await?
                .shows_all(&chat_id, &request, &command, metadata, is_true(&truncated))
                .await
        }
    ),
    flow!(
        "gateway.platforms.base_exec_approval:send_cannot_prove_whole",
        &[],
        |call, chat_id: Value, content: String| async {
            may_lose_the_end(&Live::argument(call, "adapter"), &chat_id, &content).await
        }
    ),
    flow!(
        "gateway.platforms.base_exec_approval:send_full_command",
        &[],
        |call, chat_id: Value, command: String, metadata: Option<Dict>| async {
            let metadata = metadata.unwrap_or_default().0;
            send_command(
                &Live::argument(call, "adapter"),
                &chat_id,
                &command,
                metadata,
            )
            .await
        }
    ),
];

/// One of the texts of the question, in the language of the person.
pub(super) async fn own_text(call: &Call, key: &str, values: Value) -> Result<String> {
    let translate = Live::name(call, "agent.i18n:t");
    translated(&translate, &format!("gateway.exec_approval.{key}"), values).await
}

/// A time such as "5 minutes".
async fn window(call: &Call, seconds: Value) -> Result<String> {
    let window = Live::name(call, "approval.context:format_approval_window");
    window.call("", json!([seconds])).await
}

/// The last line of each question: without an answer, the command does not run.
pub(super) async fn deadline(call: &Call, seconds: Value) -> Result<String> {
    let window = window(call, seconds).await?;
    own_text(call, "deadline", json!({"window": window})).await
}

/// The last line, with the time from the settings.
pub(super) async fn own_deadline(call: &Call) -> Result<String> {
    let seconds = Live::name(call, TIMEOUT).call("", json!([])).await?;
    deadline(call, seconds).await
}

pub(super) async fn timed_out(call: &Call, seconds: Value) -> Result<String> {
    let window = window(call, seconds).await?;
    own_text(call, "timed_out_notice", json!({"window": window})).await
}

/// The marks around a block of code. The text cannot end the block itself.
pub(super) fn fence(text: &str) -> String {
    let longest = text.split(|letter| letter != '`').map(str::len).max();
    "`".repeat(longest.unwrap_or_default().max(2) + 1)
}

/// Looks for the fence of a command that a card cuts. A longer fence has less room, and the shorter start of the
/// command can need a shorter fence.
pub(super) struct FenceSearch {
    low: usize,
    high: usize,
}

impl FenceSearch {
    pub(super) fn of(command: &str) -> Self {
        let (low, high) = (3, fence(command).len());
        Self { low, high }
    }

    /// The fence to try now, as long as there is more than one.
    pub(super) fn next(&self) -> Option<String> {
        (self.low < self.high).then(|| "`".repeat(self.middle()))
    }

    const fn middle(&self) -> usize {
        usize::midpoint(self.low, self.high)
    }

    /// `start` is the longest start of the command that fits next to the fence that [`Self::next`] gave.
    pub(super) fn note(&mut self, start: &str) {
        let middle = self.middle();
        if fence(start).len() <= middle {
            self.high = middle;
        } else {
            self.low = middle + 1;
        }
    }

    /// The fence that fits.
    pub(super) fn last(&self) -> String {
        "`".repeat(self.low)
    }
}

/// The start of a command that a card shows in any case. A long reason gets shorter for it.
const SHORTEST_COMMAND: i64 = 120;

/// How an adapter writes its card.
pub(super) struct Card<'a> {
    call: &'a Call,
    adapter: Live<'a>,
    /// The size of a card. Without one, only the command has a limit.
    most: Option<i64>,
}

impl<'a> Card<'a> {
    /// `argument` is the name of the adapter in the arguments.
    pub(super) async fn of(call: &'a Call, argument: &str) -> Result<Self> {
        let adapter = Live::argument(call, argument);
        let most: Option<i64> = adapter.field("_EA_CARD_CAP").await?;
        Ok(Self {
            call,
            adapter,
            most: most.filter(|most| *most != 0),
        })
    }

    async fn size(&self, text: &str) -> Result<i64> {
        self.adapter.call("message_len_fn", json!([text])).await
    }

    async fn part(&self, name: &str) -> Result<String> {
        self.adapter.field(name).await
    }

    async fn escaped(&self, text: &str) -> Result<String> {
        self.adapter.call("_ea_escape", json!([text])).await
    }

    async fn cut(&self, text: &str, most: i64) -> Result<String> {
        self.adapter.call("_ea_fit", json!([text, most])).await
    }

    /// The room for the command.
    /// It is `gateway.platforms.base_exec_approval:exec_approval_cmd_budget` of Hermes.
    pub(super) async fn room(&self, reason: &str, is_risky: bool) -> Result<i64> {
        let Some(most) = self.most else {
            return self.adapter.field("_EA_CMD_BUDGET").await;
        };
        let mut rest = String::new();
        for part in [
            "_EA_HEADER",
            "_EA_CODE_OPEN",
            "_EA_CODE_CLOSE",
            "_EA_REASON_LABEL",
        ] {
            rest += &self.part(part).await?;
        }
        rest += &self.escaped(reason).await?;
        rest += "...";
        rest += &self.deadline().await?;
        if is_risky {
            rest += &self.part("_EA_SMART_DENY_LINE").await?;
        }
        Ok((most - self.size(&rest).await?).max(0))
    }

    async fn deadline(&self) -> Result<String> {
        self.adapter.call("_ea_deadline_line", json!([])).await
    }

    /// The room that the adapter gives. An adapter can have an own rule.
    async fn own_room(&self, reason: &str, is_risky: bool) -> Result<i64> {
        let args = json!([reason, is_risky]);
        self.adapter.call("_exec_approval_cmd_budget", args).await
    }

    /// Whether the person can read the whole command. A request begins with only "Deny", and this ends here. When the
    /// card cuts the command, all of it goes out before the card. It is
    /// `gateway.platforms.base_exec_approval:card_shows_whole_command` of Hermes.
    pub(super) async fn shows_all(
        &self,
        chat: &Value,
        request: &Value,
        command: &str,
        metadata: Map<String, Value>,
        is_cut: bool,
    ) -> Result<bool> {
        let limit = Live::name(
            self.call,
            "approval.gate:restrict_gateway_approval_card_to_deny",
        );
        if is_cut {
            // The second card of a request begins with only "Deny" too.
            limit.run("", request).await?;
            if !send_command(&self.adapter, chat, command, metadata).await? {
                return Ok(false);
            }
        }
        let is_free = json!({"restricted": false});
        limit.run_named("", request, is_free).await?;
        Ok(true)
    }

    /// The text of the card, and whether it cuts the command. `is_shown` says that the chat has the full command
    /// already.
    pub(super) async fn write(
        &self,
        command: &str,
        mut reason: String,
        is_risky: bool,
        is_shown: bool,
    ) -> Result<(String, bool)> {
        let most: Option<i64> = self.adapter.field("_EA_REASON_BUDGET").await?;
        if let Some(most) = most.filter(|most| *most != 0) {
            reason = self.cut(&reason, most).await?;
        }
        let key = if is_shown {
            "truncated_full_above"
        } else {
            "truncated_deny_only"
        };
        let total = super::python_text::len(command);
        let notice = own_text(self.call, key, json!({"total": total})).await?;
        let notice = format!("\n\n{}", self.escaped(&notice).await?);
        let notice_size = self.size(&notice).await?;
        if self.most.is_some() {
            // The reason gets shorter first. The last line and the notice always stay.
            let room = self.own_room("", is_risky).await? - notice_size;
            let most = (room - SHORTEST_COMMAND - 3).max(0);
            reason = self.cut(&reason, most).await?;
        }
        let room = self.own_room(&reason, is_risky).await?;
        let fit = async |fence: String| {
            let longer = i64::try_from(fence.len()).unwrap_or(i64::MAX) - 3;
            let room = room - 2 * longer;
            let shown = self.cut(command, room).await?;
            if shown == command {
                return Ok(shown);
            }
            let least = if self.most.is_some() {
                0
            } else {
                room.div_euclid(2)
            };
            self.cut(command, (room - notice_size).max(least)).await
        };
        let mut search = FenceSearch::of(command);
        while let Some(fence) = search.next() {
            search.note(&fit(fence).await?);
        }
        let shown = fit(search.last()).await?;
        let fence = fence(&shown);
        let is_cut = shown != command;
        let open = self.part("_EA_CODE_OPEN").await?;
        let close = self.part("_EA_CODE_CLOSE").await?;
        let mut text = self.part("_EA_HEADER").await?;
        text += &open.replacen("```", &fence, 1);
        text += &self.escaped(&shown).await?;
        text += &close.replacen("```", &fence, 1);
        text += &self.part("_EA_REASON_LABEL").await?;
        text += &self.escaped(&reason).await?;
        if is_cut {
            text += &notice;
        }
        text += &self.deadline().await?;
        if is_risky {
            text += &self.part("_EA_SMART_DENY_LINE").await?;
        }
        Ok((text, is_cut))
    }
}

/// Whether `send` can lose the end of the text and still say that all is well.
pub(super) async fn may_lose_the_end(
    adapter: &Live<'_>,
    chat: &Value,
    content: &str,
) -> Result<bool> {
    let most: Option<usize> = adapter.known_field("MAX_SPLIT_MESSAGES").await?;
    let size = || adapter.part_of("message_len_fn_for_chat", json!([chat]));
    if let Some(most) = most.filter(|most| *most != 0) {
        let written: String = adapter.call("format_message", [content]).await?;
        let limit: Value = adapter.field("MAX_MESSAGE_LENGTH").await?;
        let size = json!({"len_fn": size().await?});
        let parts: Vec<Value> = adapter
            .call_named("truncate_message", json!([written, limit]), size)
            .await?;
        if parts.len() > most {
            return Ok(true);
        }
    }
    let does_report: Option<Value> = adapter.known_field("reports_partial_delivery").await?;
    if does_report.is_none_or(|does_report| is_true(&does_report)) {
        return Ok(false);
    }
    let written: String = adapter.call("format_message", [content]).await?;
    let size: i64 = size().await?.call("", [written]).await?;
    let most: i64 = adapter
        .call("max_message_length_for_chat", json!([chat]))
        .await?;
    Ok(size > most)
}

/// Sends the full command before a card that cuts it. Says whether the chat has all of it.
async fn send_command(
    adapter: &Live<'_>,
    chat: &Value,
    command: &str,
    mut metadata: Map<String, Value>,
) -> Result<bool> {
    if command.contains("```") {
        return Ok(false);
    }
    let content = format!("```\n{command}\n```");
    if may_lose_the_end(adapter, chat, &content).await? {
        return Ok(false);
    }
    metadata.insert("_interim_send".to_owned(), true.into());
    let args = json!([chat, content]);
    let result = adapter.make_named("send", args, json!({"metadata": metadata}));
    let Some(result) = result.await? else {
        return Ok(false);
    };
    let raw: Option<Value> = result.known_field("raw_response").await?;
    let is_cut = raw.as_ref().and_then(dictionary).is_some_and(|raw| {
        let has = |name| raw.get(name).is_some_and(is_true);
        has("warnings") || has("partial_overflow")
    });
    let is_sent: Option<Value> = result.known_field("success").await?;
    Ok(is_sent.is_some_and(|is_sent| is_true(&is_sent)) && !is_cut)
}
