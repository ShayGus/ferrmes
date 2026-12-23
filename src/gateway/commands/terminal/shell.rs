//! A command of the computer that a person types in a terminal chat after an exclamation mark. It runs in the folder of
//! the chat, and nothing of it goes into the chat.

use std::{process::Stdio, time::Duration};

use serde_json::{Map, Value, json};
use tokio::{fs, process::Command, time::timeout};

use super::{
    super::{
        local::parse,
        loose::text,
        step::{Explain, Step, refusal},
    },
    Params, authorize, bound, chat_id, check_names, in_thread,
};
use crate::gateway::{
    python::strip,
    rules::{Rule, live::Live, values::is_true},
};

pub(super) const RULES: &[Rule] = &[
    function!("gateway.session_shell:handlers", |call| {
        let client = Live::argument(&call, "connection");
        Ok(bound(&client, &[("shell.exec", EXECUTE)]))
    }),
    function!(EXECUTE, |call| {
        let client = Live::argument(&call, "connection");
        let chat = Live::argument(&call, "ref");
        execute(&client, &chat, &call.get("params")?).await
    })
    .in_step(),
    function!(RUN, |call| {
        let any = Live::name(&call, "agent.redact:redact_sensitive_text");
        let (command, folder): (String, String) = (call.get("command")?, call.get("cwd")?);
        run(&any, &command, &folder).await
    }),
];

const EXECUTE: &str = "gateway.session_shell:shell_exec";
const RUN: &str = "gateway.session_shell:_run";
const LIMIT: Duration = Duration::from_secs(30);
/// How many letters of the end of the two outputs a client gets.
const SHOWN: [usize; 2] = [4000, 2000];

async fn execute(client: &Live<'_>, chat: &Live<'_>, params: &Params) -> Step<Value> {
    check_names(params, &["session_id", "profile", "command"])?;
    let id = chat_id(chat).await?;
    let command = params.get("command").and_then(Value::as_str);
    let Some(command) = command.filter(|command| !strip(command).is_empty()) else {
        return Err(refusal("invalid_params"));
    };
    authorize(client, chat, params, "session:control").await?;
    let authority = client.part("authority").await?;
    authority
        .call::<Value>("_require_admission_open", ())
        .await?;
    let live = authority.part_of("sessions.__getitem__", [id]).await?;
    let (runner, source) = (
        authority.child("runner").await?,
        live.child("source").await?,
    );
    // Nobody sits at a keyboard in another kind of chat, and then this would open the computer to the outside.
    let is_local = "gateway.session_local:authorize_local_source";
    let is_local: Value = client.function(is_local, (&runner, &source)).await?;
    if is_local != true {
        return Err(refusal("permission_denied"));
    }
    let policy = client.other("gateway.session_policy:policy_for_source");
    let Some(policy) = policy.make("", (runner, source)).await? else {
        return Err(refusal("permission_denied"));
    };
    let terminal: String = policy.field("terminal_json").await?;
    let backend = text(&parse(&terminal)?["TERMINAL_ENV"]);
    let backend = strip(&backend).to_lowercase();
    if !["", "local"].contains(&backend.as_str()) {
        // The chat works on another computer, and this one must not take its place.
        return Err(refusal("unsupported_terminal_backend")
            .at("terminal.backend")
            .explain(backend));
    }
    // Nobody can ask a person here, so a command that needs a yes does not run.
    for check in ["detect_hardline_command", "detect_dangerous_command"] {
        let check = client.other(&format!("approval.detection.patterns:{check}"));
        let found = check.part_of("", [command]).await?;
        if is_true(&found.value(0).await?) {
            return Err(refusal("dangerous_command"));
        }
    }
    let folder: Value = policy.field("cwd").await?;
    in_thread(client, (client.other(RUN), command, folder)).await
}

/// The text of an output, with the ends of its lines as Python reads them.
fn read(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    text.replace("\r\n", "\n").replace('\r', "\n")
}

async fn run(any: &Live<'_>, command: &str, folder: &str) -> Step<Value> {
    if !fs::metadata(folder)
        .await
        .is_ok_and(|folder| folder.is_dir())
    {
        return Err(refusal("cwd_unavailable"));
    }
    // Without the passwords that the gateway knows.
    let env = any.other("terminal_backends.local:build_subprocess_env");
    let named = json!({"strip_launch_profile": true});
    let env: Map<String, Value> = env.call_named("", (), named).await?;
    let env = env
        .iter()
        .filter_map(|(name, value)| Some((name, value.as_str()?)));
    let mut shell = if cfg!(windows) {
        let mut shell = Command::new("cmd.exe");
        shell.arg("/c");
        shell
    } else {
        let mut shell = Command::new("/bin/sh");
        shell.arg("-c");
        shell
    };
    shell
        .arg(command)
        .current_dir(folder)
        .env_clear()
        .envs(env)
        .stdin(Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    shell.creation_flags(0x0800_0000);
    let done = match timeout(LIMIT, shell.output()).await {
        Err(_) => return Err(refusal("command_timeout")),
        Ok(Err(error)) => {
            tracing::debug!("A command of a person did not start: {error}");
            return Err(refusal("command_failed"));
        }
        Ok(Ok(done)) => done,
    };
    let redact = any.other("agent.redact:redact_sensitive_text");
    let mut shown = Vec::new();
    for (output, most) in [&done.stdout, &done.stderr].into_iter().zip(SHOWN) {
        // First the passwords, or else the cut could leave a half of one.
        let named = json!({"force": true, "redact_url_credentials": true});
        let clean: String = redact.call_named("", [read(output)], named).await?;
        let cut = clean.chars().count().saturating_sub(most);
        shown.push(clean.chars().skip(cut).collect::<String>());
    }
    Ok(json!({"stdout": shown[0], "stderr": shown[1], "code": code(done.status)}))
}

/// The number with which the command ended. A signal that stopped it is a number below zero.
fn code(status: std::process::ExitStatus) -> i32 {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(signal) = status.signal() {
            return -signal;
        }
    }
    status.code().unwrap_or(-1)
}
