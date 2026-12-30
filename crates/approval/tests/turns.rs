//! Whole turns with the real tools behind the gate, against Hermes Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`).
//!
//! `test-kit/approval_gate_oracle.py` ran the calls in `hermes/turns.json` with the tools of Hermes and explains the
//! fields. The answers for the model, the questions, the log and the files of the chat must be the same. All chats write in
//! one log, so this file has one test, and its chats run one after the other.

#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first fault, and so do the functions that it uses"
)]

use std::{
    collections::{BTreeMap, HashSet, VecDeque},
    fmt::{self, Write as _},
    fs,
    path::Path,
    sync::{Arc, Mutex, Weak},
};

use ferrmes_approval::{
    ApprovalConfig, ApprovalContext, ApprovalState, GatewayApprovalRequest, SmartReviewRequest,
    SmartReviewer, ToolGate, ToolGateParts,
    detection::{DetectionEnv, home_fold::HomeFoldContext},
};
use ferrmes_file_tools::{FileToolSettings, FileTools};
use ferrmes_terminal_tool::{CommandRules, EnvMap, Host, Programs, TerminalTool};
use ferrmes_tools::{
    Interrupt, ToolContext, ToolRegistry,
    json_fmt::{json_to_python_value, json_to_value},
};
use ferrmes_types::{Json, python_text};
use ferrmes_yaml::safe_load;
use pretty_assertions::assert_eq;
use regex::Regex;
use serde_json::{Value, json};
use tempfile::TempDir;
use tracing::{Event, Level, Subscriber, field};
use tracing_subscriber::layer::{Context, Layer, SubscriberExt as _};

const CHAT: &str = "agent:main:local:dm:chat";

/// The lines of the gate in the log, as Hermes writes them.
#[derive(Clone, Default)]
struct Lines(Arc<Mutex<Vec<String>>>);

struct Text(String);

impl field::Visit for Text {
    fn record_debug(&mut self, field: &field::Field, value: &dyn fmt::Debug) {
        let name = field.name();
        let name = if name == "message" {
            String::new()
        } else {
            format!(" {name}=")
        };
        write!(self.0, "{name}{value:?}").unwrap();
    }
}

impl<S: Subscriber> Layer<S> for Lines {
    fn on_event(&self, event: &Event<'_>, _: Context<'_, S>) {
        let level = match *event.metadata().level() {
            Level::ERROR => "ERROR",
            Level::WARN => "WARNING",
            Level::INFO => "INFO",
            Level::DEBUG | Level::TRACE => return,
        };
        let target = event.metadata().target();
        if !target.starts_with("approval") && !target.starts_with("ferrmes_approval") {
            return;
        }
        let mut text = Text(format!("{level} {target}: "));
        event.record(&mut text);
        self.0.lock().unwrap().push(text.0);
    }
}

/// The model for `approvals.mode: smart` says the words of the case.
#[derive(Default)]
struct Guard(Mutex<VecDeque<Value>>);

impl SmartReviewer for Guard {
    fn review(&self, _: &SmartReviewRequest) -> Result<String, String> {
        let says = self.0.lock().unwrap().pop_front();
        let says = says.ok_or("nobody expects this question")?;
        match says["error"].as_str() {
            Some(error) => Err(format!("RuntimeError: {error}")),
            None => Ok(says.as_str().unwrap().to_owned()),
        }
    }
}

struct Rules(Arc<ToolGate>);

impl CommandRules for Rules {
    fn reason(&self, command: &str) -> Option<String> {
        self.0.reason(command)
    }

    fn are_equal(&self, command: &str, other: &str) -> bool {
        self.0.are_equal(command, other)
    }
}

/// What happened to the questions of one call.
#[derive(Default)]
struct Questions {
    people: VecDeque<Value>,
    asked: Vec<Value>,
    ends: Vec<String>,
}

/// A chat in a new folder with its tools.
struct Chat {
    folder: TempDir,
    root: String,
    state: Arc<ApprovalState>,
    config: Value,
    always: Arc<Mutex<Vec<String>>>,
    guard: Arc<Guard>,
    host: Arc<Mutex<Host>>,
    programs: Arc<Programs>,
    tools: ToolRegistry,
    context: ToolContext,
}

