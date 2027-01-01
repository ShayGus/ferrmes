//! What a chat reads at the end of a turn: the answer of the model, or why there is none.
//!
//! The rules, the texts and the log lines are from Hermes (MIT, see test-kit/HERMES-LICENSE).

use std::{path::Path, sync::LazyLock, time::Duration};

use fancy_regex::Regex;
use ferrmes_redact::{KnownSecrets, Redactor, python};
use tracing::{info, warn};

use super::display::{Display, Thoughts};
use crate::gateway::{
    limits,
    media_extract::terminal_sentinel_start,
    session::EndOfTurn,
    stream_consumer::{is_intentional_silence_response, strip_trailing_silence_marker},
};

const RUN: &str = "gateway.run";

pub(super) const NO_HISTORY: &str = "⚠️ This session's history is temporarily unavailable, so this message was not processed. Ask the operator to inspect state.db, then resend after it is healthy. Use /reset only if you intentionally want to start a new conversation.";
pub(super) const GENERIC_FAILURE: &str = "⚠️ Something went wrong and I couldn't finish this reply. Use /retry to try again, or /new to start a fresh conversation. Technical details are in the gateway log (`ferrmes logs`).";
const STORAGE_FAILED: &str = "⚠️ Session storage was temporarily unavailable, so this turn was stopped to protect your conversation history. Your message should already be saved — please send it again in a moment.";
const STORAGE_FAILED_ON_DISK: &str = "⚠️ Session storage was temporarily unavailable, so this turn was stopped to protect your conversation history. Please check available disk space, then send your message again.";
const CONTEXT_OVERFLOW: &str = "⚠️ This conversation has grown too long for me to read all at once. Use /compress to shorten the history, or /new to start a fresh conversation.";
const INTERRUPTED_BEFORE_START: &str = "⚠️ Your message was interrupted before processing started (likely by a recent /stop). Please send it again.";
const NO_RESPONSE: &str = "⚠️ Processing completed but no response was generated. This may be a transient error — try sending your message again.";
const PREVIOUS_TURN_CLEANUP: &str = "⚠️ Your message wasn't processed (the previous turn was still being cleaned up). Please send it again.";
pub(super) const UNEXPECTED_SILENCE: &str = "⚠️ The model returned only a silence marker for a message that needed a reply. Try again or rephrase.";
const CONTEXT_EXHAUSTED: &str = "\n\n🔄 Session auto-reset — the conversation exceeded the maximum context size and could not be compressed further. Your next message will start a fresh session.";
const RATE_LIMITED: &str =
    "⏱️ The AI model service is rate-limiting requests. Wait a moment, then use /retry.";
const KEPT_FAILING: &str = "⚠️ The AI model service kept failing. Use /retry to try again, or /model to switch models. Details are in the gateway log (`ferrmes logs`).";
/// These codes already come with a whole sentence for the person (`SITE_FAILURE_CODES`).
const WHOLE_SENTENCES: [&str; 9] = [
    "context_overflow",
    "truncated",
    "invalid_response",
    "empty_response",
    "loop_error",
    "interpreter_shutdown",
    "session_busy",
    "gateway_connection",
    "host_error",
];

const CONNECTION_ERRORS: [&str; 13] = [
    r"(?:\w+\.)?(?:api\s*)?connection\s*(?:error|timeout)",
    r"(?:\w+\.)?connect\s*(?:error|timeout)",
    r"connection\s+refused",
    r"connection\s+reset",
    r"connection\s+aborted",
    r"actively\s+refused",
    r"winerror\s+10061\b",
    r"errno\s+111\b",
    r"no\s+route\s+to\s+host",
    r"network\s+is\s+unreachable",
    r"cannot\s+connect",
    r"failed\s+to\s+establish",
    r"could\s+not\s+connect",
];

