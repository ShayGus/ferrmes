//! One round of the chat loop: check the calls of an answer, save them, run them (`agent/turn_tool_round.py`).

use std::{
    collections::{HashMap, HashSet},
    time::Duration,
};

use ferrmes_storage::StoreError;
use ferrmes_types::{AssistantMessage, Content, NewMessage};
use serde_json::{Map, Value};
use tracing::warn;

use super::{ExecutedToolResult, ToolExecutor};
use crate::{
    batch::{prune_native_tool_blocks, replace_native_tool_blocks, sync_native_tool_ids},
    calls::{
        IncomingToolCall, ToolValidationState, ToolValidationVerdict, ValidationErrorResult,
        accepted_tool_names, cap_delegate_task_calls, deduplicate_tool_calls,
        fill_missing_call_ids, invalid_name_results, normalize_provider_tool_call_ids,
        uniquify_tool_call_ids, validate_tool_calls,
    },
    context::ToolContext,
    guardrails::{
        ToolCallGuardrailController, ToolGuardrailDecision, toolguard_controlled_halt_response,
    },
    json_fmt::strip,
    persistence::{ChatLog, closing_row, tool_calls_row},
    traits::ToolOutput,
};

/// An answer of the model with tool calls.
pub struct ToolRound<'a> {
    /// Everything but the calls. The text is the one for the chat: without blocks of thinking, and with hidden keys.
    pub answer: AssistantMessage,
    pub tool_calls: Vec<IncomingToolCall>,
    /// What the provider wants back as it was, such as `anthropic_content_blocks`. Its tool blocks change with the
    /// calls.
    pub provider_data: &'a mut Map<String, Value>,
    /// The tools of the request.
    pub offered: &'a HashSet<String>,
    /// The ids of all earlier calls in the chat.
    pub taken_call_ids: &'a HashSet<String>,
    /// The last message of the chat is a tool result.
    pub follows_tool_result: bool,
    /// Called when the calls are in `state.db` and before the first tool starts, so that nobody sees an answer that a
    /// restart takes away. Not called if no tool will start.
    pub on_saved: &'a (dyn Fn(&NewMessage) + Send + Sync),
}

/// What a round did.
#[derive(Debug)]
pub struct ToolRoundVerdict {
    pub end: ToolRoundEnd,
    /// The answer has calls that can run. If not, the model only gets errors about them, and the round is none for
    /// [`FinalAnswerRules::after_tool_round`](crate::FinalAnswerRules::after_tool_round).
    pub passed_check: bool,
    /// The new row of the answer with its calls. `None` if the round added none.
    pub answer: Option<NewMessage>,
    /// The results after that row, in the order of the chat.
    pub results: Vec<ExecutedToolResult>,
    /// Why a row of this round is not in `state.db`.
    pub save_error: Option<StoreError>,
}

/// How a round ended.
#[derive(Clone, Debug, PartialEq)]
pub enum ToolRoundEnd {
    /// The model gets the results next.
    Continue,
    /// The answer was useless and left nothing in the chat. The same request goes out again.
    Retry,
    /// A guardrail stopped a loop. The turn ends with `final_response`, which is a row of the chat now.
    GuardrailHalt {
        decision: ToolGuardrailDecision,
        final_response: String,
    },
    /// The turn ends with an error for the user: the model gave no usable call. If the chat ended with a tool result,
    /// `final_response` is a row of the chat now.
    PartialExit {
        final_response: String,
        failure_reason: &'static str,
    },
    /// The turn ends, because `state.db` does not have what happened.
    NotSaved {
        /// False if the calls themselves were not saved, so no tool ran.
        tools_started: bool,
    },
}

impl ToolRoundVerdict {
    fn new(end: ToolRoundEnd) -> Self {
        Self {
            end,
            passed_check: false,
            answer: None,
            results: Vec::new(),
            save_error: None,
        }
    }
}

