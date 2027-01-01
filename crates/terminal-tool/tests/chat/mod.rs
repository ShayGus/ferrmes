//! A chat in a new folder, with the tool, a home and stand-ins for programs. `test-kit/terminal_oracle.py` describes the
//! fields of a chat and makes the same folder for Hermes.

use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use ferrmes_terminal_tool::{
    CommandRules, EnvMap, Host, Programs, Stop, SudoPrompt, SudoUser, TerminalTool,
};
use ferrmes_tools::approval::{
    ApprovalDecision, ApprovalGate, ApprovalRequest, ApprovalScope, ApprovalSource, Denial,
    EarlierApproval, HumanWaitClock,
};
use ferrmes_tools::json_fmt::{json_to_python_value, json_to_value, python_json};
use ferrmes_tools::traits::BoxFuture;
use ferrmes_tools::{Interrupt, ToolContext, ToolRegistration, WorkingDir};
use ferrmes_types::{Json, python_text};
use ferrmes_yaml::{Yaml, safe_load};
use regex::Regex;
use rusqlite::{Connection, types::ValueRef};
use serde_json::{Value, json};
use tempfile::TempDir;

pub type Failure = Box<dyn Error + Send + Sync>;

pub struct Chat {
    root: TempDir,
    pub terminal: Arc<TerminalTool>,
    pub tool: ToolRegistration,
    pub programs: Arc<Programs>,
    pub context: ToolContext,
    host: Arc<Mutex<Host>>,
    pub verdict: Verdict,
    people: BTreeMap<String, SudoUser>,
    /// The programs in the background, in the order of their starts.
    started: Mutex<Vec<String>>,
    /// The folder of each chat, by its `session_key` or else by its id, as in `session_cwd_key` of Hermes.
    folders: Mutex<BTreeMap<String, WorkingDir>>,
    first_folder: PathBuf,
}