#[expect(
    clippy::expect_used,
    reason = "the patterns are part of the program, and the tests use them"
)]
fn pattern(text: &str) -> Regex {
    Regex::new(&format!("(?i){text}")).expect("the patterns of this file are right")
}

/// Which of the causes a text names. The first one wins: a limit often comes with words about the sign-in.
static CAUSES: LazyLock<[(Regex, &str); 6]> = LazyLock::new(|| {
    [
        (
            pattern(r"(rate\s+limit|rate-limited|\b429\b|quota|usage\s+limit)"),
            RATE_LIMITED,
        ),
        (
            pattern(
                r"(provider\s+authentication\s+failed|incorrect\s+api\s+key|invalid\s+api\s+key|(?<![\d:,.])401(?!\d))",
            ),
            "⚠️ Sign-in to the AI model service failed. Use /login to sign in again, or ask whoever runs this bot to run `ferrmes doctor` on the host.",
        ),
        (
            pattern(
                r"(cybersecurity\s+risk|security\s+policy|safety\s+policy|policy\s+violation|violat(?:e|es|ed|ion)|blocked\s+(?:because|by|under)|request\s+(?:was\s+)?(?:blocked|rejected)|disallowed|moderation)",
            ),
            "⚠️ The AI model service rejected this request. Try rephrasing your message, or use /model to switch models.",
        ),
        (
            pattern(
                r"(connection\s+reset|connection\s+aborted|errno\s+104\b|errno\s+103\b|broken\s+pipe|server\s+disconnected|peer\s+closed\s+connection|connection\s+was\s+closed|network\s+connection\s+lost|unexpected\s+eof|incomplete\s+chunked\s+read|response\s+ended\s+prematurely|socket\s+hang\s+up|(?:\w+\.)?remoteprotocolerror|(?:\w+\.)?readerror)",
            ),
            "⚠️ The connection to the AI model service was interrupted mid-request — usually transient. Use /retry to try again; if it keeps happening, run `ferrmes doctor` on the host.",
        ),
        (
            pattern(
                r"(connection\s+refused|actively\s+refused|winerror\s+10061\b|errno\s+111\b|no\s+route\s+to\s+host|network\s+is\s+unreachable|cannot\s+connect|failed\s+to\s+establish|could\s+not\s+connect|(?:\w+\.)?connect\s*(?:error|timeout))",
            ),
            "⚠️ The AI model service isn't reachable right now — the configured model endpoint is not running or is unreachable. Wait a moment and use /retry; if it persists, run `ferrmes doctor` on the host.",
        ),
        (
            pattern(&format!("({})", CONNECTION_ERRORS.join("|"))),
            "⚠️ ferrmes could not reach the AI model service (no further detail from the SDK). Use /retry to try again; if it persists, run `ferrmes doctor` on the host.",
        ),
    ]
});

/// The start of a raw answer of a model server that failed.
static RAW_FAILURE: LazyLock<Regex> = LazyLock::new(|| {
    let starts = [
        r"api\s+(?:call\s+)?failed",
        r"provider\s+authentication\s+failed",
        r"non-retryable\s+error",
        r"rate\s+limited\s+after\s+\d+\s+(?:retries|attempts?)\b",
        r"error\s+code\s*:",
        r"http\s*\d{3}\b",
        r"incorrect\s+api\s+key",
        r"invalid\s+api\s+key",
        r"unexpected\s+status\s+\d{3}\s+(?:[A-Za-z][\w' -]{0,40}|<unknown status code>):",
    ];
    let starts = starts
        .into_iter()
        .chain(CONNECTION_ERRORS.into_iter().take(8));
    let starts: Vec<&str> = starts
        .chain([r"all\s+connection\s+attempts\s+failed"])
        .collect();
    // In Python the sign that makes "⚠️" an emoji is no part of a word, but the `\w` of this crate has it.
    pattern(&format!(
        r"^\s*([^\p{{L}}\p{{N}}_]*\s*)?({})",
        starts.join("|")
    ))
});

