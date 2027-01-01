//! The folder, the files and the person of a case. `file_tools_oracle.py` makes the same ones for Hermes.

use std::{
    collections::{HashMap, HashSet},
    fs,
    io::ErrorKind,
    os::unix::{
        ffi::OsStrExt,
        fs::{MetadataExt, PermissionsExt, symlink},
    },
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, LazyLock, Mutex, mpsc},
    thread,
    time::{Duration, SystemTime},
};

use base16ct::lower;
use chrono::{Local, TimeZone};
use ferrmes_file_tools::{Attached, ChatOfReferences, ChatShell, FileToolSettings, FileTools};
use ferrmes_program_folder::{Programs, make};
use ferrmes_terminal_tool::{EnvMap, Host, OpenShell, TerminalTool};
use ferrmes_tools::{
    ApprovalDecision, ApprovalGate, ApprovalRequest, ApprovalScope, ApprovalSource, BoxFuture,
    Denial, Interrupt, ToolContext, ToolError, ToolOutput, ToolRegistry, json_fmt::json_to_value,
};
use ferrmes_types::Json;
use ferrmes_yaml::safe_load;
use nix::{
    sys::stat::{Mode, umask},
    unistd::mkfifo,
};
use regex::{Captures, Regex};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use tempfile::TempDir;

/// The types that Python itself knows. Each computer has other ones in `/etc/mime.types`, so no answer depends on them.
static MEDIA_TYPES: LazyLock<Value> = LazyLock::new(|| {
    let path = "../channels/src/python/mime_types.json";
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
});

/// The time of the first file: the start of 2026 in the time zone of this computer, because a list of a folder shows it.
static START: LazyLock<u64> = LazyLock::new(|| {
    let start = Local.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap();
    start.timestamp().try_into().unwrap()
});
const LONGEST_TEXT: usize = 4000;

/// The programs that the tools run, and what all cases share.
struct Computer {
    ripgrep: PathBuf,
    /// A folder with links to the programs of the system, but without a `rg` of the person.
    programs: PathBuf,
}

static COMPUTER: LazyLock<Computer> = LazyLock::new(|| {
    umask(Mode::from_bits_truncate(0o022));
    start_python();
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let ripgrep = answer_of(
        Command::new(here.join("tests/ripgrep.sh"))
            .arg(Path::new(env!("CARGO_TARGET_TMPDIR")).join("ripgrep")),
    );
    // Rust drops no static, so a temporary folder would stay behind after each run.
    let programs = Path::new(env!("CARGO_TARGET_TMPDIR")).join("programs");
    fs::create_dir_all(&programs).unwrap();
    for folder in ["/usr/bin", "/bin"] {
        for program in fs::read_dir(folder).unwrap() {
            let program = program.unwrap();
            let link = programs.join(program.file_name());
            if program.file_name() == "rg" {
                continue;
            }
            match symlink(program.path(), link) {
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                made => made.unwrap(),
            }
        }
    }
    Computer {
        ripgrep: ripgrep.into(),
        programs,
    }
});

fn answer_of(command: &mut Command) -> String {
    let output = command.output().unwrap();
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout)
        .unwrap()
        .trim_end()
        .to_owned()
}

/// The check of a file after a write asks Python about the syntax.
fn start_python() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let python = PathBuf::from(answer_of(
        Command::new(here.join("../python-sys/python.sh")).args([
            "-I",
            "-c",
            "import sys; print(sys.executable)",
        ]),
    ));
    let programs = Programs {
        ferrmes: &python,
        python: &python,
    };
    let folder = make(
        &Path::new(env!("CARGO_TARGET_TMPDIR")).join("file-tools-program"),
        programs,
    )
    .unwrap();
    ferrmes_python_sys::start(&folder.python()).unwrap();
}

pub(crate) fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

/// Says the same to each question.
struct Person {
    answer: String,
    cause: Option<String>,
    /// The question goes to a chat, not to a terminal.
    in_chat: bool,
}

impl ApprovalGate for Person {
    fn check<'a>(&'a self, _: &'a ApprovalRequest) -> BoxFuture<'a, ApprovalDecision> {
        let decision = match self.answer.as_str() {
            "yes" => ApprovalDecision::Allow(ApprovalSource::User(ApprovalScope::Once)),
            answer => {
                let outcome = match answer {
                    "no" => Some("denied"),
                    "late" => Some("timeout"),
                    "unreachable" => Some("notify_failed"),
                    "gone" if self.in_chat => Some("cancelled"),
                    "gone" => Some("unanswered"),
                    _ => None,
                };
                ApprovalDecision::Deny(Box::new(Denial {
                    outcome: outcome.map(str::to_owned),
                    reason: self.cause.clone(),
                    ..Denial::new("")
                }))
            }
        };
        Box::pin(async move { decision })
    }
}

