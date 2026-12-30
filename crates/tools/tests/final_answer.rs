//! The end of a turn that has tools, against Hermes Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`).
//!
//! The cases are the ones of the tests of Hermes and some more. `test-kit/tools_final_answer_oracle.py` explains them
//! and wrote the answers of Hermes.

mod hermes;
mod logged;

use std::{error::Error, fs, path::Path, time::Duration};

use ferrmes_tools::{
    ExecutedToolResult, ExitFacts, FailedEdits, FinalAnswerRules, FinalAnswerSettings, Next,
    SUMMARY_REQUEST, ThoughtsOnly, ToolOutput, TurnAnswer, exit_explanation, exit_reason_failure,
    explained_answer, failed_turn_notice, limit_exit_reason, limit_notices, limit_summary,
    resolve_turn_limit, tools_may_have_run, without_limit_summary,
};
use ferrmes_types::Effect;
use ferrmes_yaml::safe_load;
use hermes::{Outcome, list, matches_hermes, text};
use logged::logged;
use serde_json::{Value, json};
use tracing::Level;

const CASES: &str = include_str!("hermes/final_answer.json");
const MODEL: &str = "test/model-7";

fn settings(config: &str, has_tools: bool) -> Result<FinalAnswerSettings, Box<dyn Error>> {
    settings_for(MODEL, config, has_tools)
}

fn settings_for(
    model: &str,
    config: &str,
    has_tools: bool,
) -> Result<FinalAnswerSettings, Box<dyn Error>> {
    let config = safe_load(config)?;
    let agent = config.get("agent");
    Ok(FinalAnswerSettings::new(agent, has_tools, model, "custom"))
}

const fn complete(text: &str) -> TurnAnswer<'_> {
    TurnAnswer {
        text,
        is_promoted: false,
        has_inline_thoughts: false,
        finish_reason: "stop",
        is_part: false,
    }
}

fn user(content: &Value) -> Value {
    json!({"role": "user", "content": content})
}

fn tool_result() -> Value {
    json!({"role": "tool", "name": "terminal", "content": "ok"})
}

fn says_so(value: &Value) -> bool {
    value == true
}

/// A turn as the gateway does it: it asks the rules, and adds the rows that they want.
struct Turn {
    rules: FinalAnswerRules,
    rows: Vec<Value>,
    start: usize,
}

impl Turn {
    fn new(case: &Value) -> Result<Self, Box<dyn Error>> {
        let config = case["config"].as_str().unwrap_or_default();
        let mut rows = list(case, "earlier").to_vec();
        let start = rows.len();
        let mut message = user(&case["message"]);
        message["display_kind"] = case["kind"].clone();
        rows.push(message);
        Ok(Self {
            rules: FinalAnswerRules::new(settings(config, case["tools"] != false)?),
            rows,
            start,
        })
    }

    fn run_tools(&mut self, step: &Value) -> Outcome {
        let text = text(step, "text")?;
        let names = list(step, "tools");
        self.rules
            .after_tool_round(text, names.iter().filter_map(Value::as_str));
        self.rows
            .push(json!({"role": "assistant", "content": text}));
        self.rows.extend(names.iter().map(|_| tool_result()));
        Ok(())
    }

    fn answer(&mut self, step: &Value) -> Result<Value, Box<dyn Error>> {
        let answer = TurnAnswer {
            is_promoted: says_so(&step["promoted"]),
            has_inline_thoughts: step["thinking"].is_string(),
            finish_reason: step["finish"].as_str().unwrap_or("stop"),
            is_part: step["part"].is_string() || says_so(&step["stopped"]),
            ..complete(text(step, "text")?)
        };
        let next = self.rules.after_answer(answer, &self.rows, self.start);
        Ok(match next {
            Next::Answer => match self.rules.dropped_call(answer.finish_reason) {
                Some(dropped) => {
                    let mut rows = self.add(answer, answer.finish_reason, dropped.nudge);
                    for row in &mut rows {
                        row["unsaved"] = true.into();
                    }
                    json!({"next": "dropped call", "rows": rows, "lines": [dropped.line]})
                }
                None => json!({"next": "answer"}),
            },
            Next::Empty => json!({"next": "empty"}),
            Next::AskAgain { hint, note } => {
                json!({"next": "again", "hint": hint, "notes": [note]})
            }
            Next::GoOn { nudge } => {
                let rows = self.add(answer, "incomplete", nudge);
                json!({"next": "go on", "rows": rows, "lines": []})
            }
            Next::End(end) => json!({
                "next": "end",
                "answer": end.answer,
                "exit_reason": end.exit_reason,
                "row": end.row,
                "lines": end.line.as_slice(),
            }),
        })
    }

