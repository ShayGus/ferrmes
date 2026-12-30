//! The same texts on Hermes and on this package must give the same texts.
//!
//! The default test compares Rust with the saved answers of Hermes, without Python. The random test runs Hermes, so it
//! starts only by hand. `test-kit/README.md` says how. The texts are from the tests of Hermes (MIT, see
//! test-kit/HERMES-LICENSE) and from here, and all keys in them are made up.

#![expect(clippy::unwrap_used, reason = "a test stops at the first fault")]

mod random;

use std::{
    io,
    num::NonZero,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

use ferrmes_redact::{KnownSecrets, Options, Redactor, Shown, StreamRedactor, Sureness};
use pretty_assertions::assert_eq;
use serde::Deserialize;
use serde_json::{Value, json};
use tracing_subscriber::fmt;

#[expect(
    clippy::struct_excessive_bools,
    reason = "each one is a setting that a case can have"
)]
#[derive(Debug, Deserialize)]
struct Case {
    #[serde(flatten)]
    call: Call,
    #[serde(default)]
    off: bool,
    #[serde(default)]
    always: bool,
    #[serde(default)]
    in_addresses: bool,
    #[serde(default)]
    keeps_phone_numbers: bool,
    #[serde(default)]
    code_file: bool,
    #[serde(default)]
    file_read: bool,
    #[serde(default)]
    secret_file: bool,
}

/// The function that gets the text.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum Call {
    Redact {
        redact: String,
    },
    /// A long text: each part, and how many times it comes.
    Long {
        long: Vec<(String, usize)>,
        /// The patterns of a plugin.
        #[serde(default)]
        patterns: Vec<String>,
    },
    Outgoing {
        outgoing: String,
    },
    UntilStable {
        until_stable: String,
    },
    Command {
        command: String,
    },
    Question {
        question: String,
    },
    Log {
        log: String,
        head: String,
        logger: String,
        /// The lines below the entry, such as a traceback.
        #[serde(default)]
        details: String,
    },
    Growing {
        growing: String,
        /// The length of each part that comes in. After the last one, they start again.
        steps: Vec<usize>,
        /// How many words come before the text.
        #[serde(default)]
        before: usize,
        /// The patterns of plugins before the first reply, and after it.
        #[serde(default)]
        plugins: [Vec<(String, Vec<String>)>; 2],
    },
    Part {
        part: String,
        /// What the person sees already.
        shown: String,
        done: bool,
    },
    /// Each plugin adds its patterns to the ones before it. A plugin can also give something that is no text.
    Plugins {
        plugins: Vec<(String, Vec<Value>)>,
        texts: Vec<String>,
    },
    /// The output of a command.
    Output {
        output: String,
        #[serde(rename = "of")]
        command: Option<String>,
    },
    /// Values that a password manager or a page got before the parts of an output.
    Stream {
        known: Vec<Step>,
        stream: Vec<String>,
    },
    /// Values that a password manager or a page got before the texts.
    Known {
        known: Vec<Step>,
        texts: Vec<String>,
    },
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Step {
    ClearVault,
    #[serde(untagged)]
    Vault {
        vault: String,
    },
    #[serde(untagged)]
    Publish {
        origin: String,
        /// The names and values.
        values: Vec<(String, String)>,
        /// A person typed the values as passwords.
        #[serde(default)]
        typed: bool,
    },
}

