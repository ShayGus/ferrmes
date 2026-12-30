//! Compares what follows a problem of the model server with the answers of Hermes in
//! `tests/gateway/hermes/outages.json`. See test-kit/README.md, "Answers for the gateway in Rust".
//!
//! The pauses are up to one minute long. So the turn and the requests are real here, but the clock jumps over
//! each pause. Each case runs with the shortest and with the longest pauses, and Hermes must be between them.

use std::{
    ops::ControlFlow,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use chrono::{DateTime, Local, TimeDelta, Utc};
use futures_util::future::join_all;
use regex::{Captures, Regex};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};

use super::{
    config::{Config, Route},
    dialect::Thinking,
    llm::{AnswerForm, LlmClient, Message, Part, Question, Role},
    reasoning::Carriers,
    recovery::{Health, Notice, Sent, Step},
    turn::{Added, Kept, Stop, Turn, TurnEnd},
};

/// The steps of a case, and the time since the step before.
type Trace = Vec<(Duration, String)>;

/// What follows an event at the same moment.
const A_MOMENT: Duration = Duration::from_millis(500);

/// Gives the replies of a case, and the last one again and again.
async fn serve(listener: TcpListener, case: Value) {
    let mut replies: Vec<Value> = Vec::new();
    for reply in case["replies"].as_array().unwrap() {
        let times = reply["times"].as_u64().unwrap_or(1);
        replies.extend((0..times).map(|_| reply.clone()));
    }
    let mut replies = replies.into_iter().peekable();
    let mut whole = match &case["whole"] {
        Value::Null => vec![json!({"status": 500})],
        Value::Array(replies) => replies.clone(),
        reply => vec![reply.clone()],
    };
    while let Ok((mut client, _)) = listener.accept().await {
        // A look at the network sends nothing.
        let Some(request) = read_request(&mut client).await else {
            continue;
        };
        let reply = if request["stream"] == true {
            let reply = replies.next().unwrap();
            if replies.peek().is_none() {
                replies = vec![reply.clone()].into_iter().peekable();
            }
            reply
        } else if whole.len() > 1 {
            whole.remove(0)
        } else {
            whole[0].clone()
        };
        send_reply(client, &reply).await;
    }
}

async fn read_request(client: &mut TcpStream) -> Option<Value> {
    let mut request = Vec::new();
    loop {
        if client.read_buf(&mut request).await.unwrap() == 0 {
            return None;
        }
        let text = String::from_utf8_lossy(&request);
        if let Some((head, body)) = text.split_once("\r\n\r\n") {
            let head = head.to_lowercase();
            let (_, length) = head.split_once("content-length: ").unwrap();
            let length: usize = length.lines().next().unwrap().parse().unwrap();
            if body.len() == length {
                return Some(serde_json::from_str(body).unwrap());
            }
        }
    }
}

async fn send_reply(mut client: TcpStream, reply: &Value) {
    let status = reply["status"].as_u64().unwrap_or(200);
    let body = with_times(reply["body"].as_str().unwrap_or_default());
    let kind = reply["type"].as_str().unwrap_or("text/event-stream");
    let pause = reply["retry_after"].as_str();
    let pause = pause.map(|pause| ("Retry-After", pause));
    let fields = reply["headers"].as_object().into_iter().flatten();
    let fields = fields.map(|(name, value)| (name.as_str(), value.as_str().unwrap()));
    let fields = pause.into_iter().chain(fields);
    let fields = fields.map(|(name, value)| format!("{name}: {}\r\n", with_times(value)));
    let fields = fields.collect::<Vec<_>>().concat();
    let size = body.len();
    let end = if reply["breaks"].is_null() {
        format!("Connection: close\r\n\r\n{body}")
    } else {
        // After its only part, the client waits for the next one.
        format!("Transfer-Encoding: chunked\r\n\r\n{size:x}\r\n{body}\r\n")
    };
    let answer = format!("HTTP/1.1 {status} status\r\nContent-Type: {kind}\r\n{fields}{end}");
    client.write_all(answer.as_bytes()).await.unwrap();
    if reply["breaks"] == "reset" {
        // Else the client does not get the part.
        tokio::time::sleep(Duration::from_millis(100)).await;
        client.set_zero_linger().unwrap();
    }
}