    fn add(&mut self, answer: TurnAnswer<'_>, finish_reason: &str, nudge: &str) -> [Value; 2] {
        let content = if answer.is_promoted {
            ""
        } else {
            answer.text.trim()
        };
        let rows = [
            json!({"role": "assistant", "content": content, "finish_reason": finish_reason}),
            user(&nudge.into()),
        ];
        self.rows.extend(rows.clone());
        rows
    }
}

#[test]
fn a_turn_ends_as_in_hermes() -> Outcome {
    matches_hermes(CASES, "turns", |case| {
        let mut turn = Turn::new(case)?;
        let mut answers = Vec::new();
        for step in list(case, "steps") {
            if step["tools"].is_array() {
                turn.run_tools(step)?;
                continue;
            }
            let (answer, log) = logged(Level::INFO, || turn.answer(step));
            let mut answer = answer?;
            answer["log"] = log.into();
            answers.push(answer);
        }
        Ok(answers.into())
    })
}

/// Whether the rules tell the model to go on after `answer`, with `rows` after the message of the user.
fn goes_on(settings: FinalAnswerSettings, answer: TurnAnswer<'_>, rows: &[Value]) -> bool {
    let next = FinalAnswerRules::new(settings).after_answer(answer, rows, 0);
    matches!(next, Next::GoOn { .. })
}

const ANNOUNCEMENTS_ONLY: &str = "agent: {stall_guards: false, intent_ack_continuation: true}";

#[test]
fn the_settings_choose_the_guards() -> Outcome {
    matches_hermes(CASES, "settings", |case| {
        let settings = settings_for(text(case, "model")?, text(case, "config")?, true)?;
        let rows = [user(&"Go".into())];
        // Each text wakes only one of the two guards.
        Ok(json!([
            goes_on(settings.clone(), complete("Next, I stop."), &rows),
            goes_on(settings, complete("I'll look into the logs."), &rows),
        ]))
    })
}

#[test]
fn a_text_can_end_with_announced_work() -> Outcome {
    matches_hermes(CASES, "announced_work", |case| {
        let rows = [user(&"Go".into())];
        let answer = complete(text(case, "text")?);
        Ok(goes_on(settings("", true)?, answer, &rows).into())
    })
}

#[test]
fn thoughts_can_end_with_a_plan() -> Outcome {
    matches_hermes(CASES, "plans", |case| {
        let rows = [user(&"Go".into())];
        let answer = TurnAnswer {
            is_promoted: true,
            ..complete(text(case, "text")?)
        };
        Ok(goes_on(settings("", true)?, answer, &rows).into())
    })
}

#[test]
fn a_text_can_only_announce_work() -> Outcome {
    matches_hermes(CASES, "announcements", |case| {
        let mut rows = list(case, "earlier").to_vec();
        let start = rows.len();
        rows.push(user(&"launch the session".into()));
        rows.extend_from_slice(list(case, "later"));
        let mut rules = FinalAnswerRules::new(settings(ANNOUNCEMENTS_ONLY, true)?);
        let next = rules.after_answer(complete(text(case, "text")?), &rows, start);
        Ok(matches!(next, Next::GoOn { .. }).into())
    })
}

#[test]
fn a_text_can_be_a_fragment() -> Outcome {
    matches_hermes(CASES, "fragments", |case| {
        let rows = [user(&case["message"]), tool_result()];
        let settings = settings("agent: {intent_ack_continuation: true}", true)?;
        Ok(goes_on(settings, complete(text(case, "text")?), &rows).into())
    })
}

#[test]
fn a_text_can_be_a_mark_for_no_reply() -> Outcome {
    matches_hermes(CASES, "silence", |case| {
        let mut rules = FinalAnswerRules::new(settings("", true)?);
        rules.after_tool_round("Your meeting is at 3pm.", ["memory"]);
        let rows = [user(&"When is my meeting?".into()), tool_result()];
        let next = rules.after_answer(complete(text(case, "text")?), &rows, 0);
        Ok(matches!(next, Next::End(_)).into())
    })
}

#[test]
fn a_text_can_repeat_the_summary() -> Outcome {
    matches_hermes(CASES, "summaries", |case| {
        let mut rules = FinalAnswerRules::new(settings("", true)?);
        let rows = [user(&"Go on".into())];
        let next = rules.after_answer(complete(text(case, "text")?), &rows, 0);
        Ok(matches!(next, Next::AskAgain { .. }).into())
    })
}

#[test]
fn thoughts_can_be_the_answer() -> Outcome {
    matches_hermes(CASES, "thoughts", |case| {
        let answer = ThoughtsOnly {
            thoughts: text(case, "thoughts")?,
            finish_reason: text(case, "finish")?,
            details: list(case, "details"),
            model: text(case, "model")?,
            provider: text(case, "provider")?,
            base_url: text(case, "base_url")?,
            configured: case["configured"].as_bool(),
            api_calls: 3,
            tool_turns: 2,
        };
        Ok(json!(logged(Level::INFO, || answer.promoted())))
    })
}

