//! Asks a model something beside the turns of a chat: whether a command is safe, or for a title.
//!
//! The body of the request, the order of the tries and what the program remembers about a server are from Hermes:
//! `call_llm` in `agent/auxiliary_client.py`, `agent/auxiliary_reasoning_floor.py` and
//! `agent/auxiliary_structured_output.py` (MIT, see test-kit/HERMES-LICENSE).

use std::{
    collections::HashSet,
    path::Path,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use ferrmes_prompt::python_repr;
use ferrmes_settings::Environment;
use ferrmes_storage::TurnUsage;
use ferrmes_tools::is_truthy_value;
use ferrmes_types::python_text;
use ferrmes_yaml::Yaml;
use serde::Deserialize as _;
use serde_json::{Map, Value, json};
use tokio::{task::spawn_blocking, time::sleep};

use super::{
    agent::rounds::number,
    config::{Config, OwnServer, Route, is_program},
    dialect::{self, Dialect, FIELDS_OF_THOUGHTS, LOWEST_LEVEL, Thinking},
    llm::{Aside, LlmClient},
    plugins::live_settings,
    servers::is_vendor,
    text::strip,
    usage::TokenUsage,
    wire::Usage,
};

/// The usual limit for one answer, in seconds.
const USUAL_LIMIT: f64 = 30.0;
const LONGEST_LIMIT: f64 = 86_400.0;
/// How often a request goes out again after a problem of the server.
const USUAL_RETRIES: u32 = 2;
const MOST_RETRIES: u32 = 6;
const LONGEST_PAUSE: Duration = Duration::from_secs(8);
/// The text of an answer that a router sends when it could not reach the model.
const NO_ANSWER_OF_ROUTER: &str = "Connect timeout, please try again later.";

/// What asks. Its name is the one of its part of the settings under `auxiliary`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Task {
    Approval,
    Title,
}

impl Task {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Approval => "approval",
            Self::Title => "title_generation",
        }
    }
}

pub(super) struct Question<'a> {
    pub(super) system: &'a str,
    pub(super) user: &'a str,
    /// The longest answer, for the servers that need such a limit.
    pub(super) longest: u32,
    pub(super) temperature: Option<u8>,
    /// The settings can make the model think before this answer.
    pub(super) can_think: bool,
    /// The form of the answer.
    pub(super) format: Option<Value>,
}

/// What came back for a question.
pub(super) struct Reply {
    pub(super) answer: Result<Choice, Problem>,
    /// What the answer used, if the server says so.
    pub(super) spent: Option<TurnUsage>,
}

/// Why a question got no answer, in the words of Hermes.
#[derive(Debug, thiserror::Error)]
#[error("{text}")]
pub(super) struct Problem {
    /// The kind of the error in Python.
    pub(super) kind: &'static str,
    text: String,
}

impl Problem {
    fn new(kind: &'static str, text: String) -> Self {
        Self { kind, text }
    }

    fn of_run_time(text: String) -> Self {
        Self::new("RuntimeError", text)
    }
}

#[derive(Debug)]
pub(super) struct Choice {
    pub(super) message: Value,
    pub(super) finish_reason: String,
}

/// What the servers refused since the program started. The next request does not have it.
#[derive(Default)]
pub(super) struct Memory(Mutex<HashSet<Refused>>);

#[derive(PartialEq, Eq, Hash)]
struct Refused {
    host: String,
    model: String,
    what: What,
}

#[derive(PartialEq, Eq, Hash)]
enum What {
    Temperature,
    /// The model always thinks.
    NoThoughts,
    /// The answer can not have the form of this kind.
    Format(String),
}

impl Memory {
    fn has(&self, route: &Route, what: What) -> bool {
        let all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        all.contains(&Refused::by(route, what))
    }

    fn add(&self, route: &Route, what: What) {
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        all.insert(Refused::by(route, what));
    }
}

impl Refused {
    fn by(route: &Route, what: What) -> Self {
        let model = match &what {
            // Hermes: `_bare_model`. The same model can come with and without the name of its maker.
            What::Temperature => {
                let name = route.model.trim().to_lowercase();
                name.rsplit('/').next().unwrap_or_default().to_owned()
            }
            What::NoThoughts | What::Format(_) => route.model.clone(),
        };
        Self {
            host: host(route),
            model,
            what,
        }
    }
}

