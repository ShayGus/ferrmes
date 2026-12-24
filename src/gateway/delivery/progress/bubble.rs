//! The message of a chat that gets one line for each tool. A long list goes on in a new message.
//!
//! A chat app can refuse an edit because there were too many, and says how long to wait. Then nothing goes out in that
//! time, and the list grows here. What is only here is "owed": it goes out after the wait, also when no other tool
//! starts.

use serde_json::{Value, json};

use super::{CLOCK, MODULE_BASE, Result, caught, is_current, is_interrupted, sleep, track};
use crate::gateway::{
    delivery::{
        chunks::{Measure, messages},
        failures::{flood_wait, is_flood},
        objects::shown,
        sent::Sent,
        values::is_true,
    },
    pattern::Pattern,
    python::number,
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Tuple},
    },
};

/// Seconds between two edits.
const EDIT_INTERVAL: f64 = 1.5;
/// So many times, lines that nobody saw yet go out again after an error.
const MOST_TRIES: i64 = 5;
/// The wait when the app does not say how long.
const FLOOD_WAIT: f64 = 30.0;

static BLOCK_END: Pattern = Pattern::new(r"(?:^|\n)[ \t]*```[ \t]*\r?\Z", "");
static PART_NUMBER: Pattern = Pattern::new(r" \(\d+/\d+\)$", "");

