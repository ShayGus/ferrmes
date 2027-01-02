//! The thoughts of a model: what comes with an answer, what a chat keeps, and what a later request sends back.
//!
//! The rules and the lists of servers are those of `agent/chat_completion_helpers.py`, `agent/agent_runtime_helpers.py`,
//! `agent/reasoning_carriers.py`, `agent/reasoning_summaries.py` and `agent/message_sanitization.py` in Hermes (MIT, see
//! test-kit/HERMES-LICENSE).

use std::{borrow::Cow, collections::BTreeMap, sync::LazyLock};

use ferrmes_redact::python::is_space;
use ferrmes_tools::{is_local_endpoint, is_truthy_value};
use regex::Regex;
use serde::ser::SerializeMap;
use serde_json::{Value, json};

use super::{
    config::Route,
    dialect::{self, is_host},
    llm::{Message, Role},
    text::pattern,
    thoughts,
};

/// Stands for thoughts that a server wants back and the chat does not have. `DeepSeek` refuses an empty text.
const NO_THOUGHTS: &str = " ";
/// The kind of the record that keeps the signature of an answer in a chat. No server gets the record itself.
const NATIVE: &str = "hermes.native_assistant";
/// The names of the three fields in the request and in the saved chat.
const NAMES: [&str; 3] = ["reasoning", "reasoning_content", "reasoning_details"];

/// The thoughts beside an answer in the chat.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Thoughts {
    /// All thoughts as one text: `reasoning`.
    pub(super) text: Option<String>,
    /// The text of the server's own field, or the same as `text`: `reasoning_content`.
    pub(super) content: Option<String>,
    /// The parts with their signatures, and the record of [`NATIVE`]: `reasoning_details`.
    pub(super) details: Vec<Value>,
    pub(super) items: Items,
}

/// What a saved answer has of the Responses API. No request of this gateway sends it, but it decides whether the answer
/// has only thoughts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Items {
    #[default]
    None,
    /// Only thoughts that nobody can read.
    Sealed,
    /// The place of older messages that the server made shorter. Such an answer never has only thoughts.
    Checkpoint,
    Other,
}

impl Items {
    /// `thoughts` and `messages` are `codex_reasoning_items` and `codex_message_items` of the answer.
    pub(super) fn new(thoughts: Option<&Value>, messages: Option<&Value>) -> Self {
        let items = thoughts.and_then(Value::as_array);
        let has = |is_one: fn(&Value) -> bool| items.is_some_and(|items| items.iter().any(is_one));
        let is_checkpoint = |item: &Value| {
            let sealed = item["encrypted_content"].as_str();
            item["type"] == "compaction" && sealed.is_some_and(|text| !text.trim().is_empty())
        };
        let is_filled = |value: Option<&Value>| match value {
            None | Some(Value::Null | Value::Bool(false)) => false,
            Some(Value::Array(items)) => !items.is_empty(),
            Some(_) => true,
        };
        if has(is_checkpoint) {
            Self::Checkpoint
        } else if has(|item| item["type"] == "reasoning") {
            Self::Sealed
        } else if is_filled(thoughts) || is_filled(messages) {
            Self::Other
        } else {
            Self::None
        }
    }
}

impl Thoughts {
    /// Whether an answer without a text says something with these, for any server.
    ///
    /// Hermes: `_msg_has_payload` in `session_rules/turns.py`.
    pub(super) fn has_payload(&self) -> bool {
        let has_letters = |text: &String| !text.trim_matches(is_space).is_empty();
        self.content.as_ref().is_some_and(has_letters)
            || self.text.as_ref().is_some_and(|text| !text.is_empty())
            || !self.details.is_empty()
            || self.items != Items::None
    }