/// Tells when a program that opened a pipe before the tool has written its first text, or has lost its reader.
#[derive(Clone, Default)]
struct FirstText(Arc<Mutex<Option<mpsc::Receiver<()>>>>);

impl FirstText {
    /// A tool asks for the environment right before it runs a program. It gets the usual one, but only after the first text.
    ///
    /// `patch` opens the pipe and closes it at once, and then a shell opens it again and reads. The first open frees the other
    /// program. If that one writes only after the second open, the shell gets the text and the patch works, in Hermes too.
    /// Without this wait, chance decides which of the two comes first.
    fn environment(
        &self,
    ) -> impl Fn(&ToolContext) -> Option<Vec<(String, String)>> + Send + Sync + use<> {
        let Self(first_text) = self.clone();
        move |_| {
            let written = first_text.lock().unwrap().take();
            if let Some(written) = written {
                assert!(
                    written.recv_timeout(Duration::from_secs(10)).is_ok(),
                    "the tool did not open the pipe before it ran a program"
                );
            }
            None
        }
    }
}

pub(crate) struct World {
    root: PathBuf,
    registry: ToolRegistry,
    tools: FileTools,
    /// The shells of the chats. A new one stands for shells that were quiet for too long.
    terminal: Arc<Mutex<Arc<TerminalTool>>>,
    first_text: FirstText,
    host: Host,
    /// Not in the home of the case, where a search would find the files of a shell.
    _of_shells: TempDir,
    ctx: ToolContext,
    before: Map<String, Value>,
    time: Mutex<u64>,
    /// The case can close folders, and then the drop of the folder leaves them.
    folder: TempDir,
}

fn terminal_of(host: &Host) -> Arc<TerminalTool> {
    let host = host.clone();
    Arc::new(TerminalTool::new(move |_| host.clone()))
}

fn media_type_in_python(name: &str) -> Option<String> {
    let suffix = Path::new(name).extension()?.to_str()?.to_lowercase();
    MEDIA_TYPES["types"][format!(".{suffix}")]
        .as_str()
        .map(str::to_owned)
}

impl World {
    pub(crate) fn new(case: &Value) -> Self {
        let computer = &*COMPUTER;
        let folder = TempDir::with_prefix("ferrmes-").unwrap();
        let root = folder.path().canonicalize().unwrap();
        let mut case = case.clone();
        fill(&mut case, root.to_str().unwrap());
        let work = root.join("work");
        for part in ["hooks", "logs", "skills"] {
            fs::create_dir_all(root.join("home/.hermes").join(part)).unwrap();
        }
        fs::create_dir(&work).unwrap();
        fs::write(root.join("home/.hermes/config.yaml"), "{}").unwrap();

        let mut variables = HashMap::from([
            (
                "PATH".to_owned(),
                computer.programs.to_str().unwrap().to_owned(),
            ),
            (
                "HOME".to_owned(),
                root.join("home").to_str().unwrap().to_owned(),
            ),
            ("LANG".to_owned(), "C.UTF-8".to_owned()),
            ("TZ".to_owned(), "UTC".to_owned()),
        ]);
        let mut hermes_home = root.join("home/.hermes");
        let mut chat_folder = work.clone();
        for (name, value) in case["env"].as_object().into_iter().flatten() {
            variables.remove(name);
            if let Some(value) = value.as_str() {
                variables.insert(name.clone(), value.to_owned());
            }
        }
        if let Some(home) = variables.get("HERMES_HOME") {
            hermes_home = home.into();
        }
        if let Some(folder) = variables.get("TERMINAL_CWD") {
            chat_folder = folder.into();
        }

        let mut time = *START;
        for (path, file) in case["files"].as_object().into_iter().flatten() {
            write(&work.join(path), file, time);
            time += 1;
        }

        let of_shells = TempDir::with_prefix("ferrmes-shells-").unwrap();
        let mut env: EnvMap = variables
            .iter()
            .map(|(name, value)| (name.into(), value.into()))
            .collect();
        env.insert("TMPDIR".into(), of_shells.path().into());
        let host = Host::new(
            env,
            hermes_home.clone(),
            safe_load(&case["config"].to_string()).unwrap(),
        );
        let terminal = Arc::new(Mutex::new(terminal_of(&host)));
        let [of_shell, of_script] = [(); 2].map(|()| Arc::clone(&terminal));
        let first_text = FirstText::default();

        let mut settings = FileToolSettings::from_config(&case["config"]);
        settings.opened_folders = vec![work.clone()];
        if let Some(folders) = case["config"]["skills"]["external_dirs"].as_array() {
            settings.skill_folders = folders.iter().map(|folder| text(folder).into()).collect();
        }
        let mut tools = FileTools::new(move |_| settings.clone())
            .with_variables(move |name| variables.get(name).cloned())
            .with_child_environment(first_text.environment())
            .with_shell(move |ctx| {
                let terminal = Arc::clone(&of_shell.lock().unwrap());
                let OpenShell { name, limit } = terminal.open_shell(ctx)?;
                Ok(ChatShell { name, limit })
            })
            .with_script_before_command(move |ctx, folder| {
                let terminal = Arc::clone(&of_script.lock().unwrap());
                terminal.script_before_command(ctx, folder)
            });
        if case["ripgrep"] != json!(false) {
            tools = tools.with_ripgrep(&computer.ripgrep);
        }
        let registry = ToolRegistry::new();
        assert!(tools.register(&registry).unwrap());
        let mut ctx = ToolContext::new(chat_folder, hermes_home);
        ctx.approval = Arc::new(Person {
            answer: text(&case["person"]).to_owned(),
            cause: case["cause"].as_str().map(str::to_owned),
            in_chat: !case["platform"].is_null(),
        });
        let before = tree(&root);
        Self {
            root,
            registry,
            tools,
            terminal,
            first_text,
            host,
            _of_shells: of_shells,
            ctx,
            before,
            time: time.into(),
            folder,
        }
    }