fn locked<T>(value: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The answer that a case gives for the question for a permission.
#[derive(Clone)]
pub struct Verdict {
    answer: Arc<Mutex<Value>>,
    /// The user stops this turn while the question waits.
    stops: Arc<Mutex<Option<Interrupt>>>,
    pub waits: Arc<HumanWaitClock>,
}

/// The earlier permissions in an answer of Hermes.
fn earlier(answer: &Value) -> Option<Vec<EarlierApproval>> {
    let approvals = answer["pre_approved"].as_array()?.iter();
    let read = |approval: &Value| EarlierApproval {
        pattern_key: String::new(),
        description: approval["description"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
        scope: if approval["scope"] == "permanent" {
            ApprovalScope::Always
        } else {
            ApprovalScope::Session
        },
        rule: approval["rule"].as_str().map(str::to_owned),
    };
    Some(approvals.map(read).collect())
}

impl ApprovalGate for Verdict {
    fn check<'a>(&'a self, _request: &'a ApprovalRequest) -> BoxFuture<'a, ApprovalDecision> {
        if let Some(turn) = locked(&self.stops).take() {
            turn.stop(None);
        }
        let verdict = locked(&self.answer).clone();
        let text = |key: &str| verdict[key].as_str().map(str::to_owned);
        let is_on = |key: &str| verdict[key] == true;
        let decision = if let Some(earlier) = earlier(&verdict) {
            ApprovalDecision::Allow(ApprovalSource::Earlier(earlier))
        } else if is_on("user_approved") {
            ApprovalDecision::Allow(ApprovalSource::User(ApprovalScope::Once))
        } else if is_on("smart_approved") {
            ApprovalDecision::Allow(ApprovalSource::Smart)
        } else if verdict.is_null() || is_on("approved") {
            ApprovalDecision::Allow(ApprovalSource::NotNeeded)
        } else if verdict["status"] == "pending_approval" {
            ApprovalDecision::Stage {
                message: text("description").unwrap_or_default(),
            }
        } else {
            ApprovalDecision::Deny(Box::new(Denial {
                description: text("description"),
                user_summary: text("user_summary"),
                ..Denial::new(text("message").unwrap_or_default())
            }))
        };
        Box::pin(async { decision })
    }

    fn human_wait(&self) -> Option<&HumanWaitClock> {
        Some(&self.waits)
    }
}

impl CommandRules for Verdict {
    fn reason(&self, _command: &str) -> Option<String> {
        locked(&self.answer)["description"]
            .as_str()
            .map(str::to_owned)
    }

    fn are_equal(&self, _command: &str, _other: &str) -> bool {
        true
    }
}

/// How long the user needs for one password.
pub const TYPING: Duration = Duration::from_millis(50);

/// A user who types the passwords of a case.
struct Typed(Mutex<Vec<String>>);

impl SudoPrompt for Typed {
    fn password(&self, _command: &str) -> Result<String, Failure> {
        std::thread::sleep(TYPING);
        let mut passwords = locked(&self.0);
        if passwords.is_empty() {
            return Err("nobody expects this question".into());
        }
        Ok(passwords.remove(0))
    }
}

fn write(path: &Path, text: &str) -> std::io::Result<()> {
    fs::write(path, text)?;
    let mode = if text.starts_with("#!") { 0o755 } else { 0o644 };
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
}

/// A file of the oracle. A text with half of a surrogate pair has the form of [`python_text`].
pub fn read(file: &str) -> Result<Value, Box<dyn Error>> {
    let synth_key = ["sk", "proj", &"Ab3dEf6hIj9kLm2nOp5q".repeat(2)].join("-");
    let text = file.replace("<SYNTH_API_KEY>", &synth_key);
    Ok(json_to_python_value(&Json::parse(&text)?))
}

/// The arguments of a call as the model wrote them.
fn as_written(args: &str) -> Result<Json, Box<dyn Error>> {
    Ok(Json::parse(&python_text::with_backslashes(args))?)
}

/// The JSON text with a value for each sign that the oracle describes.
fn with_signs(value: &Value, root: &str) -> String {
    let text = value.to_string().replace("<root>", root);
    text.replace("<long>", &"x".repeat(140_000))
}

fn texts(value: &Value) -> Vec<String> {
    let texts = value.as_array().into_iter().flatten();
    texts.filter_map(Value::as_str).map(str::to_owned).collect()
}

fn pairs(value: &Value) -> impl Iterator<Item = (&String, &str)> {
    let pairs = value.as_object().into_iter().flatten();
    pairs.filter_map(|(name, value)| Some((name, value.as_str()?)))
}

/// A sign for each part that is new in each run.
pub fn shown_everywhere(text: &str) -> Result<String, regex::Error> {
    let mut text = text.to_owned();
    for (pattern, sign) in [
        (r"\bproc_[0-9a-f]+\b", "<id>"),
        (r#""pid": \d+"#, r#""pid": <pid>"#),
        (r"\bpid \d+", "pid <pid>"),
        (r"\bsession=[0-9a-f]{12}\b", "session=<id>"),
        (r"(/cache/terminal-output/)out-[\w-]+\.log", "${1}<file>"),
        (r"(/usr/bin/bash: line )\d+(:)", "${1}<line>${2}"),
        (
            r"\b\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(\.\d{6})?\+00:00",
            "<time>",
        ),
    ] {
        text = Regex::new(pattern)?.replace_all(&text, sign).into_owned();
    }
    Ok(text)
}

impl Chat {
    /// Makes the folder and the tool for a chat of `hermes/sessions.json`.
    pub fn open(session: &Value, programs: &Value) -> Result<Self, Box<dyn Error>> {
        // The error for half of a surrogate pair counts the characters of this path too.
        let root = tempfile::Builder::new()
            .prefix("chat-")
            .rand_bytes(8)
            .tempdir_in("/tmp")?;
        let path = root.path().canonicalize()?;
        let shown = path.to_string_lossy().into_owned();
        let session: Value = serde_json::from_str(&with_signs(session, &shown))?;
        let home = path.join("home");
        let hermes_home = home.join(".hermes");
        let work = path.join("work");
        let program = path.join("program");
        for folder in [&hermes_home, &work, &program, &path.join("bin")] {
            fs::create_dir_all(folder)?;
        }
        for folder in texts(&session["dirs"]) {
            fs::create_dir_all(path.join(folder))?;
        }
        let search = format!("{shown}/bin:/usr/bin:/bin");
        // The files of the system can change `PATH`. This one brings the stand-ins back to the front.
        write(&home.join(".profile"), &format!("export PATH={search}\n"))?;
        for name in texts(&session["programs"]) {
            let (stand_in, name) = name.split_once(':').unwrap_or((&name, &name));
            let text = programs[stand_in].as_str().ok_or("no such stand-in")?;
            write(&path.join("bin").join(name), text)?;
        }
        let config = session["config"].as_str().unwrap_or_default();
        write(&hermes_home.join("config.yaml"), config)?;
        for (name, text) in pairs(&session["files"]) {
            write(&path.join(name), text)?;
        }

        let mut env: EnvMap = [
            ("HOME", home.into_os_string()),
            ("HERMES_HOME", hermes_home.clone().into()),
            ("PATH", search.into()),
            ("LANG", "C.UTF-8".into()),
            ("TERMINAL_CWD", work.clone().into()),
        ]
        .map(|(name, value)| (name.into(), value))
        .into();
        env.extend(pairs(&session["env"]).map(|(name, value)| (name.into(), value.into())));
        let config = safe_load(config)?;
        let verdict = Verdict {
            answer: Arc::default(),
            stops: Arc::default(),
            waits: Arc::new(HumanWaitClock::new(Duration::from_secs(60))),
        };
        let mut host = Host::new(env, hermes_home.clone(), config.clone());
        host.program_dir = Some(program);
        let secrets = session["files"]["home/.hermes/.env"].as_str();
        host.secret_names = secrets
            .unwrap_or_default()
            .lines()
            .filter_map(|line| Some(line.split_once('=')?.0.to_owned()))
            .collect();
        host.rules = Some(Arc::new(verdict.clone()));
        host.plugin_secrets = texts(&session["plugin_secrets"]).into_iter().collect();
        let person = |typed| SudoUser::Present(Arc::new(Typed(Mutex::new(texts(typed)))));
        if session["sudo_answers"].is_array() {
            host.sudo_user = person(&session["sudo_answers"]);
        }
        let people = session["users"].as_object().into_iter().flatten();
        let people = people.map(|(name, typed)| (name.clone(), person(typed)));

        // `hermes chat` starts a chat in the folder of the settings, as it is written there.
        let named = config.get("terminal").and_then(|part| part.get("cwd"));
        let named = named.map(Yaml::to_text);
        let named = named.or_else(|| session["env"]["TERMINAL_CWD"].as_str().map(str::to_owned));
        let cwd = named
            .filter(|cwd| cwd.starts_with('~'))
            .map_or(work, PathBuf::from);
        let mut context = ToolContext::new(cwd.clone(), hermes_home);
        context.approval = Arc::new(verdict.clone());
        let limit = config
            .get("tool_output")
            .and_then(|part| part.get("max_bytes"));
        if let Some(limit) = limit.and_then(Yaml::to_integer) {
            context.output_limits.max_bytes = usize::try_from(limit)?;
        }
        let people = people.collect();
        let host = Arc::new(Mutex::new(host));
        let source = Arc::clone(&host);
        let tool = Arc::new(TerminalTool::new(move |_| locked(&source).clone()));
        Ok(Self {
            root,
            host,
            people,
            started: Mutex::default(),
            folders: Mutex::default(),
            first_folder: cwd,
            programs: tool.programs(),
            tool: tool.registration(),
            terminal: tool,
            context,
            verdict,
        })
    }

    /// Ends the tool. The folder stays until the caller drops it.
    pub fn close(self) -> TempDir {
        self.root
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.root.path().join(name)
    }

    /// The facts that can change between two calls. A command can write the config file.
    fn update_host(&self, call: &Value) -> Result<(), Box<dyn Error>> {
        let config = self.path("home/.hermes/config.yaml");
        let config = fs::read_to_string(config).unwrap_or_default();
        let config = safe_load(&config)?;
        let mut host = locked(&self.host);
        host.raw_config = config.clone();
        host.config = config;
        host.session_env = [
            ("platform", "HERMES_SESSION_PLATFORM"),
            ("session_key", "HERMES_SESSION_KEY"),
        ]
        .into_iter()
        .filter_map(|(key, name)| {
            let value = call["session"][key].as_str()?;
            Some((name.to_owned(), Some(value.to_owned())))
        })
        .collect();
        if let Some(user) = call["user"].as_str() {
            host.sudo_user = self.people.get(user).ok_or("no such user")?.clone();
        }
        Ok(())
    }

    /// The folder of the chat as a command shows it.
    fn shown_root(&self) -> std::io::Result<String> {
        let root = self.root.path().canonicalize()?;
        Ok(root.to_string_lossy().into_owned())
    }

    /// What the tool for programs in the background says about them.
    async fn look_at_programs(&self, call: &Value) -> Result<Option<Value>, Box<dyn Error>> {
        let started = locked(&self.started).clone();
        let programs: Vec<_> = started.iter().map(|id| self.programs.get(id)).collect();
        if let Some(number) = call["kill"].as_u64() {
            let program = programs.get(usize::try_from(number)?).cloned().flatten();
            let program = program.ok_or("no such program")?;
            let stop = tokio::task::spawn_blocking(move || program.stop()).await?;
            return Ok(Some(match stop {
                Stop::Killed => "killed".into(),
                Stop::AlreadyEnded => "already_exited".into(),
                Stop::Incomplete(_) => "error".into(),
            }));
        }
        if call["poll"] != true {
            return Ok(None);
        }
        let number_of_shell = Regex::new(r"(?m)^(\[\d+\]) \d+")?;
        let root = self.shown_root()?;
        let facts = programs.into_iter().map(|program| {
            program.map(|program| {
                let output = program.output().replace(&root, "<root>");
                json!([
                    program.exit_code(),
                    number_of_shell.replace_all(&output, "$1 <pid>")
                ])
            })
        });
        Ok(Some(json!(facts.collect::<Vec<_>>())))
    }

    /// The rows that a statement gives in the database for the checks of a project.
    fn rows(&self, statement: &str) -> rusqlite::Result<Value> {
        let path = self.path("home/.hermes/verification_evidence.db");
        let conn = Connection::open(path)?;
        let mut statement = conn.prepare(statement)?;
        let columns = statement.column_count();
        let rows = statement.query_map([], |row| {
            let values = (0..columns).map(|column| {
                Ok(match row.get_ref(column)? {
                    ValueRef::Null => Value::Null,
                    ValueRef::Integer(number) => number.into(),
                    ValueRef::Real(number) => number.into(),
                    ValueRef::Text(text) | ValueRef::Blob(text) => {
                        String::from_utf8_lossy(text).into()
                    }
                })
            });
            values.collect::<rusqlite::Result<Value>>()
        })?;
        rows.collect()
    }

    /// The answer of one call of a case, with a sign for each part that is new in each run.
    pub async fn answer(&self, call: &Value) -> Result<String, Box<dyn Error>> {
        if let Some(seconds) = call["pause"].as_f64() {
            tokio::time::sleep(Duration::from_secs_f64(seconds)).await;
        }
        if let Some(answer) = self.look_at_programs(call).await? {
            return Ok(python_json(&answer));
        }
        if call["limit_for_files"] == true {
            let shell = self.terminal.open_shell(&self.context)?;
            return Ok(python_json(&json!(shell.limit.as_secs_f64())));
        }
        let shown = self.shown_root()?;
        if let Some(statement) = call["sql"].as_str() {
            let rows = python_json(&self.rows(statement)?);
            return Ok(shown_everywhere(&rows.replace(&shown, "<root>"))?);
        }
        self.update_host(call)?;
        *locked(&self.verdict.answer) = call["verdict"].clone();
        let args = as_written(&with_signs(&call["args"], &shown))?;
        let mut context = self.context.clone();
        context.exact_args = args.to_object().map(Arc::new);
        context.interrupt = Interrupt::new();
        let id = call["id"].as_str().unwrap_or("chat");
        context.call_ids.session_id = Some(id.to_owned());
        let key = call["session"]["session_key"].as_str().unwrap_or(id);
        context.cwd = locked(&self.folders)
            .entry(key.to_owned())
            .or_insert_with(|| WorkingDir::new(self.first_folder.clone()))
            .clone();
        *locked(&self.verdict.stops) =
            (call["stop_at_question"] == true).then(|| context.interrupt.clone());
        if let Some(seconds) = call["stop_after"].as_f64() {
            let interrupt = context.interrupt.clone();
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_secs_f64(seconds)).await;
                interrupt.stop(None);
            });
        }
        let answer = self
            .tool
            .handler
            .execute(json_to_value(&args), &context)
            .await?;
        let answer = answer.as_text().ok_or("no text")?.replace(&shown, "<root>");
        let started = Regex::new(r#""session_id": "(proc_[0-9a-f]+)""#)?;
        let started = started.captures(&answer).map(|found| found[1].to_owned());
        locked(&self.started).extend(started);
        Ok(shown_everywhere(&answer)?)
    }
}
