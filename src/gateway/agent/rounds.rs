//! The tools of one turn: their limits, what they know about the chat, and the rows that they make.

use std::{
    collections::HashSet,
    sync::{Arc, LazyLock},
    time::Duration,
};

use ferrmes_approval::threat_patterns::{ThreatScope, scan_for_threats};
use ferrmes_redact::{KnownSecrets, Options, Redactor};
use ferrmes_terminal_tool::SudoUser;
use ferrmes_tools::{
    ActiveModel, CallIds, ChatLog, ChatWriter, FailedEdits, InlineToolRegistry, Interrupt,
    LoggedRow, PictureSupport, ToolCallGuardrailConfig, ToolCallGuardrailController, ToolContext,
    ToolExecutor, ToolExecutorConfig, ToolOutputLimits, ToolRound, ToolRoundVerdict,
    ToolValidationState, ValidationLine, budget_for_context_window, is_truthy_value,
};
use ferrmes_types::{AssistantMessage, NewMessage, SessionId as SavedId, str_repr};
use regex::Regex;
use serde_json::{Map, Value};

use super::{
    ChatAgent,
    commands::{self, Known, OfTurn},
    events::ToolEvents,
    name_of,
    permissions::{self, Asker, Rules},
    reviewer::Reviewer,
};
use crate::gateway::{
    reasoning::Thoughts,
    saved,
    session::{Session, TakesQuestions},
    text::pattern,
    turn::Round,
};

/// The usual limit for one call and for one group of calls, in seconds.
const USUAL_LIMIT: f64 = 420.0;
/// A longer limit counts as this one, in seconds. It is one year.
const LONGEST_LIMIT: f64 = 31_536_000.0;

/// A picture or another file inside a text. A part of its base64 can look like a key, and without that part the model
/// server cannot read the file.
static INLINE_MEDIA: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"(?-i)\A(?:data:[\w.+-]+/[\w.+-]+;base64,[A-Za-z0-9+/=\s\x1c-\x1f]*)\z")
});

/// What the tools of one turn work with.
pub(in crate::gateway) struct ToolTurn {
    executor: ToolExecutor,
    context: ToolContext,
    offered: HashSet<String>,
    validation: ToolValidationState,
    guardrails: ToolCallGuardrailController,
    log: ChatLog,
    events: Arc<ToolEvents>,
    _known: Known,
    _questions: TakesQuestions,
}

/// The turn that needs tools.
pub(in crate::gateway) struct ForTurn {
    pub(in crate::gateway) part: SavedId,
    pub(in crate::gateway) turn: String,
    pub(in crate::gateway) model: String,
    pub(in crate::gateway) provider: String,
    pub(in crate::gateway) context_length: Option<u64>,
    /// The tools that each request names.
    pub(in crate::gateway) tools: Arc<[Value]>,
    pub(in crate::gateway) file: Arc<dyn ChatWriter>,
    pub(in crate::gateway) asker: Asker,
    pub(in crate::gateway) questions: TakesQuestions,
    pub(in crate::gateway) reviewer: Reviewer,
    pub(in crate::gateway) sudo_user: SudoUser,
}

/// What a round needs to know about the chat before it.
pub(in crate::gateway) struct ChatBefore {
    /// The ids of all earlier calls.
    pub(in crate::gateway) call_ids: HashSet<String>,
    pub(in crate::gateway) ends_with_result: bool,
}

