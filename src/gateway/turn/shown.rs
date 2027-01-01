//! What the clients have of the texts of a turn.

use std::{collections::HashSet, mem};

use super::{EMPTY_ANSWER, Turn};
use crate::gateway::{
    llm::{Answered, Ending, LlmError},
    thoughts::without_thoughts,
};

#[derive(Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each one is its own fact about the text, and more than one can be true"
)]
pub(super) struct Delivered {
    /// Tools ran since the last text for the clients, so an empty line comes before the next one.
    needs_break: bool,
    /// How many texts of the turn the clients have as a whole.
    segment: u32,
    /// Those texts. A model can say the same beside each call.
    whole: HashSet<String>,
    /// The clients got a part of a text that nothing closed yet.
    is_open: bool,
    /// Whether the clients have a text of the running request.
    has_begun: bool,
    /// White space at the start of an answer. The clients get it with the first word.
    waiting: String,
    /// The server sends the thoughts of the running request beside its text.
    has_thoughts_beside: bool,
    /// The length of the text of this segment that the clients have, in UTF-16 units.
    length: usize,
}

impl Delivered {
    pub(super) fn start_request(&mut self) {
        self.has_begun = false;
        self.has_thoughts_beside = false;
        self.waiting.clear();
    }
}

impl Turn {
    /// Whether tools ran since the last text for the clients. This can be from the turn before.
    pub(in crate::gateway) fn needs_break(&self) -> bool {
        self.sent.needs_break
    }

    pub(in crate::gateway) fn set_needs_break(&mut self) {
        self.sent.needs_break = true;
    }

    /// The number of texts that the clients have as a whole.
    pub(in crate::gateway) fn segment(&self) -> u32 {
        self.sent.segment
    }

    /// Adds a part of the answer. Returns the text for the clients, and the length of the text before it in
    /// UTF-16 units.
    ///
    /// Hermes counts in these units because some of its clients are JavaScript programs.
    pub(in crate::gateway) fn add_text(&mut self, part: &str) -> Option<(String, usize)> {
        self.hide_face();
        if !self.begun_calls.is_empty() {
            return None;
        }
        let text = mem::take(&mut self.sent.waiting) + &self.filter.add(part);
        if !self.sent.has_begun && text.trim().is_empty() {
            self.sent.waiting = text;
            return None;
        }
        self.sent.has_begun = true;
        let text = if mem::take(&mut self.sent.needs_break) {
            format!("\n\n{text}")
        } else {
            self.without_first_lines(text)
        };
        (!text.is_empty()).then(|| self.count(text))
    }

    /// The server sent thoughts beside the text.
    pub(in crate::gateway) fn add_thoughts(&mut self) {
        self.hide_face();
        self.sent.has_thoughts_beside = true;
    }

    /// The thoughts that stood between marks in the last part of the text, if the server sends none beside it.
    pub(in crate::gateway) fn take_thoughts_in_text(&mut self) -> Option<String> {
        let hidden = self.filter.take_hidden();
        Some(hidden).filter(|hidden| !hidden.is_empty() && !self.sent.has_thoughts_beside)
    }

    /// The model begins to write a call of this tool.
    pub(in crate::gateway) fn begin_call(&mut self, name: &str) {
        self.hide_face();
        self.begun_calls.push(name.to_owned());
    }

    /// Looks at the text beside calls. Returns whether the clients have all of it already, or `None` if they do not
    /// need it.
    ///
    /// Hermes: `_emit_interim_assistant_message` in `agent/stream_delivery.py`.
    pub(in crate::gateway) fn interim(&mut self, text: &str) -> Option<bool> {
        let one_line = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
        let words = one_line(text);
        if words.is_empty() || words == EMPTY_ANSWER || self.sent.whole.contains(&words) {
            return None;
        }
        let is_shown = words == one_line(&without_thoughts(&self.shown));
        self.sent.whole.insert(words);
        Some(is_shown)
    }

    /// The clients have the text up to now as a whole. The next one starts from zero.
    pub(in crate::gateway) fn end_segment(&mut self) {
        self.sent.segment += 1;
        self.sent.length = 0;
        self.sent.is_open = false;
    }

    /// Whether the clients got a part of a text that nothing closed yet. It is closed now.
    pub(in crate::gateway) fn close_text(&mut self) -> bool {
        mem::take(&mut self.sent.is_open)
    }

    /// Line breaks before the first text of an answer are not for the clients.
    fn without_first_lines(&self, mut text: String) -> String {
        if self.shown.is_empty() {
            let lines = text.len() - text.trim_start_matches('\n').len();
            text.drain(..lines);
        }
        text
    }

    /// Returns a text for the clients in the form of [`Self::add_text`].
    pub(in crate::gateway) fn count(&mut self, text: String) -> (String, usize) {
        let offset = self.sent.length;
        self.sent.length += text.encode_utf16().count();
        self.sent.is_open = true;
        (text, offset)
    }

    /// The model began to write or to think, so the line does not say it any more.
    pub(in crate::gateway) fn hide_face(&mut self) {
        if mem::take(&mut self.shows_face) {
            self.recovery.say_now(String::new());
        }
    }

    /// The model says nothing more, so the line is empty.
    pub(in crate::gateway) fn end_line(&mut self) {
        self.recovery.say_now(String::new());
    }

    /// The answer of a request is over. Returns the text of a complete answer if it was only white space, in the
    /// form of [`Self::add_text`].
    pub(in crate::gateway) fn end_text(
        &mut self,
        answered: &Result<Answered, LlmError>,
    ) -> Option<(String, usize)> {
        if answered.is_ok() || self.has_shown_text() {
            self.end_line();
        }
        let is_complete = matches!(answered, Ok(answer) if answer.ending == Ending::Finished);
        let text = mem::take(&mut self.sent.waiting);
        (is_complete && !text.is_empty()).then(|| {
            let text = self.without_first_lines(text);
            self.count(text)
        })
    }

    /// The turn sends a new request. Returns the end of the text before it that was no mark for thoughts, in the
    /// form of [`Self::add_text`]. As in Hermes, the clients do not get this end in the last answer of a turn.
    pub(in crate::gateway) fn end_filter(&mut self) -> Option<(String, usize)> {
        let text = self.filter.end();
        (!text.is_empty()).then(|| self.count(text))
    }

    /// Whether a person saw a part of the running answer.
    pub(in crate::gateway) fn has_shown_text(&self) -> bool {
        !self.shown.trim().is_empty()
    }

    /// A person saw this text on the way. What nobody saw is not a part of the answer when the answer
    /// breaks off: then the turn asks the same question again.
    pub(in crate::gateway) fn was_seen(&mut self, text: &str) {
        self.shown += text;
    }
}
