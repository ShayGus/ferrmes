use std::iter;

use pretty_assertions::assert_eq;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::time::Instant;

use super::*;
use crate::{
    Delivered, Sent,
    testing::{Log, ScriptedChannel, read_json},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ScriptedResult {
    success: bool,
    message_id: Option<String>,
    error: Option<String>,
    #[serde(default)]
    retryable: bool,
    #[serde(default)]
    is_final: bool,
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
    results: Vec<ScriptedResult>,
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
                ..Sent::default()
            });
        }
        Err(SendError {
            text: result.error.unwrap_or_default(),
            link_fallback: false,
            raw_response: None,
            ids: None,
            is_retryable: result.retryable,
            is_final: result.is_final,
            retry_after: result.retry_after.map(Duration::from_secs_f64),
            delivered: result.raw_response.map(|parts| Delivered {
                parts: parts.delivered_chunks,
                of: parts.total_chunks,
            }),
        })
    }
}

fn shown(sent: SendResult) -> Value {
    let mut shown = match sent {
        Ok(sent) => json!({"success": true, "message_id": sent.message_id}),
        Err(error) => json!({
            "success": false,
            "error": error.text,
            "retryable": error.is_retryable.then_some(true),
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
        let channel = ScriptedChannel::new(case.results.into_iter().map(Into::into));
        let result = send_with_retry(&channel, &Recipient::chat("+15550002222"), &case.text).await;
        let end = Instant::now();
        let (log, logged): (Vec<_>, Vec<_>) =
            Log::lines().iter().map(|line| without_wait(line)).unzip();
        let (times, sent): (Vec<_>, Vec<_>) =
            channel.sent.into_inner().unwrap().into_iter().unzip();
        let ends = times.iter().skip(1).chain([&end]);
        let pauses = times
            .iter()
            .zip(ends)
            .map(|(start, end)| (*end - *start).as_secs_f64());
        let waits = std::mem::take(&mut answer.waits);
        let logged: Vec<_> = logged.into_iter().flatten().collect();
        assert_eq!(logged.len(), waits.len(), "{}", case.name);
        // After the last wait, the other texts go out at once.
        let shortest = waits.iter().map(Some).chain(iter::repeat(None));
        for ((pause, shortest), logged) in pauses
            .zip(shortest)
            .zip(logged.iter().map(Some).chain(iter::repeat(None)))
        {
            let is_right = match shortest.zip(logged) {
                Some((shortest, logged)) => {
                    let range = *shortest..=shortest + 1.01;
                    range.contains(&pause) && range.contains(logged)
                }
                None => pause <= 0.0,
            };
            assert!(is_right, "{}: {pause}", case.name);
        }

        answer.log = answer.log.iter().map(|line| without_wait(line).0).collect();
        if let Some(wait) = answer.result.get("retry_after").and_then(Value::as_f64) {
            answer.result["retry_after"] = json!(wait);
        }
        let outcome = Outcome {
            name: case.name,
            result: shown(result),
            sent,
            log,
            waits: Vec::new(),
        };
        assert_eq!(outcome, answer);
    }
}