/// The lines about a turn that stay in the log (`_TELEGRAM_NOISY_STATUS_RE`). This port has no compaction, so the
/// texts of a compaction are not in the list.
static NOISE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"(?s)(auxiliary\s+.+\s+failed|compression\s+summary\s+failed|fallback\s+context\s+marker|configured\s+compression\s+model\s+.+\s+failed|no\s+auxiliary\s+llm\s+provider\s+configured|auto-lowered\s+compression\s+threshold|auto-lowered\s+(?:this\s+)?session'?s?\s+threshold|configured\s+auxiliary\s+compression\s+provider\s+.+\s+unavailable|skipping\s+concurrent\s+compression|resumed\s+after\s+\d+s\s+idle\s+[—-]\s+compacting|preflight\s+compression|pre[- ]api\s+compression|context\s+too\s+large\s+\(~[\d,]+\s+tokens\)\s+[—-]+\s+compressing|compressed\s+\d[\d,]*\s+(?:→|->)\s+\d[\d,]*\s+messages,\s+retrying|compressed\s+~[\d,]+\s+(?:→|->)\s+~[\d,]+\s+tokens,\s+retrying|context\s+reduced\s+to\s+[\d,]+\s+tokens\s+\(was\s+[\d,]+\),\s+retrying|session\s+compressed\s+\d+\s+times|rate\s+limited\.\s+waiting\s+\d|retrying(?:\s+\(\d+/\d+\))?\s+in\s+\d|model\s+returning\s+empty\s+responses\s+[—-]+\s+switching\s+to\s+fallback|repeatedly\s+returning\s+empty\s+content\s+[—-]+\s+skipping\s+further\s+retries|max\s+retries\s+\(\d+\).*(?:trying\s+fallback|exhausted|invalid\s+responses)|stream\s+(?:drop|drop\s+mid\s+tool-call).+retry\s+\d|stale\s+connections\s+from\s+a\s+previous\s+provider\s+issue)",
    )
});

/// A search that is too deep finds nothing, so that the text stays as it is.
fn has(pattern: &Regex, text: &str) -> bool {
    pattern.is_match(text).unwrap_or_default()
}

/// Whether the text is a failure of a model server and not an answer. Such a text is short and starts with the failure.
fn is_raw_failure(text: &str) -> bool {
    let text = text.trim();
    text.chars().count() <= 400 && text.matches('\n').count() <= 4 && has(&RAW_FAILURE, text)
}

fn explain_failure(text: &str) -> String {
    let cause = CAUSES.iter().find(|(cause, _)| has(cause, text));
    let Some((_, reply)) = cause else {
        return KEPT_FAILING.to_owned();
    };
    let wait = limits::time_in_text(text).unwrap_or_default();
    if *reply == RATE_LIMITED && wait >= Duration::from_secs(120) {
        let seconds = wait.as_secs();
        let window = if seconds >= 3600 {
            format!("~{}h", seconds.div_ceil(3600))
        } else {
            format!("~{} min", seconds.div_ceil(60))
        };
        return format!(
            "⏱️ The AI model service's usage limit is reached; it resets in {window}. Use /retry after that, or /model to switch models."
        );
    }
    (*reply).to_owned()
}

/// Hides keys in the texts for a chat. It works also if the person turned the search for keys off.
pub(super) struct Hider<'r> {
    pub(super) redactor: &'r Redactor,
    pub(super) known: &'r KnownSecrets,
    pub(super) keeps_phone_numbers: bool,
    /// Another program reads the texts, so they stay as they are (`_GATEWAY_RAW_TEXT_PLATFORMS`).
    pub(super) keeps_all: bool,
}

