//! Asks a model whether a command that looks dangerous is safe (`approvals.mode: smart`).
//!
//! The request, the order of the tries and the rules for names of models are from Hermes: `_smart_approve` in
//! `approval/smart.py`, and `call_llm` in `agent/auxiliary_client.py` (MIT, see test-kit/HERMES-LICENSE).

use std::{path::PathBuf, sync::Arc, time::Duration};

use ferrmes_approval::{SmartReviewRequest, SmartReviewer};
use ferrmes_types::python_text;
use ferrmes_yaml::Yaml;
use serde_json::{Map, Value, json};
use tokio::{runtime::Handle, time::sleep};

use super::rounds::number;
use crate::gateway::{
    config::Route,
    dialect::{self, Dialect, Thinking},
    llm::{Aside, LlmClient},
    plugins::live_settings,
};

/// The usual limit for one answer, in seconds.
const USUAL_LIMIT: f64 = 30.0;
const LONGEST_LIMIT: f64 = 86_400.0;
/// How often a request goes out again after a problem of the server.
const USUAL_RETRIES: u32 = 2;
const MOST_RETRIES: u32 = 6;
/// The longest verdict, for the servers that need such a limit.
const LONGEST_VERDICT: u32 = 16;

pub(in crate::gateway) struct Reviewer {
    llm: Arc<LlmClient>,
    /// The model server of the chat.
    route: Route,
    home: PathBuf,
}

impl SmartReviewer for Reviewer {
    fn review(&self, request: &SmartReviewRequest) -> Result<String, String> {
        Handle::current().block_on(self.ask(request))
    }
}

impl Reviewer {
    pub(in crate::gateway) fn new(llm: Arc<LlmClient>, route: Route, home: PathBuf) -> Self {
        Self { llm, route, home }
    }

    async fn ask(&self, request: &SmartReviewRequest) -> Result<String, String> {
        let settings = live_settings().all(&self.home);
        let all = settings.get("auxiliary");
        let own = all.and_then(|all| all.get("approval"));
        let own = own.unwrap_or(&Yaml::Null);
        let route = self.route_for(own)?;
        let mut body = body(request, &route, own);
        let limit = own.get("timeout").and_then(seconds).unwrap_or(USUAL_LIMIT);
        let limit = Duration::from_secs_f64(limit.clamp(0.0, LONGEST_LIMIT));
        let retries = all.and_then(|all| all.get("transient_retries")?.to_integer());
        let retries = retries.map_or(USUAL_RETRIES, |count| {
            u32::try_from(count.max(0)).map_or(MOST_RETRIES, |count| count.min(MOST_RETRIES))
        });
        let mut pause = Duration::from_secs(1);
        let mut left = retries;
        loop {
            let bytes = to_bytes(&body)?;
            let problem = match self.llm.ask_aside(&route, bytes, limit).await {
                Ok(answer) => return verdict(&answer),
                Err(problem) => problem,
            };
            if left > 0 && problem.can_pass() {
                left -= 1;
                tracing::info!(
                    target: "agent.auxiliary_client",
                    "Auxiliary approval: transient transport error (attempt {}/{retries}); retrying same provider after \
                     {:.1}s before fallback: {}",
                    retries - left,
                    pause.as_secs_f64(),
                    problem.log_message(),
                );
                sleep(pause).await;
                pause = (pause * 2).min(Duration::from_secs(8));
                continue;
            }
            // Each field goes away once, so this ends.
            left = 0;
            if !change_after(&problem, &mut body) {
                return Err(problem.log_message());
            }
        }
    }