fn with_model(mut route: Route, model: Option<String>) -> Route {
    if let Some(model) = model {
        route.model = model;
    }
    route
}

/// Hermes: `missing_provider_credentials_message`.
fn no_server(provider: &str) -> String {
    let provider = provider.to_lowercase();
    if is_vendor(&provider) {
        return format!("the port has no provider {provider} for this question");
    }
    let variable = provider.to_uppercase().replace('-', "_");
    format!(
        "Provider '{provider}' is set in config.yaml but no API key was found. Set the {variable}_API_KEY environment \
         variable, or switch to a different provider with `hermes model`."
    )
}

/// The name of the server with its port, as the address has it.
fn host(route: &Route) -> String {
    let address = route.base_url.split_once("://");
    let address = address.map_or(route.base_url.as_str(), |(_, rest)| rest);
    let host = address.split(['/', '?', '#']).next().unwrap_or_default();
    host.to_lowercase()
}

/// The settings of a task for its questions to a model.
pub(super) struct Auxiliary<'a> {
    task: Task,
    llm: &'a LlmClient,
    /// The model server of the chat.
    chat: &'a Route,
    /// All settings of the profile.
    file: Yaml,
    variables: Arc<Environment>,
}

impl<'a> Auxiliary<'a> {
    pub(super) async fn new(task: Task, llm: &'a LlmClient, chat: &'a Route, home: &Path) -> Self {
        let home = home.to_owned();
        let read = move || {
            let settings = live_settings();
            (settings.all(&home), settings.variables(&home))
        };
        let read = spawn_blocking(read).await;
        let (file, variables) = read.unwrap_or_else(|_| (Yaml::Null, Arc::default()));
        Self {
            task,
            llm,
            chat,
            file,
            variables,
        }
    }

    pub(super) fn own(&self) -> &Yaml {
        self.setting(self.task.name()).unwrap_or(&Yaml::Null)
    }

    fn setting(&self, name: &str) -> Option<&Yaml> {
        self.file.get("auxiliary")?.get(name)
    }

    /// Hermes: `_call_llm_impl` and `_ladder_parameter_rungs`.
    pub(super) async fn ask(&self, question: &Question<'_>) -> Reply {
        let failed = |problem: Problem| Reply {
            answer: Err(problem),
            spent: None,
        };
        let route = match self.route() {
            Ok(route) => route,
            Err(problem) => return failed(Problem::of_run_time(problem)),
        };
        let mut body = self.body(question, &route);
        let limit = self.own().get("timeout").and_then(seconds);
        let limit = limit.unwrap_or(USUAL_LIMIT).clamp(0.0, LONGEST_LIMIT);
        let limit = Duration::from_secs_f64(limit);
        let mut problem = match self.with_retries(&route, &body, limit).await {
            Ok(answer) => return self.read(answer, Some(&route)),
            Err(problem) => problem,
        };
        let mut left = Repair::ALL.to_vec();
        while let Failure::OfServer(Aside::Refused { status, text }) = &problem {
            let next = left.iter().enumerate().find_map(|(place, repair)| {
                let fits = repair.fits(status.as_u16(), text);
                let next = fits.then(|| repair.change(&body)).flatten()?;
                Some((place, next))
            });
            let Some((place, changed)) = next else { break };
            let repair = left.remove(place);
            tracing::info!(
                target: "agent.auxiliary_client",
                "Auxiliary {}: {}: {}",
                self.task.name(),
                repair.words(),
                problem.log_message(),
            );
            let learned = repair.learns(&body, text);
            body = changed;
            problem = match self.send(&route, &body, limit).await {
                Ok(answer) => {
                    if let Some(what) = learned {
                        self.llm.memory().add(&route, what);
                    }
                    return self.read(answer, None);
                }
                Err(problem) => problem,
            };
        }
        failed(problem.into())
    }

    async fn send(
        &self,
        route: &Route,
        body: &Map<String, Value>,
        limit: Duration,
    ) -> Result<Value, Failure> {
        let bytes = to_bytes(body).map_err(Failure::NotSent)?;
        let answer = self.llm.ask_aside(route, bytes, limit).await;
        answer.map_err(Failure::OfServer)
    }

