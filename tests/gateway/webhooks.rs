//! Webhooks, as the whole gateway of Hermes v1.0.8 answered them. `test-kit/webhook_talks_oracle.py` recorded them, and
//! this does the same steps.

use std::{fs, net::TcpListener, path::Path, sync::LazyLock, time::Duration};

use base64::{Engine as _, prelude::BASE64_STANDARD};
use futures_util::{StreamExt as _, stream};
use hmac::{Hmac, KeyInit as _, Mac as _};
use regex::Regex;
use rusqlite::{Connection, OpenFlags};
use rustix::process::Signal;
use serde_json::{Value, json};
use sha2::Sha256;
use tokio::time::{sleep, timeout};

use crate::{
    brand_oracle,
    email::Post,
    kit::A_MOMENT,
    sms::{Twilio, port::free_port},
    talks::{PATIENCE, REFUSED, Servers, Talk, difference, replace},
    telegram::BotApi,
};

/// The parts of the log that the saved answers have, with all their lines.
const PARTS: [&str; 6] = [
    "gateway.platforms.webhook",
    "gateway.platforms.webhook_filters",
    "gateway.mirror",
    "gateway.session_authority",
    "gateway.session_unattended_unknown",
    "gateway.platforms.webhook_ingress",
];
/// The tools that ferrmes does not have yet.
const NOT_THERE: [&str; 3] = ["tool_call", "tool_describe", "tool_search"];
const SECRET: &str = "made-up-secret";
const A_PAUSE: Duration = Duration::from_millis(300);

/// The apps that a webhook can send its answers to, and the address of the webhooks.
struct Receivers {
    post: Post,
    twilio: Option<Twilio>,
    bot: BotApi,
    variables: Value,
    port: u16,
    /// Another program that listens at the address.
    _other: Option<TcpListener>,
}

impl Servers for Receivers {
    const APP: &'static str = "webhook";
    const SENT: &'static str = "letters";

    async fn start(case: &Value, folder: &Path) -> Self {
        let mail = Post::start(case, folder).await;
        let mut variables = mail.variables();
        let mut twilio = None;
        if case["sms"] == true {
            let server = twilio.insert(Twilio::start(case, folder).await);
            replace(&mut variables, &server.variables());
        }
        let (bot, port) = (BotApi::start().await, free_port());
        let other = || TcpListener::bind(("127.0.0.1", port)).unwrap();
        let other = (case["taken"] == true).then(other);

        let mut app = case["app"].clone();
        app["extra"] = case["webhooks"].clone();
        app["extra"]["host"] = "127.0.0.1".into();
        if case["by_variables"] == true {
            let names = json!({"WEBHOOK_ENABLED": "true", "WEBHOOK_PORT": port.to_string(), "WEBHOOK_SECRET": SECRET});
            replace(&mut variables, &names);
        } else {
            app["enabled"] = true.into();
            if app["extra"].get("port").is_none() {
                app["extra"]["port"] = port.into();
            }
        }
        let mut platforms = json!({"webhook": app});
        if case["telegram"] == true {
            platforms["telegram"] = json!({"extra": {"base_url": bot.base_url}});
            let names = json!({"TELEGRAM_BOT_TOKEN": "123456:made-up-token", "TELEGRAM_ALLOWED_USERS": "42"});
            replace(&mut variables, &names);
        }
        let config = folder.join("home/config.yaml");
        let text = fs::read_to_string(&config).unwrap();
        fs::write(config, format!("{text}\nplatforms: {platforms}\n")).unwrap();
        Self {
            post: mail,
            twilio,
            bot,
            variables,
            port,
            _other: other,
        }
    }

    fn variables(&self) -> Value {
        self.variables.clone()
    }

    fn environment(&self) -> Vec<(&'static str, String)> {
        let twilio = self.twilio.as_ref();
        twilio.map_or_default(Servers::environment)
    }

