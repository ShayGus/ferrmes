//! Tool calls of a model against Hermes Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`): their names, ids and
//! arguments, and the check of a whole answer.
//!
//! `test-kit/tools_calls_oracle.py` wrote the answers in `hermes/calls_and_repair.json` with the real functions of
//! Hermes.

mod hermes;
mod logged;

use std::{collections::HashSet, error::Error, sync::Arc};

use ferrmes_tools::{
    IncomingToolCall, SyncToolHandler, ToolContext, ToolOutput, ToolRegistration, ToolRegistry,
    ToolValidationState, ToolValidationVerdict, VIDEO_READ_TOOL, ValidationErrorResult,
    calls::{
        AGENT_LOOP_TOOLS, DEFAULT_MAX_CONCURRENT_CHILDREN, LEGACY_TOOL_ALIASES, TRUNCATED_COPY,
        TRUNCATED_UNREPORTED_COPY,
    },
    canonical_tool_name, cap_delegate_task_calls, coalesce_tool_call_id, deduplicate_tool_calls,
    deterministic_call_id, fill_missing_call_ids, fold_tool_name, handle_function_call,
    invalid_name_results, invalid_tool_name_error_content,
    json_fmt::{
        canonical_json, compact_ascii_json, format_with_commas, json_loads, python_json,
        python_json_indent_1_sorted, python_json_indent_2, sorted_ascii_json,
    },
    normalize_provider_tool_call_ids, parse_tool_arguments, repair_tool_call_arguments,
    repair_tool_call_name, suggest_tool_name, uniquify_tool_call_ids, validate_tool_calls,
};
use ferrmes_types::Json;
use hermes::{Outcome, list, matches_hermes, text};
use logged::logged;
use serde_json::{Map, Value, json};
use tracing::Level;

const CALLS: &str = include_str!("hermes/calls_and_repair.json");

fn names(value: &Value) -> HashSet<String> {
    let names = value.as_array().into_iter().flatten();
    names.filter_map(Value::as_str).map(str::to_owned).collect()
}

fn index(value: &Value) -> Result<usize, Box<dyn Error>> {
    Ok(usize::try_from(value.as_u64().ok_or("no number")?)?)
}

fn calls(case: &Value) -> Result<Vec<IncomingToolCall>, serde_json::Error> {
    serde_json::from_value(case["calls"].clone())
}

fn ids(calls: &[IncomingToolCall]) -> Value {
    let ids = calls
        .iter()
        .map(|call| json!({"id": call.id, "call_id": call.call_id}));
    ids.collect()
}

fn rows(results: Vec<ValidationErrorResult>) -> Value {
    let rows = results.into_iter();
    rows.map(|row| json!([row.tool_call_id, row.tool_name, row.content]))
        .collect()
}

/// `_LEGACY_TOOL_ALIASES` and `_AGENT_LOOP_TOOLS` of `tools/calls.py`, `_DEFAULT_MAX_CONCURRENT_CHILDREN` of
/// `agent/subagents/config.py` and the copies of `agent/turn_failure_copy.py`.
#[test]
fn the_tables_are_the_ones_of_hermes() -> Outcome {
    let file: Value = serde_json::from_str(CALLS)?;
    let tables = &file["tables"];
    let aliases: Map<String, Value> = LEGACY_TOOL_ALIASES
        .iter()
        .map(|(alias, name)| ((*alias).to_owned(), json!(name)))
        .collect();
    assert_eq!(Value::Object(aliases), tables["legacy_aliases"]);
    let agent_loop: HashSet<String> = AGENT_LOOP_TOOLS.map(str::to_owned).into();
    assert_eq!(agent_loop, names(&tables["agent_loop_tools"]));
    assert_eq!(
        DEFAULT_MAX_CONCURRENT_CHILDREN,
        index(&tables["max_concurrent_children"])?
    );
    assert_eq!(VIDEO_READ_TOOL, text(tables, "video_read_tool")?);
    assert_eq!(
        TRUNCATED_COPY,
        hermes::brand_oracle::apply_str(text(tables, "truncated_copy")?)
    );
    assert_eq!(
        TRUNCATED_UNREPORTED_COPY,
        hermes::brand_oracle::apply_str(text(tables, "truncated_unreported_copy")?)
    );
    Ok(())
}