/// Puts a time in place of words such as `ISO+300`, which is in 300 seconds.
pub(super) fn with_times(text: &str) -> String {
    let words = Regex::new(r"\b(EPOCH_MS|EPOCH|ISO|LOCAL|HTTP|CLOCK_12|CLOCK)([+-]\d+)").unwrap();
    let time_of = |found: &Captures<'_>| {
        let (_, [form, seconds]) = found.extract();
        let then: DateTime<Utc> = Utc::now() + TimeDelta::seconds(seconds.parse().unwrap());
        let here = then.with_timezone(&Local);
        match form {
            "EPOCH" => then.timestamp().to_string(),
            "EPOCH_MS" => then.timestamp_millis().to_string(),
            "ISO" => then.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
            "LOCAL" => here.format("%Y-%m-%d %H:%M:%S").to_string(),
            "HTTP" => then.format("%a, %d %b %Y %H:%M:%S GMT").to_string(),
            "CLOCK" => then.format("%H:%M").to_string(),
            _ => here.format("%I:%M %p").to_string(),
        }
    };
    words.replace_all(text, time_of).into_owned()
}

/// The questions of a case. A part of a question can stand for many, see `all_parts` in test-kit/gateway_oracle.py.
fn questions(case: &Value) -> Vec<String> {
    let text_of = |part: &Value| match part {
        Value::String(text) => text.clone(),
        part => {
            let times = usize::try_from(part["times"].as_u64().unwrap()).unwrap();
            part["text"].as_str().unwrap().repeat(times)
        }
    };
    let Some(questions) = case["questions"].as_array() else {
        let name = case["name"].as_str().unwrap();
        let next = (case["asks_again"] == true).then_some("And now?");
        return [name].into_iter().chain(next).map(str::to_owned).collect();
    };
    let texts = questions
        .iter()
        .map(|question| question.as_array().unwrap());
    texts
        .map(|parts| parts.iter().map(text_of).collect())
        .collect()
}

/// A long text stands in the saved answers with its start and its length.
fn shorten(text: &str) -> String {
    let (length, start) = (text.chars().count(), text.chars().take(20));
    if length < 2000 {
        text.to_owned()
    } else {
        format!(
            "{} and so on, {length} characters",
            start.collect::<String>()
        )
    }
}

/// One run of a case.
struct Run<'a> {
    case: &'a Value,
    chance: fn() -> f64,
    llm: LlmClient,
    route: Route,
    address: String,
    began: Instant,
    now: Instant,
    last: Instant,
    trace: Trace,
    /// What the model got with each request for a stream.
    chats: Vec<Value>,
    /// The text of a notice, or `request`, after which the person stops the turn.
    stop_at: Option<&'a str>,
    /// Keeps the address before the server answers.
    server: Option<TcpListener>,
    answers: bool,
}

impl<'a> Run<'a> {
    async fn new(case: &'a Value, chance: fn() -> f64) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let folder = tempfile::tempdir().unwrap();
        let config = json!({
            "model": {"provider": "custom", "base_url": format!("http://{address}/v1"), "default": "small"},
            "agent": case["agent"],
        });
        std::fs::write(folder.path().join("config.yaml"), config.to_string()).unwrap();
        let config = Config::read(folder.path()).await.unwrap();
        let began = Instant::now();
        Self {
            case,
            chance,
            llm: LlmClient::new().unwrap(),
            route: config.route(None).unwrap(),
            address,
            began,
            now: began,
            last: began,
            trace: Vec::new(),
            chats: Vec::new(),
            stop_at: case["stop_at"].as_str(),
            server: Some(listener),
            answers: false,
        }
    }

    fn write_down(&mut self, step: String) {
        self.trace.push((self.now.duration_since(self.last), step));
        self.last = self.now;
    }

    /// Whether the server listens now. At the start of some cases, nobody does.
    fn is_open(&self) -> bool {
        let after = Duration::from_secs(self.case["comes_back_after"].as_u64().unwrap_or(0));
        self.now.duration_since(self.began) >= after
    }

    async fn start_server(&mut self) {
        if !self.is_open() {
            self.server = None;
        } else if !self.answers {
            self.answers = true;
            let listener = match self.server.take() {
                Some(listener) => listener,
                None => TcpListener::bind(&self.address).await.unwrap(),
            };
            tokio::spawn(serve(listener, self.case.clone()));
        }
    }

