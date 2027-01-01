//! Talks with the whole gateway, as Hermes v1.0.8 ran them: who may write, messages and files in both directions, commands,
//! questions and what happens during a turn. `test-kit/whatsapp_talks_oracle.py` recorded them.
//!
//! The calls of a step are those to the bridge, so this also compares what goes out to `WhatsApp`.

use std::{fs, process::Command, sync::LazyLock, time::Duration};

use futures_util::{StreamExt, stream};
use hmac::{Hmac, KeyInit as _, Mac as _};
use regex::Regex;
use serde_json::{Value, json};
use sha2::Sha256;

use super::{Account, Bridge};
use crate::{
    brand_oracle,
    kit::{Gateway, Model, Reply},
    sms::port::free_port,
};

/// The parts of the log that the saved answers have.
const PARTS: [&str; 5] = [
    "gateway.run",
    "gateway.platforms.base",
    "gateway.platforms.whatsapp",
    "plugins.platforms.whatsapp.adapter",
    "hermes_plugins.platforms__whatsapp.adapter",
];
/// So long after the calls of a step, one that must not come shows. The bridge is asked each second.
const A_PAUSE: Duration = Duration::from_millis(1700);
const SECRET: &str = "made-up-secret";

struct Talk<'c> {
    case: &'c Value,
    bridge: Bridge,
    model: Model,
    gateway: Gateway,
    /// Where the web requests go.
    port: u16,
}

fn reply(value: &Value, home: &str) -> Reply {
    let text = |value: &Value| value.as_str().unwrap().replace("HOME", home);
    if value.is_string() {
        return Reply::Calls {
            text: text(value),
            calls: Vec::new(),
        };
    }
    if let Some(held) = value.get("hold") {
        return Reply::Held(vec![text(held)]);
    }
    let calls = value["calls"].as_array().into_iter().flatten();
    let calls = calls.map(|call| {
        let arguments = call[1].to_string().replace("HOME", home);
        (call[0].as_str().unwrap().to_owned(), arguments)
    });
    Reply::Calls {
        text: text(&value["text"]),
        calls: calls.collect(),
    }
}

/// The parts that differ between two runs get a name, as in the script that recorded the talks.
fn told(value: &Value, folder: &str) -> Value {
    static NAMES: LazyLock<[(Regex, &str); 5]> = LazyLock::new(|| {
        [
            (r"(\.1:)\d+", "${1}PORT"),
            (r"(approve whatsapp )[A-Z0-9]{8}", "${1}CODE"),
            (r"(pairing code: `)[A-Z0-9]{8}", "${1}CODE"),
            (r"\b20\d{6}_\d{6}_[0-9a-f]+", "SESSION"),
            (r"\b20\d\d-\d\d-\d\d \d\d:\d\d", "TIME"),
        ]
        .map(|(pattern, name)| (Regex::new(pattern).unwrap(), name))
    });
    let text = value.to_string().replace(folder, "HOME");
    let text = NAMES.iter().fold(text, |text, (pattern, name)| {
        pattern.replace_all(&text, *name).into_owned()
    });
    serde_json::from_str(&text).unwrap()
}