    /// Sends the same request again after a problem that can pass.
    async fn with_retries(
        &self,
        route: &Route,
        body: &Map<String, Value>,
        limit: Duration,
    ) -> Result<Value, Failure> {
        let retries = self.setting("transient_retries");
        let retries = retries.and_then(Yaml::to_integer);
        let retries = retries.map_or(USUAL_RETRIES, |count| {
            u32::try_from(count.max(0)).map_or(MOST_RETRIES, |count| count.min(MOST_RETRIES))
        });
        let mut result = self.send(route, body, limit).await;
        // A title is not worth a second full wait.
        if let (Err(problem), Task::Title) = (&result, self.task)
            && problem.is_late()
        {
            tracing::info!(
                target: "agent.auxiliary_client",
                "Auxiliary {}: timeout on the critical path; skipping same-provider retry and falling back: {}",
                self.task.name(),
                problem.log_message(),
            );
            return result;
        }
        let mut pause = Duration::from_secs(1);
        for attempt in 1..=retries {
            let Err(problem) = &result else { break };
            if !problem.can_pass() {
                break;
            }
            tracing::info!(
                target: "agent.auxiliary_client",
                "Auxiliary {}: transient transport error (attempt {attempt}/{retries}); retrying same provider after \
                 {:.1}s before fallback: {}",
                self.task.name(),
                pause.as_secs_f64(),
                problem.log_message(),
            );
            sleep(pause).await;
            pause = (pause * 2).min(LONGEST_PAUSE);
            result = self.send(route, body, limit).await;
        }
        result
    }

    /// Where the request goes. A place that this port does not know gives no answer.
    ///
    /// Hermes: `_resolve_task_provider_model`.
    fn route(&self) -> Result<Route, String> {
        let own = self.own();
        let text = |name: &str| {
            let text = own.get(name).filter(|value| !matches!(value, Yaml::Null))?;
            Some(text.to_text().trim().to_owned()).filter(|text| !text.is_empty())
        };
        if let Some(form) = text("api_mode").filter(|form| form != "chat_completions") {
            return Err(format!("the port has no api_mode {form}"));
        }
        let model = text("model").filter(|model| !model.eq_ignore_ascii_case("auto"));
        let provider = text("provider").filter(|name| !name.eq_ignore_ascii_case("auto"));
        let key = text("api_key").or_else(|| {
            let name = text("key_env").or_else(|| text("api_key_env"))?;
            self.variables
                .value(&name)
                .filter(|key| !key.trim().is_empty())
        });
        let base_url = text("base_url");
        let config = Config::from_expanded(self.file.clone(), (*self.variables).clone(), false);
        let config = config.map_err(|problem| problem.to_string())?;
        // Each server has fields of its own, and those of the chat stay with the turns.
        let with_fields = |mut route: Route| {
            route.extras.body.clear();
            route.extras.body_of_address =
                config.fields_at(&route.provider, &route.model, &route.base_url);
            route
        };
        let own = match (provider, &base_url, &key) {
            (provider, Some(_), Some(_)) => provider
                .filter(|name| is_program(name))
                .unwrap_or_else(|| "custom".to_owned()),
            (Some(provider), ..) => provider,
            (None, ..) => {
                // A server of the person does not know a model of `OpenRouter`.
                let model = model.filter(|model| {
                    let is_of_router = |model: &str| model.contains('/');
                    !is_of_router(model) || is_of_router(&self.chat.model)
                });
                return Ok(with_fields(with_model(self.chat.clone(), model)));
            }
        };
        let server = OwnServer {
            provider: own.clone(),
            base_url,
            key,
        };
        let route = config.route_beside(self.chat, server);
        let route = route.map_err(|problem| problem.to_string())?;
        let route = route.ok_or_else(|| no_server(&own))?;
        Ok(with_fields(with_model(route, model)))
    }