    /// Where the request goes. A place that this port does not know gives no verdict, and then the person decides.
    ///
    /// Hermes: `_resolve_task_provider_model`.
    fn route_for(&self, own: &Yaml) -> Result<Route, String> {
        let text = |name: &str| {
            let text = own.get(name).filter(|value| !matches!(value, Yaml::Null))?;
            Some(text.to_text().trim().to_owned()).filter(|text| !text.is_empty())
        };
        let mut route = self.route.clone();
        if let Some(model) = text("model").filter(|model| !model.eq_ignore_ascii_case("auto")) {
            route.model = model;
        }
        if let Some(form) = text("api_mode").filter(|form| form != "chat_completions") {
            return Err(format!("the port has no api_mode {form}"));
        }
        let provider = text("provider").unwrap_or_else(|| "auto".to_owned());
        let variables = live_settings().variables(&self.home);
        let key = text("api_key").or_else(|| {
            let name = text("key_env").or_else(|| text("api_key_env"))?;
            variables.value(&name).filter(|key| !key.trim().is_empty())
        });
        match (provider.as_str(), text("base_url"), key) {
            (_, Some(address), Some(key)) => route
                .at(&address, key)
                .ok_or_else(|| format!("{address} is no address of a model server")),
            ("auto", ..) | ("custom", None, _) => Ok(route),
            (provider, ..) => Err(format!("the port has no provider {provider} for a verdict")),
        }
    }
}

fn body(request: &SmartReviewRequest, route: &Route, own: &Yaml) -> Map<String, Value> {
    let dialect = Dialect::new(&route.model, &route.url);
    let of_person = own.get("extra_body");
    let mut more = match of_person.map(Yaml::to_json) {
        Some(Value::Object(more)) => more,
        _ => Map::new(),
    };
    let of_body = of_person.and_then(|body| body.get("reasoning"));
    let level = own.get("reasoning_effort");
    let level = level.filter(|level| !matches!(level, Yaml::Null) && !level.to_text().is_empty());
    let thinking = match of_body.or(level) {
        // One word needs no thoughts.
        None => Thinking::Off,
        // A form that only this server knows goes there as it is.
        Some(setting) if of_body.is_some() && setting.get("enabled").is_none() => Thinking::Unsaid,
        Some(setting) => {
            more.shift_remove("reasoning");
            Thinking::from_setting(setting).unwrap_or(Thinking::Unsaid)
        }
    };
    let mut body = Map::new();
    let mut add = |name: &str, value: Value| body.insert(name.to_owned(), value);
    add(
        "messages",
        json!([
            {"role": "system", "content": request.system_prompt},
            {"role": "user", "content": request.user_prompt},
        ]),
    );
    add("model", route.model.as_str().into());
    if dialect.wants_limit {
        add("max_tokens", LONGEST_VERDICT.into());
    }
    if let Some(effort) = dialect.effort(&thinking) {
        add("reasoning_effort", effort.into());
    }
    if let Some(temperature) = dialect::temperature(&route.model) {
        add("temperature", temperature);
    }
    if dialect.turns_thoughts_off(&thinking) {
        add("think", false.into());
    }
    body.extend(more);
    body
}

/// Takes the field away that the server does not know. False if nothing changes.
fn change_after(problem: &Aside, body: &mut Map<String, Value>) -> bool {
    let Aside::Refused { status, text } = problem else {
        return false;
    };
    if dialect::refuses_field(text, "temperature") && body.shift_remove("temperature").is_some() {
        return true;
    }
    if !matches!(status.as_u16(), 400 | 422) || !dialect::refuses_thinking(text) {
        return false;
    }
    let now = body.get("reasoning_effort").and_then(Value::as_str);
    let next = match now {
        Some("none") => Thinking::Off.after_refusal(text, "").0,
        _ => Thinking::Unsaid,
    };
    let is_changed = now.is_some() || body.contains_key("think");
    body.shift_remove("think");
    match next {
        Thinking::Level(level) => {
            body.insert("reasoning_effort".to_owned(), level.into());
        }
        Thinking::Off | Thinking::Unsaid => {
            body.shift_remove("reasoning_effort");
        }
    }
    is_changed
}

fn verdict(answer: &Value) -> Result<String, String> {
    let message = answer.pointer("/choices/0/message").ok_or_else(|| {
        "InvalidProviderResponseError: Auxiliary approval: LLM returned invalid response".to_owned()
    })?;
    Ok(message["content"].as_str().unwrap_or_default().to_owned())
}

