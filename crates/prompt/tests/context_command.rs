//! The answers to `/context` against those of Hermes v1.0.8. `test-kit/prompt_commands_oracle.py` made the answers in
//! `tests/hermes/context_command.json` (MIT, see `test-kit/HERMES-LICENSE`).

#![expect(clippy::unwrap_used, reason = "a test stops at the first fault")]

use std::collections::HashMap;

use ferrmes_prompt::{
    CompressionStart, ContextChat, ContextFileSource, ContextFileStatus, CountedAnswer,
    LiveContext, PromptCache, PromptTiers, SessionTotals, WindowSource, context_answer,
    context_answer_in_terminal,
};
use ferrmes_types::{
    Json, MessageDetails, MessageId, MessageLinks, OtherMessage, ProviderJson, Reasoning,
    StoredMessage, ToolCall, UnusualValues,
};
use jiff::{SignedDuration, Timestamp, tz::TimeZone};
use pretty_assertions::assert_eq;
use serde_json::{Value, json};

#[test]
fn the_answers_to_context_are_those_of_hermes() {
    let file: Value = serde_json::from_str(include_str!("hermes/context_command.json")).unwrap();
    for case in file["cases"].as_array().unwrap() {
        let answer: Vec<&str> = texts(&case["answer"]);
        assert_eq!(answer_to(case), answer.join("\n"), "{}", case["name"]);
    }
}

fn answer_to(case: &Value) -> String {
    let messages = case["messages"].as_array();
    let messages: Option<Vec<StoredMessage>> =
        messages.map(|rows| rows.iter().map(stored).collect());
    let live = &case["live"];
    let has_live = !live.is_null();
    let tools = live["tools"].as_array().into_iter().flatten();
    let tools: Vec<[&str; 3]> = tools.map(|tool| texts(tool).try_into().unwrap()).collect();
    let toolsets: HashMap<String, String> = tools
        .iter()
        .map(|[name, toolset, _]| ((*name).to_owned(), (*toolset).to_owned()))
        .collect();
    let tools: Vec<Value> = tools
        .iter()
        .map(|[name, _, description]| {
            let parameters = json!({"type": "object"});
            json!({"type": "function", "function": {"name": name, "description": description, "parameters": parameters}})
        })
        .collect();
    let tier = |name: &str| live["prompt"][name].as_str().unwrap_or_default().to_owned();
    let prompt = PromptTiers {
        stable: tier("stable"),
        context: tier("context"),
        volatile: tier("volatile"),
    };
    let files: Vec<ContextFileSource> = live["files"]
        .as_array()
        .into_iter()
        .flatten()
        .map(source)
        .collect();
    let now: Timestamp = "2026-07-01T12:00:00Z".parse().unwrap();
    let chat = ContextChat {
        model: case["model"].as_str().unwrap(),
        window: case["window"].as_u64().unwrap(),
        window_source: match case["window_source"].as_str().unwrap() {
            "known" => WindowSource::Known,
            "settings" => WindowSource::Settings,
            _ => WindowSource::Fallback,
        },
        messages: messages.as_deref(),
        live: has_live.then(|| {
            let total = |place: usize| live["totals"][place].as_u64().unwrap();
            LiveContext {
                prompt: &prompt,
                tools: &tools,
                toolsets: &toolsets,
                files: &files,
                first_answer: counted(&live["first_answer"]),
                last_answer: counted(&live["last_answer"]),
                compression: live["compression"]
                    .as_array()
                    .map(|start| CompressionStart {
                        tokens: start[0].as_u64().unwrap(),
                        share: start[1].as_f64().unwrap(),
                    }),
                totals: SessionTotals {
                    answers: total(0),
                    input_tokens: total(1),
                    output_tokens: total(2),
                    reasoning_tokens: total(3),
                    total_tokens: total(4),
                },
                cache: live["cache"].as_array().map(|cache| PromptCache {
                    used_at: now
                        .checked_sub(SignedDuration::from_secs(cache[0].as_i64().unwrap()))
                        .unwrap(),
                    is_local: cache[1].as_bool().unwrap(),
                }),
                now: now.to_zoned_datetime(TimeZone::get("Europe/London").unwrap()),
            }
        }),
    };
    let words = case["words"].as_str().unwrap();
    match case.get("shown") {
        Some(shown) => context_answer_in_terminal(&chat, texts(shown), words),
        None => context_answer(&chat, words),
    }
}

fn texts(list: &Value) -> Vec<&str> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|text| text.as_str().unwrap())
        .collect()
}

fn counted(answer: &Value) -> Option<CountedAnswer> {
    let number = |place: usize| answer[place].as_u64().unwrap();
    answer.is_array().then(|| CountedAnswer {
        prompt_tokens: number(0),
        completion_tokens: number(1),
        messages: number(2).try_into().unwrap(),
    })
}

fn source(file: &Value) -> ContextFileSource {
    let status = match file[2].as_str().unwrap() {
        "loaded" => ContextFileStatus::Loaded,
        "empty" => ContextFileStatus::Empty,
        _ => ContextFileStatus::Shadowed,
    };
    ContextFileSource {
        label: file[0].as_str().unwrap().to_owned(),
        path: String::new(),
        chars: 0,
        est_tokens: file[1].as_u64().unwrap().try_into().unwrap(),
        loaded: status.is_loaded(),
        status,
    }
}

/// A message as the file gives it, from the row in the case.
fn stored(row: &Value) -> StoredMessage {
    let text = |name: &str| row[name].as_str().map(str::to_owned);
    // The file has the text of the JSON.
    let json = |name: &str| {
        row.get(name)
            .map(|json| ProviderJson::Text(json.to_string()))
    };
    let calls = row["tool_calls"].as_array().into_iter().flatten();
    let metadata = Json::from(row["display_metadata"].clone());
    StoredMessage {
        id: MessageId::new(1).into(),
        body: OtherMessage {
            role: text("role").unwrap().into(),
            content: row["content"].clone().into(),
            tool_calls: calls.map(|call| ToolCall::from(call.clone())).collect(),
            reasoning: Reasoning {
                text: text("reasoning"),
                content: text("reasoning_content"),
                details: json("reasoning_details"),
                codex_reasoning_items: json("codex_reasoning_items"),
                codex_message_items: json("codex_message_items"),
            },
            finish_reason: text("finish_reason"),
            token_count: None,
            call_id: text("tool_call_id").map(Into::into),
            tool_name: text("tool_name"),
            effect: text("effect_disposition").map(Into::into),
        }
        .into_role_type(),
        timestamp: None,
        uid: None,
        details: MessageDetails {
            platform_message_id: text("platform_message_id").and_then(|id| id.try_into().ok()),
            observed: row.get("observed").is_some(),
            compressed_summary: row.get("_compressed_summary").is_some(),
            api_content: text("api_content"),
            display_kind: None,
            display_metadata: metadata.to_object().unwrap_or_default(),
        },
        links: MessageLinks::default(),
        unusual: UnusualValues::default(),
    }
}