    /// The folder of the chat.
    pub(crate) fn work(&self) -> PathBuf {
        self.root.join("work")
    }

    /// The programs that run in a folder of this case. Only Linux tells it here.
    fn programs(&self) -> Vec<String> {
        let all = fs::read_dir("/proc").into_iter().flatten().flatten();
        all.map(|program| program.path())
            .filter(|program| {
                fs::read_link(program.join("cwd")).is_ok_and(|cwd| cwd.starts_with(&self.root))
            })
            .map(|program| fs::read_to_string(program.join("comm")).unwrap_or_default())
            .collect()
    }

    /// What a model reads about a tool.
    pub(crate) fn describe(&self, tool: &str) -> Value {
        let names = HashSet::from([tool.to_owned()]);
        self.registry.get_definitions(&names, false).pop().unwrap()
    }

    /// What becomes of a message with references.
    pub(crate) fn attach(&self, step: &Json) -> Value {
        let mut step = json_to_value(step);
        fill(&mut step, self.root.to_str().unwrap());
        let work = self.work();
        let open_database = step["open"].as_str().map(PathBuf::from);
        let chat = ChatOfReferences {
            hermes_home: &self.ctx.hermes_home,
            folder: step["chat"].as_str().unwrap_or(work.to_str().unwrap()),
            context_length: step["tokens"].as_u64().unwrap_or(200_000),
            open_databases: open_database.as_slice(),
            media_type: &media_type_in_python,
        };
        let message = text(&step["attach"]);
        match self.tools.attach(message, &chat) {
            Attached::Nothing => Value::Null,
            Attached::Text(text) => {
                static TOKENS: LazyLock<Regex> =
                    LazyLock::new(|| Regex::new(r"\d+( tokens\)\n\$T)").unwrap());
                let text = self.clean(&format!("{}{text}", message.trim_start()));
                // The number counts the path of the folder of the case too, which has another length in each run.
                short(&TOKENS.replace_all(&text, "<number>$1"))
            }
            Attached::Refused(text) => json!({ "refused": self.clean(&text) }),
        }
    }

