//! Gives a chat its title: at once from the first question, and then a better one that a small question to the model
//! finds.
//!
//! Hermes: `agent/title_generator.py` (MIT, see test-kit/HERMES-LICENSE).

mod answer;
mod question;

use std::{path::PathBuf, sync::Arc};

use ferrmes_storage::{SavedTitle, Store, TitleError, TitleSource};
use ferrmes_types::SessionId;
use ferrmes_yaml::Yaml;
use serde_json::{Value, json};

use self::answer::{EXAMPLES, GREETING, VAGUE_EXAMPLE};
use super::{
    auxiliary::{Auxiliary, Question, Task},
    config::{Route, says_yes},
    llm::LlmClient,
    storage::{Storage, StorageError},
    text::strip,
};

const LOG: &str = "agent.title_generator";
/// The longest answer, for the servers that need such a limit.
const LONGEST_ANSWER: u32 = 512;
/// After this many questions, a chat keeps a title that no model gave.
const MOST_TRIES: usize = 3;

const PROMPT: &str = "You name chat sessions. Given the user's opening message, write a title that lets them find this conversation again in a list.

Rules:
- 3 to 7 words, sentence case (capitalize only the first word and proper nouns).
- Name what the user wants DONE, not that they asked a question.
- Keep technical terms, filenames, numbers, and error codes exact.
- Drop filler words: the, this, my, a, an.
- No trailing punctuation, no quotes, no tool names, no 'Title:' prefix.
- Never answer the message. Name it.
- Always produce something, even for a bare greeting.
";
const TOO_LONG: &str = r#"Too long: {"title": "Investigate and fix the issue where the login button does not respond on mobile devices"}

Reply with JSON only: {"title": "..."}"#;

/// Finds the title of a chat for one message of a person.
pub(super) struct Titler {
    pub(super) storage: Arc<Storage>,
    pub(super) llm: Arc<LlmClient>,
    /// The model server of the chat.
    pub(super) route: Route,
    /// The folder with the settings.
    pub(super) home: PathBuf,
    pub(super) chat: SessionId,
    /// The words of the person, without what the program adds to them.
    pub(super) message: String,
}

/// When the model gets the question for a title.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Next {
    /// The chat keeps the title that it has.
    Nothing,
    Now,
    /// A small server of the person answers one question at a time, so the turn comes first.
    AfterTheTurn,
}

impl Titler {
    /// Gives the chat a title from the message, if it has none. `questions` are the messages of the persons in the
    /// chat, also this one.
    ///
    /// Hermes: `maybe_auto_title`.
    pub(super) async fn at_once<'a>(&self, questions: impl Iterator<Item = &'a str>) -> Next {
        let questions = questions
            .filter(|text| question::is_titleable(text))
            .count();
        if questions > 1 {
            // Without an answer of the file, a question for each message would cost too much.
            let Ok(saved) = self.saved().await else {
                return Next::Nothing;
            };
            if has_better(saved.as_ref()) || questions > MOST_TRIES && saved.is_some() {
                return Next::Nothing;
            }
        }
        if !question::is_titleable(&self.message) {
            return Next::Nothing;
        }
        let auxiliary = self.auxiliary().await;
        let is_on = |name: &str| {
            let setting = auxiliary.own().get(name).map(Yaml::to_json);
            setting.is_none_or(|setting| setting.is_null() || says_yes(&setting))
        };
        if !is_on("enabled") {
            return Next::Nothing;
        }
        if let Some(title) = question::title(&self.message) {
            self.give(title, TitleSource::Question, false).await;
        }
        if !is_on("model_upgrade_enabled") {
            return Next::Nothing;
        }
        let address = auxiliary.own().get("base_url").map(Yaml::to_text);
        let address = address.unwrap_or_default();
        let address = strip(&address).trim_end_matches('/');
        if address.is_empty() || address == self.route.base_url {
            Next::AfterTheTurn
        } else {
            Next::Now
        }
    }

    /// Asks the model for a title, if it may. Returns the title of the model if the chat has it now.
    ///
    /// Hermes: `auto_title_session` and `generate_title`.
    pub(super) async fn by_model(&self, may_ask: bool) -> Option<String> {
        let saved = self.saved().await.ok()?;
        if has_better(saved.as_ref()) {
            return None;
        }
        let of_model = if may_ask { self.ask().await } else { None };
        let source = match &of_model {
            Some(title) if !answer::is_greeting(title) => TitleSource::Model,
            _ => TitleSource::Question,
        };
        // The first try gave no title if another chat has it. Now it can get a number.
        let title = of_model.or_else(|| question::title(&self.message))?;
        let given = self.give(title, source, true).await;
        given.filter(|_| source == TitleSource::Model)
    }

    async fn auxiliary(&self) -> Auxiliary<'_> {
        Auxiliary::new(Task::Title, &self.llm, &self.route, &self.home).await
    }

    async fn ask(&self) -> Option<String> {
        let message = question::for_model(&self.message);
        if !question::is_worth_asking(&message) {
            return None;
        }
        let auxiliary = self.auxiliary().await;
        let language = auxiliary.own().get("language").map(Yaml::to_text);
        let prompt = prompt(strip(language.as_deref().unwrap_or_default()));
        let question = Question {
            system: &prompt,
            user: &message,
            longest: LONGEST_ANSWER,
            temperature: None,
            can_think: false,
            format: Some(form_of_answer()),
        };
        let reply = auxiliary.ask(&question).await;
        if let Some(spent) = reply.spent {
            let chat = self.chat.clone();
            let write =
                move |store: &mut Store| store.add_task_usage(&chat, Task::Title.name(), &spent);
            if let Err(problem) = self.storage.write(write).await {
                tracing::debug!(target: LOG, "The tokens of the title are not in the file: {}", problem.log_message());
            }
        }
        match reply.answer {
            Ok(choice) => answer::title(&choice, &message),
            Err(problem) => {
                tracing::warn!(target: LOG, "Title generation failed: {problem}");
                None
            }
        }
    }

    async fn saved(&self) -> Result<Option<SavedTitle>, StorageError> {
        let chat = self.chat.clone();
        self.storage
            .read(move |reader| reader.saved_title(&chat))
            .await
    }

    /// Returns the title of the chat, if it is the new one.
    async fn give(&self, title: String, source: TitleSource, can_count: bool) -> Option<String> {
        let chat = self.chat.clone();
        let give =
            move |store: &mut Store| match store.set_auto_title(&chat, &title, source, can_count) {
                Err(TitleError::Store(problem)) => Err(problem),
                given => Ok(given),
            };
        match self.storage.write(give).await {
            Ok(Ok(given)) => given,
            Ok(Err(problem)) => {
                tracing::debug!(target: LOG, "Failed to set auto-generated title: {problem}");
                None
            }
            Err(problem) => {
                tracing::debug!(target: LOG, "Failed to set auto-generated title: {}", problem.log_message());
                None
            }
        }
    }
}

