//! The tool `terminal` with real commands, against Hermes Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`).
//!
//! `test-kit/terminal_oracle.py` ran the chats in `hermes/sessions.json` with the real tool of Hermes and wrote its
//! answers. The task asks for the answers of Hermes, letter for letter. The other tests here look at what an answer does
//! not show: processes, files and questions for a permission.

mod chat;

use std::error::Error;
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use ferrmes_terminal_tool::QuickEnd;
use ferrmes_tools::Interrupt;
use ferrmes_tools::approval::{
    ApprovalDecision, ApprovalGate, ApprovalKind, ApprovalRequest, DenyAllApprovalGate,
};
use ferrmes_tools::traits::BoxFuture;
use ferrmes_types::python_text;
use pretty_assertions::assert_eq;
use serde_json::{Value, json};
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

use chat::{Chat, TYPING};

type Outcome = Result<(), Box<dyn Error>>;

const SESSIONS: &str = include_str!("hermes/sessions.json");

/// Runs one chat and gives each answer that differs.
mod brand_oracle {
    include!("../../../tests/common/mod.rs");
}

async fn differences(session: Value, programs: Value) -> Result<Vec<String>, String> {
    let name = session["name"].to_string();
    let run = async {
        let chat = Chat::open(&session, &programs)?;
        let mut found = Vec::new();
        let expected = session["expected"].as_array().ok_or("no answers")?;
        let calls = session["calls"].as_array().ok_or("no calls")?;
        for (call, expected) in calls.iter().zip(expected) {
            let actual = chat.answer(call).await?;
            // A chat of Hermes puts U+FFFD in place of half of a surrogate pair, and the tool of ferrmes does it itself.
            let expected =
                brand_oracle::apply_str(&python_text::shown(expected.as_str().ok_or("no text")?));
            if actual != expected {
                found.push(format!(
                    "{name} {call}\n  Hermes:  {expected}\n  ferrmes: {actual}"
                ));
            }
        }
        assert_eq!(
            calls.len(),
            expected.len(),
            "{name} has an answer for each call"
        );
        Ok::<_, Box<dyn Error>>(found)
    };
    run.await.map_err(|error| format!("{name}: {error}"))
}

#[tokio::test(flavor = "multi_thread")]
async fn chats_get_the_answers_of_hermes() -> Outcome {
    let file = chat::read(SESSIONS)?;
    // As many at once as `terminal_oracle.py` runs. All at once delay the shells of the other tests in this process by
    // seconds, up to the limit of `eventually`.
    let places = Arc::new(Semaphore::new(16));
    let mut chats = JoinSet::new();
    for session in file["sessions"].as_array().ok_or("no chats")? {
        let (session, programs) = (session.clone(), file["programs"].clone());
        let places = places.clone();
        chats.spawn(async move {
            let _place = places.acquire().await.map_err(|error| error.to_string())?;
            Box::pin(differences(session, programs)).await
        });
    }
    let mut wrong = Vec::new();
    while let Some(found) = chats.join_next().await {
        wrong.extend(found??);
    }
    assert!(
        wrong.is_empty(),
        "{} answers differ\n{}",
        wrong.len(),
        wrong.join("\n")
    );
    Ok(())
}

impl Chat {
    /// The time that the user needed for questions.
    fn waited(&self) -> Duration {
        self.verdict.waits.elapsed()
    }

    /// Runs one command and reads its answer.
    async fn run(&self, args: Value) -> Result<Value, Box<dyn Error>> {
        Ok(serde_json::from_str(
            &self.answer(&json!({"args": args})).await?,
        )?)
    }
}

fn new_chat(more: Value) -> Result<Chat, Box<dyn Error>> {
    let mut session = json!({"env": {}});
    if let (Some(session), Value::Object(more)) = (session.as_object_mut(), more) {
        session.extend(more);
    }
    Chat::open(&session, &Value::Null)
}