    /// Hides the keys in all texts that no server checks. Those with a signature stay as they came.
    ///
    /// Hermes: `redact_reasoning_fields` in `agent/reasoning_summaries.py`.
    pub(super) fn hide_keys(&mut self, clean: impl Fn(&str) -> String) {
        let clean = |text: &mut String| {
            if !text.trim().is_empty() {
                *text = clean(text);
            }
        };
        self.text.iter_mut().for_each(clean);
        self.content.iter_mut().for_each(clean);
        for detail in &mut self.details {
            let name = match detail["type"].as_str() {
                Some("reasoning.text") => "text",
                Some("reasoning.summary") => "summary",
                Some("thinking") => "thinking",
                _ => continue,
            };
            let is_sealed = ["signature", "encrypted_content", "data"]
                .iter()
                .any(|name| is_truthy_value(&detail[*name]));
            if !is_sealed && let Some(Value::String(text)) = detail.get_mut(name) {
                clean(text);
            }
        }
    }

    /// The text for a request: the server's own field before the other one.
    fn for_request(&self) -> Option<&str> {
        let texts = [&self.content, &self.text].into_iter();
        texts
            .filter_map(|text| text.as_deref())
            .find(|text| !text.trim_matches(is_space).is_empty())
    }

    /// The signature of an answer of Gemini.
    pub(super) fn signature(&self) -> Option<&Value> {
        let mut details = self.details.iter();
        let record = details.find(|detail| detail["type"] == NATIVE)?;
        record
            .get("extra_content")
            .filter(|extra| is_truthy_value(extra))
    }
}

fn is_native(detail: &Value) -> bool {
    let kind = detail["type"].as_str();
    kind.is_some_and(|kind| kind.ends_with(".native_assistant"))
}

/// The field with the text of a part, and this text. Two kinds of parts of a stream have one.
fn part_text(detail: &Value) -> Option<(&'static str, &str)> {
    let name = match detail["type"].as_str()? {
        "reasoning.text" => "text",
        "reasoning.summary" => "summary",
        _ => return None,
    };
    Some((name, detail[name].as_str()?))
}

/// The text that a person can read in a part of the details.
pub(super) fn text_in(detail: &Value) -> Option<&str> {
    part_text(detail).map(|(_, text)| text)
}

/// The blocks for thoughts in the text of an answer. `None` for a text that does not come as a list.
pub(super) fn blocks_in(content: &Value) -> Option<Vec<String>> {
    let blocks = content.as_array()?.iter();
    let blocks = blocks.filter(|block| block["type"] == "thinking");
    let texts = blocks.map(|block| {
        let mut texts = ["thinking", "text"].iter().map(|name| &block[*name]);
        let text = texts.find(|text| is_truthy_value(text)).map(flat);
        text.unwrap_or_default().trim_matches(is_space).to_owned()
    });
    Some(texts.collect())
}

/// The thoughts of an answer as the server sends them.
#[derive(Clone, Debug, Default)]
pub(super) struct Received {
    /// `reasoning` of an answer that came at once.
    pub(super) text: Option<String>,
    /// `reasoning_content` of an answer that came at once, or all parts of a stream.
    pub(super) content: Option<String>,
    pub(super) details: Vec<Value>,
    pub(super) signature: Option<String>,
    /// The blocks for thoughts in an answer whose text came as a list.
    pub(super) blocks: Option<Vec<String>>,
    /// The server sent them as thoughts while they came.
    pub(super) is_seen: bool,
}

/// The part with the line break that some models leave out between two parts of a summary. `last` is the letter before it.
fn separated(last: Option<char>, part: &str) -> Cow<'_, str> {
    let begins_block = part
        .strip_prefix("**")
        .is_some_and(|rest| rest.contains("**"));
    if begins_block && last.is_some_and(|last| !is_space(last)) {
        format!("\n\n{part}").into()
    } else {
        part.into()
    }
}

/// The parts of a stream that a person sees one after the other.
#[derive(Debug, Default)]
pub(super) struct Parts {
    last: Option<char>,
}

impl Parts {
    pub(super) fn part<'a>(&mut self, part: &'a str) -> Cow<'a, str> {
        let part = separated(self.last, part);
        self.last = part.chars().next_back().or(self.last);
        part
    }
}