    /// Does the same as the gateway in `Session::ask`.
    async fn ask(
        &mut self,
        chat: Vec<Message>,
        question: Message,
        health: Health,
    ) -> (TurnEnd, Health) {
        let mut turn = Turn::new(chat, question, health).with_chance(self.chance);
        let mut now = Step::Ask;
        loop {
            self.start_server().await;
            let next = match now {
                Step::Ask => {
                    let wants_stream = !turn.takes_no_stream();
                    self.send(&mut turn, wants_stream).await
                }
                Step::AskForTheWholeAnswer => self.send(&mut turn, false).await,
                Step::Pause(pause) => {
                    let has_notice = |text: &str| {
                        let mut steps = self.trace.iter().rev().take(2);
                        steps.any(|(_, step)| step.contains(text))
                    };
                    if self
                        .stop_at
                        .is_some_and(|text| text == "request" || has_notice(text))
                    {
                        self.stop_at = None;
                        self.now += A_MOMENT;
                        if turn.is_asking() {
                            turn.end_line();
                        }
                        self.show_notices(&mut turn);
                        return turn.end(Stop::Interrupted, Some(&self.route), self.now);
                    }
                    self.now += pause;
                    turn.after_pause(&self.route)
                }
                Step::CheckNetwork | Step::GoOnInLine => {
                    let address = self.llm.first_address(&self.route);
                    let is_reachable =
                        now == Step::GoOnInLine || super::network::is_reachable(&address).await;
                    let place = || self.llm.network().place_in_line(&address);
                    turn.network_is(is_reachable, &address, place, &self.route, self.now)
                }
                Step::RunTools => unreachable!("no answer in these cases calls a tool"),
            };
            self.show_notices(&mut turn);
            match next {
                ControlFlow::Continue(step) => now = step,
                ControlFlow::Break(stop) => return turn.end(stop, Some(&self.route), self.now),
            }
        }
    }

    fn show_notices(&mut self, turn: &mut Turn) {
        for notice in turn.take_notices() {
            self.write_down(match notice {
                Notice::Line(text) => format!("status.update: {text}"),
                Notice::Now(text) => format!("thinking.delta: {text}"),
                // The saved answers of Hermes have no `agent.print`. The chats of `tests/gateway/agent.rs` have it.
                Notice::Print(_) => continue,
                Notice::Text(text) => format!("message.delta: {text}"),
                Notice::Whole(text) => format!("message.interim: {text}"),
            });
        }
    }

    async fn send(&mut self, turn: &mut Turn, wants_stream: bool) -> ControlFlow<Stop, Step> {
        self.change_text(turn, Turn::end_filter);
        let carriers = Carriers::of(&self.route);
        let (messages, max_tokens) = turn.ask(self.now, carriers);
        self.show_notices(turn);
        if wants_stream {
            let messages = messages.iter();
            let chat = messages.map(|message| json!([message.role, shorten(&message.content)]));
            self.chats.push(chat.collect());
        }
        let form = if wants_stream {
            AnswerForm::Stream { with_usage: true }
        } else {
            AnswerForm::Whole
        };
        let question = Question {
            system: None,
            messages,
            tools: Arc::default(),
            max_tokens,
            thinking: Thinking::Unsaid,
            carriers,
            form,
        };
        let body = question.to_json(&self.route).unwrap();
        let route = self.route.clone();
        let sent = Sent {
            route: &route,
            at: self.now,
            size: body.len(),
        };
        if !wants_stream {
            self.write_down("request for the whole answer".to_owned());
            let mut new = None;
            let on_text = |text: &str| new = Some(text.to_owned());
            let answered = self.llm.whole_answer(&route, body, on_text).await;
            if let Some(text) = new.filter(|_| !turn.takes_no_stream()) {
                self.change_text(turn, |turn| turn.add_text(&text));
            }
            self.change_text(turn, |turn| turn.end_text(&answered));
            return turn.add_whole_answer(answered, &route, self.now);
        }
        if self.is_open() {
            self.write_down("request".to_owned());
        }
        let parts = Mutex::new(Vec::new());
        let on_part = |part: Part<'_>| {
            parts.lock().unwrap().push(match part {
                Part::Text(text) => Some(text.to_owned()),
                Part::Thoughts => None,
                Part::Call(_) | Part::Other => return,
            });
        };
        let answered = self.llm.answer(&route, body, on_part).await;
        for part in parts.into_inner().unwrap() {
            self.change_text(turn, |turn| {
                turn.hide_face();
                part.and_then(|text| turn.add_text(&text))
            });
        }
        self.change_text(turn, |turn| turn.end_text(&answered));
        turn.add_answer(answered, &sent, self.now)
    }

    fn change_text(
        &mut self,
        turn: &mut Turn,
        change: impl FnOnce(&mut Turn) -> Option<(String, usize)>,
    ) {
        let new = change(turn);
        self.show_notices(turn);
        if let Some((text, _)) = new {
            turn.was_seen(&text);
            self.write_down(format!("message.delta: {text}"));
        }
    }
}

