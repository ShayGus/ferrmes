//! What a person reads after a command with a card, as Hermes v1.0.8 answered it. `test-kit/telegram_commands_oracle.py`
//! recorded the answers.
//!
//! The rules are those of `gateway/slash_commands.py` and `gateway/slash_commands_model.py`, and of the lists of models
//! in `hermes_cli/models.py`.

use std::{
    os::unix::fs::PermissionsExt,
    path::Path,
    process::Command,
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::{
    Router,
    body::{Body, Bytes},
    extract::State,
    http::{
        HeaderMap, Method, StatusCode, Uri,
        header::{AUTHORIZATION, HOST},
    },
    response::{IntoResponse, Response},
};
use futures_util::{StreamExt, stream};
use serde_json::{Value, json};
use tokio::{net::TcpListener, time::timeout};

use super::{BotApi, OWNER, TOKEN, start_with_parts};
use crate::{
    brand_oracle,
    kit::{A_MOMENT, Gateway, Model, Reply, soon, title_answer, wants_title},
};

/// A turn that takes longer has no answer, and the other steps still say what differs.
const LONGEST_TURN: Duration = Duration::from_secs(20);

/// The address of a server on this computer in the cases. A gateway never uses a proxy for it.
const LOCAL: &str = "localhost:8080";
/// A name that is too long for a button, and what `model_button_labels` of Hermes makes of it.
const LONG_NAME: [&str; 2] = [
    "ri.language-model-service..language-model.big",
    "ri.language-mo…l-service..language-model.big",
];

/// The model server of a case. The gateway reaches it through a proxy, so it can have the address and the port that
/// Hermes had.
#[derive(Clone)]
struct Server {
    proxy: String,
    /// What the gateway uses for `LOCAL`.
    local: String,
    /// What it says to each path, with the address before the path if the servers of a case differ. `null`: the
    /// connection breaks.
    answers: Arc<Value>,
    /// The address and the key of each question for models.
    asked: Arc<Mutex<Vec<Value>>>,
    /// Each request for an answer, with its address and its key.
    turns: Arc<Mutex<Vec<(Value, String, Value)>>>,
}

impl Server {
    async fn start(answers: Value) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = Self {
            proxy: format!("http://{address}"),
            local: format!("localhost:{}", address.port()),
            answers: Arc::new(answers),
            asked: Arc::default(),
            turns: Arc::default(),
        };
        let router = Router::new()
            .fallback(Self::answer)
            .with_state(server.clone());
        tokio::spawn(async move { axum::serve(listener, router).await });
        server
    }

    async fn answer(
        State(server): State<Self>,
        method: Method,
        uri: Uri,
        headers: HeaderMap,
        body: Body,
    ) -> Response {
        let key = headers.get(AUTHORIZATION).map(|key| key.to_str().unwrap());
        let host = headers[HOST].to_str().unwrap();
        let address = format!("{host}{}", uri.path());
        if method == Method::POST {
            let body = axum::body::to_bytes(body, usize::MAX).await.unwrap();
            let turn = serde_json::from_slice(&body).unwrap();
            if wants_title(&turn) {
                return title_answer(None).into_response();
            }
            let turn = (turn, address, key.into());
            server.turns.lock().unwrap().push(turn);
            let chunk =
                json!({"choices": [{"delta": {"content": "Fine"}, "finish_reason": "stop"}]});
            return format!("data: {chunk}\n\ndata: [DONE]\n\n").into_response();
        }
        let mut asked = vec![json!(address), json!(key)];
        let others = headers
            .iter()
            .filter(|(name, _)| name.as_str().starts_with("x-"));
        let others: serde_json::Map<_, _> = others
            .map(|(name, value)| (name.to_string(), value.to_str().unwrap().into()))
            .collect();
        if !others.is_empty() {
            asked.push(others.into());
        }
        server.asked.lock().unwrap().push(asked.into());
        let address = address.replace(&server.local, LOCAL);
        let answer = server.answers.get(&address);
        match answer.or_else(|| server.answers.get(uri.path())) {
            None => StatusCode::NOT_FOUND.into_response(),
            Some(Value::Null) => {
                let end = std::io::Error::other("the connection breaks");
                Body::from_stream(stream::iter([Err::<Bytes, _>(end)])).into_response()
            }
            Some(Value::Number(status)) => {
                let status = u16::try_from(status.as_u64().unwrap()).unwrap();
                StatusCode::from_u16(status).unwrap().into_response()
            }
            Some(answer) => axum::Json(answer).into_response(),
        }
    }
}