impl Received {
    /// The start of thoughts that did not come as thoughts in a stream, such as those between marks in the answer.
    ///
    /// Hermes: `_relay_thinking` in `agent/turn_response_intake.py`.
    pub(super) fn unseen(&self, answer: &str) -> Option<String> {
        const MOST: usize = 500;
        if self.is_seen {
            return None;
        }
        let trimmed = |text: String| text.trim_matches(is_space).to_owned();
        let text = self.clone().into_thoughts(answer, false).text;
        let text = text.map(trimmed).filter(|text| !text.is_empty());
        let text = text.or_else(|| thoughts::between_any_marks(answer))?;
        Some(text.chars().take(MOST).collect())
    }

    /// Whether the server sent no thoughts beside the answer.
    pub(super) fn is_empty(&self) -> bool {
        let mut texts = [&self.text, &self.content].into_iter().flatten();
        texts.all(String::is_empty) && self.details.is_empty()
    }

    /// Adds a part of a stream. Returns it with the line break that some models leave out between two parts of a summary.
    ///
    /// Hermes: `separate_glued_reasoning_blocks` in `agent/reasoning_summaries.py`.
    pub(super) fn add_text<'a>(&mut self, part: &'a str) -> Cow<'a, str> {
        if part.is_empty() {
            return part.into();
        }
        let content = self.content.get_or_insert_default();
        let part = separated(content.chars().next_back(), part);
        *content += &part;
        part
    }

    /// Adds a part of the details of a stream. A text goes on in the last detail of its kind.
    ///
    /// Hermes: `append_streamed_reasoning_detail` in `agent/reasoning_summaries.py`.
    pub(super) fn add_detail(&mut self, detail: Value) {
        let last = self.details.last_mut();
        let last = last.filter(|last| last["type"] == detail["type"]);
        let (Some(last), Some((name, more))) = (last, part_text(&detail)) else {
            return self.details.push(detail);
        };
        let text = last[name].as_str().unwrap_or_default().to_owned() + more;
        last[name] = text.into();
        let is_open = |value: &Value| value.is_null() || value == "";
        for name in ["signature", "id", "format", "index"] {
            if is_open(&last[name]) && !is_open(&detail[name]) {
                last[name] = detail[name].clone();
            }
        }
    }

    /// The stream is over. A model that writes its thoughts into the answer sends none beside it.
    pub(super) fn end(&mut self, answer: &str) {
        if self.content.as_ref().is_none_or(String::is_empty) {
            self.content = joined(thoughts::between_marks(answer));
        }
    }

    /// The thoughts for the chat. `needs_text` is for calls to a server that wants the thoughts back in each case.
    ///
    /// Hermes: `extract_reasoning` in `agent/agent_runtime_helpers.py` and `build_assistant_message` in
    /// `agent/chat_completion_helpers.py`.
    pub(super) fn into_thoughts(self, answer: &str, needs_text: bool) -> Thoughts {
        let Self {
            text,
            content,
            mut details,
            signature,
            blocks,
            is_seen: _,
        } = self;
        let of_details = details.iter().map(|detail| {
            let names = ["summary", "thinking", "content", "text"];
            let mut texts = names.iter().map(|name| &detail[*name]);
            let text = texts.find(|text| is_truthy_value(text));
            text.map_or_else(String::new, flat)
        });
        let texts = text.iter().chain(&content).cloned().chain(of_details);
        let in_answer = || match blocks {
            Some(blocks) => joined(blocks).or_else(|| thoughts::between_first_marks(answer)),
            None => joined(thoughts::between_marks(answer)),
        };
        let text = joined(texts.collect()).or_else(in_answer);
        let content = content
            .or_else(|| text.clone())
            .or_else(|| needs_text.then(|| NO_THOUGHTS.to_owned()));
        details.extend(signature.map(|signature| {
            json!({"type": NATIVE, "extra_content": {"google": {"thought_signature": signature}}})
        }));
        Thoughts {
            text,
            content,
            details,
            items: Items::None,
        }
    }
}

/// The text of a value that is a text or a list of blocks.
fn flat(value: &Value) -> String {
    let raw = serde_json::value::to_raw_value(value);
    raw.map_or_else(|_| String::new(), |raw| super::text::flatten(&raw, ""))
}