impl ChatAgent {
    /// Prepares the tools for one turn of this chat. It reads the settings.
    pub(in crate::gateway) fn tools_for(&self, session: Arc<Session>, turn: ForTurn) -> ToolTurn {
        let settings = self.agent.settings();
        let output_limits = ToolOutputLimits::from_yaml(&settings);
        let folder_rules = self.folder_rules(&settings);
        let settings = settings.to_json();
        let at_the_start = self.settings.to_json();
        let part = turn.part.to_string();
        let mut context = ToolContext::new(self.folder.get(), self.agent.home.clone());
        context.cwd = self.folder.clone();
        context.call_ids = CallIds {
            task_id: Some(part.clone()),
            session_id: Some(part),
            turn_id: Some(turn.turn.clone()),
            conversation_id: Some(self.chat.to_string()),
            ..CallIds::default()
        };
        self.platform.clone_into(&mut context.platform);
        context.model = ActiveModel {
            provider: turn.provider,
            name: turn.model,
            pictures: PictureSupport::default(),
        };
        let names = turn.tools.iter().filter_map(name_of);
        context.enabled_tools = names.map(str::to_owned).collect();
        context.output_limits = output_limits;
        context.redactor = Arc::clone(&self.agent.redactor);
        context.secrets = Arc::clone(&self.agent.known_secrets);
        context.archives = context
            .archives
            .with_retention_days(retention_days(&settings));
        context.threat_scan = Some(Arc::new(|text| {
            scan_for_threats(text, ThreatScope::Context)
        }));
        context.folder_rules = folder_rules;
        let app = turn.asker.chat_app.as_ref();
        let has_many_actors = app.map(|app| Arc::clone(&app.has_many_actors));
        let of_chat = commands::of_chat(self.chat.as_str(), turn.part.as_str(), &turn.asker);
        let gate = permissions::gate(
            Arc::clone(&self.agent.approvals),
            &self.agent.home,
            self.launch.frozen_approvals().cloned(),
            turn.asker,
            context.interrupt.clone(),
            Arc::new(turn.reviewer),
        );
        let known = self.agent.turns.add(
            turn.turn,
            OfTurn {
                settings: self.settings.clone(),
                variables: of_chat,
                has_many_actors: has_many_actors.unwrap_or_default(),
                folder: self.cwd.clone(),
                rules: Arc::new(Rules(Arc::clone(&gate))),
                sudo_user: turn.sudo_user,
            },
        );
        context.approval = gate;
        let files = self.agent.files.clone();
        let events = Arc::new(ToolEvents::new(session, context.clone(), files));
        context.events = Arc::clone(&events) as _;
        let guardrails = at_the_start.get("tool_loop_guardrails");
        let guardrails = ToolCallGuardrailConfig::from_json(guardrails, Some(&self.platform));
        ToolTurn {
            executor: ToolExecutor::with_config(
                Arc::clone(&self.agent.registry),
                InlineToolRegistry::new(),
                self.limits(&settings, &at_the_start, turn.context_length),
            ),
            offered: context.enabled_tools.iter().cloned().collect(),
            context,
            validation: ToolValidationState::default(),
            guardrails: ToolCallGuardrailController::new(guardrails),
            log: ChatLog::new(turn.file, turn.part),
            events,
            _known: known,
            _questions: turn.questions,
        }
    }

    fn limits(
        &self,
        settings: &Value,
        at_the_start: &Value,
        context_length: Option<u64>,
    ) -> ToolExecutorConfig {
        let timeouts = &settings["timeouts"]["tools"];
        let variable = "HERMES_CONCURRENT_TOOL_TIMEOUT_S";
        let of_group = limit_in(timeouts, "concurrent_batch").or_else(|| {
            let value = self.agent.variable(variable)?;
            let value = value.trim();
            if value.is_empty() {
                return None;
            }
            let number = number(value);
            if number.is_none() {
                tracing::warn!(target: "agent.deadline", "invalid {variable}={}; ignoring", str_repr(value));
            }
            number
        });
        let of_group = of_group.unwrap_or(USUAL_LIMIT);
        let of_call = limit_in(timeouts, "sequential_call").unwrap_or(of_group);
        let context_length = context_length.and_then(|length| usize::try_from(length).ok());
        let of_servers = settings["tool_budget"]["mcp_result_size_chars"].as_u64();
        let of_servers = of_servers.and_then(|size| usize::try_from(size).ok());
        ToolExecutorConfig {
            sequential_timeout: to_duration(of_call),
            concurrent_timeout: to_duration(of_group),
            budget: budget_for_context_window(context_length, of_servers),
            stall_guards_enabled: at_the_start
                .pointer("/agent/stall_guards")
                .is_none_or(is_truthy_value),
            ..ToolExecutorConfig::default()
        }
    }