impl Chat {
    fn open(case: &Value) -> Self {
        let folder = TempDir::with_prefix("chat-").unwrap();
        let root = folder.path().canonicalize().unwrap();
        let shown = root.to_str().unwrap().to_owned();
        let (home, work) = (root.join("home"), root.join("work"));
        let hermes_home = home.join(".hermes");
        let config = case.get("config").cloned().unwrap_or_else(|| json!({}));
        for folder in [&hermes_home, &work] {
            fs::create_dir_all(folder).unwrap();
        }
        fs::write(hermes_home.join("config.yaml"), config.to_string()).unwrap();
        fs::write(home.join(".profile"), "export PATH=/usr/bin:/bin\n").unwrap();
        for (name, text) in case["files"].as_object().into_iter().flatten() {
            let path = root.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text.as_str().unwrap()).unwrap();
        }
        let variables: BTreeMap<String, String> = [
            ("HOME", home.to_str().unwrap()),
            ("HERMES_HOME", hermes_home.to_str().unwrap()),
            ("PATH", "/usr/bin:/bin"),
            ("LANG", "C.UTF-8"),
            ("TERMINAL_CWD", work.to_str().unwrap()),
        ]
        .map(|(name, value)| (name.to_owned(), value.to_owned()))
        .into();

        let env: EnvMap = variables
            .iter()
            .map(|(name, value)| (name.into(), value.into()))
            .collect();
        let settings = safe_load(&config.to_string()).unwrap();
        let mut host = Host::new(env, hermes_home.clone(), settings);
        let platform = |name: &str, value: &str| (name.to_owned(), Some(value.to_owned()));
        host.session_env = [
            platform("HERMES_SESSION_PLATFORM", "local"),
            platform("HERMES_SESSION_KEY", CHAT),
        ]
        .into();
        let host = Arc::new(Mutex::new(host));
        let source = Arc::clone(&host);
        let tools = ToolRegistry::new();
        let terminal = Arc::new(TerminalTool::new(move |_| source.lock().unwrap().clone()));
        let programs = terminal.programs();
        tools.register(terminal.registration(), false).unwrap();
        let mut settings = FileToolSettings::from_config(&config);
        settings.opened_folders = vec![work.clone()];
        FileTools::new(move |_| settings.clone())
            .with_variables(move |name| variables.get(name).cloned())
            .register(&tools)
            .unwrap();