/// Each text once, with an empty line between two of them.
fn joined(texts: Vec<String>) -> Option<String> {
    let mut all: Vec<String> = Vec::new();
    for text in texts {
        if !text.is_empty() && !all.contains(&text) {
            all.push(text);
        }
    }
    (!all.is_empty()).then(|| all.join("\n\n"))
}

/// The signature beside a part of an answer.
pub(super) fn signature_in(extra: &Value) -> Option<&str> {
    let google = Some(&extra["google"]).filter(|google| google.is_object());
    let signature = google.unwrap_or(extra)["thought_signature"].as_str();
    signature.filter(|signature| !signature.trim_matches(is_space).is_empty())
}

/// Some of the three fields for thoughts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Fields {
    text: bool,
    content: bool,
    details: bool,
}

impl Fields {
    const ALL: Self = Self::new(true, true, true);

    const fn new(text: bool, content: bool, details: bool) -> Self {
        Self {
            text,
            content,
            details,
        }
    }

    fn is_none(self) -> bool {
        self == Self::default()
    }

    fn and(self, other: Self) -> Self {
        Self::new(
            self.text && other.text,
            self.content && other.content,
            self.details && other.details,
        )
    }

    fn or(self, other: Self) -> Self {
        Self::new(
            self.text || other.text,
            self.content || other.content,
            self.details || other.details,
        )
    }

    fn without(self, other: Self) -> Self {
        self.and(Self::new(!other.text, !other.content, !other.details))
    }

    fn list(self) -> Vec<&'static str> {
        let fields = [self.text, self.content, self.details];
        let named = NAMES.into_iter().zip(fields);
        named
            .filter_map(|(name, has)| has.then_some(name))
            .collect()
    }

    /// The names of the fields, for the person.
    pub(super) fn names(self) -> String {
        self.list().join(", ")
    }
}

/// What a server reads of the thoughts in older answers. It gets no other field, because some servers refuse a request
/// with a field that they do not know.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Carriers {
    fields: Fields,
    /// Each answer must have a text for its thoughts.
    pub(super) needs_text: bool,
    /// The server takes the signature of an answer back.
    keeps_signatures: bool,
}

impl Carriers {
    /// Hermes: `reasoning_replay_route` in `agent/message_sanitization.py`, without the providers that this gateway cannot
    /// use.
    pub(super) fn of(route: &Route) -> Self {
        /// These servers refuse each field that they do not know.
        const NONE: [&str; 5] = [
            "mistral.ai",
            "groq.com",
            "cerebras.ai",
            "sambanova.ai",
            "hunyuan.cloud.tencent.com",
        ];
        const ALL: [&str; 4] = [
            "openrouter.ai",
            "kilo.ai",
            "ai-gateway.vercel.sh",
            "nousresearch.com",
        ];
        const WITH_DETAILS: [&str; 5] = [
            "novita.ai",
            "tokenhub.tencentmaas.com",
            "tokenhub-intl.tencentcloudmaas.com",
            "minimax.io",
            "minimaxi.com",
        ];
        const WITH_TEXT: [&str; 2] = ["ollama.com", "upstage.ai"];

        let is_at = |hosts: &[&str]| hosts.iter().any(|host| is_host(&route.url, host));
        let fields = if is_at(&NONE) {
            Fields::default()
        } else if is_at(&ALL) {
            Fields::ALL
        } else if is_at(&WITH_DETAILS) {
            Fields::new(false, true, true)
        } else if !is_at(&["fireworks.ai"])
            && (is_at(&WITH_TEXT) || is_local_endpoint(&route.base_url))
        {
            Fields::new(true, true, false)
        } else {
            Fields::new(false, true, false)
        };
        let dialect = dialect::Dialect::new(&route.model, &route.url);
        Self {
            fields,
            needs_text: fields.content && (route.echoes_thoughts || must_echo(route)),
            keeps_signatures: dialect.keeps_signatures,
        }
    }

    /// The same for a server that refused some of the fields.
    pub(super) fn without(self, refused: Fields) -> Self {
        let fields = self.fields.without(refused);
        Self {
            fields,
            needs_text: self.needs_text && fields.content,
            ..self
        }
    }