/// Runs a case. Returns the ends of its turns in the form of the saved answers, the steps and the chats.
async fn play(case: &Value, chance: fn() -> f64) -> (Vec<Value>, Trace, Vec<Value>) {
    let mut run = Run::new(case, chance).await;
    let (mut chat, mut health, mut turns) = (Vec::new(), Health::default(), Vec::new());
    for question in questions(case) {
        if !turns.is_empty() {
            run.write_down("question".to_owned());
        }
        // The space around a question is not for the model, see `Session`.
        let question = Message::new(Role::User, question.trim());
        let (end, new_health) = run.ask(chat.clone(), question.clone(), health).await;
        turns.push(as_answer(&end, &run.address));
        chat.push(question);
        if end.kept == Kept::Nothing {
            chat.clear();
        }
        chat.extend(end.added.iter().map(Added::in_later_requests));
        health = new_health;
    }
    let steps = run.trace.iter();
    let trace = steps.map(|(time, step)| (*time, without_chance(step, &run.address)));
    (turns, trace.collect(), run.chats)
}

fn as_answer(end: &TurnEnd, address: &str) -> Value {
    let messages = end.added.iter();
    let messages: Vec<_> = messages
        .map(|added| json!([added.message.role, added.message.content]))
        .collect();
    json!({
        "outcome": end.outcome,
        "final_response": without_chance(&end.response, address),
        "error": end.error,
        "failure_reason": end.failure_reason,
        "failure_retryable": end.can_retry,
        "partial": end.is_partial,
        "api_calls": end.calls,
        "turn_exit_reason": end.exit_reason,
        "limit_ends_in": end.resets_at.map(minutes_until),
        "shown": without_chance(&end.closing_text(), address),
        "messages": messages,
    })
}

fn minutes_until(seconds_since_1970: f64) -> String {
    let now = (Utc::now() - DateTime::UNIX_EPOCH).as_seconds_f64();
    format!("{:.0} minutes", (seconds_since_1970 - now) / 60.0)
}

/// Replaces what is not the same in each run, as the script for Hermes does.
fn without_chance(text: &str, address: &str) -> String {
    if text.starts_with("thinking.delta: ") && text.ends_with("ing...") {
        return "thinking.delta: FACE".to_owned();
    }
    let mut text = text.replace(address, "ADDRESS");
    for (before, after, name) in [
        ("(request ", ")", "SIZE"),
        ("(since ", ")", "TIME"),
        ("Limit resets at ", " ", "TIME"),
    ] {
        if let Some((start, rest)) = text.split_once(before)
            && let Some((_, end)) = rest.split_once(after)
        {
            text = format!("{start}{before}{name}{after}{end}");
        }
    }
    text
}

/// The text with `#` in place of each number, and the numbers.
fn split_numbers(text: &str) -> (String, Vec<f64>) {
    let end_of_digits = |text: &str| {
        text.find(|letter: char| !letter.is_ascii_digit())
            .unwrap_or(text.len())
    };
    let mut words = String::new();
    let mut numbers = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find(|letter: char| letter.is_ascii_digit()) {
        words += &rest[..start];
        words.push('#');
        let number = &rest[start..];
        let mut end = end_of_digits(number);
        if let Some(part) = number[end..].strip_prefix('.')
            && end_of_digits(part) > 0
        {
            end += 1 + end_of_digits(part);
        }
        numbers.push(number[..end].parse().unwrap());
        rest = &number[end..];
    }
    (words + rest, numbers)
}

/// Whether Hermes says the same as ferrmes, with numbers between those of the shortest and the longest pauses.
fn is_same(hermes: &str, shortest: &str, longest: &str) -> bool {
    /// Hermes also needs some time between its pauses.
    const LATER: f64 = 0.9;
    let [hermes, shortest, longest] = [hermes, shortest, longest].map(split_numbers);
    let mut numbers = hermes.1.iter().zip(shortest.1.iter().zip(&longest.1));
    hermes.0 == shortest.0
        && hermes.0 == longest.0
        && numbers.all(|(number, (least, most))| (*least..=most + LATER).contains(number))
}