impl Hider<'_> {
    pub(super) fn hide(&self, text: &str) -> String {
        if self.keeps_all {
            return text.to_owned();
        }
        let text = self.known.redact(text);
        self.redactor
            .outgoing(self.keeps_phone_numbers)
            .redact(&text)
    }

    /// `_sanitize_gateway_final_response`.
    pub(super) fn clean(&self, text: &str) -> String {
        if self.keeps_all {
            return text.to_owned();
        }
        let text = terminal_sentinel_start(text).map_or(text, |start| text[..start].trim_end());
        if text
            .trim()
            .starts_with("Operation interrupted: waiting for model response (")
        {
            return String::new();
        }
        let text = self.hide(text);
        if is_raw_failure(&text) {
            explain_failure(&text)
        } else {
            text
        }
    }

    /// A line about the running turn, if the chat needs it (`_prepare_gateway_status_message`).
    pub(super) fn status(&self, line: &str) -> Option<String> {
        let line = line.trim();
        if self.keeps_all {
            return Some(line.to_owned()).filter(|line| !line.is_empty());
        }
        let line = self.hide(line);
        (!line.is_empty() && !has(&NOISE, &line) && !is_raw_failure(&line)).then_some(line)
    }
}

/// Whether an answer of only a marker for silence sends nothing.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum MayBeSilent {
    No,
    Yes,
    /// The chat hides warnings, and the answer to such a marker is one.
    InPlaceOfAWarning,
}

/// Who gets the answer, and what the person can turn on.
#[derive(Clone, Copy)]
pub(super) struct Reader {
    /// Another bot. It reads each notice as a new message, so it gets only the words of the model.
    pub(super) is_bot: bool,
    /// Nobody waits for an answer, so the model may say nothing.
    pub(super) may_be_silent: MayBeSilent,
    pub(super) shows_reasoning: bool,
}

/// The text of an answer.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Reply {
    pub(super) text: String,
    /// The model decided to say nothing.
    pub(super) is_silent: bool,
}

/// Makes the text for the chat (`_hmwa_shape_agent_response` and the notes after it).
pub(super) fn reply(
    end: &EndOfTurn,
    reader: Reader,
    hider: &Hider<'_>,
    display: &Display,
    place: &str,
) -> Reply {
    if !end.has_run {
        let text = if reader.is_bot { "" } else { NO_HISTORY };
        return Reply {
            text: text.to_owned(),
            is_silent: false,
        };
    }
    let mut response = end.response.clone();
    let is_silent = !end.is_failed && is_intentional_silence_response(&response);
    if is_silent && (reader.may_be_silent != MayBeSilent::No || reader.is_bot) {
        if reader.may_be_silent == MayBeSilent::InPlaceOfAWarning {
            let app = display.app.name();
            info!(target: RUN, "silence marker kept silent: warning notifications are suppressed for {app} chat={place}");
        }
        return Reply {
            text: String::new(),
            is_silent: true,
        };
    }
    if is_silent {
        let app = display.app.name();
        warn!(target: RUN, "silence marker rejected on a user turn: platform={app} chat={place}");
        UNEXPECTED_SILENCE.clone_into(&mut response);
    }
    if reader.is_bot && (response == "(empty)" || end.is_failed) {
        response.clear();
    }
    if response == "(empty)" {
        let model = end.model.as_deref().map_or("", str::trim);
        let model = if model.is_empty() { "The model" } else { model };
        response = format!(
            "⚠️ {model} didn't produce a reply this time, even after retries. Send `continue` to try again, or switch models with /model."
        );
    }
    let mut text = strip_trailing_silence_marker(&response);
    if !reader.is_bot {
        text = explain_nothing(end, text);
    }
    let mut text = hider.clean(&text);
    if reader.shows_reasoning
        && !text.is_empty()
        && let Some(thoughts) = end
            .thoughts
            .as_ref()
            .filter(|thoughts| !thoughts.is_empty())
    {
        text = format!("{}\n\n{text}", reasoning(&hider.hide(thoughts), display));
    }
    if !reader.is_bot {
        if let Some(notice) = end.notice {
            text = if text.trim().is_empty() {
                notice.to_owned()
            } else {
                format!("{}\n\n{notice}", text.trim())
            };
        }
        if end.is_exhausted {
            text += CONTEXT_EXHAUSTED;
        }
    }
    Reply {
        text,
        is_silent: false,
    }
}

