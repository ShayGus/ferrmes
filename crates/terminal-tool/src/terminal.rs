//! The tool itself: from the arguments of the model to the answer.
//!
//! The order of the checks and their texts are the ones of `tools/terminal_tool.py` of Hermes Agent v1.0.8 (MIT, see
//! `test-kit/HERMES-LICENSE`).

use std::error::Error;
use std::fmt;
use std::io;
use std::path::PathBuf;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use ferrmes_tools::ToolContext;
use ferrmes_tools::approval::{
    ApprovalDecision, ApprovalGate, ApprovalKind, ApprovalRequest, ApprovalScope, ApprovalSource,
    EarlierApproval, HumanWaitClock,
};
use ferrmes_tools::json_fmt::python_json;
use ferrmes_tools::registry::{CheckFn, ToolRegistration, tool_error, tool_result};
use ferrmes_tools::traits::{BoxFuture, ToolError, ToolHandler, ToolOutput};
use ferrmes_types::{python_text, str_repr};
use ferrmes_yaml::Yaml;
use serde_json::{Value, json};

use crate::answer::{Fields, Finished, NOT_RUN, failure};
use crate::background::{Cause, Started};
use crate::child_env::{KeyRules, Passthrough};
use crate::errors::{class_of, no_slice_of_map, no_whole_number, traceback, type_error};
use crate::guidance::{
    foreground_advice, needs_pipe, refusal_of_sign, without_last_sign, workdir_refusal,
};
use crate::home::apply_scratch;
use crate::host::{CommandRules, Host};
use crate::lifecycle_guard;
use crate::loggers;
use crate::programs::{Launch, Program, Programs, grace_of};
use crate::request::{Background, Notice, Request, is_true, schema};
use crate::settings::bridge;
use crate::shell::{CallFacts, Order, Shell, TimeLimit};
use crate::shells::{Lease, Shells};
use crate::skill_lock;
use crate::sudo::{self, SudoPrompt, SudoUser, TypedPasswords};

const DEFAULT_MAX_FOREGROUND: i64 = 600;
const DEFAULT_REASON: &str = "flagged as dangerous";
/// The waits before the next try of a command that could not start.
const RETRY_WAITS: [Duration; 3] = [
    Duration::from_secs(2),
    Duration::from_secs(4),
    Duration::from_secs(8),
];
const STOP_PAUSE: Duration = Duration::from_millis(100);
/// The executor waits 3 seconds for the answer of a tool after a stop. This is longer.
const AFTER_STOP: Duration = Duration::from_secs(4);
/// How often the tool looks for shells that no command used for a while.
const SWEEP_PAUSE: Duration = Duration::from_mins(1);
/// The log shows this many signs of a command, a folder or the key of a chat.
const SHOWN_SIGNS: usize = 200;
const SHOWN_KEY: usize = 8;

type HostSource = Arc<dyn Fn(Option<&ToolContext>) -> Host + Send + Sync>;

/// The tool `terminal`. It keeps the shells and the programs in the background.
///
/// A shell belongs to the key of a chat, `HERMES_SESSION_KEY` in [`Host::session_env`], and not to the id of the
/// session: `/new` gives a chat a new id and keeps its exports. All calls without a key share one shell. The folder of a
/// chat, `ToolContext::cwd`, must follow the same key, and without a key the id of the session.
pub struct TerminalTool {
    pub(crate) host: HostSource,
    max_foreground: i64,
    typed_passwords: Arc<TypedPasswords>,
    pub(crate) passthrough: Passthrough,
    shells: Shells,
    programs: Arc<Programs>,
    sweep_pause: Duration,
    /// The end of the tool drops the sender, and that ends the thread behind it.
    sweeper: OnceLock<mpsc::Sender<()>>,
}

impl fmt::Debug for TerminalTool {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TerminalTool")
            .field("shells", &self.shells)
            .field("programs", &self.programs)
            .finish_non_exhaustive()
    }
}

/// The shell of a chat, for a tool that is not the terminal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenShell {
    /// A new shell has another name.
    pub name: String,
    /// How long a command may run whose tool gives it no limit. The first command of the shell decides it.
    pub limit: Duration,
}

/// The settings of one call.
struct Settings {
    backend: String,
    limit: TimeLimit,
    keeps_exports: bool,
}

/// A command that passed the checks before the question for a permission.
struct Job {
    host: Host,
    keys: KeyRules,
    settings: Settings,
    lease: Lease,
    /// In the form of [`python_text`].
    command: String,
    cwd: String,
    /// Whether the model named the folder.
    has_workdir: bool,
    limit: TimeLimit,
    background: Option<(Background, Cause)>,
}

/// The answer for a command that must not run, as JSON.
type Refused = String;

fn refused(fields: Fields) -> Refused {
    tool_result(&fields.into())
}

/// The answer for an error that stops a call, as Hermes gives it for an exception.
fn broken(ctx: &ToolContext, error: &io::Error) -> Refused {
    let traceback = traceback(error);
    tracing::error!(
        target: loggers::TOOL,
        { python.details = ctx.secrets.redact(&traceback) },
        "terminal_tool exception:"
    );
    let text = ctx.redact_error(&format!("Failed to execute command: {error}"));
    let mut fields = failure(text, NOT_RUN, None);
    let traceback = ctx.redact_error(&traceback);
    fields.insert("traceback".to_owned(), traceback.into());
    fields.insert("status".to_owned(), "error".into());
    refused(fields)
}

