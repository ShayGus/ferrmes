//! The guards against loops of tool calls, against Hermes Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`).
//!
//! The cases are in `hermes/guardrails.json`. They are the ones of `test_tool_guardrails.py` and `test_stall_guards.py`
//! and some more. `test-kit/tools_rounds_oracle.py` asked the real controller of Hermes, and the methods of `AIAgent`
//! around it.

use std::{collections::BTreeSet, error::Error};

use ferrmes_tools::{
    GuardrailAction, IdenticalCallObservation, ToolCallGuardrailConfig,
    ToolCallGuardrailController, ToolCallSignature, ToolGuardrailDecision, ToolOutput,
    append_toolguard_guidance, canonical_tool_args,
    guardrails::{
        FAILURE_TOLERANT_TOOL_NAMES, IDEMPOTENT_TOOL_NAMES, NO_EFFECT_TOOL_NAMES,
        PROGRESS_RESET_TOOL_NAMES,
    },
    is_stall_guard_repeatable, toolguard_controlled_halt_response, toolguard_synthetic_result,
};
use pretty_assertions::assert_eq;
use serde_json::{Map, Value, json};

mod hermes;
#[path = "hermes/words.rs"]
mod words;

use hermes::{Outcome, list, matches_hermes, text};
use words::{filled, shortened};

const GUARDRAILS: &str = include_str!("hermes/guardrails.json");

fn controller(case: &Value) -> ToolCallGuardrailController {
    let config = case.get("config").filter(|config| !config.is_null());
    let config = ToolCallGuardrailConfig::from_json(config, case["platform"].as_str());
    ToolCallGuardrailController::new(config)
}

fn output(result: &Value) -> ToolOutput {
    match result.as_str() {
        Some(text) => ToolOutput::Text(text.to_owned()),
        None => ToolOutput::Multimodal {
            content: list(result, "content").to_vec(),
            text_summary: result["text_summary"]
                .as_str()
                .unwrap_or_default()
                .to_owned(),
        },
    }
}

/// `decision` of the oracle: a name or a number that says nothing is left out.
fn said(decision: &ToolGuardrailDecision) -> Map<String, Value> {
    let metadata = decision.to_metadata();
    let says_nothing = [json!(""), json!(0), json!("allow")];
    ["action", "code", "message", "count"]
        .into_iter()
        .filter(|key| !says_nothing.contains(&metadata[*key]))
        .map(|key| (key.to_owned(), metadata[key].clone()))
        .collect()
}

fn without_message(decision: &ToolGuardrailDecision) -> Value {
    let mut said = said(decision);
    said.shift_remove("message");
    Value::Object(said)
}

fn seen(observation: &IdenticalCallObservation) -> Value {
    let mut seen = Map::new();
    for (key, text) in [("notice", &observation.notice), ("stub", &observation.stub)] {
        if text.is_some() {
            seen.insert(key.to_owned(), json!(true));
        }
    }
    if let Some(kind) = &observation.kind {
        seen.insert("kind".to_owned(), json!(kind));
    }
    if let Some(steer) = &observation.steer {
        seen.insert("steer".to_owned(), without_message(steer));
    }
    Value::Object(seen)
}

/// The steps one after the other, with the number of the round in those that are repeated.
fn all_steps(steps: &[Value], all: &mut Vec<Value>) -> Outcome {
    for step in steps {
        let Some(times) = step["times"].as_u64() else {
            all.push(step.clone());
            continue;
        };
        for number in 1..=times {
            let round = filled(&step["steps"], &[("%n;", &number.to_string())])?;
            all_steps(round.as_array().ok_or("no steps")?, all)?;
        }
    }
    Ok(())
}

fn turn(case: &Value) -> Result<Value, Box<dyn Error>> {
    let mut controller = controller(case);
    let stall_guards = case["stall_guards"].as_bool().unwrap_or(true);
    let (mut steps, mut answers) = (Vec::new(), Vec::new());
    all_steps(list(&filled(case, &[])?, "steps"), &mut steps)?;
    for step in &steps {
        let id = step["id"].as_str().unwrap_or_default();
        if let Some(path) = step["saved_as"].as_str() {
            controller.record_persisted_result(id, path);
            continue;
        }
        if step["new_turn"] == json!(true) {
            controller.reset_for_turn();
            continue;
        }
        let (tool, args) = (text(step, "tool")?, &step["args"]);
        let before = controller.before_call(tool, args);
        if !before.allows_execution() {
            let result = toolguard_synthetic_result(&before);
            answers.push(json!({"before": without_message(&before), "result": result}));
            continue;
        }
        let failed = step["failed"].as_bool().unwrap_or(false);
        let (result, after, observation) = controller.apply_observation(
            tool,
            args,
            output(&step["result"]),
            failed,
            id,
            stall_guards,
        );
        answers.push(json!({
            "after": without_message(&after),
            "seen": seen(&observation),
            "result": result.to_wire_value(),
        }));
    }
    let halt = controller.halt_decision();
    shortened(&json!({
        "steps": answers,
        "halt": halt.map(said),
        "reply": halt.map(toolguard_controlled_halt_response),
    }))
}

/// Hermes: `before_call`, `after_call` and `observe_call` of `ToolCallGuardrailController`, with
/// `_append_guardrail_observation`, `_guardrail_block_result` and `_set_tool_guardrail_halt` of `AIAgent`.
#[test]
fn the_calls_of_a_turn_get_the_notes_the_refusals_and_the_end_of_hermes() -> Outcome {
    matches_hermes(GUARDRAILS, "turn", turn)
}