/// `agent/tool_executor.py::_canonical_tool_name`.
#[test]
fn an_old_tool_name_leads_to_the_new_one() -> Outcome {
    matches_hermes(CALLS, "canonical_tool_name", |case| {
        Ok(json!(canonical_tool_name(text(case, "name")?)))
    })
}

/// `agent/conversation_loop.py::_fold_tool_name`.
#[test]
fn a_name_folds_to_small_letters_and_underscores() -> Outcome {
    matches_hermes(CALLS, "fold_tool_name", |case| {
        Ok(json!(fold_tool_name(text(case, "name")?)))
    })
}

/// `tests/agent/test_repair_tool_call_name.py` and `agent/agent_runtime_helpers.py::repair_tool_call`.
#[test]
fn another_spelling_of_a_tool_name_is_repaired() -> Outcome {
    matches_hermes(CALLS, "repair_tool_call_name", |case| {
        let offered = names(&case["offered"]);
        Ok(json!(repair_tool_call_name(text(case, "name")?, &offered)))
    })
}

/// `agent/conversation_loop.py::_suggest_tool_name`.
#[test]
fn a_similar_name_is_only_a_hint() -> Outcome {
    matches_hermes(CALLS, "suggest_tool_name", |case| {
        let (offered, registered) = (names(&case["offered"]), names(&case["registered"]));
        Ok(json!(suggest_tool_name(
            text(case, "name")?,
            &offered,
            &registered
        )))
    })
}

/// `tests/agent/test_tool_name_suggestion.py` and
/// `agent/conversation_loop.py::_invalid_tool_name_error_content`.
#[test]
fn an_unknown_name_gets_an_error_with_the_offered_tools() -> Outcome {
    matches_hermes(CALLS, "invalid_tool_name_error_content", |case| {
        let (offered, registered) = (names(&case["offered"]), names(&case["registered"]));
        Ok(json!(invalid_tool_name_error_content(
            text(case, "name")?,
            &offered,
            &registered
        )))
    })
}

/// `tests/agent/test_malformed_tool_arguments.py` and `agent/tool_executor.py::_parse_tool_arguments`.
#[test]
fn arguments_that_are_no_json_object_are_refused() -> Outcome {
    matches_hermes(CALLS, "parse_tool_arguments", |case| {
        Ok(match parse_tool_arguments(text(case, "arguments")?) {
            Ok(arguments) => json!({"arguments": arguments}),
            Err(error) => json!({"error": error}),
        })
    })
}

/// `tests/agent/test_repair_tool_call_arguments.py`, `test_streaming_tool_call_repair.py` and
/// `agent/message_sanitization.py::_repair_tool_call_arguments`, byte for byte and with the log.
#[test]
fn broken_arguments_are_repaired_or_emptied() -> Outcome {
    matches_hermes(CALLS, "repair_tool_call_arguments", |case| {
        let raw = text(case, "arguments")?;
        let (arguments, log) = logged(Level::INFO, || repair_tool_call_arguments(raw, "terminal"));
        Ok(json!({"arguments": arguments, "log": log}))
    })
}

/// `tests/agent/test_message_sanitization_policy.py::TestDeterministicCallId`. The ids are part of the prompt cache.
#[test]
fn a_call_without_an_id_gets_the_same_one_each_time() -> Outcome {
    matches_hermes(CALLS, "deterministic_call_id", |case| {
        let (name, arguments) = (text(case, "name")?, text(case, "arguments")?);
        let id = deterministic_call_id(name, arguments, index(&case["index"])?);
        Ok(json!(id))
    })
}

/// `tests/agent/test_message_sanitization_policy.py::TestCoalesceToolCallId`.
#[test]
fn a_call_and_its_result_share_one_id() -> Outcome {
    matches_hermes(CALLS, "coalesce_tool_call_id", |case| {
        let id = coalesce_tool_call_id(case["call_id"].as_str(), case["id"].as_str());
        Ok(json!(id))
    })
}