/// The start of a text for the log, with the known secrets hidden. The log itself hides what looks like a key, and it
/// takes no line with half of a surrogate pair.
fn shown(ctx: &ToolContext, text: &str) -> String {
    let start: String = text.chars().take(SHOWN_SIGNS).collect();
    ctx.secrets.redact(&start)
}

/// The name of the type in Python.
fn type_name(value: &Value) -> &'static str {
    match value {
        Value::Null => "NoneType",
        Value::Bool(_) => "bool",
        Value::Number(number) if number.is_f64() => "float",
        Value::Number(_) => "int",
        Value::String(_) => "str",
        Value::Array(_) => "list",
        Value::Object(_) => "dict",
    }
}

/// `repr(value)` of Python, for a value whose texts are in the form of [`python_text`].
fn repr(value: &Value) -> String {
    match value {
        Value::Null => "None".to_owned(),
        Value::Bool(true) => "True".to_owned(),
        Value::Bool(false) => "False".to_owned(),
        Value::Number(_) => python_json(value),
        Value::String(text) => python_text::repr(text),
        Value::Array(items) => {
            let items: Vec<String> = items.iter().map(repr).collect();
            format!("[{}]", items.join(", "))
        }
        Value::Object(fields) => {
            let fields = fields.iter();
            let fields: Vec<String> = fields
                .map(|(name, value)| format!("{}: {}", python_text::repr(name), repr(value)))
                .collect();
            format!("{{{}}}", fields.join(", "))
        }
    }
}

fn whole_number(text: &str) -> Option<i64> {
    Yaml::Text(text.to_owned()).to_integer()
}

fn setting_number(host: &Host, name: &str, default: i64) -> io::Result<i64> {
    let Some(text) = host.variable(name) else {
        return Ok(default);
    };
    whole_number(&text).ok_or_else(|| {
        let error = format!(
            "Invalid value for {name}: {} (expected integer). Check ~/.hermes/.env or environment variables.",
            str_repr(text.as_str())
        );
        no_whole_number(&error, &text)
    })
}

/// How long a shell stays without a command.
fn lifetime(host: &Host) -> io::Result<Duration> {
    let seconds = setting_number(host, "TERMINAL_LIFETIME_SECONDS", 300)?;
    Ok(Duration::from_secs(
        u64::try_from(seconds).unwrap_or_default(),
    ))
}

impl Settings {
    /// Reads the `TERMINAL_*` variables. The error is the exception in Hermes.
    fn read(host: &Host) -> io::Result<Self> {
        let seconds = setting_number(host, "TERMINAL_TIMEOUT", 180)?;
        lifetime(host)?;
        Ok(Self {
            backend: host
                .variable("TERMINAL_ENV")
                .unwrap_or_else(|| "local".to_owned()),
            limit: TimeLimit::from_seconds(seconds),
            keeps_exports: host
                .variable("TERMINAL_LOCAL_PERSISTENT")
                .is_none_or(|text| matches!(text.to_lowercase().as_str(), "true" | "1" | "yes")),
        })
    }
}

/// The time that the model gives, or nothing when it gives none.
fn requested_limit(ctx: &ToolContext, value: Option<&Value>) -> Result<Option<TimeLimit>, Refused> {
    let Some(value) = value else {
        return Ok(None);
    };
    let shown = match value {
        // The type `bool` is a kind of number in Python.
        Value::Bool(false) => "False".to_owned(),
        value => {
            let Some(limit) = TimeLimit::from_json(value) else {
                let name = type_name(value);
                let error = type_error(&format!(
                    "'<=' not supported between instances of '{name}' and 'int'"
                ));
                return Err(broken(ctx, &error));
            };
            if limit.seconds > 0.0 {
                return Ok(Some(limit));
            }
            limit.shown
        }
    };
    Err(tool_error(&format!(
        "timeout must be a positive number of seconds (got {shown})."
    )))
}

impl TerminalTool {
    /// `host` gives the facts for one call. Without a call it gives the ones of the start of the program.
    #[must_use]
    pub fn new(host: impl Fn(Option<&ToolContext>) -> Host + Send + Sync + 'static) -> Self {
        let name = "TERMINAL_MAX_FOREGROUND_TIMEOUT";
        let text = host(None).variable(name).filter(|text| !text.is_empty());
        let max_foreground = text.map_or(DEFAULT_MAX_FOREGROUND, |text| {
            whole_number(&text).unwrap_or_else(|| {
                tracing::warn!(
                    target: loggers::TOOL,
                    "Invalid value for {name}: {} (expected integer). Falling back to {DEFAULT_MAX_FOREGROUND}.",
                    str_repr(text.as_str())
                );
                DEFAULT_MAX_FOREGROUND
            })
        });
        let host: HostSource = Arc::new(host);
        let for_stops = Arc::clone(&host);
        Self {
            host,
            max_foreground,
            typed_passwords: Arc::default(),
            passthrough: Passthrough::default(),
            shells: Shells::default(),
            programs: Arc::new(Programs::new(Arc::new(move || grace_of(&for_stops(None))))),
            sweep_pause: SWEEP_PAUSE,
            sweeper: OnceLock::new(),
        }
    }

    /// The programs in the background that the chat with this `HERMES_SESSION_KEY` started and that still run.
    #[must_use]
    pub fn programs_of(&self, session_key: &str) -> Vec<Arc<Program>> {
        self.programs.running_in(&shell_of(session_key))
    }

