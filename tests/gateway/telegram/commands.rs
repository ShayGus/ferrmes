//! What a person reads after a command with a card, as Hermes v1.0.8 answered it. `test-kit/telegram_commands_oracle.py`
//! recorded the answers.
//!
//! The rules are those of `gateway/slash_commands.py` and `gateway/slash_commands_model.py`, and of the lists of models
//! in `hermes_cli/models.py`.

use std::sync::{Arc, Mutex};

use axum::{
    Router,
    body::{Body, Bytes},
    extract::State,
    http::{HeaderMap, Method, StatusCode, Uri, header::AUTHORIZATION},
    response::{IntoResponse, Response},
};
use futures_util::{StreamExt, stream};
use serde_json::{Value, json};
use tokio::net::TcpListener;

use super::{BotApi, OWNER, TOKEN, start_with_parts};
use crate::{
    brand_oracle,
    kit::{A_MOMENT, Gateway, Model, Reply, soon, title_answer, wants_title},
};

/// The model server of a case. The gateway reaches it through a proxy, so it can have the address and the port that
/// Hermes had.
#[derive(Clone)]
struct Server {
    proxy: String,
    /// What it says to each path. `null`: the connection breaks.
    answers: Arc<Value>,
    /// The path and the key of each question for models.
    asked: Arc<Mutex<Vec<Value>>>,
    /// Each request for an answer, and its key.
    turns: Arc<Mutex<Vec<(Value, Value)>>>,
}