    /// The answer of a call, or the error that Python raises there. Nothing for another step.
    pub(crate) async fn step(&self, step: &Json) -> Option<Result<String, String>> {
        let step = step.as_str().replace("$T", self.root.to_str().unwrap());
        let exact = Json::parse(&step).unwrap();
        let step = json_to_value(&exact);
        let work = self.work();
        if let Some(tool) = step["tool"].as_str() {
            let mut ctx = self.ctx.clone();
            ctx.call_ids.task_id = step["task"].as_str().map(str::to_owned);
            ctx.exact_args = exact.get("args").unwrap().to_object().map(Arc::new);
            if let Some(pause) = step["stop"].as_u64() {
                ctx.interrupt = Interrupt::new();
                let turn = ctx.interrupt.clone();
                thread::spawn(move || {
                    thread::sleep(Duration::from_secs(pause));
                    turn.stop(None);
                });
            }
            let tool = self.registry.get_entry(tool).unwrap();
            let answer = match tool.handler.execute(step["args"].clone(), &ctx).await {
                Ok(ToolOutput::Text(answer)) => Ok(self.clean(&answer)),
                Ok(other) => panic!("{other:?} is no text"),
                Err(ToolError::Execution {
                    error_type,
                    message,
                }) => Err(self.clean(&format!("{error_type}: {message}"))),
                Err(other) => panic!("{other}"),
            };
            if step["stop"].is_u64() {
                assert!(ctx.interrupt.is_stopped(), "the call ended before the stop");
                assert_eq!(self.programs(), [""; 0], "still run after a stop");
            }
            return Some(answer);
        }
        if let Some(pipe) = step["feed"].as_str() {
            let (pipe, texts) = (work.join(pipe), step["texts"].clone());
            let is_first = step["first"] == json!(true);
            let (wrote, written) = mpsc::channel();
            if is_first {
                *self.first_text.0.lock().unwrap() = Some(written);
            }
            thread::spawn(move || {
                for (number, part) in texts.as_array().unwrap().iter().enumerate() {
                    if number > 0 || !is_first {
                        thread::sleep(Duration::from_secs(1));
                    }
                    let is_lost = fs::write(&pipe, text(part)).is_err();
                    // It fails when nobody waits for this text.
                    wrote.send(()).unwrap_or_default();
                    if is_lost {
                        break;
                    }
                }
            });
            if is_first {
                thread::sleep(Duration::from_secs(1));
            }
        } else if let Some(path) = step["write"].as_str() {
            let mut time = self.time.lock().unwrap();
            *time += step["at"].as_u64().unwrap_or(1);
            write(&work.join(path), &step, *time);
        } else if let Some(path) = step["remove"].as_str() {
            let path = work.join(path);
            if path.is_dir() {
                fs::remove_dir_all(path)
            } else {
                fs::remove_file(path)
            }
            .unwrap();
        } else if let Some(task) = step["other_tool"].as_str() {
            self.tools.other_tool_ran(task);
        } else if let Some(task) = step.get("compressed") {
            self.tools.chat_was_compressed(task.as_str());
        } else if let Some(task) = step["forget"].as_str() {
            self.tools.forget_task(task);
        } else if step.get("new_shell").is_some() {
            *self.terminal.lock().unwrap() = terminal_of(&self.host);
        } else {
            panic!("unknown step {step}");
        }
        None
    }

    /// Takes out what is another text in each run.
    fn clean(&self, text: &str) -> String {
        static BY_CHANCE: LazyLock<[(Regex, &str); 6]> = LazyLock::new(|| {
            [
                (r"\.hermes-tmp\.[0-9a-f]{12}", ".hermes-tmp.<random>"),
                (r"\b\d\d:\d\d:\d\d\b", "<time>"),
                // Each computer has it in another folder.
                (r"\S+/bash(: line \d+: )", "bash$1"),
                // The list of a folder. Only a file has the time of the case, and the size of a folder is another one on
                // each disk.
                (r"\b2026-01-01 (\d\d:\d\d)\b", "<start> $1"),
                (r"\b\d{4}-\d\d-\d\d \d\d:\d\d\b", "<time>"),
                (r" *\d+  (<time>  [^\\]+/)", "<size>  $1"),
            ]
            .map(|(pattern, name)| (Regex::new(pattern).unwrap(), name))
        });
        static PLACES: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r" in position \d+(-\d+)?: surrogates not allowed").unwrap()
        });
        static NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d+").unwrap());
        let root = self.root.to_str().unwrap();
        // The place of half of a surrogate pair in a path counts from the start of the folder of the case.
        let text = PLACES.replace_all(text, |places: &Captures<'_>| {
            let behind = |place: &Captures<'_>| {
                let number: usize = place[0].parse().unwrap();
                number
                    .checked_sub(root.len())
                    .map_or_else(|| place[0].to_owned(), |number| format!("$T+{number}"))
            };
            NUMBER.replace_all(&places[0], behind).into_owned()
        });
        let text = text.replace(root, "$T");
        BY_CHANCE
            .iter()
            .fold(text, |text, (pattern, name)| {
                pattern.replace_all(&text, *name).into_owned()
            })
            .replace("<start>", "2026-01-01")
    }

    /// Each file that is new, changed or gone.
    pub(crate) fn changed_files(&self) -> Map<String, Value> {
        let after = tree(&self.root);
        let gone = self
            .before
            .keys()
            .filter(|&path| !after.contains_key(path))
            .map(|path| (path.clone(), Value::Null));
        let mut changed: Map<_, _> = gone.collect();
        for (path, file) in &after {
            if self.before.get(path) != Some(file) {
                changed.insert(self.clean(path), file.clone());
            }
        }
        changed
    }
}