fn answer(case: &Value) -> Value {
    let case = Case::deserialize(case).unwrap();
    let redactor = Arc::new(Redactor::new(!case.off));
    let options = Options {
        always: case.always,
        in_addresses: case.in_addresses,
        keeps_phone_numbers: case.keeps_phone_numbers,
        code_file: case.code_file,
        file_read: case.file_read,
        secret_file: case.secret_file,
    };
    let outgoing = redactor.outgoing(case.keeps_phone_numbers);
    match case.call {
        Call::Redact { redact } => redactor.redact(&redact, options).into(),
        Call::Long { long, patterns } => answer_to_long(&redactor, options, &long, &patterns),
        Call::Outgoing { outgoing: text } => outgoing.redact(&text).into(),
        Call::UntilStable { until_stable } => outgoing.redact_until_stable(&until_stable).into(),
        Call::Command { command } => redactor
            .redact_shown(command.as_str(), Shown::Command, case.always)
            .into(),
        Call::Question { question } => redactor
            .redact_shown(question.as_str(), Shown::Question, case.always)
            .into(),
        Call::Log {
            log,
            head,
            logger,
            details,
        } => redactor.log_entry(&logger, &head, &log, &details).into(),
        Call::Growing {
            growing,
            steps,
            before,
            plugins: [first, later],
        } => {
            let add = |(source, patterns): &(String, Vec<String>)| {
                let patterns: Vec<&str> = patterns.iter().map(String::as_str).collect();
                redactor.add_patterns(source, &patterns).unwrap();
            };
            first.iter().for_each(add);
            assert_eq!(outgoing.redact_growing("", "", false).clear, 0);
            later.iter().for_each(add);
            let words = "x ".repeat(before);
            let whole = [&words, &*growing].concat();
            let mut letters = whole.chars().peekable();
            let mut steps = steps.into_iter().cycle();
            let (mut text, mut shown) = (String::new(), String::new());
            let mut clear = Vec::new();
            while letters.peek().is_some() {
                text.extend(letters.by_ref().take(steps.next().unwrap()));
                let growing = outgoing.redact_growing(&text, &shown, false);
                text = growing.text;
                assert!(text[..growing.clear].starts_with(&shown));
                text[..growing.clear].clone_into(&mut shown);
                clear.push(shown.chars().count());
            }
            let whole = outgoing.redact_growing(&text, &shown, true);
            assert_eq!(whole.clear, whole.text.len());
            let shown = shown.strip_prefix(&words).unwrap_or_default();
            let text = whole.text.strip_prefix(&words).unwrap();
            json!({"clear": clear, "shown": shown, "text": text})
        }
        Call::Part { part, shown, done } => {
            let part = outgoing.redact_growing(&part, &shown, done);
            let clear = part.text[..part.clear].chars().count();
            json!({"clear": clear, "text": part.text})
        }
        Call::Plugins { plugins, texts } => {
            let add = |(source, patterns): &(String, Vec<Value>)| {
                let patterns = patterns.iter();
                let patterns: Vec<&str> = patterns
                    .map(|pattern| pattern.as_str().unwrap_or_default())
                    .collect();
                let (count, log) = with_log(&redactor, || redactor.add_patterns(source, &patterns));
                let count = count.map_or_else(|error| error.to_string().into(), Value::from);
                let texts = texts.iter().map(|text| redactor.redact(text, options));
                json!({"count": count, "log": log, "texts": texts.collect::<Vec<_>>()})
            };
            plugins.iter().map(add).collect()
        }
        Call::Output { output, command } => {
            let is_in_home = |path: &str| path.starts_with("/homes/one/");
            let output =
                redactor.redact_terminal(&output, command.as_deref(), is_in_home, case.always);
            output.into()
        }
        Call::Stream { known, stream } => {
            let mut redactor = StreamRedactor::new(Arc::new(known_values(&known)));
            let mut clear: Vec<String> = stream.iter().map(|part| redactor.feed(part)).collect();
            clear.push(redactor.finish());
            clear.into()
        }
        Call::Known { known, texts } => {
            let secrets = known_values(&known);
            let texts = texts.iter().map(
                |text| json!({"cut": secrets.redact(text), "result": secrets.redact_sources(text)}),
            );
            texts.collect()
        }
    }
}