/// `_normalize_empty_agent_response`.
pub(super) fn explain_nothing(end: &EndOfTurn, text: String) -> String {
    let is_too_long = is_context_overflow(end);
    if !(text.is_empty() || is_too_long && is_raw_failure(&text)) {
        return text;
    }
    let start = |text: &str, length| text.chars().take(length).collect::<String>();
    if end.is_failed {
        if let Some(text) = explain_storage(end) {
            return text;
        }
        if is_too_long {
            return CONTEXT_OVERFLOW.to_owned();
        }
        let error = end.error.as_deref().unwrap_or("unknown error");
        warn!(target: RUN, "Agent turn failed; reply sanitized for chat. Detail: {}", start(error, 500));
        return GENERIC_FAILURE.to_owned();
    }
    if end.is_interrupted {
        return if end.calls == 0 {
            INTERRUPTED_BEFORE_START.to_owned()
        } else {
            text
        };
    }
    if end.calls == 0 {
        return if end.is_partial {
            text
        } else {
            PREVIOUS_TURN_CLEANUP.to_owned()
        };
    }
    if !end.is_partial {
        return NO_RESPONSE.to_owned();
    }
    let error = end.error.as_deref().unwrap_or("processing incomplete");
    if is_raw_failure(error) {
        warn!(target: RUN, "Agent turn ended partially; reply sanitized for chat. Detail: {}", start(error, 500));
        return stopped("");
    }
    let is_whole = end
        .failure_reason
        .is_some_and(|reason| WHOLE_SENTENCES.contains(&reason));
    if is_whole && !error.trim().is_empty() {
        return if error.starts_with("⚠️") {
            error.to_owned()
        } else {
            format!("⚠️ {error}")
        };
    }
    stopped(&format!(": {}", start(error, 200)))
}

/// Whether the turn failed because the chat is too long (`is_context_overflow_failure_result`). The last guess of
/// Hermes, for a failure without a reason, is not here: each failure of this port has one.
pub(super) fn is_context_overflow(end: &EndOfTurn) -> bool {
    const TOO_LONG: [&str; 3] = ["context_overflow", "payload_too_large", "long_context_tier"];
    const SAY_NOTHING: [&str; 2] = ["format_error", "unknown"];
    const PHRASES: [&str; 12] = [
        "context length",
        "context size",
        "context window",
        "maximum context",
        "token limit",
        "too many tokens",
        "reduce the length",
        "exceeds the limit",
        "request entity too large",
        "prompt is too long",
        "payload too large",
        "input is too long",
    ];
    if !end.is_failed || end.is_exhausted {
        return end.is_failed;
    }
    match end.failure_reason {
        Some(reason) if TOO_LONG.contains(&reason) => true,
        Some(reason) if !SAY_NOTHING.contains(&reason) => false,
        _ => {
            let error = end.error.as_deref().unwrap_or_default().to_lowercase();
            PHRASES.iter().any(|phrase| error.contains(phrase))
        }
    }
}

/// `storage_failure_reply`.
fn explain_storage(end: &EndOfTurn) -> Option<String> {
    let reason = end.failure_reason.unwrap_or_default();
    let error = end.error.as_deref().unwrap_or_default();
    let words = error.to_lowercase();
    if !reason.starts_with("session_persistence_failed") && !words.contains("session storage") {
        return None;
    }
    Some(if end.is_unsaved_after_tools {
        error.to_owned()
    } else if reason.ends_with(":disk") || words.contains("disk") {
        STORAGE_FAILED_ON_DISK.to_owned()
    } else {
        STORAGE_FAILED.to_owned()
    })
}