/// Compares two JSON values. Texts can have other numbers, see [`is_same`].
fn compare(hermes: &Value, [shortest, longest]: [&Value; 2], place: &str, wrong: &mut Vec<String>) {
    let is_same = match (hermes, shortest, longest) {
        (Value::Object(hermes), ..) => {
            for (name, hermes) in hermes {
                let ours = [&shortest[name], &longest[name]];
                compare(hermes, ours, &format!("{place}.{name}"), wrong);
            }
            true
        }
        (Value::Array(hermes), Value::Array(shortest), Value::Array(longest)) => {
            let count = hermes.len();
            if [shortest.len(), longest.len()] != [count; 2] {
                wrong.push(format!("{place}: {hermes:?} and not {shortest:?}"));
                return;
            }
            for (index, hermes) in hermes.iter().enumerate() {
                let ours = [&shortest[index], &longest[index]];
                compare(hermes, ours, &format!("{place}[{index}]"), wrong);
            }
            true
        }
        (Value::String(hermes), Value::String(shortest), Value::String(longest)) => {
            is_same(hermes, shortest, longest)
        }
        // Hermes does not send it for a turn that worked.
        (Value::Null, Value::Bool(false), Value::Bool(false)) => true,
        _ => hermes == shortest && hermes == longest,
    };
    if !is_same {
        wrong.push(format!("{place}: {hermes} and not {shortest} to {longest}"));
    }
}

/// Hermes says so when it makes a chat shorter. This port cannot do that yet.
fn is_about_shortening(step: &str) -> bool {
    step.contains("🗜️") || step.contains("compression attempt")
}

#[tokio::test]
async fn a_problem_of_the_model_server_is_treated_as_in_hermes() {
    let read = |text| -> Value { serde_json::from_str(text).unwrap() };
    let cases = read(include_str!("../../tests/gateway/hermes/cases.json"));
    let answers = read(include_str!("../../tests/gateway/hermes/outages.json"));
    let (cases, answers) = (
        cases["outages"].as_array().unwrap(),
        answers.as_array().unwrap(),
    );
    assert_eq!(cases.len(), answers.len());
    let compared = cases.iter().zip(answers).map(async |(case, hermes)| {
        assert_eq!(case["name"], hermes["name"]);
        let (shortest, longest) = tokio::join!(play(case, || 0.0), play(case, || 1.0));
        let mut wrong = Vec::new();
        let ends = [&shortest.0.into(), &longest.0.into()];
        let expected_turns = {
            let mut turns = hermes["turns"].clone();
            if let Some(items) = turns.as_array_mut() {
                for item in items {
                    for key in ["final_response", "shown"] {
                        if let Some(text) = item[key].as_str() {
                            item[key] = serde_json::Value::String(
                                text.replace("`hermes doctor`", "`ferrmes doctor`"),
                            );
                        }
                    }
                }
            }
            turns
        };
        compare(&expected_turns, ends, "turns", &mut wrong);
        if let Some(chats) = hermes["chats"].as_array() {
            for (index, ours) in [&shortest.2, &longest.2].into_iter().enumerate() {
                if ours != chats {
                    wrong.push(format!("chats {index}: {chats:?} and not {ours:?}"));
                }
            }
        }
        let steps: Vec<(f64, String)> = serde_json::from_value(hermes["trace"].clone()).unwrap();
        let steps = steps
            .into_iter()
            .filter(|(_, step)| !is_about_shortening(step));
        let steps: Vec<_> = steps.collect();
        let ours = shortest.1.iter().zip(&longest.1);
        for ((seconds, step), (short, long)) in steps.iter().zip(ours) {
            let (least, most) = (short.0.as_secs_f64(), long.0.as_secs_f64() + 1.6);
            // The saved times have one digit after the point. The time of the script itself does not count.
            let is_in_time = step == "question" || (least - 0.1..=most).contains(seconds);
            if !is_in_time || !is_same(step, &short.1, &long.1) {
                wrong.push(format!("{seconds} s, {step} and not {short:?} to {long:?}"));
                break;
            }
        }
        let counts = [steps.len(), shortest.1.len(), longest.1.len()];
        if counts != [steps.len(); 3] {
            wrong.push(format!("the number of steps: {counts:?}"));
        }
        (!wrong.is_empty()).then(|| format!("{}\n  {}", case["name"], wrong.join("\n  ")))
    });
    let wrong: Vec<_> = join_all(compared).await.into_iter().flatten().collect();
    assert!(
        wrong.is_empty(),
        "{} cases:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}