        let mut context = ToolContext::new(work, hermes_home);
        context.call_ids.session_id = Some("chat".to_owned());
        context.call_ids.task_id = Some("chat".to_owned());
        // As the gateway names it to the tools.
        "cli".clone_into(&mut context.platform);
        let state = Arc::new(ApprovalState::new(false));
        let always = Arc::new(Mutex::new(Vec::new()));
        save_always(&state, &always);
        Self {
            folder,
            root: shown,
            state,
            config,
            always,
            guard: Arc::default(),
            host,
            programs,
            tools,
            context,
        }
    }

    /// The gate for one turn.
    fn gate(&self, interrupt: Interrupt, is_finite: bool) -> Arc<ToolGate> {
        let (config, always) = (self.config.clone(), Arc::clone(&self.always));
        let read = move || {
            let mut config = config.clone();
            config["command_allowlist"] = json!(*always.lock().unwrap());
            ApprovalConfig::from_yaml(&safe_load(&config.to_string()).unwrap())
        };
        let home = format!("{}/home", self.root);
        Arc::new(ToolGate::new(ToolGateParts {
            state: Arc::clone(&self.state),
            config: Arc::new(read),
            ctx: ApprovalContext {
                interrupt,
                is_single_query: is_finite,
                ..ApprovalContext::gateway(CHAT, "local")
            },
            env: DetectionEnv {
                home_fold: HomeFoldContext {
                    user_homes: vec![home.clone()],
                    hermes_homes: vec![format!("{home}/.hermes")],
                    env_home: home,
                    ..HomeFoldContext::default()
                },
                ..DetectionEnv::default()
            },
            reviewer: Some(Arc::clone(&self.guard) as Arc<dyn SmartReviewer>),
            env_type: "local".to_owned(),
            has_host_access: false,
            hermes_home: Some(self.context.hermes_home.clone()),
        }))
    }

    /// The person of this call sees each question and does what the case says.
    fn listen(&self, questions: &Arc<Mutex<Questions>>, turn: Interrupt) {
        let (state, questions) = (Arc::downgrade(&self.state), Arc::clone(questions));
        let ask = move |request: GatewayApprovalRequest| {
            let state = state.upgrade().unwrap();
            let id = request.request_id.clone();
            let mut now = questions.lock().unwrap();
            let person = now
                .people
                .pop_front()
                .ok_or("nobody expects this question")?;
            now.asked.push(serde_json::to_value(request).unwrap());
            drop(now);
            let ends = Arc::clone(&questions);
            let end = Box::new(move |how: &str| ends.lock().unwrap().ends.push(how.to_owned()));
            assert!(state.observe_gateway_settle(CHAT, &id, end));
            match (person.as_str(), person.as_object()) {
                (Some("leaves"), _) => state.unregister_gateway_notify(CHAT),
                (_, Some(person)) => {
                    if let Some(cause) = person.get("unreachable") {
                        return Err(cause.as_str().unwrap().to_owned());
                    } else if let Some(reason) = person.get("stops") {
                        turn.stop(reason.as_str());
                    } else {
                        let choice = person["choice"].as_str().unwrap();
                        let reason = person.get("reason").and_then(Value::as_str);
                        state.resolve_gateway_approval(CHAT, choice, false, reason, Some(&id));
                    }
                }
                _ => {}
            }
            Ok(())
        };
        self.state.register_gateway_notify(CHAT, Arc::new(ask));
    }

    async fn call(&mut self, call: &Value) -> Value {
        if let Some(approval) = call.get("approval") {
            self.config["security"]["approval"] = approval.clone();
        }
        if call["yolo"] == true {
            self.state.enable_session_yolo(CHAT);
        }
        let list = |name: &str| call[name].as_array().cloned().unwrap_or_default().into();
        let questions = Arc::new(Mutex::new(Questions {
            people: list("person"),
            ..Questions::default()
        }));
        *self.guard.0.lock().unwrap() = list("guard");
        let mut context = self.context.clone();
        context.interrupt = Interrupt::new();
        let gate = self.gate(context.interrupt.clone(), call["finite"] == true);
        self.host.lock().unwrap().rules = Some(Arc::new(Rules(Arc::clone(&gate))));
        context.approval = gate;
        if call["nobody"] != true {
            self.listen(&questions, context.interrupt.clone());
        }
        let tool = self
            .tools
            .get_entry(call["tool"].as_str().unwrap())
            .unwrap();
        let args = as_written(&call["args"]);
        context.exact_args = args.to_object().map(Arc::new);
        let answer = tool.handler.execute(json_to_value(&args), &context).await;
        self.state.unregister_gateway_notify(CHAT);
        let questions = std::mem::take(&mut *questions.lock().unwrap());
        let unused: [Value; 0] = [];
        assert_eq!(questions.people, unused, "in {call}");
        assert_eq!(*self.guard.0.lock().unwrap(), unused, "in {call}");
        json!({
            "answer": answer.unwrap().as_text().unwrap(),
            "questions": questions.asked,
            "ends": questions.ends,
        })
    }

    /// Each file of the chat with its text. The home of Hermes belongs to other parts.
    fn files(&self) -> BTreeMap<String, String> {
        let mut files = BTreeMap::new();
        let root = self.folder.path();
        let mut folders = vec![root.join("home"), root.join("work")];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                let name = path.strip_prefix(root).unwrap().to_str().unwrap();
                if name.ends_with(".hermes") || name.ends_with(".motd_shown") {
                    continue;
                }
                if path.is_dir() {
                    folders.push(path);
                } else {
                    files.insert(name.to_owned(), fs::read_to_string(&path).unwrap());
                }
            }
        }
        files
    }
}

/// The arguments as the model wrote them. In `args`, a text with half of a surrogate pair has the form of
/// [`python_text`].
fn as_written(args: &Value) -> Json {
    Json::parse(&python_text::with_backslashes(&args.to_string())).unwrap()
}