#[test]
fn a_person_reads_why_the_turn_ended() -> Outcome {
    matches_hermes(CASES, "exits", |case| {
        let facts = ExitFacts {
            model: case["model"].as_str().unwrap_or_default(),
            storage_cause: case["cause"].as_str().unwrap_or_default(),
            tools_may_have_run: says_so(&case["tools_ran"]),
            home: "~/.hermes",
            profile_option: "-p work ",
            database: "/srv/hermes/state.db",
            backups: "/srv/hermes/backups",
        };
        Ok(exit_explanation(text(case, "exit_reason")?, &facts).into())
    })
}

#[test]
fn a_broken_answer_gets_an_explanation() -> Outcome {
    let facts = ExitFacts {
        model: MODEL,
        ..ExitFacts::default()
    };
    matches_hermes(CASES, "explained_answers", |case| {
        let exit_reason = text(case, "exit_reason")?;
        Ok(explained_answer(text(case, "answer")?, exit_reason, &facts).into())
    })
}

#[test]
fn a_failed_turn_says_if_something_may_have_run() -> Outcome {
    matches_hermes(CASES, "failed_turns", |case| {
        Ok(failed_turn_notice(list(case, "rows")).into())
    })
}

#[test]
fn some_ends_are_failures() -> Outcome {
    matches_hermes(CASES, "failures", |case| {
        let failure = exit_reason_failure(text(case, "exit_reason")?);
        Ok(json!(failure.map(|failure| (
            failure.code,
            failure.is_retryable,
            failure.fails_turn
        ))))
    })
}

#[test]
fn a_round_that_was_not_saved_may_have_run() -> Outcome {
    matches_hermes(CASES, "unsaved_rounds", |case| {
        let results: Result<Vec<_>, Box<dyn Error>> = list(case, "calls")
            .iter()
            .map(|call| {
                let output = ToolOutput::Text(text(call, "result")?.to_owned());
                Ok(ExecutedToolResult {
                    tool_call_id: "call_1".to_owned(),
                    tool_name: text(call, "name")?.to_owned(),
                    args: json!({}),
                    // The model can read less than what the tool gave.
                    output: "".into(),
                    display_output: output,
                    duration: Duration::ZERO,
                    is_error: false,
                    blocked: says_so(&call["blocked"]) || says_so(&call["bad_arguments"]),
                    effect: (call["starts"] == false).then_some(Effect::Nothing),
                    saved: false,
                })
            })
            .collect();
        Ok(tools_may_have_run(&results?).into())
    })
}

#[test]
fn a_turn_has_a_limit() -> Outcome {
    matches_hermes(CASES, "limits", |case| {
        let config = safe_load(text(case, "config")?)?;
        let limit = || resolve_turn_limit(config.get("max_turns"));
        Ok(json!(logged(Level::DEBUG, limit)))
    })
}

#[test]
fn a_turn_at_its_limit_ends_with_a_summary() -> Outcome {
    matches_hermes(CASES, "limit_ends", |case| {
        let limit = case["limit"].as_i64().ok_or("no limit")?;
        let mut requests = 0;
        let (answer, log) = logged(Level::INFO, || {
            list(case, "answers").iter().find_map(|answer| {
                requests += 1;
                if let Some(error) = answer["error"].as_str() {
                    return Some(without_limit_summary(limit, &error));
                }
                let text = answer.as_str().or_else(|| answer["text"].as_str());
                limit_summary(
                    text.unwrap_or_default(),
                    says_so(&answer["calls"]),
                    requests > 1,
                )
            })
        });
        Ok(json!({
            "answer": answer,
            "exit_reason": limit_exit_reason(limit, limit),
            "lines": limit_notices(limit, limit),
            "requests": requests,
            "rows": [user(&SUMMARY_REQUEST.into()), {"role": "assistant", "content": answer}],
            "log": log,
        }))
    })
}

fn write_all(folder: &Path, files: &Value) -> Outcome {
    for (name, text) in files.as_object().into_iter().flatten() {
        fs::write(folder.join(name), text.as_str().unwrap_or_default())?;
    }
    Ok(())
}

#[test]
fn a_person_reads_which_edits_failed() -> Outcome {
    matches_hermes(CASES, "failed_edits", |case| {
        let folder = tempfile::tempdir()?;
        let folder = folder.path();
        let edits = FailedEdits::default();
        write_all(folder, &case["files"])?;
        for call in list(case, "calls") {
            let args = call["args"].as_object().ok_or("no arguments")?;
            let (tool, result) = (text(call, "tool")?, text(call, "result")?);
            edits.note(tool, args, result, says_so(&call["failed"]), folder);
            write_all(folder, &call["then"])?;
        }
        Ok(edits.footer().into())
    })
}