/// Hermes: `after_call` without `failed`, which then reads the result (`classify_tool_failure`).
#[test]
fn a_result_without_a_word_from_the_executor_is_a_failure_when_its_text_says_so() -> Outcome {
    matches_hermes(GUARDRAILS, "unjudged_failures", |case| {
        let mut controller = controller(case);
        let tool = text(case, "tool")?;
        let decisions = list(case, "results").iter().map(|result| {
            let decision = controller.after_call(tool, &case["args"], &output(result), None);
            Value::Object(said(&decision))
        });
        Ok(decisions.collect())
    })
}

/// Hermes: `ToolCallGuardrailConfig.from_mapping` and `LoopCapConfig.from_mapping`.
#[test]
fn the_limits_are_read_from_the_configuration_and_the_platform() -> Outcome {
    matches_hermes(GUARDRAILS, "guardrail_config", |case| {
        let config = controller(case).config().clone();
        Ok(json!({
            "warnings_enabled": config.warnings_enabled,
            "hard_stop_enabled": config.hard_stop_enabled,
            "non_interactive_hard_stop_enabled": config.non_interactive_hard_stop_enabled,
            "exact_failure_warn_after": config.exact_failure_warn_after,
            "exact_failure_block_after": config.exact_failure_block_after,
            "same_tool_failure_warn_after": config.same_tool_failure_warn_after,
            "same_tool_failure_halt_after": config.same_tool_failure_halt_after,
            "no_progress_warn_after": config.no_progress_warn_after,
            "no_progress_block_after": config.no_progress_block_after,
            "loop_caps": {
                "max_web_searches": config.loop_caps.max_web_searches,
                "max_subagents": config.loop_caps.max_subagents,
            },
        }))
    })
}

/// Hermes: `ToolCallSignature.from_call` and `canonical_tool_args`.
#[test]
fn equal_arguments_have_one_signature_in_any_order() -> Outcome {
    matches_hermes(GUARDRAILS, "signature", |case| {
        let signature = ToolCallSignature::from_call(text(case, "tool")?, &case["args"]);
        Ok(json!({
            "canonical": canonical_tool_args(&case["args"]),
            "tool_name": signature.tool_name,
            "args_hash": signature.args_hash,
        }))
    })
}

fn decision(case: &Value) -> Result<ToolGuardrailDecision, Box<dyn Error>> {
    let decision = &case["decision"];
    Ok(ToolGuardrailDecision {
        action: serde_json::from_value::<GuardrailAction>(decision["action"].clone())?,
        code: text(decision, "code")?.to_owned(),
        message: text(decision, "message")?.to_owned(),
        tool_name: text(decision, "tool_name")?.to_owned(),
        count: usize::try_from(decision["count"].as_u64().ok_or("no count")?)?,
        signature: None,
    })
}

/// Hermes: `toolguard_synthetic_result`.
#[test]
fn a_call_that_does_not_run_gets_a_result_that_says_why() -> Outcome {
    matches_hermes(GUARDRAILS, "synthetic_result", |case| {
        Ok(json!(toolguard_synthetic_result(&decision(case)?)))
    })
}

/// Hermes: `append_toolguard_guidance` and `append_tool_result_note`.
#[test]
fn guidance_goes_after_the_text_of_a_result() -> Outcome {
    matches_hermes(GUARDRAILS, "append_guidance", |case| {
        let guided = append_toolguard_guidance(output(&case["result"]), &decision(case)?);
        Ok(guided.to_wire_value())
    })
}

/// Hermes: `AIAgent._toolguard_controlled_halt_response`.
#[test]
fn the_user_reads_which_tool_ended_the_turn() -> Outcome {
    matches_hermes(GUARDRAILS, "halt_response", |case| {
        Ok(json!(toolguard_controlled_halt_response(&decision(case)?)))
    })
}

/// Hermes: `is_stall_guard_repeatable`.
#[test]
fn a_poller_may_repeat_its_call() -> Outcome {
    matches_hermes(GUARDRAILS, "is_stall_guard_repeatable", |case| {
        Ok(json!(is_stall_guard_repeatable(text(case, "tool")?)))
    })
}

/// Hermes: `NO_EFFECT_TOOL_NAMES` in `session_rules/recovery.py` and the sets of `agent/tool_guardrails.py`.
#[test]
fn the_guards_know_the_same_tools() -> Outcome {
    let file: Value = serde_json::from_str(GUARDRAILS)?;
    for (table, names) in [
        ("no_effect_tools", NO_EFFECT_TOOL_NAMES.as_slice()),
        ("idempotent_tools", &IDEMPOTENT_TOOL_NAMES),
        ("failure_tolerant_tools", &FAILURE_TOLERANT_TOOL_NAMES),
        ("progress_reset_tools", &PROGRESS_RESET_TOOL_NAMES),
    ] {
        let sorted: BTreeSet<&str> = names.iter().copied().collect();
        assert_eq!(json!(sorted), file["tables"][table], "{table}");
    }
    Ok(())
}

/// Hermes: `_int_at_least`. An answer of Python cannot be in the file, because it is larger than every number of Rust.
#[test]
fn a_limit_above_all_numbers_of_rust_is_no_limit() {
    let config = |number: &str| {
        let caps = json!({"loop_caps": {"max_web_searches": number, "max_subagents": 1e25}});
        ToolCallGuardrailConfig::from_json(Some(&caps), None).loop_caps
    };
    let caps = config("99999999999999999999");
    assert_eq!(caps.max_web_searches, usize::MAX);
    assert_eq!(caps.max_subagents, usize::MAX);
    assert_eq!(config("-99999999999999999999").max_web_searches, 50);
}