    /// The text of the model as the chat keeps it: without keys, if the person did not turn that off.
    pub(in crate::gateway) fn without_keys(&self, text: &str) -> String {
        let settings = self.agent.settings().to_json();
        let phone_numbers = &settings["security"]["redact_phone_numbers"];
        if !matches!(phone_numbers, Value::Null | Value::Bool(_)) {
            tracing::warn!(
                target: "agent.redact_phone_policy",
                "security.redact_phone_numbers must be true or false, got {}; phone numbers stay masked",
                repr(phone_numbers)
            );
        }
        let options = Options {
            keeps_phone_numbers: *phone_numbers == Value::Bool(false),
            ..Options::default()
        };
        let redacted = self.agent.redactor.redact(text, options);
        // Hermes `redact_sensitive_text` always masks registered known secrets (such as sudo passwords)
        // even when `security.redact_secrets: false`.
        self.agent.known_secrets.redact(&redacted)
    }

    /// The same for the thoughts of the model. As in Hermes, the setting for phone numbers does not count there.
    pub(in crate::gateway) fn hide_keys_in(&self, thoughts: &mut Thoughts) {
        thoughts.hide_keys(|text| {
            let redacted = self.agent.redactor.redact(text, Options::default());
            self.agent.known_secrets.redact(&redacted)
        });
    }

    /// The same for each text of a stored result. As in Hermes, the setting for phone numbers does not count there.
    pub(in crate::gateway) fn hide_keys_in_result(&self, result: &mut Value) {
        hide_keys(&self.agent.redactor, &self.agent.known_secrets, result);
    }

    /// The same for the note of an error that a chat keeps (`_redact_display_metadata`). The error came from a provider
    /// or a tool, so it hides keys also if the person turned the search for keys off.
    pub(in crate::gateway) fn hide_keys_in_note(&self, note: &mut Value) {
        match note {
            Value::String(text) => {
                let options = Options {
                    always: true,
                    ..Options::default()
                };
                let known = self.agent.known_secrets.redact(text);
                *text = self.agent.redactor.redact(&known, options);
            }
            Value::Array(items) => items
                .iter_mut()
                .for_each(|item| self.hide_keys_in_note(item)),
            Value::Object(fields) => fields
                .values_mut()
                .for_each(|field| self.hide_keys_in_note(field)),
            _ => {}
        }
    }
}

fn hide_keys(redactor: &Redactor, known_secrets: &KnownSecrets, value: &mut Value) {
    match value {
        Value::String(text) if !INLINE_MEDIA.is_match(text) => {
            let redacted = redactor.redact(text, Options::default());
            *text = known_secrets.redact(&redacted);
        }
        Value::Array(items) => items
            .iter_mut()
            .for_each(|item| hide_keys(redactor, known_secrets, item)),
        Value::Object(fields) => fields
            .values_mut()
            .for_each(|field| hide_keys(redactor, known_secrets, field)),
        _ => {}
    }
}

impl ToolTurn {
    /// Checks the calls, saves them, runs them and saves their results.
    pub(in crate::gateway) async fn run(
        &mut self,
        round: Round,
        before: ChatBefore,
        on_saved: &(dyn Fn(&NewMessage) + Send + Sync),
    ) -> ToolRoundVerdict {
        let round = ToolRound {
            answer: AssistantMessage {
                finish_reason: Some(round.reason),
                reasoning: saved::reasoning(&round.thoughts),
                ..AssistantMessage::new(round.text)
            },
            tool_calls: round.calls,
            provider_data: &mut Map::new(),
            offered: &self.offered,
            taken_call_ids: &before.call_ids,
            follows_tool_result: before.ends_with_result,
            on_saved,
        };
        let run = self.executor.run_tool_round(
            round,
            &self.context,
            &mut self.validation,
            &mut self.guardrails,
            &mut self.log,
        );
        run.await
    }

    /// Stops the tools that run.
    pub(in crate::gateway) fn interrupt(&self) -> Interrupt {
        self.context.interrupt.clone()
    }

    pub(in crate::gateway) fn failed_edits(&self) -> FailedEdits {
        self.context.failed_edits.clone()
    }

    pub(in crate::gateway) fn events(&self) -> Arc<ToolEvents> {
        Arc::clone(&self.events)
    }

    /// The new rows of the chat since the last call.
    pub(in crate::gateway) fn take_rows(&mut self) -> Vec<LoggedRow> {
        self.log.take_rows()
    }

    /// What the person has to know about calls that cannot run.
    pub(in crate::gateway) fn take_lines(&mut self) -> Vec<ValidationLine> {
        std::mem::take(&mut self.validation.lines)
    }
}