macro_rules! state {
    ($($(#[$comment:meta])* $name:ident: $type:ty = $python:literal,)*) => {
        #[derive(Clone, Debug, Default, PartialEq)]
        struct State {
            $($(#[$comment])* $name: $type,)*
        }

        const NEEDS: &[&str] = &[
            $(concat!(".st.", $python),)*
            LENGTH,
            "builtins:len",
            "gateway.platforms.base:utf16_len",
        ];

        impl State {
            /// `None` means that a field has a value that Rust does not know.
            fn of(call: &Call) -> Option<Self> {
                Some(Self {
                    $($name: call.maybe(concat!(".st.", $python)).ok()?.unwrap_or_default(),)*
                })
            }

            /// Gives Python the fields that are not the same as in `old`.
            #[expect(clippy::float_cmp, reason = "a number that nobody changed is exactly the same")]
            fn changes(self, old: &Self, mut answer: Answer) -> Answer {
                $(if self.$name != old.$name {
                    answer = answer.changes(concat!("st.", $python), json!(self.$name));
                })*
                answer
            }
        }
    };
}

const LENGTH: &str = ".st._progress_len_fn";

state! {
    lines: Vec<String> = "progress_lines",
    id: Value = "progress_msg_id",
    can_edit: bool = "can_edit",
    most: i64 = "_PROGRESS_TEXT_LIMIT",
    takes_metadata: bool = "_edit_accepts_metadata",
    /// Nothing goes out before this time.
    flood_until: f64 = "flood_until",
    is_owed: bool = "flood_pending",
    /// The messages, each with its last text, that ended while an edit was owed.
    ended: Vec<Tuple<(Value, String)>> = "owed_bubbles",
    /// The lines are the rest of a message that ended, and nobody saw them yet.
    is_rest: bool = "owed_fresh",
    failed_rests: i64 = "owed_send_failures",
    /// The answer of the app for a long text of which only the first parts arrived.
    tail: Value = "owed_tail",
    failed_tails: i64 = "owed_tail_failures",
}

/// A function with the state of the list as the argument `st`.
macro_rules! bubble {
    ($name:literal, |$bubble:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        Rule::flow($name, NEEDS, |call| {
            Box::pin(async move {
                $(let $param: $type = call.get(stringify!($param))?;)*
                let old = State::of(&call)?;
                let function = call.maybe::<Object>(LENGTH).ok()?;
                let length = Length {
                    known: Measure::from(&call, function.as_ref()),
                    function: Live::argument(&call, "st._progress_len_fn"),
                };
                let this = Live::argument(&call, "self");
                #[allow(unused_mut, reason = "some functions only read it")]
                let mut $bubble = Bubble {
                    turn: this.given("self._ctx"),
                    this,
                    adapter: Live::argument(&call, "st.adapter"),
                    length,
                    state: old.clone(),
                    call: &call,
                    place: None,
                    ends_edit: None,
                };
                let result: Result<Value> = async { Ok(json!($work)) }.await;
                Some($bubble.state.changes(&old, Answer::result(result)))
            })
        })
        .in_step()
    };
}

pub(super) const RULES: &[Rule] = &[
    plain!(
        "gateway.run_turn_progress:_append_progress_repeat_count",
        &[],
        |_call, message: String, occurrences: i64| counted(&message, occurrences)
    ),
    bubble!(
        "gateway.run_turn_progress:_note_flood",
        |bubble, result: Value| {
            let result = bubble.read(result).await?;
            bubble.is_flood(&result).await?
        }
    ),
    bubble!("gateway.run_turn_progress:_in_flood_window", |bubble| {
        bubble.must_wait().await?
    }),
    bubble!("gateway.run_turn_progress:_owed_send_failed", |bubble| {
        bubble.keeps_rest()
    }),
    bubble!(
        "gateway.run_turn_progress:_settle_progress_send",
        |bubble, result: Value| {
            let result = bubble.read(result).await?;
            bubble.settle(&result).await?;
        }
    ),
    flow!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._progress_edit_state",
        COUNTS,
        |call| async {
            let this = Live::argument(call, "self");
            let new = Bubble::new(call, this.given("self._ctx"), this.given("adapter")).await?;
            let named = json!({
                "adapter": new.adapter,
                "progress_lines": [],
                "progress_msg_id": null,
                "can_edit": new.state.can_edit,
                "_progress_len_fn": new.length.function,
                "_PROGRESS_TEXT_LIMIT": new.state.most,
                "_edit_accepts_metadata": new.state.takes_metadata,
            });
            this.make_named("_ProgressEditState", (), named).await
        }
    ),
    bubble!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._edit_progress_message",
        |bubble, message_id: Value, content: String| {
            bubble.edit(&message_id, &content).await?.object
        }
    ),
    plain!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._progress_text",
        &[],
        |_call, lines: Vec<Value>| {
            let lines: Vec<_> = lines.iter().map(shown).collect();
            lines.join("\n")
        }
    ),
    bubble!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._cap_sized_pieces",
        |bubble, line: String| bubble.pieces(line).await?
    ),
    bubble!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._split_progress_groups",
        |bubble, lines: Vec<String>| bubble.groups(lines).await?
    ),
    bubble!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._send_progress_text",
        |bubble, text: String| bubble.send(&text).await?.object
    ),
    bubble!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._hold_partial_tail",
        |bubble, result: Value| {
            let result = bubble.read(result).await?;
            bubble.keeps_tail(&result)
        }
    ),
    bubble!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._settle_partial_progress",
        |bubble, result: Value, rest: Vec<String>| {
            let result = bubble.read(result).await?;
            bubble.is_part(&result, rest).await?
        }
    ),
    bubble!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._owed_tail_blocks",
        |bubble| bubble.waits_for_tail().await?
    ),
    bubble!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._roll_progress_overflow_if_needed",
        |bubble| bubble.goes_on().await?
    ),
    plain!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._is_reset_marker",
        &[],
        |_call, raw: Value| is_end(&raw)
    ),
    bubble!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._reset_progress_bubble",
        |bubble| bubble.end().await?
    ),
    bubble!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._progress_absorb",
        |bubble, raw: Value| bubble.add(&raw)
    ),
    bubble!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._flush_progress_edit",
        |bubble| bubble.show_all().await?
    ),
    bubble!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._drain_progress_on_cancel",
        |bubble| bubble.show_rest().await?
    ),
    bubble!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._progress_restore_typing",
        |bubble| bubble.show_typing().await?
    ),
    bubble!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._progress_send_or_edit",
        |bubble, msg: String| bubble.show(&msg).await?
    ),
    bubble!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._deliver_flood_pending_progress",
        |bubble| bubble.pays().await?
    ),
    flow!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin.send_progress_messages",
        COUNTS,
        |call| async { Box::pin(watch(call)).await }
    ),
];

const COUNTS: &[&str] = &["builtins:len", "gateway.platforms.base:utf16_len"];

/// Puts the number of repeats behind a line. After the end of a block of code it needs a line of its own, because the
/// block has no end with other text on that line.
pub(super) fn counted(line: &str, times: i64) -> String {
    let text = line.trim_end_matches(['\r', '\n']);
    if !BLOCK_END.is_in(text) {
        return format!("{line} (×{times})");
    }
    let line_end = if line.ends_with("\r\n") { "\r\n" } else { "\n" };
    format!("{text}{line_end}(×{times})")
}