/// `TestUniquifyToolCallIds` in `tests/agent/test_message_sanitization_policy.py` and `test_agent_guardrails.py`.
#[test]
fn a_repeated_id_gets_a_number() -> Outcome {
    matches_hermes(CALLS, "uniquify_tool_call_ids", |case| {
        let (mut calls, taken) = (calls(case)?, names(&case["taken"]));
        let ((), log) = logged(Level::INFO, || uniquify_tool_call_ids(&mut calls, &taken));
        Ok(json!({"ids": ids(&calls), "log": log}))
    })
}

/// `tests/agent/test_provider_id_mint_normalization.py`.
#[test]
fn a_batch_with_only_ids_of_a_server_gets_other_ids() -> Outcome {
    matches_hermes(CALLS, "normalize_provider_tool_call_ids", |case| {
        let mut calls = calls(case)?;
        let ((), log) = logged(Level::INFO, || normalize_provider_tool_call_ids(&mut calls));
        Ok(json!({"ids": ids(&calls), "log": log}))
    })
}

/// `agent/turn_tool_round.py::_fill_missing_call_ids`.
#[test]
fn only_a_call_without_any_id_gets_one() -> Outcome {
    matches_hermes(CALLS, "fill_missing_call_ids", |case| {
        let mut calls = calls(case)?;
        fill_missing_call_ids(&mut calls);
        Ok(ids(&calls))
    })
}

fn kept(run: impl FnOnce() -> Vec<IncomingToolCall>) -> Value {
    let (calls, log) = logged(Level::INFO, run);
    let kept: Vec<String> = calls.into_iter().map(|call| call.id).collect();
    json!({"kept": kept, "log": log})
}

/// `tests/agent/test_agent_guardrails.py::TestCapDelegateTaskCalls`.
#[test]
fn a_turn_starts_only_so_many_subagents() -> Outcome {
    matches_hermes(CALLS, "cap_delegate_task_calls", |case| {
        let (calls, most) = (calls(case)?, index(&case["max_children"])?);
        Ok(kept(|| cap_delegate_task_calls(calls, most)))
    })
}

/// `tests/agent/test_agent_guardrails.py::TestDeduplicateToolCalls`.
#[test]
fn the_same_call_runs_once_in_a_turn() -> Outcome {
    matches_hermes(CALLS, "deduplicate_tool_calls", |case| {
        let calls = calls(case)?;
        Ok(kept(|| deduplicate_tool_calls(calls)))
    })
}

/// `agent/chat_completion_helpers.py::_assistant_tool_call_dict` and
/// `tests/agent/test_tool_call_arg_no_redaction.py`: a masked password would come back in the next command.
#[test]
fn a_stored_call_has_the_ids_of_both_interfaces() -> Outcome {
    matches_hermes(CALLS, "stored_call", |case| {
        let call: IncomingToolCall = serde_json::from_value(case["call"].clone())?;
        Ok(call.to_stored_json(index(&case["index"])?))
    })
}

/// The answers of a model in one turn, one after the other. The state counts the strikes over them.
fn validated(case: &Value) -> Result<Vec<Value>, Box<dyn Error>> {
    let (offered, registered) = (names(&case["offered"]), names(&case["registered"]));
    let mut state = ToolValidationState::default();
    let mut answers = Vec::new();
    for answer in list(case, "answers") {
        let mut calls = calls(answer)?;
        let verdict = validate_tool_calls(
            &mut calls,
            answer["finish_reason"].as_str(),
            &offered,
            &registered,
            &names(&answer["taken"]),
            &mut state,
        );
        let calls: Vec<Value> = calls
            .iter()
            .map(|call| json!({"id": call.id, "name": call.name, "arguments": call.arguments}))
            .collect();
        let strikes = [state.invalid_tool_retries, state.invalid_json_retries];
        let mut seen = json!({
            "action": "ok", "mixed": false, "final_response": null, "failure_reason": null, "results": [],
            "has_new_rows": false, "calls": calls, "strikes": strikes,
        });
        match verdict {
            ToolValidationVerdict::Ok {
                mixed_invalid_batch,
            } => seen["mixed"] = json!(mixed_invalid_batch),
            ToolValidationVerdict::Continue {
                append_assistant_and_results,
                error_results,
            } => {
                seen["action"] = json!("continue");
                seen["results"] = rows(error_results);
                seen["has_new_rows"] = json!(append_assistant_and_results);
            }
            ToolValidationVerdict::PartialExit {
                final_response,
                failure_reason,
            } => {
                seen["action"] = json!("return");
                seen["final_response"] = json!(final_response);
                seen["failure_reason"] = json!(failure_reason);
            }
        }
        answers.push(seen);
    }
    Ok(answers)
}