/// Writes each "always" of the person where the gate reads the settings, as the gateway does with `config.yaml`.
fn save_always(state: &Arc<ApprovalState>, always: &Arc<Mutex<Vec<String>>>) {
    let (saved, state_of_chat): (_, Weak<ApprovalState>) =
        (Arc::clone(always), Arc::downgrade(state));
    state.set_allowlist_saver(Some(Arc::new(move |home, _| {
        let state = state_of_chat.upgrade().ok_or("the chat is over")?;
        let mut saved = saved.lock().unwrap();
        let on_disk: HashSet<String> = saved.iter().cloned().collect();
        *saved = state.permanent_to_save(home, &on_disk);
        state.permanent_is_saved(home, &saved);
        Ok(())
    })));
}

/// The words of a run with a sign for each part that is new in each run.
fn shown(value: &Value, root: &str) -> Value {
    let mut text = value.to_string().replace(root, "<root>");
    for (pattern, sign) in [
        (r"\brequest_id=[0-9a-f]{32}\b", "request_id=<id>"),
        (r"\bproc_[0-9a-f]+\b", "<id>"),
        (r"\bblocked-\d+-[0-9a-f]{8}\b", "blocked-<id>"),
        (r"in position \d+", "in position <number>"),
        (r#"(\\?"pid\\?": )\d+"#, "$1<pid>"),
        (r"after \d+\.\ds", "after <seconds>s"),
    ] {
        text = Regex::new(pattern)
            .unwrap()
            .replace_all(&text, sign)
            .into_owned();
    }
    serde_json::from_str(&text).unwrap()
}

/// The words of Hermes in the form of this port.
fn expected(case: &Value) -> Value {
    let mut expected = case["expected"].clone();
    let key = Regex::new(r#""pattern_key": "[^"]+""#).unwrap();
    for call in expected["calls"].as_array_mut().unwrap() {
        if call["answer"]
            .as_str()
            .unwrap()
            .contains("pending_approval")
        {
            // `ApprovalDecision::Stage` has no place for the key.
            let answer = call["answer"].as_str().unwrap();
            call["answer"] = key.replace(answer, r#""pattern_key": """#).into();
        }
        for question in call["questions"].as_array_mut().unwrap() {
            // Hermes leaves it out when it is false.
            let fields = question.as_object_mut().unwrap();
            fields.entry("smart_denied").or_insert(false.into());
        }
        for line in call["log"].as_array_mut().unwrap() {
            // The reviewer gives only the text of the model.
            *line = line
                .as_str()
                .unwrap()
                .replace(" (finish_reason=stop)", "")
                .into();
        }
    }
    expected
}

mod brand_oracle {
    include!("../../../tests/common/mod.rs");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_tools_ask_and_answer_as_in_hermes() {
    let lines = Lines::default();
    let log = tracing_subscriber::registry().with(lines.clone());
    tracing::subscriber::set_global_default(log).unwrap();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/hermes/turns.json");
    let file = json_to_python_value(&Json::parse(&fs::read_to_string(path).unwrap()).unwrap());
    let only = std::env::var("FERRMES_CASE").unwrap_or_default();
    for case in file["cases"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        if !name.contains(&only) {
            continue;
        }
        let mut chat = Chat::open(case);
        let before = chat.files();
        let mut calls = Vec::new();
        for call in case["calls"].as_array().unwrap() {
            let mut answer = chat.call(call).await;
            for question in answer["questions"].as_array_mut().unwrap() {
                question.as_object_mut().unwrap().remove("request_id");
            }
            answer["log"] = json!(std::mem::take(&mut *lines.0.lock().unwrap()));
            calls.push(answer);
        }
        let programs = Arc::clone(&chat.programs);
        tokio::task::spawn_blocking(move || programs.stop_all())
            .await
            .unwrap();
        let after = chat.files();
        let changed: BTreeMap<&String, Option<&String>> = before
            .keys()
            .chain(after.keys())
            .filter(|name| before.get(*name) != after.get(*name))
            .map(|name| (name, after.get(name)))
            .collect();
        let always = chat.always.lock().unwrap().clone();
        let given = json!({"calls": calls, "files": changed, "always": always});
        assert_eq!(
            shown(&given, &chat.root),
            brand_oracle::apply_json(expected(case)),
            "{name}"
        );
    }
}