    /// Hermes: `_build_call_kwargs`.
    fn body(&self, question: &Question<'_>, route: &Route) -> Map<String, Value> {
        let task = self.task.name();
        let dialect = Dialect::new(&route.model, &route.url);
        let mut more = route.extras.fields();
        if let Some(Value::Object(own)) = self.own().get("extra_body").map(Yaml::to_json) {
            more.extend(own);
        }
        let mut thinking = if question.can_think {
            self.thinking(&mut more)
        } else {
            Thinking::Off
        };
        if thinking != Thinking::Unsaid {
            let is_off = thinking == Thinking::Off;
            more.retain(|name, _| !is_of_thoughts(name) || (!is_off && name == "reasoning"));
        }
        let memory = self.llm.memory();
        if thinking == Thinking::Off && memory.has(route, What::NoThoughts) {
            tracing::info!(
                target: "agent.auxiliary_reasoning_floor",
                "Auxiliary {task}: {} ({}) cannot disable reasoning; sending effort={LOWEST_LEVEL} up front",
                host(route),
                route.model,
            );
            thinking = Thinking::Level(LOWEST_LEVEL.to_owned());
        }
        if let Some(format) = &question.format {
            more.insert("response_format".to_owned(), format.clone());
        }
        if let Some(kind) = kind_of_format(&more)
            && memory.has(route, What::Format(kind.clone()))
        {
            tracing::info!(
                target: "agent.auxiliary_structured_output",
                "Auxiliary {task}: {} ({}) does not accept response_format {kind}; sending without it (schema \
                 enforcement degrades to prompt compliance)",
                host(route),
                route.model,
            );
            more.shift_remove("response_format");
        }
        let mut body = Map::new();
        let mut add = |name: &str, value: Value| body.insert(name.to_owned(), value);
        add(
            "messages",
            json!([
                {"role": "system", "content": question.system},
                {"role": "user", "content": question.user},
            ]),
        );
        add("model", route.model.as_str().into());
        if dialect.wants_limit {
            add("max_tokens", question.longest.into());
        }
        if let Some(effort) = dialect.effort(&thinking) {
            add("reasoning_effort", effort.into());
        }
        if let Some(temperature) = dialect::temperature(&route.model, question.temperature)
            && !memory.has(route, What::Temperature)
        {
            add("temperature", temperature);
        }
        if dialect.turns_thoughts_off(&thinking) {
            add("think", false.into());
        }
        body.extend(more);
        body
    }

    /// What the settings of the task say about thoughts. The field for it goes out of the body, except in a form that
    /// only this server knows. The fields of the server count only beside a level of the task that nobody knows.
    ///
    /// Hermes: `_get_task_extra_body` and `_verdict_reasoning`.
    fn thinking(&self, more: &mut Map<String, Value>) -> Thinking {
        let own = self.own();
        let of_body = own.get("extra_body").and_then(|body| body.get("reasoning"));
        let level = own.get("reasoning_effort");
        let level =
            level.filter(|level| !matches!(level, Yaml::Null) && !level.to_text().is_empty());
        match (of_body, level) {
            (None, None) => Thinking::Off,
            (Some(setting), _) if setting.get("enabled").is_none() => Thinking::Unsaid,
            (Some(setting), _) => {
                more.shift_remove("reasoning");
                Thinking::from_setting(setting).unwrap_or(Thinking::Unsaid)
            }
            (None, Some(level)) => {
                if let Some(level) = Thinking::from_setting(level) {
                    more.shift_remove("reasoning");
                    return level;
                }
                tracing::warn!(
                    target: "agent.auxiliary_client",
                    "auxiliary.{}.reasoning_effort {} is not a valid level (none, minimal, low, medium, high, xhigh, \
                     max, ultra) — ignoring",
                    self.task.name(),
                    python_repr(&level.to_json()),
                );
                let of_server = more.get("reasoning");
                if of_server.is_none_or(|setting| setting.get("enabled").is_none()) {
                    return Thinking::Unsaid;
                }
                let setting = more.shift_remove("reasoning").unwrap_or_default();
                let setting = ferrmes_yaml::safe_load(&setting.to_string());
                let setting = setting.ok().as_ref().and_then(Thinking::from_setting);
                setting.unwrap_or(Thinking::Unsaid)
            }
        }
    }