    async fn act(&self, step: &Value) {
        self.post.act(step).await;
        if let Some(twilio) = &self.twilio {
            twilio.act(step).await;
        }
    }

    fn sent(&self) -> Vec<Value> {
        let mut sent = self.post.sent();
        sent.extend(self.twilio.iter().flat_map(Servers::sent));
        let kept = [
            "chat_id",
            "message_thread_id",
            "text",
            "parse_mode",
            "disable_notification",
        ];
        sent.extend(self.bot.calls("sendMessage").iter().map(|call| {
            let fields = kept.iter().filter_map(|name| {
                let value = call.get(*name).filter(|value| !value.is_null())?;
                let value = value
                    .as_str()
                    .map_or_else(|| value.to_string(), str::to_owned);
                Some(((*name).to_owned(), Value::from(value)))
            });
            fields.collect::<Value>()
        }));
        sent
    }

    fn sent_count(&self) -> usize {
        self.sent().len()
    }

    fn clean(&self, text: String) -> String {
        static RANDOM: LazyLock<Regex> = LazyLock::new(|| {
            let id = "[0-9]{8}_[0-9]{6}_[0-9a-f]{8}|(?P<lost>automation admission )[0-9a-f]{32}";
            Regex::new(id).unwrap()
        });
        static TIME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d+\.\ds elapsed").unwrap());
        let text = match &self.twilio {
            Some(twilio) => twilio.clean(text),
            None => text,
        };
        let text = text.replace(&self.port.to_string(), "PORT");
        let text = RANDOM.replace_all(&text, "${lost}ID");
        TIME.replace_all(&text, "0.0s elapsed").into_owned()
    }
}

struct Hooks<'c> {
    case: &'c Value,
    talk: Talk<'c, Receivers>,
    client: reqwest::Client,
}