    /// The programs in the background, for the tool that manages them.
    #[must_use]
    pub fn programs(&self) -> Arc<Programs> {
        Arc::clone(&self.programs)
    }

    /// Opens the shell of this chat, or keeps it open. In Hermes each tool for files does this, so the profile of the user
    /// counts as it was at the first of them.
    ///
    /// # Errors
    ///
    /// The text of the error of Python for a setting of the terminal that is no number. Also another backend: the files of
    /// this computer are not the ones that the user means.
    pub fn open_shell(&self, ctx: &ToolContext) -> Result<OpenShell, String> {
        let host = self.facts(Some(ctx));
        let settings = Settings::read(&host).map_err(|error| error.to_string())?;
        if settings.backend != "local" {
            return Err(missing_backend(&settings));
        }
        Ok(
            self.in_shell(ctx, &host, &settings, |shell, _, _| OpenShell {
                name: shell.id().to_owned(),
                limit: shell.limit().duration(),
            }),
        )
    }

    /// The script around a command in `cwd`, from its start up to the first letter of the command. `None` without a shell.
    ///
    /// Python counts from there to a character that it cannot write, and bash counts the line of its own messages. So a tool
    /// that says what Hermes says needs this script.
    #[must_use]
    pub fn script_before_command(&self, ctx: &ToolContext, cwd: &str) -> Option<String> {
        let host = self.facts(Some(ctx));
        let settings = Settings::read(&host).ok()?;
        self.in_shell(ctx, &host, &settings, |shell, facts, _| {
            shell.before_command(facts, cwd).ok()
        })
    }

    /// Whether the settings let commands run on this computer (`check_terminal_requirements`). In Hermes the tools for files
    /// have a check with the same answer.
    #[must_use]
    pub fn check(self: &Arc<Self>) -> CheckFn {
        let tool = Arc::clone(self);
        Arc::new(move || match Settings::read(&tool.facts(None)) {
            Ok(settings) => settings.backend == "local",
            Err(error) => {
                tracing::error!(target: loggers::TOOL, "Terminal requirements check failed: {error}");
                false
            }
        })
    }

    /// The variables that a command of this chat finds, with the ones that its shell got from the profile of the user and
    /// from earlier commands. A program that another tool starts gets the same ones. `None` without a shell.
    #[must_use]
    pub fn environment(&self, ctx: &ToolContext) -> Option<Vec<(String, String)>> {
        let host = self.facts(Some(ctx));
        let settings = Settings::read(&host).ok()?;
        let outcome = self.in_shell(ctx, &host, &settings, |shell, facts, cwd| {
            let order = Order {
                command: "env -0",
                cwd,
                limit: &settings.limit,
                falls_back: true,
                max_chars: usize::MAX / 8,
                secrets: Arc::default(),
                sudo: &self.sudo_access(&host, ctx),
            };
            shell.run(facts, &order).ok()
        })?;
        let variables = outcome.output.split('\0');
        let variables = variables.filter_map(|variable| variable.split_once('='));
        let variables: Vec<_> = variables
            // The shell sets this one for each program.
            .filter(|(name, _)| *name != "_")
            .map(|(name, value)| (name.to_owned(), value.to_owned()))
            .collect();
        (outcome.code == 0).then_some(variables)
    }