/// Whether a model or a person gave the title.
fn has_better(title: Option<&SavedTitle>) -> bool {
    let source = title.and_then(|title| title.source);
    source.is_some_and(|source| source > TitleSource::Question)
}

fn prompt(language: &str) -> String {
    let language = if language.is_empty() {
        "in the same language as the user's message".to_owned()
    } else {
        format!("in {language}")
    };
    let as_json = |title: &str| json!({"title": title}).to_string().replacen(':', ": ", 1);
    let examples = EXAMPLES.iter().chain([&GREETING]);
    let good = Vec::from_iter(examples.map(|title| format!("Good: {}", as_json(title)))).join("\n");
    let vague = as_json(VAGUE_EXAMPLE);
    format!("{PROMPT}- Write the title {language}.\n{good}\nToo vague: {vague}\n{TOO_LONG}")
}

fn form_of_answer() -> Value {
    json!({
        "type": "json_schema",
        "json_schema": {
            "name": "session_title",
            "strict": true,
            "schema": {
                "type": "object",
                "properties": {"title": {"type": "string"}},
                "required": ["title"],
                "additionalProperties": false,
            },
        },
    })
}

#[cfg(test)]
mod tests {
    use std::{fs, path::Path, sync::Mutex, thread, time::Duration};

    use ferrmes_storage::StoreOptions;
    use ferrmes_types::{NewSession, Source};
    use rusqlite::{Connection, types::ValueRef};
    use tokio::{net::TcpListener, runtime::Builder, time::timeout};

    use super::*;
    use crate::gateway::{
        auxiliary::{Choice, stand_in::serve},
        capture_logs,
        config::Config,
    };

    /// The answers of Hermes v1.0.8, from `test-kit/titles_oracle.py`.
    static SAVED: std::sync::LazyLock<Value> = std::sync::LazyLock::new(|| {
        serde_json::from_str(include_str!("../../tests/gateway/hermes/titles.json")).unwrap()
    });