/// `sessions.retention_days`. `None` stands for a value that is no number.
fn retention_days(settings: &Value) -> Option<f64> {
    const USUAL: f64 = 90.0;
    match &settings["sessions"]["retention_days"] {
        Value::Null => settings["sessions"]
            .get("retention_days")
            .map_or(Some(USUAL), |_| None),
        value => to_number(value),
    }
}

/// A limit from the settings. The log lines about limits are from Hermes (MIT, see test-kit/HERMES-LICENSE).
///
/// Hermes: `resolve_timeout` in `agent/deadline.py`.
fn limit_in(timeouts: &Value, name: &str) -> Option<f64> {
    let value = timeouts.get(name).filter(|value| !value.is_null())?;
    let number = to_number(value).filter(|number| !number.is_nan() && !value.is_boolean());
    if number.is_none() {
        tracing::warn!(
            target: "agent.deadline",
            "timeouts.tools.{name}: invalid value {} in config.yaml; ignoring",
            repr(value)
        );
    }
    number
}

/// `None` is no limit.
fn to_duration(seconds: f64) -> Option<Duration> {
    let seconds = (seconds > 0.0).then_some(seconds)?;
    Duration::try_from_secs_f64(seconds.min(LONGEST_LIMIT)).ok()
}

/// `float(value)` of Python.
pub(in crate::gateway) fn to_number(value: &Value) -> Option<f64> {
    match value {
        Value::Bool(is_one) => Some(f64::from(u8::from(*is_one))),
        Value::Number(number) => number.as_f64(),
        Value::String(text) => number(text),
        Value::Null | Value::Array(_) | Value::Object(_) => None,
    }
}

/// `float(text)` of Python. It allows one `_` between two digits.
pub(super) fn number(text: &str) -> Option<f64> {
    let text = text.trim();
    let is_digit = |place: Option<usize>| {
        place
            .and_then(|place| text.as_bytes().get(place))
            .is_some_and(u8::is_ascii_digit)
    };
    let mut lines = text.match_indices('_');
    let are_lines_good =
        lines.all(|(place, _)| is_digit(place.checked_sub(1)) && is_digit(Some(place + 1)));
    if !are_lines_good {
        return None;
    }
    text.replace('_', "").parse().ok()
}

pub(in crate::gateway) fn repr(value: &Value) -> String {
    match value {
        Value::String(text) => str_repr(text.as_str()),
        value => value.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// `tests/gateway/test_session_results.py` of Hermes (MIT, see test-kit/HERMES-LICENSE). The base64 of the picture
    /// has a part that looks like a key.
    #[test]
    fn a_picture_in_a_stored_result_stays_whole_beside_a_hidden_key() {
        let picture = format!(
            "data:image/jpeg;base64,/9j/4AAQ{}+VeyJNurQWERTYqwertyQWERTYgqvU+lNORnIwKkmG04U=",
            "A".repeat(40)
        );
        let key = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dozjgNryP4J3jVmNHl0w5N_XNy_IOH0d3NLQxpCw8Mk";
        let known = KnownSecrets::new();
        known.add_vault_value("SudoPassSecret12345");
        let mut result = json!({
            "final_response": format!("token {key} pass SudoPassSecret12345"),
            "error": format!("data:text/plain,{key}"),
            "messages": [{"role": "tool", "content": [
                {"type": "image_url", "image_url": {"url": picture}},
                {"type": "text", "text": format!("token {key} SudoPassSecret12345")},
            ]}],
        });
        hide_keys(&Redactor::new(true), &known, &mut result);
        let content = &result["messages"][0]["content"];
        assert_eq!(content[0]["image_url"]["url"], picture);
        for hidden in [
            &result["final_response"],
            &result["error"],
            &content[1]["text"],
        ] {
            let hidden = hidden.as_str().unwrap();
            assert!(!hidden.contains(key), "{hidden}");
            assert!(!hidden.contains("SudoPassSecret12345"), "{hidden}");
        }
        let mut disabled_result = json!({"final_response": "SudoPassSecret12345"});
        hide_keys(&Redactor::new(false), &known, &mut disabled_result);
        assert!(
            !disabled_result["final_response"]
                .as_str()
                .unwrap()
                .contains("SudoPassSecret12345")
        );
    }
}