    /// Runs `work` with the shell of the chat, its facts and the folder of the chat.
    fn in_shell<T>(
        &self,
        ctx: &ToolContext,
        host: &Host,
        settings: &Settings,
        work: impl FnOnce(&Shell, &CallFacts<'_>, &str) -> T,
    ) -> T {
        self.start_sweeper();
        let lease = self.shells.lease(&shell_key(host));
        let facts = CallFacts {
            host,
            keys: &KeyRules::new(host, &self.passthrough),
            is_stopped: &|| ctx.is_cancelled(),
        };
        let cwd = chat_folder(ctx, host);
        let shell = open_shell(&lease, &facts, &cwd, settings, &settings.limit);
        work(shell, &facts, &cwd)
    }

    /// The tool for the registry.
    #[must_use]
    pub fn registration(self: &Arc<Self>) -> ToolRegistration {
        let tool = Arc::clone(self);
        let for_floor = Arc::clone(self);
        let schema = schema(tool.max_foreground);
        let mut registration =
            ToolRegistration::new("terminal", "terminal", schema, Arc::new(Handler(tool)));
        "💻".clone_into(&mut registration.emoji);
        registration.max_result_size_chars = Some(100_000.0);
        registration.compat_args = ["code", "notify_on_complete", "watch_patterns"]
            .map(str::to_owned)
            .into();
        registration.check_fn = Some(self.check());
        registration.deadline_floor = Some(Arc::new(move |args| for_floor.blocking_seconds(args)));
        registration
    }

    fn facts(&self, ctx: Option<&ToolContext>) -> Host {
        facts(&self.host, ctx)
    }

    /// Starts the thread that closes quiet shells, with the first command.
    fn start_sweeper(&self) {
        self.sweeper.get_or_init(|| {
            let (sender, receiver) = mpsc::channel();
            let (host, shells) = (Arc::clone(&self.host), self.shells.clone());
            // The thread must not be an owner of the programs, whose last owner stops them.
            let programs = Arc::downgrade(&self.programs);
            let pause = self.sweep_pause;
            let sweep = move || {
                while receiver.recv_timeout(pause) == Err(RecvTimeoutError::Timeout) {
                    let Some(programs) = programs.upgrade() else {
                        return;
                    };
                    match lifetime(&facts(&host, None)) {
                        Ok(lifetime) => shells.close_idle(lifetime, &programs),
                        Err(error) => {
                            tracing::warn!(target: loggers::TOOL, "Error in cleanup thread: {error}");
                        }
                    }
                }
            };
            let thread = thread::Builder::new().name("terminal-cleanup".to_owned());
            if let Err(error) = thread.spawn(sweep) {
                tracing::warn!(target: loggers::TOOL, "Error in cleanup thread: {error}");
            }
            sender
        });
    }

    /// How long a call blocks. A program in the background does not block it.
    fn blocking_seconds(&self, args: &Value) -> Option<f64> {
        let request = Request::read(args).ok()?;
        if request.background.is_some() {
            return None;
        }
        #[expect(
            clippy::cast_precision_loss,
            reason = "a limit of this size is not a number of seconds that anybody waits"
        )]
        let as_seconds = |number: i64| number as f64;
        let requested = match &request.timeout {
            // The call itself refuses a number in a text. Hermes reads it here all the same.
            Some(Value::String(text)) => whole_number(text).map(as_seconds),
            Some(value) => TimeLimit::from_json(value).map(|limit| limit.seconds.trunc()),
            None => None,
        };
        let seconds = requested.unwrap_or(0.0);
        let most = as_seconds(self.max_foreground);
        if seconds > most {
            None
        } else if seconds > 0.0 {
            Some(seconds)
        } else {
            let settings = Settings::read(&self.facts(None)).ok()?;
            Some(settings.limit.seconds)
        }
    }

    /// Checks everything before the question for a permission, and opens the shell of the chat.
    fn plan(&self, request: Request, ctx: &ToolContext) -> Result<Job, Refused> {
        let Value::String(mut command) = request.command else {
            let name = type_name(&request.command);
            tracing::warn!(
                target: loggers::TOOL,
                "Rejected invalid terminal command value: {name}"
            );
            let error = format!("Invalid command: expected string, got {name}");
            return Err(refused(failure(error, NOT_RUN, Some("error"))));
        };
        let host = self.facts(Some(ctx));
        let settings = Settings::read(&host).map_err(|error| broken(ctx, &error))?;
        let requested = requested_limit(ctx, request.timeout.as_ref())?;
        let background = match request.background {
            Some(wishes) => Some((wishes, Cause::Asked)),
            None => {
                self.moves_to_background(&mut command, requested.as_ref(), host.rules.as_deref())?
            }
        };
        if settings.backend != "local" {
            let error = ctx.redact_error(&format!(
                "Terminal tool disabled: environment creation failed ({})",
                missing_backend(&settings)
            ));
            return Err(refused(failure(error, NOT_RUN, Some("disabled"))));
        }

        self.start_sweeper();
        let lease = self.shells.lease(&shell_key(&host));
        let keys = KeyRules::new(&host, &self.passthrough);
        let facts = CallFacts {
            host: &host,
            keys: &keys,
            is_stopped: &|| ctx.is_cancelled(),
        };
        let chat_cwd = chat_folder(ctx, &host);
        let limit = requested.as_ref().unwrap_or(&settings.limit);
        let shell = open_shell(&lease, &facts, &chat_cwd, &settings, limit);
        let pre_guard_cwd = resolve_guard_cwd(
            &host,
            &chat_cwd,
            request.workdir.as_ref().and_then(Value::as_str),
        );
        if let Some(error) =
            lifecycle_guard::gateway_lifecycle_block(&host, &command, &pre_guard_cwd)
        {
            return Err(refused(failure(error, 1, Some("error"))));
        }
        let cwd = match &request.workdir {
            None => chat_cwd,
            Some(workdir) => {
                let blocked = |error: String| {
                    let shown_folder = match workdir {
                        Value::String(workdir) => shown(ctx, workdir),
                        other => shown(ctx, &repr(other)),
                    };
                    tracing::warn!(
                        target: loggers::TOOL,
                        "Blocked dangerous workdir: {shown_folder} (command: {})",
                        shown(ctx, &command)
                    );
                    refused(failure(error, NOT_RUN, Some("blocked")))
                };
                match workdir_text(workdir).map_err(|error| broken(ctx, &error))? {
                    Workdir::Refused(error) => return Err(blocked(error)),
                    Workdir::Folder(folder) => {
                        check_workdir(folder, shell, &host)?;
                        folder.to_owned()
                    }
                }
            }
        };
        if let Some(reason) = skill_lock::command_refusal(&host, &command, &pre_guard_cwd) {
            tracing::warn!(
                target: loggers::TOOL,
                "Blocked write to a locked skill (command: {})",
                shown(ctx, &command)
            );
            return Err(refused(failure(
                format!("Blocked: {reason}"),
                1,
                Some("blocked"),
            )));
        }
        Ok(Job {
            limit: requested.unwrap_or_else(|| settings.limit.clone()),
            has_workdir: request.workdir.is_some(),
            host,
            keys,
            settings,
            lease,
            command,
            cwd,
            background,
        })
    }

    /// Finds a command that must not run in the foreground.
    fn moves_to_background(
        &self,
        command: &mut String,
        limit: Option<&TimeLimit>,
        rules: Option<&dyn CommandRules>,
    ) -> Result<Option<(Background, Cause)>, Refused> {
        // The permission is for the command that runs. Without the rules nobody can say that both forms need the same.
        let converted = without_last_sign(command)
            .filter(|other| rules.is_some_and(|rules| rules.are_equal(command, other)));
        if let Some(converted) = converted {
            *command = converted;
            return Ok(Some((Background::default(), Cause::Converted)));
        }
        if let Some(advice) = foreground_advice(command) {
            return Err(refused(failure(advice, NOT_RUN, Some("error"))));
        }
        #[expect(
            clippy::cast_precision_loss,
            reason = "a limit of this size is not a number of seconds that anybody waits"
        )]
        let is_too_long = |limit: &&TimeLimit| limit.seconds > self.max_foreground as f64;
        Ok(limit.filter(is_too_long).map(|limit| {
            let wishes = Background {
                wants_notice: Notice::AtEnd,
                ..Background::default()
            };
            let cause = Cause::TooLong {
                requested: limit.shown.clone(),
                most: self.max_foreground,
            };
            (wishes, cause)
        }))
    }

    fn sudo_access(&self, host: &Host, ctx: &ToolContext) -> sudo::Access {
        let user = match &host.sudo_user {
            SudoUser::Present(prompt) => SudoUser::Present(Arc::new(CountedPrompt {
                prompt: Arc::clone(prompt),
                gate: Arc::clone(&ctx.approval),
            })),
            other => other.clone(),
        };
        sudo::Access::new(host, &self.typed_passwords, user)
    }

    fn run(&self, job: &Job, ctx: &ToolContext, approval: Option<String>) -> Fields {
        match &job.background {
            Some((wishes, cause)) => self.start(job, wishes, cause, ctx, approval),
            None => self.run_and_wait(job, ctx, approval),
        }
    }

    fn start(
        &self,
        job: &Job,
        wishes: &Background,
        cause: &Cause,
        ctx: &ToolContext,
        approval: Option<String>,
    ) -> Fields {
        let lost_terminal = wishes.wants_terminal && needs_pipe(&job.command);
        let launch = Launch {
            command: &job.command,
            cwd: &job.cwd,
            shell: job.lease.key(),
            wants_terminal: wishes.wants_terminal && !lost_terminal,
        };
        if launch.wants_terminal && python_text::encode_error(&job.command).is_some() {
            // The library of Hermes for terminals makes the new process before Python looks at the command. That process
            // does not end, and the call waits for it until its time is over.
            wait_for_end_of_call(ctx);
        }
        match self
            .programs
            .start(&job.host, &job.keys, &ctx.secrets, &launch)
        {
            Ok(program) => Started {
                command: &job.command,
                cwd: &job.cwd,
                wishes,
                cause,
                lost_terminal,
                approval,
            }
            .answer(&program),
            Err(error) => {
                let text = format!("Failed to start background process: {error}");
                failure(ctx.redact_error(&text), NOT_RUN, None)
            }
        }
    }

    fn run_and_wait(&self, job: &Job, ctx: &ToolContext, approval: Option<String>) -> Fields {
        let facts = CallFacts {
            host: &job.host,
            keys: &job.keys,
            is_stopped: &|| ctx.is_cancelled(),
        };
        let shell = open_shell(&job.lease, &facts, &job.cwd, &job.settings, &job.limit);
        let access = self.sudo_access(&job.host, ctx);
        let mut waits = RETRY_WAITS.iter().enumerate();
        let (cwd, outcome) = loop {
            // Another call of the chat can move the folder in the meantime.
            let cwd = if job.has_workdir {
                job.cwd.clone()
            } else {
                chat_folder(ctx, &job.host)
            };
            let order = Order {
                command: &job.command,
                cwd: &cwd,
                limit: &job.limit,
                falls_back: !job.has_workdir,
                max_chars: ctx.output_limits.max_bytes,
                secrets: Arc::clone(&ctx.secrets),
                sudo: &access,
            };
            let error = match shell.run(&facts, &order) {
                Ok(outcome) => break (cwd, outcome),
                Err(error) => error,
            };
            if error.to_string().to_lowercase().contains("timeout") {
                let text = format!("Command timed out after {} seconds", job.limit.shown);
                return failure(text, 124, None);
            }
            let text = format!("{}: {error}", class_of(&error));
            let next = waits.next();
            let facts = format!(
                "Command: {} - Error: {} - Task: {}, Backend: local",
                shown(ctx, &job.command),
                ctx.secrets.redact(&text),
                job.lease.key()
            );
            let Some((number, wait)) = next else {
                tracing::error!(
                    target: loggers::TOOL,
                    "Execution failed after {} retries - {facts}",
                    RETRY_WAITS.len()
                );
                let text = ctx.redact_error(&format!("Command execution failed: {text}"));
                return failure(text, NOT_RUN, None);
            };
            tracing::warn!(
                target: loggers::TOOL,
                "Execution error, retrying in {}s (attempt {}/{}) - {facts}",
                wait.as_secs(),
                number + 1,
                RETRY_WAITS.len()
            );
            sleep_until_stop(*wait, ctx);
        };
        if !job.has_workdir
            && let Some(cwd) = &outcome.cwd
        {
            ctx.cwd.set(PathBuf::from(cwd));
        }
        Finished {
            command: &job.command,
            cwd: &cwd,
            outcome,
            sudo: &access,
            approval,
        }
        .answer(ctx, &job.host)
    }
}