/// What a tuple in the queue says. The first text is its kind.
fn mark<'v>(raw: &'v Value, kind: &str) -> Option<&'v [Value]> {
    let items = raw.get("$tuple")?.as_array()?;
    let (first, rest) = items.split_first()?;
    (first == kind).then_some(rest)
}

/// Whether the text of the agent goes on in the chat. The next tool then starts a new message below it.
fn is_end(raw: &Value) -> bool {
    mark(raw, "__reset__").is_some()
}

/// How the app counts the size of a text. A plugin can have a function of its own for it.
struct Length<'a> {
    known: Option<Measure>,
    function: Live<'a>,
}

impl Length<'_> {
    async fn of(&self, text: &str) -> Result<i64> {
        match self.known {
            Some(measure) => Ok(measure.size(text)),
            None => self.function.call("", [text]).await,
        }
    }
}

/// Where the messages go.
#[derive(Clone)]
struct Place<'a> {
    chat: Value,
    reply_to: Value,
    /// The object of Python, because an adapter can write in it.
    metadata: Option<Live<'a>>,
}

struct Bubble<'a> {
    call: &'a Call,
    this: Live<'a>,
    turn: Live<'a>,
    adapter: Live<'a>,
    length: Length<'a>,
    state: State,
    place: Option<Place<'a>>,
    /// Whether the app must know that an edit is complete.
    ends_edit: Option<bool>,
}

impl<'a> Bubble<'a> {
    async fn new(call: &'a Call, turn: Live<'a>, adapter: Live<'a>) -> Result<Self> {
        let size = |value: Option<Value>| match value {
            Some(value) if is_true(&value) => crate::gateway::python::whole_number(&value),
            _ => Some(4000),
        };
        let most = caught(adapter.known_field("MAX_MESSAGE_LENGTH").await)?;
        let mut most = most.ok().and_then(size).unwrap_or(4000);
        let mut length = Length {
            known: Some(Measure::Letters),
            function: turn.other(COUNTS[0]),
        };
        if adapter.is_one_of(&[MODULE_BASE]).await? {
            // One adapter can stand for many apps, and each of them has its own size.
            let chat = async {
                let chat: Value = turn.field("source.chat_id").await?;
                let own = adapter.call("max_message_length_for_chat", [&chat]).await?;
                let own = size(own).ok_or_else(|| HermesError::new("builtins:ValueError", ""))?;
                let count: Option<Object> =
                    adapter.call("message_len_fn_for_chat", [&chat]).await?;
                let function = adapter.later("message_len_fn_for_chat", [&chat]).await?;
                Ok((own, count, function))
            };
            if let Ok((own, count, function)) = caught(chat.await)? {
                most = own;
                length.known = Measure::from(call, count.as_ref());
                length.function = function.unwrap_or(length.function);
            }
        }
        let grouping: Value = turn.field("progress_grouping").await?;
        let mut takes_metadata = turn.is_on("_progress_metadata").await?;
        if takes_metadata {
            let edit = adapter.part("edit_message").await?;
            let takes = "gateway.run_turn_progress:_accepts_keyword";
            takes_metadata = turn.function(takes, (edit, "metadata")).await?;
        }
        Ok(Self {
            call,
            this: turn.given("self"),
            state: State {
                can_edit: grouping != "separate",
                // Some room, because a text can grow when the app gets its format.
                most: (most - if most > 128 { 64 } else { 0 }).max(1),
                takes_metadata,
                ..State::default()
            },
            turn,
            adapter,
            length,
            place: None,
            ends_edit: None,
        })
    }

    async fn read(&self, result: Value) -> Result<Sent> {
        Sent::read(self.call, result).await
    }