/// The marks of the formatting are the work of the channel, which has tests of its own.
fn plain(text: &str) -> String {
    text.replace(['\\', '*', '_', '`'], "")
}

fn settings(gateway: &Gateway) -> Value {
    let text = std::fs::read_to_string(gateway.home().join("config.yaml")).unwrap();
    let mut settings = ferrmes_yaml::safe_load(&text).unwrap().to_json();
    settings.as_object_mut().unwrap().remove("platforms");
    settings
}

/// The names and the data of the buttons below a message, without the ones that move in the card.
fn buttons(call: &Value) -> (Vec<String>, Vec<String>) {
    let keyboard: Value = serde_json::from_str(call["reply_markup"].as_str().unwrap()).unwrap();
    let rows = keyboard["inline_keyboard"].as_array().unwrap().iter();
    let buttons = rows.flat_map(|row| row.as_array().unwrap());
    let text = |button: &Value, name: &str| button[name].as_str().unwrap().to_owned();
    let buttons = buttons.map(|button| (text(button, "text"), text(button, "callback_data")));
    buttons
        .filter(|(name, _)| !name.starts_with(['✗', '◀']))
        .unzip()
}

/// What is on the buttons for the models of a server.
fn model_buttons(models: &Value) -> Value {
    let models = models.as_array().unwrap();
    let names = models.iter().enumerate().map(|(index, name)| {
        // The channel numbers the models with the same name.
        let is_only = models.iter().filter(|other| *other == name).count() == 1;
        let name = name.as_str().unwrap();
        let name = if name == LONG_NAME[0] {
            LONG_NAME[1]
        } else {
            name
        };
        if is_only {
            name.to_owned()
        } else {
            format!("{name} #{}", index + 1)
        }
    });
    names.collect()
}

/// The part of `config.yaml` that the gateway needs for this channel.
fn telegram(api: &BotApi) -> String {
    format!(
        "platforms:\n  telegram:\n    extra:\n      base_url: {}\n",
        api.base_url
    )
}

/// Writes `config.yaml` with these settings.
fn configure(home: &Path, settings: &str, api: &BotApi, server: &Server) {
    let settings = settings.replace(LOCAL, &server.local);
    let text = settings + &telegram(api);
    std::fs::write(home.join("config.yaml"), text).unwrap();
}

/// The program that starts the gateway of a case.
fn command_of(case: &Value, home: &Path, server: &Server) -> Command {
    let mut command = super::command(home);
    command
        .env("HTTP_PROXY", &server.proxy)
        .env("NO_PROXY", "127.0.0.1");
    for (name, value) in case["process"].as_object().into_iter().flatten() {
        command.env(name, value.as_str().unwrap());
    }
    command
}

struct Talk<'c> {
    case: &'c Value,
    api: BotApi,
    gateway: Gateway,
    server: Server,
    differences: Vec<String>,
}

impl<'c> Talk<'c> {
    async fn start(case: &'c Value) -> Self {
        let text = |name: &str| case[name].as_str().unwrap_or_default();
        let api = BotApi::start().await;
        api.script.lock().unwrap().refuses_cards = case["has_cards"] == false;
        let server = case.get("server").cloned().unwrap_or_else(|| json!({}));
        let server = Server::start(server).await;
        let folder = tempfile::tempdir().unwrap();
        let home = folder.path().join("home");
        std::fs::create_dir_all(&home).unwrap();
        configure(&home, text("config"), &api, &server);
        let variables = format!(
            "TELEGRAM_BOT_TOKEN={TOKEN}\nTELEGRAM_ALLOWED_USERS={OWNER}\n{}",
            text("env")
        );
        std::fs::write(home.join(".env"), variables).unwrap();
        *api.log.lock().unwrap() = home.join("logs/gateway.log");
        let process = command_of(case, &home, &server).spawn().unwrap();
        let gateway = Gateway::of(folder, home, process);
        gateway.wait_for_the_log("✓ telegram connected").await;
        Self {
            case,
            api,
            gateway,
            server,
            differences: Vec::new(),
        }
    }