fn stopped(reason: &str) -> String {
    format!(
        "⚠️ I had to stop before finishing{reason}. Use /retry to try again, or /compress if this conversation has grown very long."
    )
}

/// The last thoughts of the model, for a block above the answer.
pub(super) fn reasoning(thoughts: &str, display: &Display) -> String {
    const MOST_LINES: usize = 15;
    let thoughts = thoughts.trim();
    let lines: Vec<&str> = python::lines(thoughts).collect();
    let shown = if lines.len() > MOST_LINES {
        let more = lines.len() - MOST_LINES;
        format!(
            "{}\n_... ({more} more lines)_",
            lines[..MOST_LINES].join("\n")
        )
    } else {
        thoughts.to_owned()
    };
    let (head, prefix, empty) = match display.thoughts() {
        Thoughts::Quote => ("> 💭 **Reasoning:**", "> ", ">"),
        Thoughts::Small => ("-# 💭 Reasoning", "-# ", "-#"),
        Thoughts::Code => {
            let shown = shown.replace("```", r"\`\`\`");
            return format!("💭 **Reasoning:**\n```\n{shown}\n```");
        }
    };
    let quoted: Vec<String> = python::lines(&shown)
        .map(|line| {
            if line.is_empty() {
                empty.to_owned()
            } else {
                format!("{prefix}{line}")
            }
        })
        .collect();
    format!("{head}\n{}", quoted.join("\n"))
}

/// What the line below an answer can say.
pub(super) struct FooterFacts<'f> {
    pub(super) model: Option<&'f str>,
    pub(super) served_model: Option<&'f str>,
    pub(super) context_tokens: u64,
    pub(super) context_length: Option<u64>,
    pub(super) folder: Option<&'f Path>,
    pub(super) user_home: Option<&'f Path>,
    pub(super) turn: Duration,
}

/// The line below an answer, or nothing (`build_footer_line`).
pub(super) fn footer(facts: &FooterFacts<'_>, display: &Display) -> String {
    let (is_on, fields) = display.footer();
    if is_on {
        footer_of(facts, &fields)
    } else {
        String::new()
    }
}

pub(super) fn footer_of(facts: &FooterFacts<'_>, fields: &[String]) -> String {
    let parts = fields.iter().filter_map(|field| {
        let part = match &**field {
            "model" => facts.model?.rsplit('/').next()?.to_owned(),
            "served_model" => {
                let (asked, served) = (facts.model.unwrap_or_default(), facts.served_model?);
                let name = asked.rsplit('/').next()?;
                if served.is_empty() || [asked, name].contains(&served) {
                    return None;
                }
                format!("{name} → {served}")
            }
            "context_pct" => {
                let length = facts.context_length.filter(|length| *length > 0)?;
                #[expect(
                    clippy::cast_precision_loss,
                    reason = "a number of tokens is far below 2^52"
                )]
                let share = facts.context_tokens as f64 / length as f64 * 100.0;
                format!("{}%", share.round_ties_even().clamp(0.0, 100.0))
            }
            "latency" => latency(facts.turn),
            "cwd" => {
                let folder = facts.folder?;
                match facts.user_home.map(|home| folder.strip_prefix(home)) {
                    Some(Ok(below)) if below.as_os_str().is_empty() => "~".to_owned(),
                    Some(Ok(below)) => format!("~/{}", below.display()),
                    _ => folder.display().to_string(),
                }
            }
            _ => return None,
        };
        (!part.is_empty()).then_some(part)
    });
    parts.collect::<Vec<_>>().join(" · ")
}

fn latency(turn: Duration) -> String {
    let seconds = turn.as_secs_f64();
    if seconds < 1.0 {
        return "<1s".to_owned();
    }
    let seconds = Duration::from_secs_f64(seconds.round_ties_even()).as_secs();
    if seconds < 60 {
        format!("{seconds}s")
    } else {
        format!("{}m{:02}s", seconds / 60, seconds % 60)
    }
}