    /// For the last summary request at the round limit, Hermes strips `"reasoning"` while keeping
    /// `"reasoning_content"` (`_SUMMARY_FOREIGN_MESSAGE_KEYS` in `agent/chat_completion_helpers.py`).
    pub(super) fn for_summary(self) -> Self {
        self.without(Fields::new(true, false, false))
    }

    /// What the request says about the thoughts of a message.
    pub(super) fn shape(self, message: &Message) -> Shape<'_> {
        if message.role != Role::Assistant {
            return Shape::default();
        }
        let thoughts = message.thoughts.as_deref();
        let text = thoughts.and_then(Thoughts::for_request);
        let needed = self.needs_text.then_some(NO_THOUGHTS);
        let details = thoughts.map_or(&[][..], |thoughts| &thoughts.details);
        Shape {
            text: text.filter(|_| self.fields.text),
            content: text.or(needed).filter(|_| self.fields.content),
            details: if self.fields.details { details } else { &[] },
            has_details: details
                .iter()
                .any(|detail| self.fields.details || is_native(detail)),
            signature: thoughts
                .filter(|_| self.keeps_signatures)
                .and_then(Thoughts::signature),
            items: thoughts.map_or(Items::None, |thoughts| thoughts.items),
        }
    }
}

/// Whether a server refuses a request with calls that has not the thoughts beside them.
///
/// Hermes: `needs_reasoning_echo` in `agent/message_sanitization.py`.
fn must_echo(route: &Route) -> bool {
    const SERVERS: [&str; 6] = [
        "api.kimi.com",
        "moonshot.ai",
        "moonshot.cn",
        "api.deepseek.com",
        "api.xiaomimimo.com",
        "xiaomimimo.com",
    ];
    const MODELS: [&str; 3] = ["deepseek", "mimo", "stealth/missingno"];

    let model = route.model.to_lowercase();
    SERVERS.iter().any(|host| is_host(&route.url, host))
        || MODELS.iter().any(|name| model.contains(name))
}

/// The thoughts of one message in one request.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Shape<'a> {
    text: Option<&'a str>,
    content: Option<&'a str>,
    details: &'a [Value],
    /// Also for a record that no server gets.
    has_details: bool,
    signature: Option<&'a Value>,
    items: Items,
}

impl Shape<'_> {
    fn has_text(self) -> bool {
        let is_text = |text: &str| !text.trim_matches(is_space).is_empty();
        self.text.or(self.content).is_some_and(is_text)
    }

    /// Whether a message without a text says something with this.
    pub(super) fn has_payload(self) -> bool {
        self.has_text() || self.has_details || self.items != Items::None
    }

    /// Whether these are thoughts. Some servers refuse an answer that has nothing else.
    ///
    /// Hermes: `_is_thinking_only_assistant` in `run_agent.py`.
    pub(super) fn is_thought(self) -> bool {
        self.items != Items::Checkpoint
            && (self.has_text() || self.has_details || self.items == Items::Sealed)
    }

    /// Writes the fields after the text of the message.
    pub(super) fn write<M: SerializeMap>(self, message: &mut M) -> Result<(), M::Error> {
        let [text, content, all_details] = NAMES;
        if let Some(value) = self.text {
            message.serialize_entry(text, value)?;
        }
        if let Some(value) = self.content {
            message.serialize_entry(content, value)?;
        }
        let details: Vec<_> = self.details.iter().filter(|one| !is_native(one)).collect();
        if !details.is_empty() {
            message.serialize_entry(all_details, &details)?;
        }
        Ok(())
    }

    /// Writes what stands at the end of the message.
    pub(super) fn write_end<M: SerializeMap>(self, message: &mut M) -> Result<(), M::Error> {
        match self.signature {
            Some(signature) => message.serialize_entry("extra_content", signature),
            None => Ok(()),
        }
    }

    fn fields(self) -> Fields {
        let has_details = self.details.iter().any(|detail| !is_native(detail));
        Fields::new(self.text.is_some(), self.content.is_some(), has_details)
    }
}