    fn compare(&mut self, what: &str, found: &Value, wanted: &Value) {
        let found = found.to_string().replace(&self.server.local, LOCAL);
        let found: Value = serde_json::from_str(&found).unwrap();
        if found != *wanted {
            self.differences.push(format!(
                "{}, {what}:\n  found  {found}\n  wanted {wanted}",
                self.case["name"]
            ));
        }
    }

    /// The first call of this method after `known` others.
    async fn call_after(&self, method: &str, known: usize) -> Value {
        soon(async {
            loop {
                if let Some(call) = self.api.calls(method).into_iter().nth(known) {
                    return call;
                }
                tokio::time::sleep(A_MOMENT).await;
            }
        })
        .await
    }

    /// Presses the button with this data, and gives the message after it.
    async fn tap(&self, card: &Value, data: &str) -> Value {
        let known = self.api.calls("editMessageText").len();
        let chat = json!({"id": OWNER, "type": "private", "first_name": "Ada"});
        self.api.press_button(&chat, OWNER, card, data);
        let mut edited = self.call_after("editMessageText", known).await;
        // The card stays the same message.
        edited["sent"] = card["sent"].clone();
        edited
    }

    /// Compares the card with the one of Hermes, and returns it. A card with servers also shows the models of each one.
    async fn card(&mut self, what: &str, mut card: Value, wanted: &Value) -> Value {
        let (names, _) = buttons(&card);
        if let Some(choices) = wanted["choices"].as_array() {
            let title = plain(wanted["title"].as_str().unwrap());
            let text = plain(card["text"].as_str().unwrap());
            self.compare(what, &text.into(), &title.into());
            let choices = choices.iter().map(|choice| {
                let mark = if choice[2] == true { "✓ " } else { "" };
                format!("{mark}{}", choice[1].as_str().unwrap())
            });
            self.compare(what, &names.into(), &choices.collect());
            return card;
        }
        let rows = wanted["rows"].as_array().unwrap();
        let providers = rows.iter().map(|row| {
            let mark = if row[2] == true { "✓ " } else { "" };
            format!("{mark}{} ({})", row[1].as_str().unwrap(), row[4])
        });
        self.compare(what, &names.into(), &providers.collect());
        let model = wanted["model"].as_str().unwrap();
        let model = if model.is_empty() { "unknown" } else { model };
        let label = wanted["label"].as_str().or(rows[0][1].as_str()).unwrap();
        let text = format!(
            "⚙ Model Configuration\n\nCurrent model: {model}\nProvider: {label}\n\nSelect a provider:"
        );
        self.compare(
            what,
            &plain(card["text"].as_str().unwrap()).into(),
            &plain(&text).into(),
        );
        for row in rows {
            let slug = row[0].as_str().unwrap();
            let Some(models) = self.open(&card, slug).await else {
                self.differences
                    .push(format!("{}, {what}: no row {slug}", self.case["name"]));
                continue;
            };
            let what = format!("{what}, {slug}");
            self.compare(&what, &buttons(&models).0.into(), &model_buttons(&row[3]));
            card = self.tap(&models, "mb").await;
        }
        card
    }

    /// Opens the models of a server.
    async fn open(&self, card: &Value, slug: &str) -> Option<Value> {
        let data = format!("mp:{slug}");
        let has_row = buttons(card).1.contains(&data);
        if has_row {
            Some(self.tap(card, &data).await)
        } else {
            None
        }
    }

    /// Takes a choice of the card. `None`: the card does not have it.
    async fn take(&self, card: &Value, step: &Value) -> Option<Value> {
        let value = step["tap"].as_str().unwrap();
        let slug = step["provider"].as_str().unwrap_or("custom");
        let has_servers = buttons(card).1.iter().any(|data| data.starts_with("mp:"));
        let card = if has_servers {
            &self.open(card, slug).await?
        } else {
            card
        };
        let (names, data) = buttons(card);
        // A choice can have an explanation behind its word.
        let is_meant = |name: &String| name.split(" — ").next() == Some(value);
        let index = names.iter().position(is_meant)?;
        Some(self.tap(card, &data[index]).await)
    }

