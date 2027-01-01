//! Commands of the settings and of plugins, and files that a message names, as the whole gateway of Hermes v1.0.8 ran
//! them. `test-kit/telegram_talks_oracle.py` recorded the talks.
//!
//! The rules are those of `gateway/run_inbound_hooks.py`, `gateway/run_busy.py`, `gateway/platforms/base.py` and
//! `gateway/session_context_refs.py`.

use std::{fs, path::Path, time::Duration};

use futures_util::{StreamExt, stream};
use rusqlite::Connection;
use serde_json::Value;

use super::{BotApi, OWNER, TOKEN, command};
use crate::{
    brand_oracle,
    kit::{A_MOMENT, Gateway, Model, Reply, chat_in},
};

/// The parts of the log that the saved answers have.
const PARTS: [&str; 3] = [
    "gateway.run",
    "gateway.platforms.base",
    "hermes_cli.plugins",
];
/// Nothing outside shows that a command took its place among those that wait, or that the conversation is free again.
const A_PAUSE: Duration = Duration::from_millis(250);
/// A text takes its place later: the channel waits for the rest of it, and `busy_text_hard_cap_seconds` for more of it.
/// After the last step, this shows an answer that must not come.
const A_LONG_PAUSE: Duration = Duration::from_secs(2);

/// A longer file shows only its name.
const LONG: usize = 1000;

struct Talk<'c> {
    case: &'c Value,
    api: BotApi,
    model: Model,
    gateway: Gateway,
}

/// The marks of the formatting are the work of the channel, which has tests of its own.
fn plain(text: &str) -> String {
    text.replace('\\', "")
}

fn texts(value: &Value) -> Vec<String> {
    let texts = value.as_array().unwrap().iter();
    texts
        .map(|text| text.as_str().unwrap().to_owned())
        .collect()
}

/// The files that the person has: a text, or a text and how often it comes.
fn files(case: &Value) -> Vec<(&String, String)> {
    let files = case["files"].as_object().into_iter().flatten();
    let text = |value: &Value| {
        let Some(text) = value.as_str() else {
            let times = usize::try_from(value[1].as_u64().unwrap()).unwrap();
            return value[0].as_str().unwrap().repeat(times);
        };
        text.to_owned()
    };
    files.map(|(name, value)| (name, text(value))).collect()
}

fn short(case: &Value, text: String) -> String {
    let long = files(case)
        .into_iter()
        .filter(|(_, text)| text.len() > LONG);
    long.fold(text, |text, (name, content)| {
        text.replace(&content, &format!("<{name}>"))
    })
}