    async fn place(&mut self) -> Result<Place<'a>> {
        if let Some(place) = &self.place {
            return Ok(place.clone());
        }
        let place = Place {
            chat: self.turn.field("source.chat_id").await?,
            reply_to: self
                .turn
                .known_field("_progress_reply_to")
                .await?
                .unwrap_or_default(),
            metadata: self.turn.child("_progress_metadata").await?,
        };
        Ok(self.place.insert(place).clone())
    }

    async fn now(&self) -> Result<f64> {
        self.turn.function(CLOCK, ()).await
    }

    /// Whether the app still wants no messages.
    async fn must_wait(&self) -> Result<bool> {
        let until = self.state.flood_until;
        Ok(until > 0.0 && self.now().await? < until)
    }

    /// Whether the app refused a message because there were too many. Then the message is owed.
    async fn is_flood(&mut self, result: &Sent) -> Result<bool> {
        let error = result.error();
        let words = error.to_lowercase();
        if !is_flood(&error) && !words.contains("flood") && !words.contains("retry after") {
            return Ok(false);
        }
        let wait = result.get("retry_after");
        let wait = number(wait).filter(|wait| *wait > 0.0);
        // The text of the app can have the time too.
        let wait = wait.unwrap_or_else(|| flood_wait(&error, FLOOD_WAIT));
        self.state.flood_until = self.now().await? + wait;
        self.state.is_owed = true;
        Ok(true)
    }

    /// Whether lines that nobody saw yet stay here for another try.
    fn keeps_rest(&mut self) -> bool {
        self.state.failed_rests += 1;
        if self.state.failed_rests >= MOST_TRIES {
            tracing::warn!(
                "Progress: gave up on carried tool-progress lines after {MOST_TRIES} failed sends"
            );
            (self.state.failed_rests, self.state.is_rest) = (0, false);
            return false;
        }
        self.state.is_owed = true;
        true
    }

    /// Nothing is owed after a new message. Only when the app wants to wait, the message is surely not in the chat.
    async fn settle(&mut self, result: &Sent) -> Result<()> {
        if result.success()? || !self.is_flood(result).await? {
            self.state.is_owed = false;
        }
        Ok(())
    }

    async fn edit(&mut self, id: &Value, text: &str) -> Result<Sent> {
        let place = self.place().await?;
        let mut named = json!({"chat_id": place.chat, "message_id": id, "content": text});
        let ends_edit = match self.ends_edit {
            Some(ends_edit) => ends_edit,
            None => self.adapter.is_on("REQUIRES_EDIT_FINALIZE").await?,
        };
        self.ends_edit = Some(ends_edit);
        if ends_edit {
            named["finalize"] = true.into();
        }
        if self.state.takes_metadata {
            named["metadata"] = json!(place.metadata);
        }
        let result = self.adapter.call_named("edit_message", (), named).await?;
        self.read(result).await
    }

    async fn send(&mut self, text: &str) -> Result<Sent> {
        let place = self.place().await?;
        let named = json!({
            "chat_id": place.chat,
            "content": text,
            "reply_to": place.reply_to,
            "metadata": place.metadata,
        });
        let result = self.adapter.call_named("send", (), named).await?;
        let result = self.read(result).await?;
        track(&self.turn, &result).await?;
        Ok(result)
    }

    /// A line in parts that each fit in a message. The command of a tool can be one line of any size.
    async fn pieces(&self, line: String) -> Result<Vec<String>> {
        let most = self.state.most;
        if self.length.of(&line).await? <= most {
            return Ok(vec![line]);
        }
        let parts = if let Some(measure) = self.length.known {
            messages(&line, most, measure)
        } else {
            let base = self.turn.other(MODULE_BASE);
            let named = json!({"len_fn": self.length.function});
            base.call_named("truncate_message", (line, most), named)
                .await?
        };
        let parts = parts.iter().map(|part| PART_NUMBER.remove(part));
        Ok(parts.collect())
    }

    /// The lines of each message.
    async fn groups(&self, lines: Vec<String>) -> Result<Vec<Vec<String>>> {
        let (mut groups, mut group) = (Vec::new(), Vec::<String>::new());
        for line in lines {
            for piece in self.pieces(line).await? {
                group.push(piece);
                if group.len() > 1 && self.length.of(&group.join("\n")).await? > self.state.most {
                    let next = group.split_off(group.len() - 1);
                    groups.push(std::mem::replace(&mut group, next));
                }
            }
        }
        if !group.is_empty() {
            groups.push(group);
        }
        Ok(groups)
    }

    /// Whether only the first parts of a long text arrived. Nothing sends them again. The other parts are owed when the
    /// app is sure that they did not arrive.
    fn keeps_tail(&mut self, result: &Sent) -> bool {
        if !result.has("partial_overflow") {
            return false;
        }
        if result.has("undelivered_chunks") {
            self.state.tail = result.object.clone();
        }
        true
    }

    /// The same, and the lines after this text go on in a new message.
    async fn is_part(&mut self, result: &Sent, rest: Vec<String>) -> Result<bool> {
        if !self.keeps_tail(result) {
            return Ok(false);
        }
        self.is_flood(result).await?;
        self.state.is_rest = !rest.is_empty();
        self.state.is_owed = !rest.is_empty();
        (self.state.id, self.state.lines) = (Value::Null, rest);
        Ok(true)
    }

    /// Sends the parts that are owed. New lines wait while this does not work.
    async fn waits_for_tail(&mut self) -> Result<bool> {
        if self.state.tail.is_null() {
            return Ok(false);
        }
        let mut result = Value::Null;
        if let Some(resume) = self.adapter.child("_resume_partial_send").await? {
            let place = self.place().await?;
            let named = json!({"reply_to": place.reply_to, "metadata": place.metadata});
            result = resume
                .call_named("", (place.chat, &self.state.tail), named)
                .await?;
        }
        if !result.is_null() {
            let result = self.read(result).await?;
            if !result.success()? {
                let is_flood = self.is_flood(&result).await?;
                self.state.failed_tails += i64::from(!is_flood);
                let may_try = is_flood || self.state.failed_tails < MOST_TRIES;
                if may_try && result.has("undelivered_chunks") {
                    self.state.tail = result.object;
                    return Ok(true);
                }
                if !is_flood {
                    tracing::warn!(
                        "Progress: gave up on the undelivered tail of a split tool-progress message"
                    );
                }
                (self.state.tail, self.state.failed_tails) = (Value::Null, 0);
                return Ok(false);
            }
            track(&self.turn, &result).await?;
        }
        (self.state.tail, self.state.failed_tails) = (Value::Null, 0);
        Ok(false)
    }

    /// Keeps the lines that did not go out for a new message.
    fn keep(&mut self, groups: &[Vec<String>]) -> bool {
        (self.state.id, self.state.lines) = (Value::Null, groups.concat());
        true
    }

    /// Starts new messages when the lines do not fit in one. Returns whether there is nothing more to do now.
    async fn goes_on(&mut self) -> Result<bool> {
        if self.state.lines.is_empty() || !self.state.can_edit || self.must_wait().await? {
            return Ok(false);
        }
        let groups = self.groups(self.state.lines.clone()).await?;
        if groups.len() <= 1 {
            return Ok(false);
        }
        if self.waits_for_tail().await? {
            return Ok(true);
        }
        let mut groups = &groups[..];
        if !self.state.id.is_null() {
            let id = self.state.id.clone();
            let result = self.edit(&id, &groups[0].join("\n")).await?;
            groups = &groups[1..];
            if self.is_part(&result, groups.concat()).await? {
                return Ok(true);
            }
            if !result.success()? {
                if is_true(result.get("retryable")) || self.is_flood(&result).await? {
                    let app = self.app().await?;
                    tracing::debug!(
                        "[{app}] Transient overflow edit failure — keeping can_edit=True"
                    );
                    return Ok(true);
                }
                self.state.can_edit = false;
                return Ok(false);
            }
        }
        for (index, group) in groups.iter().enumerate() {
            let result = self.send(&group.join("\n")).await?;
            if self.is_part(&result, groups[index + 1..].concat()).await? {
                return Ok(true);
            }
            let is_success = result.success()?;
            if !is_success && self.is_flood(&result).await? {
                return Ok(self.keep(&groups[index..]));
            }
            if self.state.is_rest && !is_success && self.keeps_rest() {
                return Ok(self.keep(&groups[index..]));
            }
            if is_success && is_true(result.message_id()) {
                self.state.id = result.message_id().clone();
                self.state.failed_rests = 0;
            }
        }
        (self.state.is_owed, self.state.is_rest) = (false, false);
        // Only the last message can still change.
        self.state.lines = groups.last().cloned().unwrap_or_default();
        Ok(true)
    }

    async fn app(&self) -> Result<String> {
        Ok(shown(&self.adapter.field("name").await?))
    }

    /// The next line starts a new message.
    async fn end(&mut self) -> Result<()> {
        let mut rest = Vec::new();
        let state = &self.state;
        let has_message = !state.id.is_null();
        if state.is_owed && state.can_edit && has_message && !state.lines.is_empty() {
            // The lines can be too long for this message, because nothing went out while the app wanted to wait.
            let groups = self.groups(self.state.lines.clone()).await?;
            if let Some((first, groups)) = groups.split_first() {
                let items = (self.state.id.clone(), first.join("\n"));
                self.state.ended.push(Tuple { items });
                rest = groups.concat();
            }
        } else if state.is_rest && !has_message {
            rest.clone_from(&state.lines);
        }
        self.state.is_rest = !rest.is_empty();
        (self.state.id, self.state.lines) = (Value::Null, rest);
        let line = (0, Value::Null);
        self.turn
            .call::<Value>("last_progress_msg.__setitem__", line)
            .await?;
        self.turn.call("repeat_count.__setitem__", (0, 0)).await
    }

    /// Takes a thing from the queue. Returns the line for a message that has only this line.
    fn add(&mut self, raw: &Value) -> String {
        if let Some([line, times]) = mark(raw, "__dedup__") {
            let line = shown(line);
            let Some(last) = self.state.lines.last_mut() else {
                return line;
            };
            last.clone_from(&counted(&line, times.as_i64().unwrap_or_default() + 1));
            return last.clone();
        }
        let line = shown(raw);
        self.state.lines.push(line.clone());
        line
    }

    async fn show_all(&mut self) -> Result<()> {
        let state = &self.state;
        if !state.can_edit
            || state.lines.is_empty()
            || !is_true(&state.id)
            || self.must_wait().await?
        {
            return Ok(());
        }
        let (id, text) = (self.state.id.clone(), self.state.lines.join("\n"));
        caught(self.edit(&id, &text).await).map(drop)
    }

    /// Shows what is still in the queue at the end of the turn.
    async fn show_rest(&mut self) -> Result<()> {
        let work = async {
            let queue = self.turn.part("progress_queue").await?;
            while !queue.says("empty", ()).await? {
                let raw: Value = queue.call("get_nowait", ()).await?;
                if is_end(&raw) {
                    self.goes_on().await?;
                    self.show_all().await?;
                    self.end().await?;
                } else {
                    self.add(&raw);
                    self.goes_on().await?;
                }
            }
            Ok(())
        };
        caught(work.await)?.ok();
        if self.state.can_edit && is_true(&self.state.id) {
            self.goes_on().await?;
        }
        self.show_all().await
    }

    /// A new message ends the sign that somebody writes, so it comes again.
    async fn show_typing(&mut self) -> Result<()> {
        sleep(&self.turn, 0.3).await?;
        if !is_current(&self.turn).await? {
            return Ok(());
        }
        let place = self.place().await?;
        let anchor: Value = self.turn.field("event_message_id").await?;
        let metadata = "gateway.run_turn_progress:typing_metadata_for_turn";
        let about = (&self.adapter, &place.chat, anchor, place.metadata);
        let metadata = json!({"metadata": self.turn.made_by(metadata, about).await?});
        let args = [place.chat];
        self.adapter
            .call_named::<Value>("send_typing", args, metadata)
            .await
            .map(drop)
    }

    /// Sends the lines or changes the message. `false` means that a later try has to do it.
    async fn show(&mut self, line: &str) -> Result<bool> {
        if self.must_wait().await? || self.waits_for_tail().await? {
            self.state.is_owed = true;
            return Ok(false);
        }
        let text = self.state.lines.join("\n");
        if self.state.can_edit && !self.state.id.is_null() {
            let id = self.state.id.clone();
            let result = self.edit(&id, &text).await?;
            if result.success()? {
                self.state.is_owed = false;
                return Ok(true);
            }
            if self.is_part(&result, Vec::new()).await? {
                return Ok(true);
            }
            if is_true(result.get("retryable")) {
                let app = self.app().await?;
                tracing::debug!("[{app}] Transient edit failure — keeping can_edit=True");
                return Ok(false);
            }
            if self.is_flood(&result).await? {
                // A new message in the same chat would only make the wait longer.
                let app = self.app().await?;
                tracing::info!("[{app}] Progress edit flood control, backing off");
                return Ok(false);
            }
            self.state.can_edit = false;
            let result = self.send(line).await?;
            if !self.is_part(&result, Vec::new()).await? {
                self.settle(&result).await?;
            }
            return Ok(true);
        }
        let text = if self.state.can_edit { &text } else { line };
        let result = self.send(text).await?;
        if self.is_part(&result, Vec::new()).await? {
            return Ok(true);
        }
        let is_success = result.success()?;
        if self.state.is_rest && !is_success && !self.is_flood(&result).await? && self.keeps_rest()
        {
            return Ok(true);
        }
        self.settle(&result).await?;
        if is_success && is_true(result.message_id()) {
            self.state.id = result.message_id().clone();
            (self.state.is_rest, self.state.failed_rests) = (false, 0);
        }
        Ok(true)
    }

    /// Sends what is owed when no new line comes. Returns whether it tried.
    async fn pays(&mut self) -> Result<bool> {
        let owes_lines = self.state.is_owed && !self.state.lines.is_empty();
        let owes = owes_lines || !self.state.ended.is_empty() || !self.state.tail.is_null();
        if !owes
            || self.must_wait().await?
            || !is_current(&self.turn).await?
            || is_interrupted(&self.turn).await?
        {
            return Ok(false);
        }
        if let Some(Tuple { items: (id, text) }) = self.state.ended.first().cloned() {
            let result = self.edit(&id, &text).await?;
            let is_part = self.keeps_tail(&result);
            let is_success = result.success()?;
            let is_flood = !is_success && self.is_flood(&result).await?;
            if is_success || is_part || !(is_true(result.get("retryable")) || is_flood) {
                self.state.ended.remove(0);
            }
            return Ok(true);
        }
        if !self.state.tail.is_null() {
            let waits = self.waits_for_tail().await?;
            if waits || !self.state.is_owed || self.state.lines.is_empty() {
                return Ok(true);
            }
        }
        if !self.goes_on().await? {
            let line = self.state.lines.last().cloned().unwrap_or_default();
            self.show(&line).await?;
        }
        Ok(true)
    }

    /// Takes one thing from the queue. `None` ends the work.
    async fn tick(&mut self, queue: &Live<'_>, last_edit: &mut f64) -> Result<Option<()>> {
        if !is_current(&self.turn).await? {
            self.this.call::<Value>("_drain_progress_queue", ()).await?;
            return Ok(None);
        }
        let raw: Value = queue.call("get_nowait", ()).await?;
        if is_interrupted(&self.turn).await? {
            // The person stopped the turn, so nobody wants to see these tools.
            sleep(&self.turn, 0.0).await?;
            return Ok(Some(()));
        }
        if is_end(&raw) {
            self.end().await?;
            return Ok(Some(()));
        }
        let line = self.add(&raw);
        if !self.goes_on().await? {
            let wait = EDIT_INTERVAL - (self.now().await? - *last_edit);
            if wait > 0.0 {
                // More lines can come in this time, and one edit shows all of them.
                sleep(&self.turn, wait).await?;
                return Ok(Some(()));
            }
            if !is_current(&self.turn).await? {
                return Ok(None);
            }
            if !self.show(&line).await? {
                return Ok(Some(()));
            }
        }
        *last_edit = self.now().await?;
        self.show_typing().await?;
        Ok(Some(()))
    }
}