    /// `route`: the server gave the answer at once. Hermes keeps no server beside the tokens of a request that it had
    /// to change.
    ///
    /// Hermes: `_validate_llm_response` in `agent/auxiliary_client.py` and `record_aux_usage` in
    /// `agent/aux_accounting.py`.
    fn read(&self, answer: Value, route: Option<&Route>) -> Reply {
        let task = self.task.name();
        let answer = match unwrap_envelope(answer) {
            Ok(answer) => answer,
            Err(problem) => {
                return Reply {
                    answer: Err(Problem::of_run_time(format!(
                        "Auxiliary {task}: provider returned error envelope: {problem}"
                    ))),
                    spent: None,
                };
            }
        };
        let spent = spent(&answer, route);
        let choice = answer.pointer("/choices/0");
        let choice = choice.filter(|choice| choice.get("message").is_some());
        let reason = |of: &Value| of["finish_reason"].as_str().unwrap_or("stop").to_owned();
        let choice = match choice {
            Some(choice) => Choice {
                message: choice["message"].clone(),
                finish_reason: reason(choice),
            },
            None => Choice {
                message: json!({"content": text_of_response(&answer)}),
                finish_reason: reason(&answer),
            },
        };
        let has_answer =
            answer.pointer("/choices/0/message").is_some() || choice.message["content"] != "";
        let answer = if !has_answer {
            Err(Problem::new(
                "InvalidProviderResponseError",
                format!("Auxiliary {task}: LLM returned invalid response"),
            ))
        } else if is_shim(&answer) {
            Err(Problem::of_run_time(format!(
                "Auxiliary {task}: provider returned a timeout shim instead of a completion"
            )))
        } else {
            Ok(choice)
        };
        Reply { answer, spent }
    }
}

/// Why a request gave no answer.
enum Failure {
    /// The text is no UTF-8.
    NotSent(String),
    OfServer(Aside),
}

impl Failure {
    fn can_pass(&self) -> bool {
        matches!(self, Self::OfServer(problem) if problem.can_pass())
    }

    fn is_late(&self) -> bool {
        matches!(self, Self::OfServer(Aside::NoAnswer(problem)) if problem.is_timeout())
    }

    fn log_message(&self) -> String {
        match self {
            Self::NotSent(text) => text.clone(),
            Self::OfServer(problem) => problem.log_message(),
        }
    }
}

impl From<Failure> for Problem {
    fn from(failure: Failure) -> Self {
        let kind = match &failure {
            Failure::NotSent(_) => "UnicodeEncodeError",
            Failure::OfServer(problem) => problem.kind(),
        };
        Self::new(kind, failure.log_message())
    }
}

/// A field that a server can refuse. Each one changes once, in the order of the refusals.
///
/// Hermes: `_parameter_rungs`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Repair {
    Temperature,
    Format,
    /// The server knows the field, but the model must think.
    NoThoughts,
    Thoughts,
    Longest,
}

impl Repair {
    /// If more than one fits, the first one counts.
    const ALL: [Self; 5] = [
        Self::Temperature,
        Self::Format,
        Self::NoThoughts,
        Self::Thoughts,
        Self::Longest,
    ];

    fn fits(self, status: u16, problem: &str) -> bool {
        let is_about_the_request = matches!(status, 400 | 422);
        match self {
            Self::Temperature => dialect::refuses_field(problem, "temperature"),
            Self::Format => is_about_the_request && dialect::refuses_format(problem),
            Self::NoThoughts => is_about_the_request && dialect::needs_thoughts(problem),
            Self::Thoughts => is_about_the_request && dialect::refuses_thinking(problem),
            Self::Longest => {
                problem.contains("max_tokens")
                    || problem.contains("unsupported_parameter")
                    || dialect::refuses_field(problem, "max_tokens")
            }
        }
    }

    /// `None`: the request does not have the field.
    fn change(self, body: &Map<String, Value>) -> Option<Map<String, Value>> {
        let mut next = body.clone();
        match self {
            Self::Temperature => {
                next.shift_remove("temperature")?;
            }
            Self::Format => {
                next.shift_remove("response_format")?;
            }
            Self::NoThoughts => {
                let effort = next.get_mut("reasoning_effort")?;
                if effort != "none" {
                    return None;
                }
                *effort = LOWEST_LEVEL.into();
            }
            Self::Thoughts => {
                next.retain(|name, _| !is_of_thoughts(name));
                if next.len() == body.len() {
                    return None;
                }
            }
            // Something between this program and the model can add a limit, so the same request can work.
            Self::Longest => {
                next.shift_remove("max_tokens");
                next.shift_remove("max_completion_tokens");
            }
        }
        Some(next)
    }