impl Drop for World {
    fn drop(&mut self) {
        // A folder without permissions keeps its files.
        fn open(folder: &Path) {
            let Ok(entries) = fs::read_dir(folder) else {
                return;
            };
            for entry in entries.flatten() {
                if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                    let is_open =
                        fs::set_permissions(entry.path(), fs::Permissions::from_mode(0o755));
                    assert!(is_open.is_ok());
                    open(&entry.path());
                }
            }
        }
        open(self.folder.path());
    }
}

/// Puts the folder of the case into its texts.
fn fill(value: &mut Value, root: &str) {
    match value {
        Value::String(text) => *text = text.replace("$T", root),
        Value::Array(items) => items.iter_mut().for_each(|item| fill(item, root)),
        Value::Object(items) => {
            *items = std::mem::take(items)
                .into_iter()
                .map(|(key, mut item)| {
                    fill(&mut item, root);
                    (key.replace("$T", root), item)
                })
                .collect();
        }
        _ => {}
    }
}

fn write(path: &Path, file: &Value, time: u64) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    if let Some(target) = file["link"].as_str() {
        symlink(target, path).unwrap();
        return;
    }
    if file["folder"] == json!(true) {
        fs::create_dir_all(path).unwrap();
    } else if file["pipe"] == json!(true) {
        mkfifo(path, Mode::from_bits_truncate(0o664)).unwrap();
    } else {
        let content = match file["hex"].as_str() {
            Some(bytes) => lower::decode_vec(bytes).unwrap(),
            None => file.as_str().unwrap_or_else(|| text(&file["text"])).into(),
        };
        let times = file["times"].as_u64().unwrap_or(1).try_into().unwrap();
        fs::write(path, content.repeat(times)).unwrap();
        let time = SystemTime::UNIX_EPOCH + Duration::from_secs(time);
        let file = fs::File::options().append(true).open(path).unwrap();
        file.set_times(fs::FileTimes::new().set_accessed(time).set_modified(time))
            .unwrap();
    }
    if let Some(mode) = file["mode"].as_str() {
        let mode = u32::from_str_radix(mode, 8).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    }
}

/// Each file below a folder, as in "files" of "expected".
fn tree(root: &Path) -> Map<String, Value> {
    fn walk(folder: &Path, root: &Path, found: &mut Map<String, Value>) {
        let Ok(entries) = fs::read_dir(folder) else {
            return;
        };
        for entry in entries {
            let path = entry.unwrap().path();
            let about = path.symlink_metadata().unwrap();
            let kind = about.file_type();
            let mode = format!("{:o}", about.mode() & 0o7777);
            let file = if kind.is_symlink() {
                json!({ "link": path.read_link().unwrap() })
            } else if kind.is_dir() {
                walk(&path, root, found);
                json!({ "folder": true, "mode": mode })
            } else if kind.is_file() {
                match fs::read(&path) {
                    Err(_) => json!({ "mode": mode }),
                    Ok(content) => match std::str::from_utf8(&content) {
                        Ok(text) if text.chars().count() <= LONGEST_TEXT => {
                            json!({ "mode": mode, "text": text })
                        }
                        _ => json!({ "mode": mode, "sha256": sha256(&content) }),
                    },
                }
            } else {
                json!({ "pipe": true })
            };
            found.insert(name_of(path.strip_prefix(root).unwrap()), file);
        }
    }
    let mut found = Map::new();
    walk(root, root, &mut found);
    found
}

/// `os.fsencode(path).decode("utf-8", "backslashreplace")`
fn name_of(path: &Path) -> String {
    path.as_os_str()
        .as_bytes()
        .utf8_chunks()
        .map(|part| {
            let bytes = part.invalid().iter().map(|byte| format!("\\x{byte:02x}"));
            part.valid().to_owned() + &bytes.collect::<String>()
        })
        .collect()
}

fn sha256(content: &[u8]) -> String {
    lower::encode_string(&Sha256::digest(content))
}

/// A long answer has only its start, its end and its SHA-256 in the file.
pub(crate) fn short(text: &str) -> Value {
    let letters: Vec<_> = text.chars().collect();
    if letters.len() <= LONGEST_TEXT {
        return text.into();
    }
    json!({
        "start": String::from_iter(&letters[..500]),
        "end": String::from_iter(&letters[letters.len() - 500..]),
        "sha256": sha256(text.as_bytes()),
    })
}
