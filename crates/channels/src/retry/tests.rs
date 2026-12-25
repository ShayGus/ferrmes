use std::{collections::VecDeque, sync::Mutex};

use async_trait::async_trait;
use pretty_assertions::assert_eq;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::time::Instant;

use super::*;
use crate::{
    ChatInfo, ConnectError, Connected, Delivered, Gateway, Platform, Proxies, Sent,
    testing::{Log, Recorder, read_json},
};

/// A chat app whose results are known before.
struct Script {
    results: Mutex<VecDeque<ScriptedResult>>,
    sent: Mutex<Vec<String>>,
    gateway: Recorder,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ScriptedResult {
    success: bool,
    message_id: Option<String>,
    error: Option<String>,
    #[serde(default)]
    retryable: bool,
    retry_after: Option<f64>,
    raw_response: Option<Parts>,
}

#[derive(Deserialize)]
struct Parts {
    delivered_chunks: usize,
    total_chunks: usize,
}

#[derive(Deserialize)]
struct Case {
    name: String,
    text: String,
    results: VecDeque<ScriptedResult>,
}

/// What Hermes did.
#[derive(Debug, Deserialize, PartialEq)]
struct Outcome {
    name: String,
    result: Value,
    sent: Vec<String>,
    log: Vec<String>,
    waits: Vec<f64>,
}

impl From<ScriptedResult> for SendResult {
    fn from(result: ScriptedResult) -> Self {
        if result.success {
            return Ok(Sent {
                message_id: result.message_id,
            });
        }
        Err(SendError {
            text: result.error.unwrap_or_default(),
            is_retryable: result.retryable,
            retry_after: result.retry_after.map(Duration::from_secs_f64),
            delivered: result.raw_response.map(|parts| Delivered {
                parts: parts.delivered_chunks,
                of: parts.total_chunks,
            }),
        })
    }
}

#[async_trait]
impl Channel for Script {
    fn platform(&self) -> Platform {
        Platform::Sms
    }

    fn gateway(&self) -> &dyn Gateway {
        &self.gateway
    }

    async fn connect(&self, _is_reconnect: bool) -> Result<Connected, ConnectError> {
        unreachable!()
    }

    async fn disconnect(&self) {}

    async fn send(&self, _to: &Recipient, text: &str) -> SendResult {
        self.sent.lock().unwrap().push(text.to_owned());
        self.results.lock().unwrap().pop_front().unwrap().into()
    }

    async fn chat_info(&self, _chat_id: &str) -> ChatInfo {
        unreachable!()
    }
}

fn script(results: VecDeque<ScriptedResult>, config: &Value) -> Script {
    Script {
        results: Mutex::new(results),
        sent: Mutex::default(),
        gateway: Recorder::new(config, Proxies::default()),
    }
}

fn shown(sent: SendResult) -> Value {
    let mut shown = match sent {
        Ok(sent) => json!({"success": true, "message_id": sent.message_id}),
        Err(error) => json!({
            "success": false,
            "error": error.text,
            "retry_after": error.retry_after.map(|wait| wait.as_secs_f64()),
            "raw_response": error.delivered.map(|delivered| json!({
                "partial_overflow": true,
                "delivered_chunks": delivered.parts,
                "total_chunks": delivered.of,
            })),
        }),
    };
    shown
        .as_object_mut()
        .unwrap()
        .retain(|_, value| !value.is_null());
    shown
}

/// Takes the wait out of a log line. Chance adds up to one second to it, but not in the answers.
fn without_wait(line: &str) -> (String, Option<f64>) {
    match line.split_once("retrying in ") {
        Some((start, rest)) => {
            let (wait, end) = rest.split_once("s)").unwrap();
            (format!("{start}retrying){end}"), wait.parse().ok())
        }
        None => (line.to_owned(), None),
    }
}

#[tokio::test(start_paused = true)]
async fn a_failed_message_is_sent_again_as_in_hermes() {
    let cases: Vec<Case> = read_json("retry_cases.json");
    let answers: Vec<Outcome> = read_json("retry_answers.json");
    assert_eq!(cases.len(), answers.len());
    for (case, mut answer) in cases.into_iter().zip(answers) {
        Log::start();
        let start = Instant::now();
        let channel = script(case.results, &Value::Null);
        let result = send_with_retry(&channel, &Recipient::chat("+15550002222"), &case.text).await;
        let (log, logged): (Vec<_>, Vec<_>) =
            Log::lines().iter().map(|line| without_wait(line)).unzip();
        for (wait, shortest) in logged.into_iter().flatten().zip(&answer.waits) {
            assert!(
                (*shortest..=shortest + 1.0).contains(&wait),
                "{}: {wait}",
                case.name
            );
        }
        let shortest: f64 = answer.waits.iter().sum();
        let chance = Duration::from_secs(answer.waits.len() as u64).as_secs_f64();
        let waited = start.elapsed().as_secs_f64();
        assert!(
            (shortest..=shortest + chance + 0.01).contains(&waited),
            "{}: {waited}",
            case.name
        );

        answer.log = answer.log.iter().map(|line| without_wait(line).0).collect();
        if let Some(wait) = answer.result.get("retry_after").and_then(Value::as_f64) {
            answer.result["retry_after"] = json!(wait);
        }
        let outcome = Outcome {
            name: case.name,
            result: shown(result),
            sent: channel.sent.into_inner().unwrap(),
            log,
            waits: answer.waits.clone(),
        };
        assert_eq!(outcome, answer);
    }
}