    fn words(self) -> &'static str {
        match self {
            Self::Temperature => "provider rejected temperature; retrying without it",
            Self::Format => {
                "provider rejected the structured-output format field; retrying without it (schema enforcement \
                 degrades to prompt compliance)"
            }
            Self::NoThoughts => "provider requires reasoning; retrying at the floor effort",
            Self::Thoughts => {
                "provider rejected the reasoning field; retrying without it (route default applies)"
            }
            Self::Longest => "provider rejected the output cap; retrying without it",
        }
    }

    /// What the refusal of `body` says about the next requests to the server.
    fn learns(self, body: &Map<String, Value>, problem: &str) -> Option<What> {
        match self {
            Self::Temperature => Some(What::Temperature),
            Self::NoThoughts => Some(What::NoThoughts),
            Self::Format => kind_of_format(body)
                .filter(|_| dialect::knows_no_format(problem))
                .map(What::Format),
            Self::Thoughts | Self::Longest => None,
        }
    }
}

fn is_of_thoughts(name: &str) -> bool {
    FIELDS_OF_THOUGHTS.contains(&name.trim().to_lowercase().as_str())
}

fn kind_of_format(body: &Map<String, Value>) -> Option<String> {
    let kind = body.get("response_format")?.get("type")?.as_str()?;
    Some(kind.to_owned()).filter(|kind| !kind.is_empty())
}

/// Some servers put the answer into the field `data`. The error is what such a server says about its problem.
///
/// Hermes: `_unwrap_data_envelope`.
fn unwrap_envelope(answer: Value) -> Result<Value, String> {
    let has_choices = |answer: &Value| {
        let choices = answer["choices"].as_array();
        choices.is_some_and(|choices| !choices.is_empty())
    };
    if has_choices(&answer) || !answer["data"].is_object() {
        return Ok(answer);
    }
    let data = &answer["data"];
    if answer["success"] == false {
        let problem = data.get("error").filter(|error| is_truthy_value(error));
        let problem = problem.unwrap_or(data);
        let words = problem
            .get("message")
            .filter(|words| is_truthy_value(words));
        return Err(match words.unwrap_or(problem) {
            Value::String(words) => words.clone(),
            other => python_repr(other),
        });
    }
    Ok(if has_choices(data) {
        data.clone()
    } else {
        answer
    })
}

/// The text of an answer in the form of another interface.
///
/// Hermes: `_extract_aux_response_text`.
fn text_of_response(answer: &Value) -> String {
    let words = |text: &Value| text.as_str().map(strip).map(str::to_owned);
    if let Some(text) = words(&answer["output_text"]).filter(|text| !text.is_empty()) {
        return text;
    }
    let items = answer["output"].as_array().into_iter().flatten();
    let messages =
        items.filter(|item| !is_truthy_value(&item["type"]) || item["type"] == "message");
    let parts = messages.flat_map(|item| item["content"].as_array().into_iter().flatten());
    let texts = parts
        .filter(|part| {
            part["type"].is_null() || part["type"] == "output_text" || part["type"] == "text"
        })
        .filter_map(|part| words(&part["text"]))
        .filter(|text| !text.is_empty());
    texts.collect::<Vec<_>>().join("\n")
}

/// Whether a router says with this answer that it did not reach the model.
///
/// Hermes: `is_router_timeout_shim` in `agent/transports/chat_completions.py`.
fn is_shim(answer: &Value) -> bool {
    let choices = answer["choices"].as_array();
    let Some([choice]) = choices.map(Vec::as_slice) else {
        return false;
    };
    let message = &choice["message"];
    let text = message["content"].as_str().map(strip);
    let usage = &answer["usage"];
    let wrote = ["completion_tokens", "output_tokens"]
        .iter()
        .any(|name| usage[name].as_f64().is_some_and(|count| count > 0.0));
    text == Some(NO_ANSWER_OF_ROUTER) && !is_truthy_value(&message["tool_calls"]) && !wrote
}

fn spent(answer: &Value, route: Option<&Route>) -> Option<TurnUsage> {
    let usage = answer.get("usage").filter(|usage| !usage.is_null())?;
    let usage = TokenUsage::deserialize(usage).ok()?;
    if usage == TokenUsage::default() {
        return None;
    }
    let tokens = Usage::from(usage);
    let model = answer["model"].as_str().filter(|model| !model.is_empty());
    Some(TurnUsage {
        model: model.unwrap_or("unknown").to_owned(),
        provider: route.map_or_else(String::new, |route| route.provider.clone()),
        // The library of Hermes puts the line at the end of an address.
        base_url: route.map_or_else(String::new, |route| format!("{}/", route.base_url)),
        calls: 1,
        input: tokens.input_tokens,
        output: tokens.output_tokens,
        cache_read: tokens.cache_read_tokens,
        cache_write: tokens.cache_write_tokens,
        reasoning: tokens.reasoning_tokens,
    })
}