/// The fields for thoughts that servers refused in a chat. The chat keeps them, so a gateway that starts again does not
/// ask with them again.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Refusals(BTreeMap<[String; 3], Fields>);

impl Refusals {
    /// The name in the settings of the chat, as in Hermes.
    pub(super) const NAME: &'static str = "reasoning_rejected_carriers";

    /// Reads the form of [`Self::to_json`]. What has another form does not count.
    pub(super) fn from_json(saved: &Value) -> Self {
        let mut all = Self::default();
        for refusal in saved.as_array().into_iter().flatten() {
            let Some([provider, host, model, fields]) =
                refusal.as_array().and_then(|parts| parts.as_array::<4>())
            else {
                continue;
            };
            let place = [provider, host, model].map(|part| part.as_str().map(str::to_owned));
            let ([Some(provider), Some(host), Some(model)], Some(fields)) =
                (place, fields.as_array())
            else {
                continue;
            };
            let has = |name: &str| fields.iter().any(|field| field == name);
            let [text, content, details] = NAMES.map(has);
            let known = all.0.entry([provider, host, model]).or_default();
            *known = known.or(Fields::new(text, content, details));
        }
        all
    }

    pub(super) fn to_json(&self) -> Value {
        let refusals = self.0.iter();
        let refusals = refusals
            .map(|([provider, host, model], fields)| json!([provider, host, model, fields.list()]));
        refusals.collect()
    }

    pub(super) fn of(&self, route: &Route) -> Fields {
        self.0.get(&place(route)).copied().unwrap_or_default()
    }

    /// Keeps the fields that the server refused with `problem`. Returns only the new ones, so the same request goes out
    /// again only for them.
    ///
    /// Hermes: `record_reasoning_field_rejection` in `agent/message_sanitization.py`.
    pub(super) fn add(
        &mut self,
        problem: &str,
        sent: &[Message],
        carriers: Carriers,
        route: &Route,
    ) -> Option<Fields> {
        let mut fields = refused(&problem.to_lowercase(), sent, carriers);
        if must_echo(route) {
            // This server always wants the field, so it only does not like the text in it.
            fields.content = false;
        }
        let known = self.of(route);
        let new = fields.without(known);
        if new.is_none() {
            return None;
        }
        self.0.insert(place(route), known.or(new));
        Some(new)
    }
}

/// One server can pass its models on to servers with other rules.
fn place(route: &Route) -> [String; 3] {
    let host = route.url.host_str().unwrap_or_default();
    let host = host.trim_start_matches('[').trim_end_matches(']');
    [
        route.provider.trim().to_lowercase(),
        host.to_owned(),
        route.model.trim().to_owned(),
    ]
}

/// The fields that a server refused. `problem` is all that it says, in small letters. A server names only one field, so the
/// ones that it would refuse next count too.
///
/// Hermes: `rejected_reasoning_fields` in `agent/message_sanitization.py`.
fn refused(problem: &str, sent: &[Message], carriers: Carriers) -> Fields {
    const UNKNOWN: [&str; 10] = [
        "extra inputs are not permitted",
        "is unsupported",
        "no such field",
        "unknown field",
        "unrecognized request argument",
        "unrecognized field",
        "unknown parameter",
        "unexpected field",
        "additional propert",
        "unknown key",
    ];
    static TWICE: LazyLock<Regex> =
        LazyLock::new(|| pattern(r"duplicate field[^a-z0-9_]{0,4}([a-z_][a-z0-9_]*)"));
    // The first name is also one of the request itself. So only a place in a message counts.
    static NAMED: LazyLock<[Regex; 3]> = LazyLock::new(|| {
        [
            pattern(r"messages[^\n]{0,80}?\breasoning\b"),
            pattern(r"\breasoning_content\b"),
            pattern(r"\breasoning_details\b"),
        ]
    });

    let answers = sent
        .iter()
        .filter(|message| message.role == Role::Assistant);
    let answers = answers.map(|message| carriers.shape(message).fields());
    if problem.contains("use one reasoning field per message") {
        let beside = answers.filter(|fields| fields.content);
        let beside = beside.fold(Fields::default(), Fields::or);
        return Fields {
            content: false,
            ..beside
        };
    }
    let mut twice = TWICE.captures_iter(problem);
    if twice.any(|field| ["reasoning", "reasoning_content"].contains(&&field[1])) {
        let mut answers = answers;
        let has_both = answers.any(|fields| fields.text && fields.content);
        return Fields::new(has_both, false, false);
    }
    if !UNKNOWN.iter().any(|words| problem.contains(words)) {
        return Fields::default();
    }
    let sent = answers.fold(Fields::default(), Fields::or);
    let [text, content, details] = [0, 1, 2].map(|place| NAMED[place].is_match(problem));
    let named = sent.and(Fields::new(text, content, details));
    if named.is_none() {
        Fields::default()
    } else if named.content {
        sent
    } else {
        sent.and(Fields::new(true, false, true))
    }
}