impl Drop for TerminalTool {
    fn drop(&mut self) {
        // The files of a shell go away with it. The thread that closes quiet shells must not log one of them again.
        drop(self.sweeper.take());
        self.shells.close_all();
    }
}

fn sleep_until_stop(wait: Duration, ctx: &ToolContext) {
    let end = Instant::now() + wait;
    while Instant::now() < end && !ctx.is_cancelled() {
        thread::sleep(STOP_PAUSE.min(end.saturating_duration_since(Instant::now())));
    }
}

/// Waits until a stop or the end of the time for this call, and then until nobody waits for its answer any more.
fn wait_for_end_of_call(ctx: &ToolContext) {
    while !ctx.is_cancelled() {
        thread::sleep(STOP_PAUSE);
    }
    thread::sleep(AFTER_STOP);
}

fn facts(host: &HostSource, ctx: Option<&ToolContext>) -> Host {
    let mut host = host(ctx);
    // Hermes names its temporary folder at its start, before it reads the settings.
    let mut env = host.env.clone();
    apply_scratch(&host, &mut env);
    host.env = env;
    bridge(&mut host);
    host
}

/// The key of the shell for the chat of this call.
fn shell_key(host: &Host) -> String {
    match host.session_value("HERMES_SESSION_KEY") {
        Some(key) if !key.is_empty() => shell_of(&key),
        _ => "default".to_owned(),
    }
}

