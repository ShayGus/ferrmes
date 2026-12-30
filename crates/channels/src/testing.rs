//! What the tests of this package share.

pub(crate) mod chain;
mod oracle;
pub(crate) mod tls;
pub(crate) use oracle::{Oracle, compare_generated};
use std::{
    cell::RefCell,
    collections::VecDeque,
    env, fs, io,
    path::Path,
    sync::{Mutex, Once},
};

use async_trait::async_trait;
use serde::de::DeserializeOwned;
use serde_json::Value;
use tokio::time::Instant;
use tracing::Level;

use crate::{
    Channel, ChannelSettings, ChatInfo, ConnectError, Connected, Gateway, MessageEvent, Notices,
    Platform, Proxies, Recipient, SendResult,
};

/// Applies exact approved `[hermes, ferrmes]` brand replacements from `brand_decisions.json`
/// (Beads decision `ferrmes-mma.48`) to a saved Hermes oracle string without modifying the recording.
pub(crate) fn apply_brand_str(text: &str) -> String {
    #[derive(serde::Deserialize)]
    struct BrandDecisions {
        decision: String,
        replacements: Vec<[String; 2]>,
    }
    static DECISIONS: std::sync::LazyLock<BrandDecisions> = std::sync::LazyLock::new(|| {
        let parsed: BrandDecisions =
            serde_json::from_str(include_str!("../../../brand_decisions.json")).unwrap();
        assert_eq!(parsed.decision, "ferrmes-mma.48");
        parsed
    });
    let mut out = text.to_owned();
    for [from, to] in &DECISIONS.replacements {
        if out.contains(from.as_str()) {
            out = out.replace(from.as_str(), to.as_str());
        }
    }
    out
}

/// Recursively applies [`apply_brand_str`] to all string leaves of a saved Hermes JSON value.
pub(crate) fn apply_brand_json(value: Value) -> Value {
    match value {
        Value::String(s) => Value::String(apply_brand_str(&s)),
        Value::Array(items) => Value::Array(items.into_iter().map(apply_brand_json).collect()),
        Value::Object(map) => Value::Object(
            map.into_iter()
                .map(|(k, v)| (k, apply_brand_json(v)))
                .collect(),
        ),
        other => other,
    }
}

/// Reads a file of `hermes/`. `test-kit/channel_oracle.py` says how the answers in it were made.
pub(crate) fn read_json<T: DeserializeOwned>(name: &str) -> T {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("hermes");
    serde_json::from_slice(&fs::read(folder.join(name)).unwrap()).unwrap()
}

/// Reads a saved Hermes answer file and applies approved `ferrmes-mma.48` brand replacements.
pub(crate) fn read_branded_json<T: DeserializeOwned>(name: &str) -> T {
    let value: Value = read_json(name);
    serde_json::from_value(apply_brand_json(value)).unwrap()
}

/// The inputs of a function that all channels share, with the answers of Hermes.
pub(crate) fn cases<I: DeserializeOwned, O: DeserializeOwned>(function: &str) -> Vec<(I, O)> {
    let read = |file| match read_json::<Value>(file)[function].take() {
        Value::Array(values) => values,
        other => panic!("{file} has no {function}: {other}"),
    };
    let (inputs, answers) = (read("base_cases.json"), read("base_answers.json"));
    assert_eq!(inputs.len(), answers.len());
    let typed = |(input, answer)| {
        let input = serde_json::from_value(input).unwrap();
        (input, serde_json::from_value(answer).unwrap())
    };
    inputs.into_iter().zip(answers).map(typed).collect()
}