impl Hooks<'_> {
    async fn post(&self, request: &Value) -> Value {
        let text = |name: &str| request[name].as_str();
        let (id, body) = (text("id").unwrap(), request["json"].to_string());
        let sign = |signed: &str| {
            let secret = text("secret").unwrap_or(SECRET);
            let mut key = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).unwrap();
            key.update(signed.as_bytes());
            key.finalize().into_bytes()
        };
        let path = format!("/webhooks/{}", text("post").unwrap());
        let path = text("path").unwrap_or(&path);
        let url = format!("http://127.0.0.1:{}{path}", self.talk.servers.port);
        let call = self.client.post(url);
        let call = call.header("Content-Type", "application/json");
        let call = call.header("X-GitHub-Event", text("event").unwrap_or("push"));
        let call = if request["signs_id"] == true {
            let now = jiff::Timestamp::now().as_second().to_string();
            let signature = BASE64_STANDARD.encode(sign(&format!("{id}.{now}.{body}")));
            let call = call.header("svix-id", id).header("svix-timestamp", now);
            call.header("svix-signature", format!("v1,{signature}"))
        } else {
            let signature = base16ct::lower::encode_string(&sign(&body));
            let call = call.header("X-GitHub-Delivery", id);
            call.header("X-Hub-Signature-256", format!("sha256={signature}"))
        };
        match call.body(body).send().await {
            Ok(answer) => {
                let status = answer.status().as_u16();
                json!([status, self.talk.clean(&answer.text().await.unwrap())])
            }
            Err(_) => Value::Null,
        }
    }

    fn asked(&self) -> Vec<Value> {
        let breaks: Vec<_> = self.case["breaks"]
            .as_array()
            .into_iter()
            .flatten()
            .collect();
        let mut asked = self.talk.asked();
        for question in &mut asked {
            let text = question[1].as_str().unwrap();
            if breaks
                .iter()
                .any(|end| text.ends_with(end.as_str().unwrap()))
            {
                question[1] = REFUSED.into();
            }
        }
        asked
    }

    /// The chats of the webhooks, each with why it ended, its messages and what became of its turns.
    fn chats(&self) -> Vec<Value> {
        let path = self.talk.gateway.home().join("state.db");
        let database = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        database.busy_timeout(PATIENCE).unwrap();
        let pairs = |question: &str, chat: &str| -> Vec<Value> {
            let mut question = database.prepare(question).unwrap();
            let pairs = question.query_map([chat], |row| {
                let text: Option<String> = row.get(1)?;
                let text = text.map(|text| self.talk.clean(&text));
                Ok(json!([row.get::<_, String>(0)?, text]))
            });
            pairs.unwrap().map(Result::unwrap).collect()
        };
        let mut chats = database
            .prepare("SELECT id, session_key, end_reason FROM sessions WHERE source = 'webhook' ORDER BY started_at, id")
            .unwrap();
        let chats = chats.query_map([], |row| {
            let id: String = row.get(0)?;
            let said = "SELECT role, coalesce(content, '') FROM messages WHERE session_id = ? ORDER BY id";
            let turns = "SELECT status, outcome FROM session_admissions WHERE target_session_id = ? ORDER BY seq";
            Ok(json!({
                "key": row.get::<_, String>(1)?,
                "end": row.get::<_, Option<String>>(2)?,
                "messages": pairs(said, &id),
                "turns": pairs(turns, &id),
            }))
        });
        chats.unwrap().map(Result::unwrap).collect()
    }

    fn ends(&self) -> Vec<Value> {
        self.chats()
            .iter()
            .map(|chat| chat["end"].clone())
            .collect()
    }

    async fn act(&mut self, step: &Value) -> Vec<Value> {
        let mut replies = Vec::new();
        if let Some(parts) = step.as_array() {
            for part in parts {
                replies.extend(Box::pin(self.act(part)).await);
            }
        } else if step.get("post").is_some() {
            replies.push(self.post(step).await);
        } else if let Some(name) = step["write"].as_str() {
            let folder = self.talk.gateway.home().parent().unwrap();
            fs::write(folder.join(name), step["text"].as_str().unwrap()).unwrap();
        } else if let Some(statements) = step["sql"].as_array() {
            let path = self.talk.gateway.home().join("state.db");
            let database = Connection::open(path).unwrap();
            database.busy_timeout(PATIENCE).unwrap();
            for statement in statements {
                database.execute(statement.as_str().unwrap(), []).unwrap();
            }
        } else if step["stop"] == "begins" {
            self.talk.gateway.send_signal(Signal::TERM);
            sleep(A_PAUSE).await;
        } else if step.get("kill").is_some() {
            self.talk.gateway.send_signal(Signal::KILL);
            self.talk.gateway.wait().await;
        } else {
            self.talk.act(step).await;
        }
        replies
    }

    fn log(&self) -> Vec<String> {
        let log = fs::read_to_string(self.talk.gateway.home().join("logs/gateway.log")).unwrap();
        let lines = log.lines().filter_map(|line| line.splitn(3, ' ').nth(2));
        let lines = lines.filter(|line| {
            let part = line
                .split(' ')
                .nth(1)
                .and_then(|part| part.strip_suffix(':'));
            part.is_some_and(|part| PARTS.contains(&part)) && !line.starts_with("DEBUG")
        });
        let mut kept: Vec<String> = Vec::new();
        for line in lines.map(|line| self.talk.clean(line)) {
            // A new file of subscriptions is read once more when it is two seconds old, as the time falls.
            if !line.contains("Reloaded") || !kept.contains(&line) {
                kept.push(line);
            }
        }
        kept
    }

    /// The names of the tools in the last question to the model, and what it says there about the chat.
    fn read(&self) -> (Value, Value) {
        let requests = self.talk.model.requests();
        let Some(last) = requests.last() else {
            return (Value::Null, Value::Null);
        };
        let tools = last["tools"].as_array().into_iter().flatten();
        let mut tools: Vec<_> = tools.map(|tool| tool["function"]["name"].clone()).collect();
        tools.sort_by_key(ToString::to_string);
        let instructions = last["messages"][0]["content"].as_str().unwrap();
        let about = instructions.find("## Current Session Context");
        let about = about.map(|start| self.talk.clean(&instructions[start..]));
        (tools.into(), about.into())
    }

    /// Does the steps, and says what is not as in Hermes.
    async fn run(mut self) -> Option<String> {
        let (mut letters, mut asked) = (0, 0);
        let mut found = Vec::new();
        let steps = self.case["steps"].as_array().unwrap();
        for (step, wanted) in steps.iter().zip(self.case["expected"].as_array().unwrap()) {
            let replies = self.act(step).await;
            let count = |name: &str| wanted[name].as_array().unwrap().len();
            let (sent, questions) = (letters + count("letters"), asked + count("model"));
            let done = timeout(PATIENCE, async {
                while self.talk.sent().len() < sent
                    || self.talk.model.requests().len() < questions
                    || Value::from(self.ends()) != wanted["ends"]
                {
                    sleep(A_MOMENT).await;
                }
            });
            done.await.ok();
            sleep(A_PAUSE).await;
            let (says, gets, ends) = (self.talk.sent(), self.asked(), self.ends());
            found.push(json!({"letters": says[letters..], "model": gets[asked..], "replies": replies, "ends": ends}));
            (letters, asked) = (says.len(), gets.len());
        }
        // The last turn can still go on after its question to the model. The last line of the log comes with the stop.
        let lines = self.case["log"].as_array().unwrap().len();
        let all_ended = timeout(PATIENCE, async {
            while Value::from(self.chats()) != self.case["chats"] || self.log().len() + 1 < lines {
                sleep(A_MOMENT).await;
            }
        });
        all_ended.await.ok();
        sleep(A_PAUSE).await;
        let now = self.talk.gateway.state();
        let exit = if self.case["fails_to_start"] == true {
            json!([self.talk.gateway.wait().await.code(), now["gateway_state"]])
        } else {
            Value::Null
        };
        let now = &now["platforms"]["webhook"];
        let state = ["state", "error_code", "error_message"];
        let state = state.map(|name| now[name].as_str().map(|text| self.talk.clean(text)));
        let (chats, (offers, reads)) = (self.chats(), self.read());
        if exit.is_null() {
            self.talk.gateway.send_signal(Signal::TERM);
            self.talk.gateway.wait().await;
        }
        let mut case = self.case.clone();
        if let Some(offers) = case.get_mut("offers").and_then(Value::as_array_mut) {
            offers.retain(|tool| !NOT_THERE.iter().any(|name| tool == name));
        }
        let found = json!({"expected": found, "log": self.log(), "state": state, "chats": chats, "exit": exit, "offers": offers, "reads": reads});
        difference(&case, found)
    }
}

/// What is not as in Hermes in one talk.
async fn run(case: &Value) -> Option<String> {
    let hooks = Hooks {
        case,
        talk: Talk::start(case).await,
        client: reqwest::Client::builder().no_proxy().build().unwrap(),
    };
    hooks.run().await
}

/// A program gets the same answers, each person the same texts, the model the same questions, and the chats and the log
/// are the same as in Hermes.
#[tokio::test(flavor = "multi_thread")]
async fn a_webhook_goes_as_with_hermes() {
    let cases = include_str!("hermes/webhook_talks.json");
    // The name of the program, also in the heads of a letter.
    let cases = cases.replace("Re: Hermes Agent", "Re: ferrmes");
    let cases = serde_json::from_str(&cases).unwrap();
    let cases = brand_oracle::apply_json(cases);
    let cases = cases.as_array().unwrap();
    assert_eq!(cases.len(), 56);
    let differences: Vec<_> = stream::iter(cases)
        .map(run)
        .buffer_unordered(12)
        .filter_map(async |difference| difference)
        .collect()
        .await;
    assert!(differences.is_empty(), "{}", differences.join("\n\n"));
}