/// The length, the start and the end of the answer to a long text.
fn answer_to_long(
    redactor: &Redactor,
    options: Options,
    long: &[(String, usize)],
    patterns: &[String],
) -> Value {
    let patterns: Vec<&str> = patterns.iter().map(String::as_str).collect();
    redactor.add_patterns("plugin", &patterns).unwrap();
    let parts = long.iter().map(|(part, times)| part.repeat(*times));
    let text = parts.collect::<String>();
    // The tests of Hermes have a limit of 2 seconds. But this build is slower, other programs can run beside it,
    // and some texts here have more than a million letters. The time must not grow faster than the text.
    let megabytes = u32::try_from(text.len() / 1_000_000).unwrap();
    let limit = Duration::from_secs(10) * (1 + megabytes);
    let start = Instant::now();
    let text = redactor.redact(&text, options);
    assert!(start.elapsed() < limit, "{long:?}");
    let letters: Vec<char> = text.chars().collect();
    let start: String = letters.iter().take(100).collect();
    let end: String = letters[letters.len().saturating_sub(100)..]
        .iter()
        .collect();
    json!({"length": letters.len(), "start": start, "end": end})
}

fn known_values(steps: &[Step]) -> KnownSecrets {
    let secrets = KnownSecrets::new();
    for step in steps {
        match step {
            Step::Vault { vault } => secrets.add_vault_value(vault),
            Step::ClearVault => secrets.clear_vault_values(),
            Step::Publish {
                origin,
                values,
                typed,
            } => {
                let values = values.iter().map(|(name, value)| (&**name, &**value));
                let sureness = if *typed {
                    Sureness::Password
                } else {
                    Sureness::Setting
                };
                secrets.publish(origin, &values.collect::<Vec<_>>(), sureness);
            }
        }
    }
    secrets
}

/// The result of `work`, and what it writes to the log. The log uses the same redactor, as in the gateway.
fn with_log<T>(redactor: &Arc<Redactor>, work: impl FnOnce() -> T) -> (T, Vec<String>) {
    struct Line(Arc<Redactor>, Arc<Mutex<Vec<String>>>);
    impl io::Write for Line {
        fn write(&mut self, line: &[u8]) -> io::Result<usize> {
            let text = str::from_utf8(line).unwrap().trim();
            let (level, message) = text.split_once(' ').unwrap();
            let head = level.replace("WARN", "WARNING") + " ";
            let line_without_keys = self.0.log_entry("agent.redact", &head, message, "");
            self.1.lock().unwrap().push(line_without_keys);
            Ok(line.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let lines = Arc::<Mutex<Vec<String>>>::default();
    let writer = (Arc::clone(redactor), Arc::clone(&lines));
    let subscriber = fmt()
        .with_max_level(tracing::Level::DEBUG)
        .without_time()
        .with_target(false)
        .with_ansi(false)
        .with_writer(move || Line(Arc::clone(&writer.0), Arc::clone(&writer.1)))
        .finish();
    let result = tracing::subscriber::with_default(subscriber, work);
    let lines = lines.lock().unwrap().clone();
    (result, lines)
}

/// The values of a file of this folder. Each long word there has a `¦` in it, so that no scanner takes one for a real
/// key.
fn read(file: &str) -> Vec<Value> {
    let text = file.replace(r"\u00a6", "");
    serde_json::from_str(&text).unwrap()
}

fn cases() -> Vec<Value> {
    read(include_str!("cases.json"))
}

#[test]
fn each_text_is_the_same_as_in_hermes() {
    let cases = cases();
    let answers = read(include_str!("answers.json"));
    assert_eq!(cases.len(), answers.len());
    let all: Vec<_> = cases.iter().zip(&answers).collect();
    let threads = thread::available_parallelism().map_or(1, NonZero::get);
    thread::scope(|scope| {
        for first in 0..threads {
            let part = all.iter().skip(first).step_by(threads);
            scope.spawn(move || {
                for (case, of_hermes) in part {
                    assert_eq!(answer(case), **of_hermes, "{case}");
                }
            });
        }
    });
}