/// The error is the one of Python for a command with half of a surrogate pair: no request goes out.
fn to_bytes(body: &Map<String, Value>) -> Result<Vec<u8>, String> {
    let text = serde_json::to_string(body).unwrap_or_default();
    match python_text::strict_encode_error(&text) {
        Some(error) => Err(format!("UnicodeEncodeError: {error}")),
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

#[cfg(test)]
mod tests {
    use std::{fs, sync::Mutex, time::Instant};

    use ferrmes_approval::smart_approve;
    use ferrmes_tools::json_fmt::json_to_python_value;
    use ferrmes_types::Json;
    use tokio::{
        io::{AsyncBufReadExt as _, AsyncReadExt as _, AsyncWriteExt as _, BufReader},
        net::TcpListener,
        task::{JoinSet, spawn_blocking},
    };

    use super::*;

    /// Gives one reply to each request, and then the requests with the time of each.
    async fn serve(listener: TcpListener, replies: Vec<Value>) -> Vec<(Instant, Value)> {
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
                field.unwrap().1.trim_end().to_owned()
            };
            let mut body = vec![0; field("content-length").parse().unwrap()];
            client.read_exact(&mut body).await.unwrap();
            let request = json!({
                "path": lines[0].split(' ').nth(1),
                "authorization": field("authorization"),
                "body": serde_json::from_slice::<Value>(&body).unwrap(),
            });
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

    async fn play(case: Value) {
        let name = &case["name"];
        let folder = tempfile::tempdir().unwrap();
        let config = &case["config"];
        fs::write(folder.path().join("config.yaml"), config.to_string()).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}/v1", listener.local_addr().unwrap());
        let route = Route {
            model: "test-model".to_owned(),
            ..Route::example()
        };
        let route = route.at(&address, "test-key".to_owned()).unwrap();
        let home = folder.path().to_owned();
        let reviewer = Reviewer::new(Arc::new(LlmClient::new().unwrap()), route, home);
        let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
        let (command, reason) = (text(&case["command"]), text(&case["description"]));
        let policy = text(&config["approvals"]["smart_policy"]);
        let server = tokio::spawn(serve(listener, case["replies"].as_array().unwrap().clone()));
        let reviewer = Arc::new(Listener(reviewer, Mutex::default()));
        let asks = Arc::clone(&reviewer);
        let verdict = spawn_blocking(move || smart_approve(&*asks, &command, &reason, &policy));
        let expected = &case["expected"];
        assert_eq!(
            verdict.await.unwrap().as_str(),
            expected["verdict"],
            "{name}"
        );
        let (times, requests): (Vec<_>, Vec<_>) = server.await.unwrap().into_iter().unzip();
        assert_eq!(json!(requests), expected["requests"], "{name}");
        let pauses = expected["pauses"].as_array().unwrap();
        for (times, pause) in times.windows(2).zip(pauses) {
            let (waited, pause) = (times[1] - times[0], pause.as_f64().unwrap());
            assert!(waited.as_secs_f64() >= pause, "{name}: {waited:?}");
        }
        if let Some(log) = expected["log"].as_array() {
            let error = reviewer.1.lock().unwrap().take().unwrap();
            assert_eq!(log.len(), 1, "{name}");
            let line = log[0].as_str().unwrap();
            assert!(line.contains(&format!("s ({error}), ")), "{name}: {error}");
        }
    }

    /// Keeps the error for the log.
    struct Listener(Reviewer, Mutex<Option<String>>);

    impl SmartReviewer for Listener {
        fn review(&self, request: &SmartReviewRequest) -> Result<String, String> {
            let answer = self.0.review(request);
            *self.1.lock().unwrap() = answer.as_ref().err().cloned();
            answer
        }
    }

    /// Intent: `approvals.mode: smart` asks the model server as Hermes v1.0.8 does: the same requests, the same pauses
    /// between them and the same verdict. The answers are from `test-kit/approval_gate_oracle.py`.
    #[tokio::test]
    async fn the_model_server_gets_the_requests_of_hermes() {
        let saved = include_str!("../../../crates/approval/tests/hermes/reviewer.json");
        let saved = json_to_python_value(&Json::parse(saved).unwrap());
        let mut plays = JoinSet::new();
        for case in saved["cases"].as_array().unwrap() {
            plays.spawn(play(case.clone()));
        }
        while let Some(played) = plays.join_next().await {
            played.unwrap();
        }
    }
}