fn shell_of(session_key: &str) -> String {
    format!("session:{session_key}")
}

/// The folder of the chat. The first one comes from a setting, which can start with `~`.
fn chat_folder(ctx: &ToolContext, host: &Host) -> String {
    let folder = ctx.cwd.get();
    let folder = host.expand_user(&folder.to_string_lossy());
    folder.to_string_lossy().into_owned()
}

/// Resolves the working directory used by pre-execution guards (`_resolve_command_cwd`).
fn resolve_guard_cwd(host: &Host, default_cwd: &str, workdir: Option<&str>) -> String {
    let Some(workdir) = workdir.filter(|w| !w.is_empty()) else {
        return default_cwd.to_owned();
    };
    let expanded = host.expand_user(workdir);
    if expanded.is_absolute() {
        expanded.to_string_lossy().into_owned()
    } else {
        PathBuf::from(default_cwd)
            .join(expanded)
            .to_string_lossy()
            .into_owned()
    }
}

fn open_shell<'a>(
    lease: &'a Lease,
    facts: &CallFacts<'_>,
    cwd: &str,
    settings: &Settings,
    limit: &TimeLimit,
) -> &'a Shell {
    lease.shell(|| {
        let key: String = lease.key().chars().take(SHOWN_KEY).collect();
        tracing::info!(
            target: loggers::TOOL,
            "Creating new local environment for task {key}..."
        );
        let shell = Shell::open(facts, cwd, settings.keeps_exports, limit);
        tracing::info!(target: loggers::TOOL, "local environment ready for task {key}");
        shell
    })
}

/// The folder that a model names, after the look at its letters.
enum Workdir<'a> {
    Folder(&'a str),
    /// The text for the model.
    Refused(String),
}

/// A value that is no text runs through the same check in Python, item by item.
fn workdir_text(value: &Value) -> io::Result<Workdir<'_>> {
    let name = type_name(value);
    let items: Vec<Value> = match value {
        Value::String(folder) => {
            return Ok(workdir_refusal(folder).map_or(Workdir::Folder(folder), Workdir::Refused));
        }
        Value::Array(items) => items.clone(),
        Value::Object(fields) => fields.keys().cloned().map(Value::String).collect(),
        _ => return Err(type_error(&format!("'{name}' object is not iterable"))),
    };
    // Hermes writes the start of the folder in its log before it answers, and a `dict` has no start.
    let refused = |text| match value {
        Value::Object(_) => Err(no_slice_of_map()),
        _ => Ok(Workdir::Refused(text)),
    };
    for item in &items {
        if !is_true(Some(item)) {
            return refused(refusal_of_sign(&repr(item)));
        }
        let Value::String(item) = item else {
            return Err(type_error(&format!(
                "ord() expected string of length 1, but {} found",
                type_name(item)
            )));
        };
        let length = python_text::to_python(item).code_points().count();
        if length > 1 {
            return Err(type_error(&format!(
                "ord() expected a character, but string of length {length} found"
            )));
        }
        if let Some(refusal) = workdir_refusal(item) {
            return refused(refusal);
        }
    }
    Err(type_error(&format!(
        "expected str, bytes or os.PathLike object, not {name}"
    )))
}

fn missing_backend(settings: &Settings) -> String {
    let name = str_repr(settings.backend.as_str());
    format!("ferrmes has no terminal backend {name} yet")
}

/// A folder that the model names is never swapped for another one. `rm -f ./*` in the wrong folder would be a loss.
fn check_workdir(workdir: &str, shell: &Shell, host: &Host) -> Result<(), Refused> {
    if shell.usable_cwd(host, workdir).1.is_some() {
        let error = format!(
            "workdir {workdir} does not exist or is not accessible; the command did not run. \
             Create it first or pass an existing directory."
        );
        let mut fields = failure(error, 126, Some("error"));
        fields.insert("executed".to_owned(), json!(false));
        return Err(refused(fields));
    }
    Ok(())
}

/// How a command got its permission.
struct Permission {
    /// The words about it for the answer.
    note: Option<String>,
    /// The user answered the question of this call.
    is_from_user: bool,
}

