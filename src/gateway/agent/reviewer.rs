//! Asks a model whether a command that looks dangerous is safe (`approvals.mode: smart`).
//!
//! Hermes: `_smart_approve` in `approval/smart.py`.

use std::{path::PathBuf, sync::Arc};

use ferrmes_approval::{SmartReviewRequest, SmartReviewer};
use tokio::runtime::Handle;

use crate::gateway::{
    auxiliary::{Auxiliary, Question, Task},
    config::Route,
    llm::LlmClient,
};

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
        let auxiliary = Auxiliary::new(Task::Approval, &self.llm, &self.route, &self.home).await;
        let question = Question {
            system: &request.system_prompt,
            user: &request.user_prompt,
            longest: LONGEST_VERDICT,
            temperature: Some(0),
            can_think: true,
            format: None,
        };
        let answer = auxiliary.ask(&question).await.answer;
        let answer = answer.map_err(|problem| format!("{}: {problem}", problem.kind))?;
        let content = answer.message["content"].as_str();
        Ok(content.unwrap_or_default().to_owned())
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, sync::Mutex};

    use ferrmes_approval::smart_approve;
    use ferrmes_tools::json_fmt::json_to_python_value;
    use ferrmes_types::Json;
    use serde_json::{Value, json};
    use tokio::{
        net::TcpListener,
        task::{JoinSet, spawn_blocking},
    };

    use super::*;
    use crate::gateway::auxiliary::stand_in::serve;

    async fn play(case: Value) {
        let name = &case["name"];
        let folder = tempfile::tempdir().unwrap();
        let config = &case["config"];
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}/v1", listener.local_addr().unwrap());
        let file = config.to_string().replace("SERVER", &address);
        fs::write(folder.path().join("config.yaml"), file).unwrap();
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