#[cfg(test)]
mod tests {
    use reqwest::Url;

    use super::*;
    use crate::gateway::llm::ForServer;

    /// The answers of Hermes (`test-kit/thoughts_oracle.py`).
    fn saved(part: &str) -> Vec<Value> {
        let all: Value =
            serde_json::from_str(include_str!("../../tests/gateway/hermes/thoughts.json")).unwrap();
        all[part].as_array().unwrap().clone()
    }

    fn chat() -> Vec<Message> {
        let rows = saved("rows").into_iter().map(|row| {
            let text = |name: &str| row[name].as_str().map(str::to_owned);
            let is_answer = row["role"] == "assistant";
            let role = if is_answer {
                Role::Assistant
            } else {
                Role::User
            };
            let thoughts = Thoughts {
                text: text("reasoning"),
                content: text("reasoning_content"),
                details: row["reasoning_details"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default(),
                items: Items::None,
            };
            let mut message = Message::new(role, row["content"].as_str().unwrap());
            message.thoughts = is_answer.then(|| thoughts.into());
            message
        });
        rows.collect()
    }

    fn route(case: &Value) -> Route {
        let url = case["url"].as_str().unwrap();
        Route {
            model: case["model"].as_str().unwrap().to_owned(),
            base_url: url.to_owned(),
            url: Url::parse(url).unwrap(),
            echoes_thoughts: case["echo"] == true,
            ..Route::example()
        }
    }

    fn sent(chat: &[Message], carriers: Carriers) -> Value {
        json!(
            chat.iter()
                .map(|message| ForServer(message, carriers))
                .collect::<Vec<_>>()
        )
    }

    /// The task: the thoughts go back to the model as in Hermes. Each server gets only the fields that it reads.
    #[test]
    fn each_server_gets_the_thoughts_as_from_hermes() {
        let chat = chat();
        for case in saved("routes") {
            let found = sent(&chat, Carriers::of(&route(&case)));
            assert_eq!(found, case["expected"], "{} {}", case["url"], case["model"]);
        }
    }

    /// The task: a server that refuses a field for thoughts does not get it again, also after a restart.
    #[test]
    fn a_refused_field_for_thoughts_stays_away_as_in_hermes() {
        let chat = chat();
        for case in saved("refusals") {
            let route = route(&case);
            let mut refusals = Refusals::default();
            let carriers = |refusals: &Refusals| Carriers::of(&route).without(refusals.of(&route));
            let errors = case["errors"].as_array().unwrap().iter();
            let left_out = errors.map(|error| {
                let now = carriers(&refusals);
                let new = refusals.add(error.as_str().unwrap(), &chat, now, &route);
                new.unwrap_or_default().list()
            });
            let left_out: Vec<_> = left_out.collect();
            let expected = &case["expected"];
            assert_eq!(json!(left_out), expected["left_out"], "{}", case["errors"]);
            let saved = &expected["saved"][Refusals::NAME];
            if !saved.is_null() {
                assert_eq!(refusals.to_json(), *saved, "{}", case["errors"]);
            }
            let after_restart = Refusals::from_json(saved);
            let found = sent(&chat, carriers(&after_restart));
            assert_eq!(found, expected["then"], "{}", case["errors"]);
        }
    }
}
