//! What the gate does when the turn stops, when nobody can answer and when something breaks: nothing runs. The words of
//! the guard model come from Hermes Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`).

#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test stops at the first fault, and one of them is a fault of the settings"
)]

use std::{
    ffi::OsString,
    fs,
    os::unix::ffi::OsStringExt,
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use ferrmes_approval::{
    ApprovalConfig, ApprovalContext, ApprovalMode, ApprovalState, SmartReviewRequest,
    SmartReviewer, ToolGate, ToolGateParts, detection::DetectionEnv, smart_approve,
};
use ferrmes_tools::{
    ApprovalDecision, ApprovalGate, ApprovalKind, ApprovalRequest, ApprovalSource, CallIds,
    Interrupt, json_fmt::json_to_python_value,
};
use ferrmes_types::Json;
use pretty_assertions::assert_eq;
use serde_json::{Value, json};

const CHAT: &str = "agent:main:local:dm:chat";
/// A wait looks at the stop once in each second by itself. A test that ends before that saw the wake.
const AT_ONCE: Duration = Duration::from_millis(700);

/// A chat with a person who sees the questions and says nothing.
struct Chat {
    state: Arc<ApprovalState>,
    interrupt: Interrupt,
    ends: Arc<Mutex<Vec<String>>>,
    is_broken: Arc<AtomicBool>,
    gate: ToolGate,
}

impl Chat {
    fn new() -> Self {
        let chat = Self::without_a_person(ApprovalContext::gateway(CHAT, "local"));
        let (state, ends) = (Arc::downgrade(&chat.state), Arc::clone(&chat.ends));
        chat.state.register_gateway_notify(
            CHAT,
            Arc::new(move |request| {
                let ends = Arc::clone(&ends);
                let end = Box::new(move |how: &str| ends.lock().unwrap().push(how.to_owned()));
                let state = state.upgrade().unwrap();
                assert!(state.observe_gateway_settle(CHAT, &request.request_id, end));
                Ok(())
            }),
        );
        chat
    }

    fn without_a_person(ctx: ApprovalContext) -> Self {
        let state = Arc::new(ApprovalState::new(false));
        let is_broken = Arc::new(AtomicBool::new(false));
        let breaks = Arc::clone(&is_broken);
        let config = move || {
            assert!(!breaks.load(Ordering::Relaxed), "the settings are broken");
            ApprovalConfig {
                mode: ApprovalMode::Manual,
                ..ApprovalConfig::default()
            }
        };
        let interrupt = Interrupt::new();
        let gate = ToolGate::new(ToolGateParts {
            state: Arc::clone(&state),
            config: Arc::new(config),
            ctx: ApprovalContext {
                interrupt: interrupt.clone(),
                ..ctx
            },
            env: DetectionEnv::default(),
            reviewer: None,
            env_type: "local".to_owned(),
            has_host_access: false,
            hermes_home: None,
        });
        Self {
            state,
            interrupt,
            ends: Arc::default(),
            is_broken,
            gate,
        }
    }

    async fn check(&self, kind: ApprovalKind) -> ApprovalDecision {
        let request = ApprovalRequest {
            call_ids: CallIds::default(),
            tool_name: "terminal".to_owned(),
            kind,
            args: Value::Null,
        };
        self.gate.check(&request).await
    }

    /// Comes back when the person has this number of open questions.
    async fn until_open(&self, count: usize) {
        let open = async {
            while self.state.list_gateway_approvals(CHAT).len() != count {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        let limit = Duration::from_secs(10);
        tokio::time::timeout(limit, open).await.unwrap();
    }
}

fn command(command: &str) -> ApprovalKind {
    ApprovalKind::DangerousCommand {
        command: command.to_owned(),
        workdir: None,
        pattern_keys: Vec::new(),
        description: String::new(),
    }
}

/// The message of a refusal. Everything else fails the test.
fn refusal(decision: ApprovalDecision) -> String {
    match decision {
        ApprovalDecision::Deny(denial) => denial.message,
        other => panic!("{other:?} is no refusal"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stop_ends_the_question_at_once() {
    let chat = Chat::new();
    let stop = async {
        chat.until_open(1).await;
        chat.interrupt.stop(Some("user sent a new message"));
        Instant::now()
    };
    let (decision, stopped) = tokio::join!(chat.check(command("rm -rf /srv/data")), stop);
    assert!(stopped.elapsed() < AT_ONCE, "{:?}", stopped.elapsed());
    let message = refusal(decision);
    let cause = "BLOCKED: Command approval was withdrawn before the user answered (user sent a new message).";
    assert!(message.starts_with(cause), "{message}");
    assert_eq!(*chat.ends.lock().unwrap(), ["interrupted"]);
    chat.until_open(0).await;

    // The turn is over, so the next question does not wait either, and an answer has nobody to go to.
    let start = Instant::now();
    refusal(chat.check(command("rm -rf /srv/data")).await);
    assert!(start.elapsed() < AT_ONCE);
    assert_eq!(
        chat.state
            .resolve_gateway_approval(CHAT, "once", true, None, None),
        0
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn equal_questions_ask_once_and_stop_together() {
    let chat = Chat::new();
    let both = async {
        chat.until_open(1).await;
        // The second question finds the first one, so no other one opens.
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(chat.state.list_gateway_approvals(CHAT).len(), 1);
        chat.interrupt.stop(None);
        Instant::now()
    };
    let (first, second, stopped) = tokio::join!(
        chat.check(command("rm -rf /srv/data")),
        chat.check(command("rm -rf /srv/data")),
        both
    );
    assert!(stopped.elapsed() < AT_ONCE, "{:?}", stopped.elapsed());
    for decision in [first, second] {
        let message = refusal(decision);
        assert!(message.contains("(turn interrupted)"), "{message}");
    }
    assert_eq!(*chat.ends.lock().unwrap(), ["interrupted"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_tool_that_goes_away_takes_its_question_with_it() {
    let chat = Chat::new();
    let question = chat.check(command("rm -rf /srv/data"));
    tokio::select! {
        decision = question => panic!("{decision:?} without an answer"),
        () = chat.until_open(1) => {}
    }
    let gone = Instant::now();
    chat.until_open(0).await;
    assert!(gone.elapsed() < AT_ONCE, "{:?}", gone.elapsed());
    assert_eq!(*chat.ends.lock().unwrap(), ["interrupted"]);
    assert!(!chat.interrupt.is_stopped(), "the turn itself goes on");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_action_that_no_rule_knows_is_refused() {
    let chat = Chat::new();
    let text = str::to_owned;
    let write = |path: OsString, reason: &str| ApprovalKind::SensitiveWrite {
        path: path.into(),
        reason: text(reason),
    };
    for kind in [
        ApprovalKind::ExecuteCode {
            code: text("1"),
            description: text("code"),
        },
        ApprovalKind::StagedWrite {
            subsystem: text("memory"),
            summary: text("note"),
            details: json!({}),
        },
        ApprovalKind::Action {
            rule_key: text("rule"),
            description: text("action"),
            details: json!({}),
        },
        // A write whose kind of file the gate cannot tell, or whose name nobody can read.
        write("~/.ssh/config".into(), "Write to a file."),
        write(OsString::from_vec(vec![0xff]), "Write to a file."),
        ApprovalKind::ProtectedWrite {
            path: OsString::from_vec(vec![0xff]).into(),
            reason: text("Write to AGENTS.md"),
        },
    ] {
        let shown = format!("{kind:?}");
        let message = refusal(chat.check(kind).await);
        assert!(message.starts_with("BLOCKED"), "{shown}: {message}");
    }
    assert_eq!(*chat.ends.lock().unwrap(), [""; 0], "nobody was asked");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_check_that_breaks_is_a_refusal() {
    let chat = Chat::new();
    chat.is_broken.store(true, Ordering::Relaxed);
    let message = refusal(chat.check(command("ls")).await);
    assert!(
        message.starts_with("BLOCKED: the approval check failed"),
        "{message}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_dangerous_runs_without_a_person() {
    // Also when the program forgets to say that this is a chat: it is never like a program without any questions.
    for ctx in [
        ApprovalContext::gateway(CHAT, "local"),
        ApprovalContext::default(),
    ] {
        let chat = Chat::without_a_person(ctx);
        let decision = chat.check(command("rm -rf /srv/data")).await;
        let ApprovalDecision::Stage { message } = decision else {
            panic!("{decision:?} without a person");
        };
        assert_eq!(message, "delete in root path");
        let decision = chat.check(command("ls")).await;
        assert_eq!(decision, ApprovalDecision::Allow(ApprovalSource::NotNeeded));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn only_the_wait_for_the_person_counts_as_human_time() {
    let chat = Chat::new();
    let clock = chat.gate.human_wait().unwrap();
    assert_eq!(
        clock.ceiling(),
        Duration::from_mins(6),
        "`approvals.timeout` and a minute"
    );
    chat.check(command("ls")).await;
    assert_eq!(clock.elapsed(), Duration::ZERO);
    let pause = Duration::from_millis(200);
    let answer = async {
        chat.until_open(1).await;
        tokio::time::sleep(pause).await;
        chat.state
            .resolve_gateway_approval(CHAT, "once", false, None, None)
    };
    let (decision, count) = tokio::join!(chat.check(command("rm -rf /srv/data")), answer);
    assert!(
        matches!(decision, ApprovalDecision::Allow(ApprovalSource::User(_))),
        "{decision:?}"
    );
    assert_eq!(count, 1);
    let waited = clock.elapsed();
    assert!(waited >= pause, "{waited:?}");
    tokio::time::sleep(pause).await;
    assert_eq!(
        clock.elapsed(),
        waited,
        "the clock stands still after the answer"
    );
}

/// The terminal tool shows only a part of it. The rest is for the next readers of a refusal.
#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_tells_who_said_no() {
    let chat = Chat::new();
    let answer = async {
        chat.until_open(1).await;
        chat.state
            .resolve_gateway_approval(CHAT, "deny", false, Some("keep it"), None)
    };
    let (decision, _) = tokio::join!(chat.check(command("rm -rf /srv/data")), answer);
    let ApprovalDecision::Deny(denial) = decision else {
        panic!("{decision:?} is no refusal");
    };
    let text = |text: &str| Some(text.to_owned());
    assert_eq!(denial.outcome, text("denied"));
    assert_eq!(denial.reason, text("keep it"));
    assert_eq!(denial.pattern_key, text("delete in root path"));
    assert_eq!(denial.description, text("delete in root path"));
    assert!(!denial.hardline && !denial.user_rule && !denial.smart);

    let decision = chat.check(command("rm -rf /")).await;
    assert!(
        matches!(&decision, ApprovalDecision::Deny(denial) if denial.hardline && denial.outcome.is_none()),
        "{decision:?}"
    );
}

/// The model of a case in `hermes/reviewer.json`: what its server says last.
struct Model {
    answer: Result<String, String>,
    asked: Mutex<Option<SmartReviewRequest>>,
}

impl SmartReviewer for Model {
    fn review(&self, request: &SmartReviewRequest) -> Result<String, String> {
        *self.asked.lock().unwrap() = Some(request.clone());
        self.answer.clone()
    }
}

/// `test-kit/approval_gate_oracle.py` recorded the requests of Hermes to a real server. The settings of the model, the
/// pauses and the next requests belong to the model client, and they are in the file for it.
#[test]
fn the_guard_model_reads_and_decides_as_in_hermes() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/hermes/reviewer.json");
    let file = json_to_python_value(&Json::parse(&fs::read_to_string(path).unwrap()).unwrap());
    for case in file["cases"].as_array().unwrap() {
        let expected = &case["expected"];
        let answered = case["replies"].as_array().unwrap().last();
        let message = answered.and_then(|reply| reply["body"].pointer("/choices/0/message"));
        let model = Model {
            answer: match message {
                Some(message) => Ok(message["content"].as_str().unwrap_or_default().to_owned()),
                None => Err("no answer".to_owned()),
            },
            asked: Mutex::default(),
        };
        let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
        let policy = text(&case["config"]["approvals"]["smart_policy"]);
        let (command, reason) = (text(&case["command"]), text(&case["description"]));
        let verdict = smart_approve(&model, &command, &reason, &policy);
        let name = &case["name"];
        assert_eq!(verdict.as_str(), expected["verdict"], "{name}");
        let asked = model.asked.into_inner().unwrap().unwrap();
        for request in expected["requests"].as_array().unwrap() {
            let messages = json!([
                {"role": "system", "content": asked.system_prompt},
                {"role": "user", "content": asked.user_prompt},
            ]);
            assert_eq!(messages, request["body"]["messages"], "{name}");
        }
    }
}