    async fn run(mut self) -> Vec<String> {
        let steps = self.case["steps"].as_array().unwrap().iter();
        let mut card = Value::Null;
        let mut before = self.case["config"].as_str().unwrap();
        for (step, wanted) in steps.zip(self.case["expected"]["steps"].as_array().unwrap()) {
            if let Some(settings) = step["config"].as_str() {
                before = settings;
                configure(self.gateway.home(), settings, &self.api, &self.server);
                continue;
            }
            if step["restart"] == true {
                let program = command_of(self.case, self.gateway.home(), &self.server);
                self.gateway.start_again_as(program).await;
                continue;
            }
            let what = step.to_string();
            self.server.asked.lock().unwrap().clear();
            let answer = if step["tap"].is_string() {
                let Some(answer) = self.take(&card, step).await else {
                    self.differences
                        .push(format!("{}, {what}: no such button", self.case["name"]));
                    return self.differences;
                };
                answer
            } else {
                let words = step.as_str().unwrap();
                if !words.starts_with('/') {
                    self.turn(words, wanted).await;
                    continue;
                }
                let known = self.api.calls("sendMessage").len();
                self.api.write(OWNER, words);
                self.call_after("sendMessage", known).await
            };
            let has_card = wanted["text"].is_null();
            if has_card {
                card = self.card(&what, answer, &wanted["card"]).await;
            } else {
                let text = plain(answer["text"].as_str().unwrap());
                let wanted = plain(wanted["text"].as_str().unwrap());
                self.compare(&what, &text.into(), &wanted.into());
            }
            let asked = Value::from(self.server.asked.lock().unwrap().clone());
            let wanted = wanted["asked"].as_array().into_iter().flatten();
            // With `provider: auto`, Hermes also asks OpenRouter, which ferrmes does not have yet.
            let is_known = |question: &&Value| {
                let address = question[0].as_str().unwrap();
                !address.starts_with("openrouter.ai") || before.contains("openrouter.ai")
            };
            let wanted = wanted.filter(is_known).cloned().collect();
            self.compare(&format!("{what}, questions"), &asked, &wanted);
        }
        let expected = &self.case["expected"];
        let config = settings(&self.gateway);
        let before = ferrmes_yaml::safe_load(before).unwrap().to_json();
        let config_wanted = Some(&expected["config"]).filter(|config| !config.is_null());
        self.compare("config.yaml", &config, config_wanted.unwrap_or(&before));
        if expected["file"].is_array() {
            let file = self.gateway.home().join("config.yaml");
            let mode = std::fs::metadata(&file).unwrap().permissions().mode() & 0o777;
            let text = std::fs::read_to_string(&file).unwrap();
            let text = text.replace(&telegram(&self.api), "");
            let file = json!([text, format!("{mode:o}")]);
            self.compare("the text of config.yaml", &file, &expected["file"]);
        }
        let lists = self.gateway.home().join("provider_models_cache.json");
        let lists = std::fs::read_to_string(lists).unwrap_or_else(|_| "{}".to_owned());
        let mut lists: Value = serde_json::from_str(&lists).unwrap();
        for row in lists.as_object_mut().unwrap().values_mut() {
            row.as_object_mut().unwrap().remove("at");
        }
        self.compare("lists", &lists, &expected["lists"]);
        self.differences
    }

    /// A message goes to the model, the server and the key of Hermes, and tells the model about the change.
    async fn turn(&mut self, words: &str, wanted: &Value) {
        let answers = |api: &BotApi| {
            let calls = api.calls("sendMessage").into_iter();
            calls.filter(|call| call["text"] == "Fine").count()
        };
        let known = answers(&self.api);
        self.api.write(OWNER, words);
        let answered = timeout(LONGEST_TURN, async {
            while answers(&self.api) == known {
                tokio::time::sleep(A_MOMENT).await;
            }
        });
        if answered.await.is_err() {
            let calls = self.api.calls("sendMessage");
            let last = calls.last().map_or(&Value::Null, |call| &call["text"]);
            self.compare("the last message of the turn", last, &"Fine".into());
            self.server.turns.lock().unwrap().clear();
            return;
        }
        let (turn, address, key) = self.server.turns.lock().unwrap().remove(0);
        // With `provider: auto`, Hermes looks for OpenRouter, which ferrmes does not have yet, and ends the turn with an
        // error text.
        if let Some([model, wanted, server]) = wanted["turn"].as_array().map(Vec::as_slice) {
            let wanted = format!("Bearer {}", wanted.as_str().unwrap());
            self.compare("the model of the turn", &turn["model"], model);
            self.compare("the key of the turn", &key, &wanted.into());
            let server = server.as_str().unwrap().trim_end_matches('/');
            let server = format!("{server}/chat/completions");
            let address = format!("http://{address}");
            self.compare("the server of the turn", &address.into(), &server.into());
        }
        let messages = turn["messages"].as_array().unwrap();
        let text = &messages.last().unwrap()["content"];
        let wanted = match wanted["note"].as_str() {
            Some(note) => format!("{note}\n\n{words}"),
            None => words.to_owned(),
        };
        self.compare("the turn", text, &wanted.into());
    }
}