impl<'c> Talk<'c> {
    async fn start(shared: &Value, case: &'c Value) -> Self {
        let steps = case["expected"].as_array().unwrap().iter();
        let has = |name: &str, text: &str| {
            let list = case[name].as_array();
            list.is_some_and(|list| list.iter().any(|one| one == text))
        };
        let folder = tempfile::tempdir().unwrap();
        let here = folder.path().to_str().unwrap();
        let replies = steps.flat_map(|step| texts(&step["model"])).map(|text| {
            if has("holds", &text) {
                Reply::Held(vec!["done".to_owned()])
            } else if has("overflows", &text) {
                Reply::TooLong
            } else if let Some(answer) = case["answers"][&text].as_str() {
                let (text, calls) = (answer.replace("HOME", here), Vec::new());
                Reply::Calls { text, calls }
            } else {
                Reply::Text(&["Fine"])
            }
        });
        let model = Model::start(replies).await;
        let api = BotApi::start().await;
        let unconfirmed = case["holds_sends"][0].as_str();
        api.script.lock().unwrap().unconfirmed = unconfirmed.map(str::to_owned);
        let home = folder.path().join("home");
        let plugin = home.join("plugins/sidecar");
        fs::create_dir_all(&plugin).unwrap();
        fs::write(plugin.join("plugin.yaml"), "name: sidecar\n").unwrap();
        fs::write(
            plugin.join("__init__.py"),
            shared["plugin"].as_str().unwrap(),
        )
        .unwrap();
        let config = format!(
            "model: {{default: small, provider: custom, base_url: {}, api_key: test-key, context_length: 200000}}\n\
             platforms: {{telegram: {{extra: {{base_url: {}}}}}}}\n\
             auxiliary: {{title_generation: {{enabled: false}}}}\n{}{}",
            model.base_url(),
            api.base_url,
            shared["config"].as_str().unwrap(),
            case["config"].as_str().unwrap_or_default()
        );
        fs::write(home.join("config.yaml"), config).unwrap();
        for (name, text) in files(case) {
            let path = folder.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        // The steps of the recording are further apart than the pause in which a second text joins the first in silence.
        let variables = format!(
            "TELEGRAM_BOT_TOKEN={TOKEN}\nTELEGRAM_ALLOWED_USERS={OWNER}\nHERMES_TELEGRAM_FOLLOWUP_GRACE_SECONDS=0\n"
        );
        fs::write(home.join(".env"), variables).unwrap();
        *api.log.lock().unwrap() = home.join("logs/gateway.log");
        let process = command(&home).spawn().unwrap();
        let gateway = Gateway::of(folder, home, process);
        gateway.wait_for_the_log("✓ telegram connected").await;
        Self {
            case,
            api,
            model,
            gateway,
        }
    }

    fn said(&self) -> Vec<String> {
        let port = self.model.base_url().rsplit(':').next().unwrap();
        let port = port.trim_end_matches("/v1");
        let folder = self.gateway.home().parent().unwrap().to_str().unwrap();
        let script = self.api.script.lock().unwrap();
        let said = script.calls.iter().filter_map(|(method, fields)| {
            let is_silent = fields.get("disable_notification").is_some()
                || fields["parts"]
                    .as_str()
                    .is_some_and(|parts| parts.contains(r#"name="disable_notification""#));
            let sound = if is_silent { "<silent> " } else { "" };
            if method == "sendMessage" {
                let text = plain(fields["text"].as_str().unwrap());
                let text = text.replace(port, "PORT").replace(folder, "HOME");
                return Some(format!("{sound}{text}"));
            }
            let media = fields["media"].as_str().or(fields["parts"].as_str())?;
            let media = media.replace(' ', "");
            let count = media.matches(r#""type":"photo""#).count();
            Some(format!("{sound}<{method}: {count}>"))
        });
        said.collect()
    }

    fn asked(&self) -> Vec<String> {
        let requests = self.model.requests();
        let last = requests.iter().map(|request| {
            let text = &chat_in(request).pop().unwrap()["content"];
            short(self.case, text.as_str().unwrap().to_owned())
        });
        last.collect()
    }

    /// The messages of the person in `state.db`.
    fn saved(&self) -> Vec<String> {
        let database = Connection::open(self.gateway.home().join("state.db")).unwrap();
        let mut rows = database
            .prepare("SELECT content FROM messages WHERE role = 'user' ORDER BY id")
            .unwrap();
        let texts = rows.query_map([], |row| row.get(0)).unwrap();
        texts.map(|text| short(self.case, text.unwrap())).collect()
    }

    fn act(&self, step: &Value) {
        if let Some(text) = step.as_str() {
            let folder = self.gateway.home().parent().unwrap();
            let text = text.replace("HOME", folder.to_str().unwrap());
            self.api.write(OWNER, &text);
        } else if let Some(name) = step["tap"].as_str() {
            let mut calls = self.api.calls("sendMessage").into_iter().rev();
            let card = calls.find(|call| call.get("reply_markup").is_some());
            self.api.press(OWNER, &card.unwrap(), name);
        } else if step.get("command").is_some() {
            fs::write(self.gateway.home().with_file_name("end"), "").unwrap();
        } else if step.get("send").is_some() {
            self.api.script.lock().unwrap().unconfirmed = None;
        } else {
            self.model.go_on();
        }
    }

    /// Does the steps, and says what is not as in Hermes.
    async fn run(self) -> Vec<String> {
        let name = &self.case["name"];
        let (mut said, mut asked) = (0, 0);
        let steps = self.case["steps"].as_array().unwrap();
        let wanted = self.case["expected"].as_array().unwrap();
        for (place, (step, wanted)) in (1..).zip(steps.iter().zip(wanted)) {
            self.act(step);
            let mut says = texts(&wanted["says"]);
            let gets = texts(&wanted["model"]);
            let is_done = || {
                self.said().len() >= said + says.len() && self.asked().len() >= asked + gets.len()
            };
            let done = tokio::time::timeout(Duration::from_secs(20), async {
                while !is_done() {
                    tokio::time::sleep(A_MOMENT).await;
                }
            });
            // What is missing shows in the comparison.
            done.await.ok();
            let is_text = step.as_str().is_some_and(|text| !text.starts_with('/'));
            let is_silent = is_text && says.is_empty() && gets.is_empty();
            let pause = if is_silent || place == steps.len() {
                A_LONG_PAUSE
            } else {
                A_PAUSE
            };
            tokio::time::sleep(pause).await;
            let mut found = self.said().split_off(said);
            let got = self.asked().split_off(asked);
            (said, asked) = (said + found.len(), asked + got.len());
            // A notice and the answer of the turn after it race, in Hermes too.
            says.sort();
            found.sort();
            if (&found, &got) != (&says, &gets) {
                return vec![format!(
                    "{name}, {step}:\n  found  {found:?} {got:?}\n  wanted {says:?} {gets:?}"
                )];
            }
        }
        if self.case.get("saved").is_some() {
            let (saved, wanted) = (self.saved(), texts(&self.case["saved"]));
            if saved != wanted {
                return vec![format!(
                    "{name}, the saved chat:\n  found  {saved:?}\n  wanted {wanted:?}"
                )];
            }
        }
        let log = warnings(self.gateway.home());
        let wanted = texts(&self.case["log"]);
        if log == wanted {
            return Vec::new();
        }
        vec![format!(
            "{name}, the log:\n  found  {log:#?}\n  wanted {wanted:#?}"
        )]
    }
}

/// The warnings and errors in the log, without their time.
fn warnings(home: &Path) -> Vec<String> {
    let log = fs::read_to_string(home.join("logs/errors.log")).unwrap_or_default();
    let lines = log.lines().filter_map(|line| line.splitn(3, ' ').nth(2));
    let lines = lines.filter(|line| {
        let part = line
            .split(' ')
            .nth(1)
            .and_then(|part| part.strip_suffix(':'));
        ["WARNING ", "ERROR "]
            .iter()
            .any(|level| line.starts_with(level))
            && part.is_some_and(|part| PARTS.contains(&part))
    });
    lines.map(str::to_owned).collect()
}

/// Each talk has the same answers, the same texts for the model and the same warnings as in Hermes.
#[tokio::test(flavor = "multi_thread")]
async fn a_talk_goes_as_with_hermes() {
    let cases = include_str!("../hermes/telegram_talks.json");
    let mut shared: Value = serde_json::from_str(cases).unwrap();
    let mut cases = shared["talks"].take();
    for case in cases.as_array_mut().unwrap() {
        for step in case["expected"].as_array_mut().unwrap() {
            for text in step["says"].as_array_mut().unwrap() {
                *text = plain(text.as_str().unwrap()).into();
            }
        }
    }
    let cases = brand_oracle::apply_json(cases);
    let cases = cases.as_array().unwrap();
    assert_eq!(cases.len(), 57);
    let differences: Vec<_> = stream::iter(cases)
        .map(|case| async { Talk::start(&shared, case).await.run().await })
        .buffer_unordered(16)
        .collect()
        .await;
    let differences = differences.concat();
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}