    fn cases(part: &str) -> &'static [Value] {
        SAVED[part].as_array().unwrap()
    }

    /// The lines about titles and about the server for them, as the recording has them.
    const LINES: [&str; 2] = [
        "agent.title_generator: ",
        "agent.auxiliary_client: resolve_provider_client: ",
    ];

    fn lines(log: &str) -> Vec<String> {
        let lines = log.lines().filter_map(|line| {
            let start = LINES.iter().find_map(|start| line.find(start))?;
            let (before, line) = line.split_at(start);
            before.contains("WARN").then(|| format!("WARNING {line}"))
        });
        lines.collect()
    }

    fn expected_lines(log: &Value) -> Vec<&str> {
        // The other lines are about the servers that take the place of a broken one. This port has none yet.
        let lines = log
            .as_array()
            .unwrap()
            .iter()
            .map(|line| line.as_str().unwrap());
        let lines = lines.filter(|line| LINES.iter().any(|start| line.contains(start)));
        // Hermes adds the name of a Python type and what to look at.
        lines
            .map(|line| line.split(" (type=").next().unwrap())
            .collect()
    }

    /// Intent: the title that a chat gets at once is the one of Hermes v1.0.8.
    #[test]
    fn a_message_gives_the_title_of_hermes() {
        for case in cases("texts") {
            let text = case["text"].as_str().unwrap();
            let found = json!({
                "is_titleable": question::is_titleable(text),
                "title": question::title(text),
            });
            assert_eq!(found, case["expected"], "{text:?}");
        }
    }

    /// Intent: a chat goes on after a message of any length. An album of ten text files gives one of a megabyte.
    #[test]
    fn a_very_long_message_gives_a_title_too() {
        let text = "Look at these words. ".repeat(100_000);
        assert!(question::is_titleable(&text));
        let title = question::title(&text);
        assert_eq!(
            title.as_deref(),
            Some("Look at these words. Look at these words. Look…")
        );
        let files = "@file:notes.txt ".repeat(100_000);
        assert!(!question::is_titleable(&files));
        assert_eq!(question::title(&files), None);
    }

    /// Intent: the title from an answer of the model is the one of Hermes v1.0.8, also from an answer that has more
    /// than a title, or none.
    #[test]
    fn an_answer_gives_the_title_of_hermes() {
        for case in cases("answers") {
            let choice = Choice {
                message: case["message"].clone(),
                finish_reason: case["finish_reason"].as_str().unwrap_or("stop").to_owned(),
            };
            let message = question::for_model(case["text"].as_str().unwrap());
            if !question::is_worth_asking(&message) {
                // Hermes asks nothing about such a message.
                assert_eq!(case["expected"]["title"], Value::Null, "{case}");
                continue;
            }
            let (title, log) = capture_logs(|| answer::title(&choice, &message));
            let is_greeting = title.as_deref().is_some_and(answer::is_greeting);
            let expected = &case["expected"];
            assert_eq!(json!(title), expected["title"], "{case}");
            assert_eq!(json!(is_greeting), expected["is_greeting"], "{case}");
            assert_eq!(lines(&log), expected_lines(&expected["log"]), "{case}");
        }
    }

    fn row(home: &Path) -> Value {
        let file = Connection::open(home.join("state.db")).unwrap();
        let read = "SELECT title, title_source FROM sessions WHERE id = 'chat'";
        let row = |row: &rusqlite::Row<'_>| {
            Ok(json!([
                row.get::<_, Option<String>>(0)?,
                row.get::<_, Option<String>>(1)?
            ]))
        };
        file.query_row(read, [], row).unwrap()
    }

    fn usage(home: &Path) -> Value {
        const COLUMNS: usize = 11;
        let file = Connection::open(home.join("state.db")).unwrap();
        let read = "SELECT model, billing_provider, billing_base_url, billing_mode, task, api_call_count, input_tokens,
                    output_tokens, cache_read_tokens, cache_write_tokens, reasoning_tokens
                    FROM session_model_usage WHERE session_id = 'chat'";
        let mut read = file.prepare(read).unwrap();
        let rows = read.query_map([], |row| {
            let columns = (0..COLUMNS).map(|column| match row.get_ref(column).unwrap() {
                ValueRef::Text(text) => std::str::from_utf8(text).unwrap().into(),
                ValueRef::Integer(number) => number.into(),
                _ => Value::Null,
            });
            Ok(Value::Array(columns.collect()))
        });
        rows.unwrap().map(Result::unwrap).collect()
    }

    /// What the chat of a case has after its questions, as the recording says it.
    async fn play(case: &Value) -> Value {
        let folder = tempfile::tempdir().unwrap();
        let home = folder.path();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}/v1", listener.local_addr().unwrap());
        let host = address.trim_end_matches("/v1");
        let (_, port) = host.rsplit_once(':').unwrap();
        let mut config = json!({"model": {
            "default": "test-model", "provider": "custom", "base_url": address, "api_key": "test-key",
        }});
        for (name, value) in case["config"].as_object().into_iter().flatten() {
            config[name] = value.clone();
        }
        let config = config.to_string().replace("SERVER", &address);
        let config = config.replace("HOST", host).replace("PORT", port);
        fs::write(home.join("config.yaml"), config).unwrap();
        let env = case["env"].as_str().unwrap_or_default();
        fs::write(home.join(".env"), env.replace("PORT", port)).unwrap();
        let path = home.join("state.db");
        let storage = Storage::open(path, StoreOptions::default()).await.unwrap();
        let storage = Arc::new(storage);
        let others = case["others"].as_array().into_iter().flatten();
        let others = others
            .enumerate()
            .map(|(place, title)| (format!("other{place}"), title.as_str().unwrap().to_owned()));
        for (id, title) in others.chain([("chat".to_owned(), String::new())]) {
            let id = SessionId::new(id).unwrap();
            let chat = NewSession::new(id.clone(), Source::new("telegram").unwrap());
            let make = move |store: &mut Store| {
                store.create_session(&chat)?;
                if !title.is_empty() {
                    assert!(store.set_title(&id, &title).unwrap());
                }
                Ok(())
            };
            storage.write(make).await.unwrap();
        }
        let config = Config::read(home).await.unwrap();
        let provider = case["server"]["provider"].as_str();
        let route = config.route_to(None, provider, None).unwrap();
        let route = route.named(provider.unwrap_or("custom"));
        let llm = Arc::new(LlmClient::new().unwrap());
        let mut replies = case["replies"].as_array().cloned().unwrap_or_default();
        for reply in &mut replies {
            let status = reply["status"].as_u64().unwrap_or(200);
            reply["status"] = status.into();
        }
        let server = tokio::spawn(serve(listener, replies));
        let (mut asked, mut steps) = (Vec::new(), Vec::new());
        for question in case["questions"].as_array().unwrap() {
            let id = SessionId::new("chat").unwrap();
            if let Some(title) = question["title"].as_str().map(str::to_owned) {
                let id = id.clone();
                let name = move |store: &mut Store| Ok(store.set_title(&id, &title).unwrap());
                assert!(storage.write(name).await.unwrap());
            }
            let message = question["text"].as_str().or(question.as_str()).unwrap();
            asked.push(message);
            let titler = Titler {
                storage: Arc::clone(&storage),
                llm: Arc::clone(&llm),
                route: route.clone(),
                home: home.to_owned(),
                chat: id,
                message: message.to_owned(),
            };
            let next = titler.at_once(asked.iter().copied()).await;
            let at_once = row(home);
            let title = match next {
                Next::Nothing => None,
                Next::Now | Next::AfterTheTurn => titler.by_model(true).await,
            };
            let renames: Vec<_> = title.into_iter().collect();
            steps.push(json!({"at_once": at_once, "after": row(home), "renames": renames}));
        }
        let requests = timeout(Duration::from_secs(5), server).await;
        let requests = requests.expect("each reply has a request").unwrap();
        let (times, requests): (Vec<_>, Vec<_>) = requests.into_iter().unzip();
        let pauses: Vec<_> = times
            .windows(2)
            .map(|times| (times[1] - times[0]).as_secs_f64())
            .collect();
        let found = json!({
            "steps": steps, "requests": requests, "pauses": pauses, "usage": usage(home),
        });
        let found = found.to_string().replace(&address, "SERVER");
        let found = found
            .replace(host, "HOST")
            .replace(&format!(":{port}"), ":PORT");
        serde_json::from_str(&found).unwrap()
    }

    fn check(case: &Value) {
        let name = &case["name"];
        let runtime = Builder::new_current_thread().enable_all().build().unwrap();
        let (found, log) = capture_logs(|| runtime.block_on(play(case)));
        let expected = &case["expected"];
        for part in ["steps", "requests"] {
            assert_eq!(found[part], expected[part], "{name}");
        }
        // Without a price list, the last columns say nothing.
        let rows = expected["usage"].as_array().unwrap().iter();
        let rows: Vec<_> = rows.map(|row| &row.as_array().unwrap()[..11]).collect();
        assert_eq!(found["usage"], json!(rows), "{name}");
        assert_eq!(lines(&log), expected_lines(&expected["log"]), "{name}");
        // The requests of two questions have no pause between them.
        let mut pauses = found["pauses"].as_array().unwrap().iter();
        for pause in expected["pauses"].as_array().unwrap() {
            let pause = pause.as_f64().unwrap();
            let is_kept = pauses.any(|waited| waited.as_f64().unwrap() >= pause);
            assert!(is_kept, "{name}: {}", found["pauses"]);
        }
    }

    /// Intent: a chat gets the titles of Hermes v1.0.8, with the same requests to the model server, the same pauses
    /// between them, the same saved tokens and the same warnings.
    #[test]
    fn a_chat_gets_the_titles_of_hermes() {
        let failed = Mutex::new(Vec::new());
        thread::scope(|scope| {
            for case in cases("chats") {
                let failed = &failed;
                scope.spawn(move || {
                    let checked = std::panic::catch_unwind(|| check(case));
                    if checked.is_err() {
                        failed.lock().unwrap().push(&case["name"]);
                    }
                });
            }
        });
        let failed = failed.into_inner().unwrap();
        assert!(failed.is_empty(), "{failed:?}");
    }
}