impl<'c> Talk<'c> {
    async fn start(case: &'c Value) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let here = folder.path().to_str().unwrap();
        let steps = case["expected"].as_array().unwrap().iter();
        let asked: usize = steps
            .map(|step| step["model"].as_array().unwrap().len())
            .sum();
        let fine = json!("Fine");
        let replies = case["replies"].as_array().into_iter().flatten();
        let replies = replies.chain(std::iter::repeat(&fine)).take(asked);
        let model = Model::start(replies.map(|value| reply(value, here))).await;
        let bridge = Bridge::start().await;
        for (name, text) in case["files"].as_object().into_iter().flatten() {
            let path = folder.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text.as_str().unwrap()).unwrap();
        }
        let variables = case["env"].as_object().unwrap().iter();
        // The steps of the recording are further apart than the pause in which a second text joins the first in silence.
        let grace = (
            "HERMES_TELEGRAM_FOLLOWUP_GRACE_SECONDS".to_owned(),
            "0".to_owned(),
        );
        let port = free_port();
        let account = Account {
            variables: variables
                .map(|(name, value)| {
                    let value = value.as_str().unwrap();
                    (name.clone(), value.replace("PORT", &port.to_string()))
                })
                .chain([grace])
                .collect(),
            extra: case["whatsapp"].as_object().cloned().unwrap_or_default(),
            config: case["config"]
                .as_str()
                .unwrap_or_default()
                .replace("HOME", here),
        };
        let gateway = account.start(folder, &model, &bridge).await;
        Self {
            case,
            bridge,
            model,
            gateway,
            port,
        }
    }

    fn folder(&self) -> &str {
        self.gateway.home().parent().unwrap().to_str().unwrap()
    }

    fn calls(&self) -> Vec<Value> {
        let script = self.bridge.script.lock().unwrap();
        let calls = script.calls.iter().filter(|(route, _)| route != "typing");
        calls
            .map(|(route, call)| told(&json!([route, call]), self.folder()))
            .collect()
    }

    /// The last message of the person in each request.
    fn asked(&self) -> Vec<Value> {
        let requests = self.model.requests();
        let last = requests.iter().map(|request| {
            let messages = request["messages"].as_array().unwrap().iter().rev();
            let mut texts = messages.filter(|message| message["role"] == "user");
            told(&texts.next().unwrap()["content"], self.folder())
        });
        last.collect()
    }

    /// Another program sends this step to its subscription.
    async fn request(&self, name: &str, step: &Value) {
        let body = step["body"].to_string();
        let mut key = Hmac::<Sha256>::new_from_slice(SECRET.as_bytes()).unwrap();
        key.update(body.as_bytes());
        let signature = base16ct::lower::encode_string(&key.finalize().into_bytes());
        let address = format!("http://127.0.0.1:{}/webhooks/{name}", self.port);
        let call = reqwest::Client::new().post(address);
        let call = call.header("Content-Type", "application/json");
        let call = call.header("X-GitHub-Event", "push");
        let call = call.header("X-Hub-Signature-256", format!("sha256={signature}"));
        let answer = call.body(body).send().await.unwrap();
        assert!(answer.status().is_success(), "{answer:?}");
    }

    async fn act(&self, step: &Value) {
        let here = |value: &Value| value.to_string().replace("HOME", self.folder());
        if let Some(text) = step.as_str() {
            self.bridge.write(&text.replace("HOME", self.folder()));
        } else if step.is_array() {
            let records: Vec<Value> = serde_json::from_str(&here(step)).unwrap();
            self.bridge.put(&records);
        } else if step.get("approve").is_some() {
            let sent = json!(self.bridge.calls("send")).to_string();
            let (_, rest) = sent.rsplit_once("approve whatsapp ").unwrap();
            let approve = Command::new(env!("CARGO_BIN_EXE_ferrmes"))
                .args(["pairing", "approve", "whatsapp", &rest[..8]])
                .env_clear()
                .env("HOME", self.folder())
                .env("HERMES_HOME", self.gateway.home())
                .output()
                .unwrap();
            assert!(approve.status.success(), "{approve:?}");
        } else if let Some(does) = step.get("bridge") {
            self.bridge.holds.send_replace(does == "holds");
        } else if let Some(name) = step["webhook"].as_str() {
            self.request(name, step).await;
        } else {
            self.model.go_on();
        }
    }

    /// Does the steps, and says what is not as in Hermes.
    async fn run(self) -> Vec<String> {
        let name = &self.case["name"];
        let (mut called, mut asked) = (0, 0);
        let steps = self.case["steps"].as_array().unwrap();
        let wanted = self.case["expected"].as_array().unwrap();
        let mut differences = Vec::new();
        for (step, wanted) in steps.iter().zip(wanted) {
            self.act(step).await;
            let mut calls = wanted["calls"].as_array().unwrap().clone();
            let gets = wanted["model"].as_array().unwrap();
            let is_done = || {
                let script = self.bridge.script.lock().unwrap();
                let now = script.calls.iter().filter(|(route, _)| route != "typing");
                now.count() >= called + calls.len()
                    && self.model.requests().len() >= asked + gets.len()
            };
            let done = tokio::time::timeout(Duration::from_secs(20), async {
                while !is_done() {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
            });
            // What is missing shows in the comparison.
            done.await.ok();
            tokio::time::sleep(A_PAUSE).await;
            let mut found = self.calls().split_off(called);
            let got = self.asked().split_off(asked);
            (called, asked) = (called + found.len(), asked + got.len());
            // A notice and the answer of the turn after it race, in Hermes too.
            calls.sort_by_key(Value::to_string);
            found.sort_by_key(Value::to_string);
            if found != calls || got != *gets {
                differences.push(format!(
                    "{name}, {step}:\n  found  {}\n  wanted {}\n  model found  {}\n  model wanted {}",
                    json!(found),
                    json!(calls),
                    json!(got),
                    json!(gets)
                ));
            }
        }
        let (log, wanted) = (self.warnings(), &self.case["log"]);
        if log != *wanted {
            differences.push(format!(
                "{name}, the log:\n  found  {log}\n  wanted {wanted}"
            ));
        }
        differences
    }

    /// The warnings and errors in the log, without their time.
    fn warnings(&self) -> Value {
        let log = fs::read_to_string(self.gateway.home().join("logs/errors.log"));
        let log = log.unwrap_or_default();
        let lines = log.lines().filter_map(|line| line.splitn(3, ' ').nth(2));
        let lines = lines.filter(|line| {
            let mut words = line.split(' ');
            let is_loud = matches!(words.next(), Some("WARNING" | "ERROR"));
            let part = words.next().and_then(|part| part.strip_suffix(':'));
            is_loud && part.is_some_and(|part| PARTS.contains(&part))
        });
        told(&lines.collect(), self.folder())
    }
}

/// Each talk has the same calls to `WhatsApp`, the same texts for the model and the same warnings as in Hermes.
#[tokio::test(flavor = "multi_thread")]
async fn a_talk_goes_as_with_hermes() {
    let cases = include_str!("../hermes/whatsapp_talks.json");
    let mut cases: Value = serde_json::from_str(cases).unwrap();
    let cases = brand_oracle::apply_json(cases["talks"].take());
    let cases = cases.as_array().unwrap();
    assert_eq!(cases.len(), 54);
    let differences: Vec<_> = stream::iter(cases)
        .map(|case| async { Talk::start(case).await.run().await })
        .buffer_unordered(24)
        .collect()
        .await;
    let differences = differences.concat();
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}