/// Shows the tools of a turn until the turn ends.
async fn watch(call: &Call) -> Result<()> {
    let this = Live::argument(call, "self");
    let turn = this.given("self._ctx");
    let Some(queue) = turn.child("progress_queue").await? else {
        return Ok(());
    };
    let source = turn.child("source").await?;
    let adapter = this.make("_runner._delivery_adapter_for", [source]).await?;
    let Some(adapter) = adapter else {
        return Ok(());
    };
    if turn.is_on("_native_slack_task_cards").await?
        && adapter
            .child("send_native_task_card_progress")
            .await?
            .is_some()
    {
        return this
            .call("_send_native_task_card_progress", [adapter])
            .await;
    }
    let edit = adapter.child("__class__.edit_message").await?;
    let base = this.other(MODULE_BASE).part("edit_message").await?;
    let can_edit = match edit {
        Some(edit) => !edit.same(&base).await?,
        None => false,
    };
    if !can_edit {
        // Each tool would be a message of its own.
        return this.call("_drain_progress_queue", ()).await;
    }
    let mut bubble = Bubble::new(call, turn, adapter).await?;
    let mut last_edit = 0.0;
    loop {
        match bubble.tick(&queue, &mut last_edit).await {
            Ok(Some(())) => {}
            Ok(None) => return Ok(()),
            Err(error) if error.class_name() == "Empty" => {
                let is_time = bubble.now().await? - last_edit >= EDIT_INTERVAL;
                if is_time && bubble.pays().await? {
                    last_edit = bubble.now().await?;
                }
                sleep(&bubble.turn, 0.3).await?;
            }
            Err(error) if error.is_cancel() => return bubble.show_rest().await,
            Err(error) => {
                let error = error.text();
                tracing::error!("Progress message error: {error}");
                sleep(&bubble.turn, 1.0).await?;
            }
        }
    }
}