impl ToolExecutor {
    /// Checks the calls of an answer, saves them, runs them and saves their results.
    ///
    /// The calls are in `state.db` before a tool starts. So a later program knows about them, also if a tool ends this
    /// one.
    pub async fn run_tool_round(
        &self,
        round: ToolRound<'_>,
        ctx: &ToolContext,
        validation: &mut ToolValidationState,
        guardrails: &mut ToolCallGuardrailController,
        log: &mut ChatLog,
    ) -> ToolRoundVerdict {
        let ToolRound {
            mut answer,
            mut tool_calls,
            provider_data,
            offered,
            taken_call_ids,
            follows_tool_result,
            on_saved,
        } = round;
        let registered: HashSet<String> = self.registry.get_all_tool_names().into_iter().collect();
        let original = pairing_ids(&tool_calls);
        let written_names: Vec<String> = tool_calls.iter().map(|call| call.name.clone()).collect();
        let verdict = validate_tool_calls(
            &mut tool_calls,
            answer.finish_reason.as_deref(),
            offered,
            &registered,
            taken_call_ids,
            validation,
        );
        sync_native_tool_ids(provider_data, &original, &tool_calls);
        let renamed = tool_calls.iter().zip(&written_names);
        let renamed = renamed.filter(|(call, written)| call.name != **written);
        let renamed: HashMap<_, _> = renamed
            .map(|(call, _)| (call.pairing_id(), vec![call.clone()]))
            .collect();
        replace_native_tool_blocks(provider_data, &renamed);
        let has_unknown_names = match verdict {
            ToolValidationVerdict::Ok {
                mixed_invalid_batch,
            } => mixed_invalid_batch,
            ToolValidationVerdict::Continue {
                append_assistant_and_results: false,
                ..
            } => return ToolRoundVerdict::new(ToolRoundEnd::Retry),
            ToolValidationVerdict::Continue { error_results, .. } => {
                return save_answer(answer, &tool_calls, error_results, log).await;
            }
            ToolValidationVerdict::PartialExit {
                final_response,
                failure_reason,
            } => {
                let row = follows_tool_result.then(|| closing_row(Some(&final_response), false));
                let end = ToolRoundEnd::PartialExit {
                    final_response,
                    failure_reason,
                };
                return ToolRoundVerdict {
                    save_error: save_last(row, log).await,
                    ..ToolRoundVerdict::new(end)
                };
            }
        };

        let tool_calls = self.runnable_calls(&tool_calls, provider_data, taken_call_ids);
        let unknown = if has_unknown_names {
            invalid_name_results(&tool_calls, offered, &registered)
        } else {
            Vec::new()
        };
        drop_bare_marker(&mut answer);
        let mut verdict = save_answer(answer, &tool_calls, unknown, log).await;
        verdict.passed_check = true;
        if verdict.save_error.is_some() {
            return verdict;
        }
        if let Some(answer) = &verdict.answer {
            on_saved(answer);
        }

        let accepted = accepted_tool_names(offered);
        let mut tool_calls = tool_calls;
        tool_calls.retain(|call| !has_unknown_names || accepted.contains(&call.name));
        let outcome = self.execute_batch(&tool_calls, ctx, guardrails, log).await;
        verdict.results.extend(outcome.results);
        if outcome.save_error.is_some() {
            verdict.end = ToolRoundEnd::NotSaved {
                tools_started: true,
            };
            verdict.save_error = outcome.save_error;
        } else if let Some(decision) = guardrails.halt_decision().cloned() {
            let final_response = toolguard_controlled_halt_response(&decision);
            let row = AssistantMessage {
                content: Content::Text(final_response.clone()),
                ..AssistantMessage::default()
            };
            verdict.save_error = save_last(Some(row.into()), log).await;
            verdict.end = ToolRoundEnd::GuardrailHalt {
                decision,
                final_response,
            };
        }
        verdict
    }

    /// The calls that get a result: without repeated ones and without too many subagents, and each with its own id.
    fn runnable_calls(
        &self,
        emitted: &[IncomingToolCall],
        provider_data: &mut Map<String, Value>,
        taken_call_ids: &HashSet<String>,
    ) -> Vec<IncomingToolCall> {
        let capped = cap_delegate_task_calls(emitted.to_vec(), self.config.max_concurrent_children);
        let mut calls = deduplicate_tool_calls(capped);
        // While the ids still match those of the blocks.
        if calls.len() < emitted.len() {
            prune_native_tool_blocks(provider_data, emitted, &calls);
        }
        fill_missing_call_ids(&mut calls);
        // Without the dropped calls, all others can be from the provider now, so their ids can need the change that
        // the check did not make.
        let original = pairing_ids(&calls);
        normalize_provider_tool_call_ids(&mut calls);
        uniquify_tool_call_ids(&mut calls, taken_call_ids);
        sync_native_tool_ids(provider_data, &original, &calls);
        calls
    }
}

fn pairing_ids(calls: &[IncomingToolCall]) -> Vec<String> {
    calls.iter().map(IncomingToolCall::pairing_id).collect()
}

/// Saves the calls, and the results of the ones that cannot run.
async fn save_answer(
    answer: AssistantMessage,
    tool_calls: &[IncomingToolCall],
    refused: Vec<ValidationErrorResult>,
    log: &mut ChatLog,
) -> ToolRoundVerdict {
    let answer = tool_calls_row(answer, tool_calls);
    let results = refused.into_iter().map(|refused| {
        let output = ToolOutput::Text(refused.content);
        ExecutedToolResult {
            tool_call_id: refused.tool_call_id,
            tool_name: refused.tool_name,
            args: Value::Object(Map::new()),
            display_output: output.clone(),
            output,
            duration: Duration::ZERO,
            is_error: true,
            blocked: true,
            effect: None,
            saved: true,
        }
    });
    let mut results: Vec<_> = results.collect();
    let rows = results.iter().map(ExecutedToolResult::to_row);
    let rows = std::iter::once(answer.clone()).chain(rows).collect();
    let save_error = log.append(rows).await.err();
    let mut end = ToolRoundEnd::Continue;
    if let Some(error) = &save_error {
        warn!(target: "agent.conversation_loop", "Incremental tool-call persistence failed before execution: {}", error.log_message());
        end = ToolRoundEnd::NotSaved {
            tools_started: false,
        };
        for result in &mut results {
            result.saved = false;
        }
    }
    ToolRoundVerdict {
        end,
        passed_check: false,
        answer: Some(answer),
        results,
        save_error,
    }
}

/// Saves the row that ends the turn.
async fn save_last(row: Option<NewMessage>, log: &mut ChatLog) -> Option<StoreError> {
    let error = log.append(vec![row?]).await.err()?;
    warn!(target: "run_agent", "Session DB append_message failed: {}", error.log_message());
    Some(error)
}

/// A text such as `[memory]` beside a call is a mark of the provider. In the chat, it could become the answer of the
/// turn if the model says nothing after the tools.
fn drop_bare_marker(answer: &mut AssistantMessage) {
    if let Content::Text(text) = &mut answer.content
        && is_bare_marker(strip(text))
    {
        warn!(target: "agent.conversation_loop", "Discarding bare tool-call marker from assistant content: {text}");
        text.clear();
    }
}

pub(crate) fn is_bare_marker(text: &str) -> bool {
    let name = text
        .strip_prefix('[')
        .and_then(|text| text.strip_suffix(']'));
    let Some(name) = name else {
        return false;
    };
    name.starts_with(|first: char| first.is_ascii_alphabetic() || first == '_')
        && name
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.' | '-'))
}