/// The error is the one of Python for a text with half of a surrogate pair: no request goes out.
fn to_bytes(body: &Map<String, Value>) -> Result<Vec<u8>, String> {
    let text = serde_json::to_string(body).unwrap_or_default();
    match python_text::strict_encode_error(&text) {
        Some(error) => Err(error),
        None => Ok(python_text::encode(&text)),
    }
}

/// `float(value)` of Python for a setting.
fn seconds(value: &Yaml) -> Option<f64> {
    let seconds = match value {
        Yaml::Text(text) => number(text),
        Yaml::Bool(_) | Yaml::Integer(_) | Yaml::Float(_) => value.to_float(),
        _ => None,
    };
    seconds.filter(|seconds| !seconds.is_nan())
}

/// A model server for the tests of the questions.
#[cfg(test)]
pub(super) mod stand_in {
    use std::time::Instant;

    use serde_json::{Value, json};
    use tokio::{
        io::{AsyncBufReadExt as _, AsyncReadExt as _, AsyncWriteExt as _, BufReader},
        net::TcpListener,
    };

    /// Gives one reply to each request, and then the requests with the time of each.
    pub(in crate::gateway) async fn serve(
        listener: TcpListener,
        replies: Vec<Value>,
    ) -> Vec<(Instant, Value)> {
        let mut requests = Vec::new();
        for reply in replies {
            let (client, _) = listener.accept().await.unwrap();
            let mut client = BufReader::new(client);
            let mut lines = Vec::new();
            loop {
                let mut line = String::new();
                client.read_line(&mut line).await.unwrap();
                if line == "\r\n" {
                    break;
                }
                lines.push(line);
            }
            let field = |name: &str| {
                let mut fields = lines.iter().filter_map(|line| line.split_once(": "));
                let field = fields.find(|(field, _)| field.eq_ignore_ascii_case(name));
                Some(field?.1.trim_end().to_owned())
            };
            let length = field("content-length").unwrap();
            let mut body = vec![0; length.parse().unwrap()];
            client.read_exact(&mut body).await.unwrap();
            let mut request = json!({
                "path": lines[0].split(' ').nth(1),
                "authorization": field("authorization").unwrap(),
                "body": serde_json::from_slice::<Value>(&body).unwrap(),
            });
            if let Some(team) = field("x-team") {
                request["team"] = team.into();
            }
            requests.push((Instant::now(), request));
            if let Some(status) = reply.get("status") {
                let body = reply["body"].to_string();
                let answer = format!(
                    "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\
                     \r\n{body}",
                    body.len()
                );
                client.write_all(answer.as_bytes()).await.unwrap();
            }
        }
        requests
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Intent: a model whose server refused a temperature gets none with the next question, also when the settings write
    /// it with the name of its maker by then. Hermes: `_bare_model`, and
    /// `test_route_that_rejected_temperature_omits_it_next_call` in `test_unsupported_temperature_retry.py`.
    #[test]
    fn a_refused_temperature_is_known_for_each_name_of_the_model() {
        let route = |model: &str| with_model(Route::example(), Some(model.to_owned()));
        let (llm, chat) = (LlmClient::new().unwrap(), Route::example());
        llm.memory().add(&route("Acme/Relay-X"), What::Temperature);
        let auxiliary = Auxiliary {
            task: Task::Approval,
            llm: &llm,
            chat: &chat,
            file: Yaml::Null,
            variables: Arc::default(),
        };
        let question = Question {
            system: "",
            user: "",
            longest: 16,
            temperature: Some(0),
            can_think: false,
            format: None,
        };
        let sent = |model: &str| {
            let body = auxiliary.body(&question, &route(model));
            body.get("temperature").cloned()
        };
        assert_eq!(sent("relay-x"), None);
        assert_eq!(sent("relay-y"), Some(json!(0)));
    }
}