/// `agent/turn_tool_validation.py::validate_tool_calls`, with the cases of
/// `tests/agent/test_tool_name_suggestion.py`, `test_provider_id_mint_normalization.py` and
/// `test_dict_tool_call_args.py`.
#[test]
fn an_answer_with_broken_calls_is_repaired_retried_or_ended() -> Outcome {
    matches_hermes(CALLS, "validate_tool_calls", |case| {
        let (answers, log) = logged(Level::INFO, || validated(case));
        Ok(json!({"answers": answers?, "log": log}))
    })
}

/// `agent/turn_tool_round.py::run_tool_round`: an unknown name in a batch gets an error, and the others run.
#[test]
fn only_the_unknown_names_of_a_batch_get_an_error() -> Outcome {
    matches_hermes(CALLS, "invalid_name_results", |case| {
        let (offered, registered) = (names(&case["offered"]), names(&case["registered"]));
        let results = invalid_name_results(&calls(case)?, &offered, &registered);
        Ok(rows(results))
    })
}

/// A registry whose tools return their name and their arguments.
fn echoing(tools: &Value) -> Result<ToolRegistry, Box<dyn Error>> {
    let registry = ToolRegistry::new();
    for name in names(tools) {
        let ran = name.clone();
        let handler = SyncToolHandler::new(move |args, _| {
            let answer = json!({"ran": ran, "args": args});
            Ok(ToolOutput::Text(python_json(&answer)))
        });
        let schema = json!({"name": name, "description": name});
        let tool = ToolRegistration::new(&*name, "probe", schema, Arc::new(handler));
        assert!(registry.register(tool, false)?);
    }
    Ok(registry)
}

/// `tests/tools/test_model_tools.py::TestHandleFunctionCall` and `tools/calls.py::handle_function_call`.
#[test]
fn a_call_reaches_the_tool_with_the_new_name() -> Outcome {
    let runtime = tokio::runtime::Builder::new_current_thread().build()?;
    matches_hermes(CALLS, "handle_function_call", |case| {
        let registry = echoing(&case["tools"])?;
        let context = ToolContext::new("/work".into(), "/home/hermes".into());
        let call = handle_function_call(
            &registry,
            text(case, "name")?,
            case["args"].clone(),
            &context,
        );
        Ok(json!(runtime.block_on(call).as_text()))
    })
}

/// `json.loads` and `json.dumps` of Python, which write the arguments of a call. The error is in a tool result.
#[test]
fn json_is_read_and_written_as_python_does() -> Outcome {
    matches_hermes(CALLS, "json_loads", |case| {
        let given = text(case, "text")?;
        Ok(match (json_loads(given), Json::parse(given)) {
            (Ok(_), Ok(json)) => json!({
                "compact": compact_ascii_json(&json),
                "sorted": sorted_ascii_json(&json).as_str(),
            }),
            (Err(error), Err(_)) => json!({"error": error.to_string()}),
            _ => return Err("only one of the two readers takes the text".into()),
        })
    })
}

/// The forms of `json.dumps` in the results of tools.
#[test]
fn values_are_written_as_python_does() -> Outcome {
    matches_hermes(CALLS, "json_dumps", |case| {
        let value = &case["value"];
        Ok(json!({
            "spaces": python_json(value),
            "sorted_compact": canonical_json(value),
        }))
    })?;
    matches_hermes(CALLS, "json_dumps_lines", |case| {
        let value = Json::parse(text(case, "text")?)?;
        Ok(json!({
            "sorted_indent_1": python_json_indent_1_sorted(&value),
            "indent_2": python_json_indent_2(&value),
        }))
    })
}

/// `f"{number:,}"`, in the notes about long results.
#[test]
fn a_number_has_a_comma_after_each_three_digits() -> Outcome {
    matches_hermes(CALLS, "format_with_commas", |case| {
        Ok(json!(format_with_commas(index(&case["number"])?)))
    })
}