impl Job {
    async fn ask(&self, ctx: &ToolContext, args: Value) -> Result<Permission, Refused> {
        const UNKNOWN: &str = "command flagged";
        let request = ApprovalRequest {
            call_ids: ctx.call_ids.clone(),
            tool_name: "terminal".to_owned(),
            kind: ApprovalKind::DangerousCommand {
                command: self.command.clone(),
                workdir: Some(PathBuf::from(&self.cwd)),
                // The gate looks at the command with its own rules.
                pattern_keys: Vec::new(),
                description: UNKNOWN.to_owned(),
            },
            args,
        };
        let reason = || {
            let rules = self.host.rules.as_deref();
            rules
                .and_then(|rules| rules.reason(&self.command))
                .unwrap_or_else(|| DEFAULT_REASON.to_owned())
        };
        match ctx.approval.check(&request).await {
            ApprovalDecision::Allow(source) => Ok(Permission {
                is_from_user: matches!(source, ApprovalSource::User(_)),
                note: match source {
                    ApprovalSource::NotNeeded => None,
                    ApprovalSource::User(_) => Some(format!(
                        "Command required approval ({}) and was approved by the user.",
                        reason()
                    )),
                    ApprovalSource::Smart => Some(format!(
                        "Command was flagged ({}) and auto-approved by smart approval.",
                        reason()
                    )),
                    ApprovalSource::Earlier(earlier) => earlier_note(&earlier),
                },
            }),
            ApprovalDecision::Stage { message } => {
                let description = if message.is_empty() {
                    UNKNOWN
                } else {
                    &message
                };
                let mut fields = failure("", NOT_RUN, Some("pending_approval"));
                for (name, value) in [
                    ("approval_pending", json!(true)),
                    ("command", python_text::shown(&self.command).into()),
                    ("description", description.into()),
                    ("pattern_key", "".into()),
                    ("smart_denied", json!(false)),
                    ("allow_permanent", json!(true)),
                ] {
                    fields.insert(name.to_owned(), value);
                }
                Err(refused(fields))
            }
            ApprovalDecision::Deny(denial) => {
                let message = if denial.message.is_empty() {
                    format!(
                        "Command denied: {}. Use the approval prompt to allow it, or rephrase the command.",
                        denial.description.as_deref().unwrap_or(UNKNOWN)
                    )
                } else {
                    denial.message
                };
                let mut fields = failure(message, NOT_RUN, Some("blocked"));
                if let Some(summary) = denial.user_summary.filter(|text| !text.is_empty()) {
                    fields.insert("user_summary".to_owned(), summary.into());
                }
                Err(refused(fields))
            }
        }
    }
}

/// Tells that earlier answers of the user cover the command (`preapproval_note` in `approval/provenance.py`).
fn earlier_note(earlier: &[EarlierApproval]) -> Option<String> {
    if earlier.is_empty() {
        return None;
    }
    let mut reasons: Vec<String> = Vec::new();
    for approval in earlier {
        let words = match (&approval.rule, approval.scope) {
            (Some(rule), _) => format!("the command_allowlist entry `{rule}` in config.yaml"),
            (None, ApprovalScope::Always) => {
                "an 'always' approval the user saved earlier".to_owned()
            }
            (None, ApprovalScope::Session | ApprovalScope::Once) => {
                "an approval the user gave earlier in this session".to_owned()
            }
        };
        let reason = if earlier.len() > 1 {
            format!("{}: {words}", approval.description)
        } else {
            words
        };
        if !reasons.contains(&reason) {
            reasons.push(reason);
        }
    }
    let flagged: Vec<&str> = earlier
        .iter()
        .map(|approval| approval.description.as_str())
        .collect();
    Some(format!(
        "Command was flagged ({}) and auto-approved by {}.",
        flagged.join("; "),
        reasons.join("; ")
    ))
}

/// A question for the password whose time does not count for the limit of the call.
struct CountedPrompt {
    prompt: Arc<dyn SudoPrompt>,
    gate: Arc<dyn ApprovalGate>,
}

impl SudoPrompt for CountedPrompt {
    fn password(&self, command: &str) -> Result<String, Box<dyn Error + Send + Sync>> {
        let _window = self.gate.human_wait().map(HumanWaitClock::window);
        self.prompt.password(&python_text::shown(command))
    }
}

struct Handler(Arc<TerminalTool>);

/// Runs work that waits on a thread for such work.
async fn on_thread<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, ToolError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| ToolError::Execution {
            error_type: "RuntimeError".to_owned(),
            message: error.to_string(),
        })
}

impl Handler {
    async fn answer(&self, args: Value, ctx: &ToolContext) -> Result<ToolOutput, ToolError> {
        let request = match Request::read(&args) {
            Ok(request) => request.with_exact_texts(ctx),
            Err(error) => return Ok(ToolOutput::error(error)),
        };
        let (tool, context) = (Arc::clone(&self.0), ctx.clone());
        let job = match on_thread(move || tool.plan(request, &context)).await? {
            Ok(job) => job,
            Err(answer) => return Ok(ToolOutput::Text(answer)),
        };
        let permission = match job.ask(ctx, args).await {
            Ok(permission) => permission,
            Err(answer) => return Ok(ToolOutput::Text(answer)),
        };
        let (tool, mut context) = (Arc::clone(&self.0), ctx.clone());
        // A stop can come just before the user says yes, and the yes is the newer wish.
        if permission.is_from_user {
            context.interrupt = ctx.interrupt.cleared();
        }
        let fields = on_thread(move || tool.run(&job, &context, permission.note)).await?;
        Ok(ToolOutput::json(&fields.into()))
    }
}