impl Server {
    async fn start(answers: Value) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let server = Self {
            proxy: format!("http://{}", listener.local_addr().unwrap()),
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
        if method == Method::POST {
            let body = axum::body::to_bytes(body, usize::MAX).await.unwrap();
            let turn = serde_json::from_slice(&body).unwrap();
            if wants_title(&turn) {
                return title_answer(None).into_response();
            }
            server.turns.lock().unwrap().push((turn, key.into()));
            let chunk =
                json!({"choices": [{"delta": {"content": "Fine"}, "finish_reason": "stop"}]});
            return format!("data: {chunk}\n\ndata: [DONE]\n\n").into_response();
        }
        let asked = json!([uri.path(), key]);
        server.asked.lock().unwrap().push(asked);
        match server.answers.get(uri.path()) {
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

/// The names of the buttons below a message, without the ones that move in the card.
fn buttons(call: &Value) -> Vec<String> {
    let keyboard: Value = serde_json::from_str(call["reply_markup"].as_str().unwrap()).unwrap();
    let rows = keyboard["inline_keyboard"].as_array().unwrap().iter();
    let names = rows.flat_map(|row| row.as_array().unwrap());
    let names = names.map(|button| button["text"].as_str().unwrap().to_owned());
    names.filter(|name| !name.starts_with(['✗', '◀'])).collect()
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
        let config = format!(
            "{}platforms:\n  telegram:\n    extra:\n      base_url: {}\n",
            text("config"),
            api.base_url
        );
        std::fs::write(home.join("config.yaml"), config).unwrap();
        let variables = format!(
            "TELEGRAM_BOT_TOKEN={TOKEN}\nTELEGRAM_ALLOWED_USERS={OWNER}\n{}",
            text("env")
        );
        std::fs::write(home.join(".env"), variables).unwrap();
        *api.log.lock().unwrap() = home.join("logs/gateway.log");
        let mut command = super::command(&home);
        command
            .env("HTTP_PROXY", &server.proxy)
            .env("NO_PROXY", "127.0.0.1");
        for (name, value) in case["process"].as_object().into_iter().flatten() {
            command.env(name, value.as_str().unwrap());
        }
        let gateway = Gateway::of(folder, home, command.spawn().unwrap());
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
        if found != wanted {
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

    /// Presses a button, and gives the message after it.
    async fn tap(&self, card: &Value, name: &str) -> Value {
        let known = self.api.calls("editMessageText").len();
        self.api.press(OWNER, card, name);
        let mut edited = self.call_after("editMessageText", known).await;
        // The card stays the same message.
        edited["sent"] = card["sent"].clone();
        edited
    }

    /// Compares the card with the one of Hermes. Returns it, with its models open.
    async fn card(&mut self, what: &str, card: Value, wanted: &Value) -> Value {
        let names = buttons(&card);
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
        let row = &wanted["rows"][0];
        assert_eq!(wanted["rows"].as_array().unwrap().len(), 1);
        let provider = format!("✓ {} ({})", row[1].as_str().unwrap(), row[4]);
        self.compare(what, &names.into(), &json!([provider]));
        let model = wanted["model"].as_str().unwrap();
        let model = if model.is_empty() { "unknown" } else { model };
        let text = format!(
            "⚙ Model Configuration\n\nCurrent model: {model}\nProvider: {}\n\nSelect a provider:",
            row[1].as_str().unwrap()
        );
        self.compare(
            what,
            &plain(card["text"].as_str().unwrap()).into(),
            &plain(&text).into(),
        );
        let models = self.tap(&card, row[1].as_str().unwrap()).await;
        let names = row[3].as_array().unwrap();
        let shown = names.iter().enumerate().map(|(index, name)| {
            // The channel numbers the models with the same name.
            let is_only = names.iter().filter(|other| *other == name).count() == 1;
            let name = name.as_str().unwrap();
            if is_only {
                name.to_owned()
            } else {
                format!("{name} #{}", index + 1)
            }
        });
        self.compare(what, &buttons(&models).into(), &shown.collect());
        models
    }

    async fn run(mut self) -> Vec<String> {
        let steps = self.case["steps"].as_array().unwrap().iter();
        let mut card = Value::Null;
        let mut last = &Value::Null;
        for (step, wanted) in steps.zip(self.case["expected"]["steps"].as_array().unwrap()) {
            let what = step.to_string();
            self.server.asked.lock().unwrap().clear();
            let answer = if let Some(value) = step["tap"].as_str() {
                if !card["reply_markup"].as_str().unwrap().contains(value) {
                    // The step before it has the difference.
                    return self.differences;
                }
                self.tap(&card, value).await
            } else {
                let known = self.api.calls("sendMessage").len();
                self.api.write(OWNER, step.as_str().unwrap());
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
            let none = json!([]);
            let wanted_questions = wanted.get("asked").unwrap_or(&none);
            self.compare(&format!("{what}, questions"), &asked, wanted_questions);
            if wanted.get("note").is_some() {
                last = wanted;
            }
        }
        let expected = &self.case["expected"];
        let config = settings(&self.gateway);
        let before = self.case["config"].as_str().unwrap();
        let before = ferrmes_yaml::safe_load(before).unwrap().to_json();
        let config_wanted = Some(&expected["config"]).filter(|config| !config.is_null());
        self.compare("config.yaml", &config, config_wanted.unwrap_or(&before));
        let lists = self.gateway.home().join("provider_models_cache.json");
        let lists = std::fs::read_to_string(lists).unwrap_or_else(|_| "{}".to_owned());
        let mut lists: Value = serde_json::from_str(&lists).unwrap();
        for row in lists.as_object_mut().unwrap().values_mut() {
            row.as_object_mut().unwrap().remove("at");
        }
        self.compare("lists", &lists, &expected["lists"]);
        if last["note"].is_string() {
            self.next_turn(last).await;
        }
        self.differences
    }

    /// The next turn goes to the new model with the key of Hermes, and tells the model about the change.
    async fn next_turn(&mut self, step: &Value) {
        self.api.write(OWNER, "Hi");
        self.api.says("Fine").await;
        let (turn, key) = self.server.turns.lock().unwrap().remove(0);
        // With `provider: auto`, Hermes looks for OpenRouter, which ferrmes does not have yet, and ends the turn with an
        // error text.
        if let Some([model, wanted]) = step["turn"].as_array().map(Vec::as_slice) {
            let wanted = format!("Bearer {}", wanted.as_str().unwrap());
            self.compare("the model of the turn", &turn["model"], model);
            self.compare("the key of the turn", &key, &wanted.into());
        }
        let messages = turn["messages"].as_array().unwrap();
        let text = &messages.last().unwrap()["content"];
        let note = step["note"].as_str().unwrap();
        self.compare("the turn", text, &format!("{note}\n\nHi").into());
    }
}

/// Each talk has the same answers, cards, questions to the server, settings and saved lists as in Hermes.
#[tokio::test(flavor = "multi_thread")]
async fn a_command_with_a_card_does_what_hermes_does() {
    let cases = include_str!("../hermes/telegram_commands.json");
    let cases = brand_oracle::apply_json(serde_json::from_str(cases).unwrap());
    let cases = cases["talks"].as_array().unwrap();
    assert_eq!(cases.len(), 79);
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
    for (answer, result) in [
        (
            "/cancel",
            "Model switch cancelled. Current model unchanged (small).",
        ),
        ("/approve", "Model switched to `big`"),
    ] {
        api.write(OWNER, "/model big");
        api.says("This session holds ~100 tokens of context.").await;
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