/// Waits for something that another process does. A test that never sees it fails.
async fn eventually(what: &str, is_done: impl Fn() -> bool) -> Outcome {
    let end = Instant::now() + Duration::from_secs(10);
    while !is_done() {
        if Instant::now() > end {
            return Err(format!("not seen: {what}").into());
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    Ok(())
}

/// The number of a process that a command wrote in a file.
async fn process(file: &Path) -> Result<String, Box<dyn Error>> {
    let has_line = || fs::read_to_string(file).is_ok_and(|text| text.ends_with('\n'));
    eventually("the number of a process", has_line).await?;
    Ok(fs::read_to_string(file)?.trim().to_owned())
}

/// Whether a process still runs. A zombie has ended.
fn runs(process: &str) -> bool {
    fs::read_to_string(format!("/proc/{process}/stat"))
        .ok()
        .and_then(|stat| Some(stat.rsplit_once(')')?.1.trim_start().starts_with('Z')))
        == Some(false)
}

/// The task asks that no process of a command stays after its time limit or a stop. The cases are the ones of
/// `test_local_setsid_descendant_sweep.py` and `test_local_interrupt_cleanup.py` of Hermes.
const FAMILY: &str = "#!/bin/sh
sleep 300 & echo $! > child
setsid sh -c 'echo $$ > escaped; exec sleep 300' &
sh -c 'trap \"\" TERM; echo $$ > stubborn; while :; do sleep 1; done' &
wait
";

/// A chat with [`FAMILY`] in a file, because the tool takes no command with `setsid` itself.
fn chat_with_family() -> Result<Chat, Box<dyn Error>> {
    new_chat(json!({"files": {"work/family": FAMILY}}))
}

async fn family(chat: &Chat) -> Result<Vec<String>, Box<dyn Error>> {
    let mut found = Vec::new();
    for name in ["child", "escaped", "stubborn"] {
        found.push(process(&chat.path("work").join(name)).await?);
    }
    Ok(found)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_time_limit_ends_each_process_of_the_command() -> Outcome {
    let chat = chat_with_family()?;
    let answer = chat
        .run(json!({"command": "./family", "timeout": 2}))
        .await?;
    assert_eq!(answer["exit_code"], 124);
    for process in family(&chat).await? {
        eventually("the end of the process", || !runs(&process)).await?;
    }
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stop_ends_each_process_of_the_command() -> Outcome {
    let chat = chat_with_family()?;
    let mut context = chat.context.clone();
    context.interrupt = Interrupt::new();
    let stop = async {
        let family = family(&chat).await?;
        assert!(family.iter().all(|process| runs(process)));
        context.interrupt.stop(None);
        Ok::<_, Box<dyn Error>>(family)
    };
    let call = async {
        let args = json!({"command": "./family"});
        Ok(chat.tool.handler.execute(args, &context).await?)
    };
    let (answer, family) = tokio::try_join!(call, stop)?;
    assert_eq!(
        answer.as_text(),
        Some(r#"{"output": "[Command interrupted]", "exit_code": 130, "error": null}"#)
    );
    for process in family {
        eventually("the end of the process", || !runs(&process)).await?;
    }
    Ok(())
}

/// A gate that keeps each request and says no.
#[derive(Default)]
struct Asked(Mutex<Vec<ApprovalRequest>>);

impl ApprovalGate for Asked {
    fn check<'a>(&'a self, request: &'a ApprovalRequest) -> BoxFuture<'a, ApprovalDecision> {
        let mut asked = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        asked.push(request.clone());
        DenyAllApprovalGate.check(request)
    }
}

/// The task asks for a gate before each command, also before one in the background.
#[tokio::test(flavor = "multi_thread")]
async fn no_command_starts_before_the_gate_allows_it() -> Outcome {
    let mut chat = new_chat(json!({"dirs": ["other"]}))?;
    let gate = Arc::new(Asked::default());
    chat.context.approval = gate.clone();
    let other = chat.path("other").to_string_lossy().into_owned();
    for args in [
        json!({"command": "touch made"}),
        json!({"command": "touch made", "background": true, "workdir": other}),
    ] {
        let answer = chat.tool.handler.execute(args, &chat.context).await?;
        let answer: Value = serde_json::from_str(answer.as_text().ok_or("no text")?)?;
        assert_eq!(answer["status"], "blocked");
    }
    assert!(chat.programs.is_empty());
    let asked = gate.0.lock().unwrap_or_else(PoisonError::into_inner);
    let work = chat.path("work");
    let kinds: Vec<_> = asked.iter().map(|request| &request.kind).collect();
    let folders: Vec<_> = kinds
        .iter()
        .map(|kind| match kind {
            ApprovalKind::DangerousCommand {
                command, workdir, ..
            } => (command.as_str(), workdir.as_deref()),
            _ => ("", None),
        })
        .collect();
    assert_eq!(
        folders,
        [
            ("touch made", Some(work.as_path())),
            ("touch made", Some(Path::new(&other)))
        ]
    );
    assert!(!work.join("made").exists() && !Path::new(&other).join("made").exists());
    Ok(())
}

/// Hermes does not count this time for the limit of a tool (`human_wait_window` in `_prompt_for_sudo_password`).
#[tokio::test(flavor = "multi_thread")]
async fn the_time_for_a_password_belongs_to_the_user() -> Outcome {
    let chat = new_chat(json!({
        "files": {"bin/sudo": "#!/bin/sh\nexit 1\n"},
        "sudo_answers": ["synthetic-pw-7"],
    }))?;
    chat.run(json!({"command": "echo no question"})).await?;
    assert_eq!(chat.waited(), Duration::ZERO);
    chat.run(json!({"command": "sudo true"})).await?;
    assert!(chat.waited() >= TYPING, "{:?}", chat.waited());
    Ok(())
}

/// Hermes keeps one shell for each session key and not for each session id (`_session_scoped_container_key` in
/// `terminal_tool.py`). So the state stays when a chat gets a new id, and no chat sees the state of another one.
#[tokio::test(flavor = "multi_thread")]
async fn each_chat_has_its_own_state() -> Outcome {
    let chat = new_chat(json!({}))?;
    let of_chat = |key: &str, id: &str, command: &str| json!({"args": {"command": command}, "session": {"session_key": key}, "id": id});
    let look = "echo \"${WHO-nobody} $PWD\"";
    chat.answer(&of_chat("first", "1", "export WHO=first; cd /"))
        .await?;
    assert_eq!(
        chat.answer(&of_chat("other", "1", look)).await?,
        r#"{"output": "nobody <root>/work", "exit_code": 0, "error": null}"#
    );
    assert_eq!(
        chat.answer(&of_chat("first", "2", look)).await?,
        r#"{"output": "first /", "exit_code": 0, "error": null}"#
    );
    Ok(())
}

/// `test_old_spills_cleaned` in `test_terminal_truncation_spill.py` of Hermes.
#[tokio::test(flavor = "multi_thread")]
async fn old_outputs_go_away() -> Outcome {
    let old = "home/.hermes/cache/terminal-output/out-1-2-dead.log";
    let chat =
        new_chat(json!({"dirs": ["home/.hermes/cache/terminal-output"], "files": {old: "old"}}))?;
    let long_ago = std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(1);
    fs::File::options()
        .write(true)
        .open(chat.path(old))?
        .set_modified(long_ago)?;
    chat.run(json!({"command": "true"})).await?;
    assert!(!chat.path(old).exists());
    Ok(())
}

/// The package has no other place for commands yet. A command must then not run on this computer instead.
#[tokio::test(flavor = "multi_thread")]
async fn another_backend_never_runs_a_command_here() -> Outcome {
    let chat = new_chat(json!({"env": {"TERMINAL_ENV": "docker"}}))?;
    let answer = chat.run(json!({"command": "touch made"})).await?;
    assert_eq!(answer["status"], "disabled");
    assert!(!chat.path("work/made").exists());
    let is_ready = chat.tool.check_fn.as_ref().ok_or("no check")?;
    assert!(!is_ready());
    Ok(())
}

async fn start(
    chat: &Chat,
    args: Value,
) -> Result<Arc<ferrmes_terminal_tool::Program>, Box<dyn Error>> {
    let answer = chat.tool.handler.execute(args, &chat.context).await?;
    let answer: Value = serde_json::from_str(answer.as_text().ok_or("no text")?)?;
    let id = answer["session_id"]
        .as_str()
        .ok_or_else(|| answer.to_string())?;
    Ok(chat.programs.get(id).ok_or("no such program")?)
}

/// The answer for the background gives a number. Behind it is a program with its output, its input and its end.
#[tokio::test(flavor = "multi_thread")]
async fn a_program_in_the_background_can_be_read_and_stopped() -> Outcome {
    // Without this file, the login shell of some systems starts with a text for the user.
    let quiet = json!({"home/.hushlogin": ""});
    let chat = new_chat(json!({"env": {"OPENAI_API_KEY": "synthetic-1"}, "files": quiet}))?;
    let command = "echo \"${OPENAI_API_KEY-hidden} $PYTHONUNBUFFERED\"; echo err >&2; (exit 3)";
    let short = start(&chat, json!({"command": command, "background": true})).await?;
    eventually("the end of the program", || short.exit_code().is_some()).await?;
    assert_eq!(short.exit_code(), Some(3));
    assert_eq!(short.output(), "hidden 1\nerr\n");

    let long = start(&chat, json!({"command": "echo $$ > leader; sleep 300 & echo $! > child; wait", "background": true})).await?;
    let mut family = Vec::new();
    for name in ["leader", "child"] {
        family.push(process(&chat.path("work").join(name)).await?);
    }
    assert!(long.exit_code().is_none() && family.iter().all(|process| runs(process)));
    tokio::task::spawn_blocking(move || long.stop()).await?;
    for process in family {
        eventually("the end of the process", || !runs(&process)).await?;
    }
    Ok(())
}

/// `test_live_pty_subprocess_unblocked_by_cursor_report` in `test_pty_query_responder.py` of Hermes, with the tool.
#[tokio::test(flavor = "multi_thread")]
async fn a_program_with_a_terminal_can_ask_and_read_it() -> Outcome {
    let chat = new_chat(json!({}))?;
    let command = "test -t 0 && test -t 1 && stty size && stty -echo -icanon; printf 'alpha\\033[6n'; \
        dd bs=1 count=6 2>/dev/null | od -An -c; stty echo icanon; read line; echo \"got $line\"";
    let program = start(
        &chat,
        json!({"command": command, "background": true, "pty": true}),
    )
    .await?;
    eventually("the answer of the terminal", || {
        program.output().contains("033   [   1   ;   1   R")
    })
    .await?;
    assert!(program.output().contains("30 120"), "{}", program.output());
    assert!(!program.output().contains("[6n"), "{}", program.output());
    program.write(b"hello\n")?;
    eventually("the end of the program", || program.exit_code().is_some()).await?;
    assert_eq!(program.exit_code(), Some(0));
    assert!(
        program.output().contains("got hello"),
        "{}",
        program.output()
    );
    Ok(())
}

/// Hermes ends the programs of the background with itself (`kill_all` in `process_registry.py`).
#[tokio::test(flavor = "multi_thread")]
async fn programs_end_with_the_tool() -> Outcome {
    let chat = new_chat(json!({}))?;
    start(
        &chat,
        json!({"command": "echo $$ > leader; sleep 300", "background": true}),
    )
    .await?;
    let leader = process(&chat.path("work/leader")).await?;
    let folder = chat.close();
    eventually("the end of the program", || !runs(&leader)).await?;
    drop(folder);
    Ok(())
}

/// The words after `sh -c`.
fn words(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| (*word).to_owned()).collect()
}

/// `_hm_run_exec_quick_command` in `gateway/run_inbound_hooks.py` of Hermes: stdout, else stderr, and no key of the gateway.
#[tokio::test(flavor = "multi_thread")]
async fn a_command_of_the_settings_gives_its_output() -> Outcome {
    let env = json!({
        "OPENROUTER_API_KEY": "synthetic", "HERMES_SESSION_KEY": "synthetic", "HERMES_TURN_LINEAGE": "1", "PLAIN": "yes",
    });
    let chat = new_chat(json!({"env": env}))?;
    let shows_env = "echo $OPENROUTER_API_KEY $HERMES_SESSION_KEY $HERMES_TURN_LINEAGE $PLAIN";
    for (words_of_case, output) in [
        (vec!["echo out; echo err >&2"], "out\n"),
        (vec!["echo err >&2; exit 3"], "err\n"),
        (vec!["true"], ""),
        (vec!["echo $0 $1", "a", "b"], "a b\n"),
        (vec![shows_env], "yes\n"),
    ] {
        let end = chat.terminal.run_quick(words(&words_of_case)).await;
        assert_eq!(
            end,
            QuickEnd::Output(output.as_bytes().to_vec()),
            "{words_of_case:?}"
        );
    }
    let end = chat.terminal.run_quick(words(&["a\0b"])).await;
    assert_eq!(end, QuickEnd::Failed("embedded null byte".to_owned()));
    Ok(())
}

/// `_stop_exec_tree` in `gateway/run_inbound_hooks.py` of Hermes: a program that left the group of the shell ends too, and
/// so does one that the shell left behind.
#[tokio::test(flavor = "multi_thread")]
async fn a_command_of_the_settings_ends_with_all_its_programs() -> Outcome {
    let chat = new_chat(json!({}))?;
    for (names, command) in [
        (
            vec!["shell", "group", "session"],
            "sleep 60 & echo $! > group; setsid sh -c 'echo $$ > session; sleep 60' & echo $$ > shell; wait",
        ),
        (vec!["group"], "sleep 60 & echo $! > group"),
    ] {
        let folder = tempfile::tempdir()?;
        let command = format!("cd {} && {{ {command}\n}}", folder.path().display());
        let terminal = Arc::clone(&chat.terminal);
        let run = tokio::spawn(async move { terminal.run_quick(words(&[&command])).await });
        let mut programs = Vec::new();
        for name in names {
            programs.push(process(&folder.path().join(name)).await?);
        }
        let last = programs.last().ok_or("no program")?;
        assert!(runs(last), "{programs:?}");
        run.abort();
        for program in &programs {
            eventually("the end of a program", || !runs(program)).await?;
        }
    }
    Ok(())
}

/// `_EXEC_QUICK_COMMAND_TIMEOUT` in `gateway/run_inbound_hooks.py` of Hermes. Here the shell ends at once, and what it left
/// holds the pipe.
#[tokio::test(start_paused = true)]
async fn a_command_of_the_settings_has_thirty_seconds() -> Outcome {
    let chat = new_chat(json!({}))?;
    let begin = tokio::time::Instant::now();
    let end = chat.terminal.run_quick(words(&["sleep 60 &"])).await;
    assert_eq!(end, QuickEnd::TimedOut);
    assert_eq!(begin.elapsed(), Duration::from_secs(30));
    Ok(())
}