/// Each talk has the same answers, cards, questions to the server, settings and saved lists as in Hermes.
#[tokio::test(flavor = "multi_thread")]
async fn a_command_with_a_card_does_what_hermes_does() {
    let cases = include_str!("../hermes/telegram_commands.json");
    let cases = brand_oracle::apply_json(serde_json::from_str(cases).unwrap());
    let cases = cases["talks"].as_array().unwrap();
    assert_eq!(cases.len(), 182);
    let differences: Vec<_> = stream::iter(cases)
        .map(|case| async { Talk::start(case).await.run().await })
        .buffer_unordered(8)
        .collect()
        .await;
    let differences = differences.concat();
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

/// `_guard_model_selection` in `gateway/slash_commands_model.py`: a model with a warning waits for a yes, as a word or as
/// a tap. A chat without a request since its last model has no size yet, so its next model needs no yes.
#[tokio::test]
async fn a_model_with_a_warning_waits_for_a_yes() {
    let model = Model::start([Reply::Text(&["One"]), Reply::Text(&["Two"])]).await;
    model.has_models(&["small", "big", "big-contributor"]);
    let api = BotApi::start().await;
    let variables = format!("TELEGRAM_BOT_TOKEN={TOKEN}\nTELEGRAM_ALLOWED_USERS={OWNER}\n");
    let limit = "  switch_context_confirm_tokens: 100\n";
    let _gateway = start_with_parts(&model, &api, &variables, limit, "", &[], &[]).await;
    api.write(OWNER, "First");
    api.says("One").await;
    for (time, answer, result) in [
        (
            1,
            "/cancel",
            "Model switch cancelled. Current model unchanged (small).",
        ),
        (2, "/approve", "Model switched to `big`"),
    ] {
        api.write(OWNER, "/model big");
        let question = "This session holds ~100 tokens of context.";
        api.says_times(time, question).await;
        api.write(OWNER, answer);
        api.says(result).await;
    }
    api.write(OWNER, "/model small");
    api.says("Model switched to `small`").await;
    api.write(OWNER, "/model big-contributor");
    let question = api.says("TRAINS ON YOUR DATA").await;
    api.press(OWNER, &question, "Always Approve");
    api.says("Model switched to `big-contributor`").await;
    api.write(OWNER, "Second");
    api.says("Two").await;
    let models: Vec<_> = model
        .requests()
        .iter()
        .map(|turn| turn["model"].clone())
        .collect();
    assert_eq!(models, ["small", "big-contributor"]);
}

/// `_cached_agent_for` in `gateway/run_agent_cache.py`: Hermes knows the size only while it keeps the chat open. Another
/// level closes the chat, and so does `agent.agent_cache.idle_ttl_secs` without work.
#[tokio::test]
async fn a_closed_chat_needs_no_yes_for_its_next_model() {
    let short = "agent:\n  agent_cache:\n    idle_ttl_secs: 0.001\n";
    for (settings, before) in [(short, None), ("", Some("/reasoning high"))] {
        let model = Model::start([Reply::Text(&["One"])]).await;
        model.has_models(&["small", "big"]);
        let api = BotApi::start().await;
        let variables = format!("TELEGRAM_BOT_TOKEN={TOKEN}\nTELEGRAM_ALLOWED_USERS={OWNER}\n");
        let limit = "  switch_context_confirm_tokens: 100\n";
        let _gateway = start_with_parts(&model, &api, &variables, limit, settings, &[], &[]).await;
        api.write(OWNER, "First");
        api.says("One").await;
        if let Some(command) = before {
            api.write(OWNER, command);
            api.says("Reasoning effort set to").await;
        }
        api.write(OWNER, "/model big");
        api.says("Model switched to `big`").await;
    }
}