thread_local! {
    static LINES: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

/// The log of this thread. Each test has its own thread, and all its tasks run there.
pub(crate) struct Log;

impl Log {
    /// Forgets all lines.
    pub(crate) fn start() {
        static START: Once = Once::new();
        START.call_once(|| {
            tracing_subscriber::fmt()
                .without_time()
                .with_ansi(false)
                .with_max_level(Level::DEBUG)
                .with_writer(|| ThisThread)
                .init();
        });
        LINES.take();
    }

    /// The lines of this package so far, in the form of Hermes: `WARNING gateway.platforms.base: text`.
    pub(crate) fn lines() -> Vec<String> {
        const OWN: [&str; 11] = [
            "cron.jobs",
            "hermes_cli.config",
            "hermes_cli.managed_scope",
            "hermes_plugins",
            "plugins.platforms.telegram.adapter",
            "plugins.platforms.telegram.update_admission",
            "plugins.platforms.telegram.rich_parts",
            "plugins.platforms.telegram.telegram_network",
            "gateway",
            "aiohttp",
            "utils.url_safety",
        ];
        let text = LINES.with_borrow(|lines| String::from_utf8(lines.clone()).unwrap());
        let mut lines = Vec::<String>::new();
        for line in text.lines() {
            let (level, rest) = line.split_at_checked(6).unwrap_or(("", line));
            match level.trim() {
                "WARN" => lines.push(format!("WARNING {rest}")),
                level @ ("DEBUG" | "INFO" | "ERROR") => lines.push(format!("{level} {rest}")),
                // Blank and indented lines belong to the preceding diagnostic.
                _ => match lines.last_mut() {
                    Some(previous) => previous.extend(["\n", line]),
                    None => lines.push(line.to_owned()),
                },
            }
        }
        lines.retain(|line| {
            line.split_once(' ')
                .is_some_and(|(_, line)| OWN.iter().any(|name| line.starts_with(name)))
        });
        lines.iter().map(|line| without_time(line)).collect()
    }
}

/// A line of a request has the time in brackets: `127.0.0.1 [25/Dec/2026:08:37:40 +0000] "GET / HTTP/1.1"`.
fn without_time(line: &str) -> String {
    match line.split_once(" [").zip(line.split_once("] \"")) {
        Some(((start, _), (_, end))) if line.contains("aiohttp.access") => {
            format!("{start} [TIME] \"{end}")
        }
        _ => line.to_owned(),
    }
}

struct ThisThread;

impl io::Write for ThisThread {
    fn write(&mut self, text: &[u8]) -> io::Result<usize> {
        LINES.with_borrow_mut(|lines| lines.write(text))
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// A gateway that only keeps what a channel gives to it.
pub(crate) struct Recorder {
    pub(crate) settings: ChannelSettings,
    pub(crate) events: Mutex<Vec<MessageEvent>>,
    pub(crate) awaited: Mutex<Vec<String>>,
}

impl Recorder {
    /// `config` is the `config.yaml` of Hermes.
    pub(crate) fn new(config: &Value, proxies: Proxies) -> Self {
        let language = config["display"]["language"].as_str().unwrap_or("en");
        let hides = config["display"]["suppress_warning_notifications"] == true;
        let trusts = config["gateway"]["trust_env"] != false;
        Self {
            settings: ChannelSettings {
                notices: Notices::in_language(language).unwrap(),
                shows_warnings: !hides,
                proxies: trusts.then_some(proxies),
            },
            events: Mutex::default(),
            awaited: Mutex::default(),
        }
    }
}

impl Gateway for Recorder {
    fn handle_message(&self, event: MessageEvent) {
        self.events.lock().unwrap().push(event);
    }

    fn await_typed_answer(&self, question_id: &str) {
        self.awaited.lock().unwrap().push(question_id.to_owned());
    }

    fn settings(&self) -> ChannelSettings {
        self.settings.clone()
    }
}

/// A chat app whose results are known before.
pub(crate) struct ScriptedChannel {
    results: Mutex<VecDeque<SendResult>>,
    /// Each text, with the time when it went out.
    pub(crate) sent: Mutex<Vec<(Instant, String)>>,
    gateway: Recorder,
}

impl ScriptedChannel {
    pub(crate) fn new(results: impl IntoIterator<Item = SendResult>) -> Self {
        Self {
            results: Mutex::new(results.into_iter().collect()),
            sent: Mutex::default(),
            gateway: Recorder::new(&Value::Null, Proxies::default()),
        }
    }
}

#[async_trait]
impl Channel for ScriptedChannel {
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
        let sent = (Instant::now(), text.to_owned());
        self.sent.lock().unwrap().push(sent);
        self.results.lock().unwrap().pop_front().unwrap()
    }

    async fn chat_info(&self, _chat_id: &str) -> ChatInfo {
        unreachable!()
    }

    async fn send_animation(&self, to: &Recipient, url: &str, caption: Option<&str>) -> SendResult {
        let text = format!("animation: {}\n{url}", caption.unwrap_or_default());
        self.send(to, &text).await
    }
}