impl ToolHandler for Handler {
    fn execute<'a>(
        &'a self,
        args: Value,
        ctx: &'a ToolContext,
    ) -> BoxFuture<'a, Result<ToolOutput, ToolError>> {
        Box::pin(self.answer(args, ctx))
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error;
    use std::fs;
    use std::time::Instant;

    use ferrmes_tools::approval::AllowAllApprovalGate;
    use pretty_assertions::assert_eq;
    use serde_json::json;

    use super::*;

    /// Files of a shell hold the state of the user. Hermes looks once in a minute for quiet shells and removes them
    /// (`_cleanup_thread_worker` in `terminal_tool.py`).
    #[tokio::test]
    async fn a_quiet_shell_goes_away() -> Result<(), Box<dyn Error>> {
        let folder = tempfile::tempdir()?;
        let home = folder.path().canonicalize()?;
        let env = [
            ("HOME", home.as_os_str()),
            ("PATH", "/usr/bin:/bin".as_ref()),
            ("TERMINAL_LIFETIME_SECONDS", "1".as_ref()),
        ];
        let env = env.map(|(name, value)| (name.into(), value.into())).into();
        let host = Host::new(env, home.clone(), Yaml::Null);
        let mut tool = TerminalTool::new(move |_| host.clone());
        assert_eq!(tool.sweep_pause, Duration::from_secs(60));
        tool.sweep_pause = Duration::from_millis(100);
        let handler = Handler(Arc::new(tool));
        let mut context = ToolContext::new(home.clone(), home.clone());
        context.approval = Arc::new(AllowAllApprovalGate);
        let run = |command: &str| handler.answer(json!({"command": command}), &context);

        let files = || fs::read_dir(home.join("cache/scratch")).map_or(0, Iterator::count);
        run("export LEFT=1").await?;
        let first = run("echo ${LEFT-gone}").await?;
        assert_eq!(
            first.as_text(),
            Some(r#"{"output": "1", "exit_code": 0, "error": null}"#)
        );
        assert_ne!(files(), 0);
        let end = Instant::now() + Duration::from_secs(10);
        while files() > 0 {
            assert!(Instant::now() < end, "the files of the shell stay");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let second = run("echo ${LEFT-gone}").await?;
        assert_eq!(
            second.as_text(),
            Some(r#"{"output": "gone", "exit_code": 0, "error": null}"#)
        );
        Ok(())
    }

    /// ferrmes runs commands only on this computer (ferrmes-euo.8). For someone who chose another place, the files of this
    /// computer are the wrong ones, so the tools for files get no shell either.
    #[test]
    fn another_backend_gives_no_shell() {
        let env = [("TERMINAL_ENV".into(), "docker".into())];
        let host = Host::new(env.into(), PathBuf::from("/"), Yaml::Null);
        let tool = Arc::new(TerminalTool::new(move |_| host.clone()));
        assert!(!tool.check()());
        assert_eq!(
            tool.open_shell(&ToolContext::new(PathBuf::from("/"), PathBuf::from("/"))),
            Err("ferrmes has no terminal backend 'docker' yet".to_owned())
        );
    }

    #[tokio::test]
    async fn pre_exec_guards_block_before_approval_even_with_allow_all()
    -> Result<(), Box<dyn Error>> {
        let folder = tempfile::tempdir()?;
        let home = folder.path().canonicalize()?;
        let skill_dir = home.join("skills/ops/locked-skill");
        fs::create_dir_all(&skill_dir)?;
        fs::write(skill_dir.join("SKILL.md"), "---\nname: locked-skill\n---\n")?;
        fs::write(
            home.join("skills/.usage.json"),
            r#"{"locked-skill": {"locked": true}}"#,
        )?;
        fs::write(
            home.join("gateway.pid"),
            format!(r#"{{"pid": {}}}"#, std::process::id()),
        )?;

        let mut env = crate::host::EnvMap::new();
        env.insert("HOME".into(), home.as_os_str().to_owned());
        env.insert("HERMES_HOME".into(), home.as_os_str().to_owned());
        env.insert("PATH".into(), "/usr/bin:/bin".into());
        env.insert("_HERMES_GATEWAY".into(), "1".into());
        env.insert("INVOCATION_ID".into(), "test-unit".into());
        let host = Host::new(env, home.clone(), Yaml::Null);
        let tool = TerminalTool::new(move |_| host.clone());
        let handler = Handler(Arc::new(tool));
        let mut context = ToolContext::new(home.clone(), home.clone());
        context.approval = Arc::new(AllowAllApprovalGate);

        let gw_out = handler
            .answer(json!({"command": "hermes gateway restart"}), &context)
            .await?;
        let gw_json: Value = serde_json::from_str(gw_out.as_text().unwrap_or_default())?;
        assert_eq!(gw_json["status"], "error");
        assert_eq!(gw_json["exit_code"], 1);
        assert!(
            gw_json["error"]
                .as_str()
                .is_some_and(|e| e.contains("Blocked:"))
        );

        let lock_cmd = format!("echo x > {}/SKILL.md", skill_dir.display());
        let lock_out = handler
            .answer(json!({"command": lock_cmd}), &context)
            .await?;
        let lock_json: Value = serde_json::from_str(lock_out.as_text().unwrap_or_default())?;
        assert_eq!(lock_json["status"], "blocked");
        assert_eq!(lock_json["exit_code"], 1);
        assert!(
            lock_json["error"]
                .as_str()
                .is_some_and(|e| e.contains("locked"))
        );
        Ok(())
    }
}
