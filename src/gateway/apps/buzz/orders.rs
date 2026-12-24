//! Runs the program `buzz` for one order. The private key goes to it only as a variable, and never to a shell.

use std::{collections::HashMap, os::unix::process::ExitStatusExt, process::Stdio, time::Duration};

use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::Command,
    time::timeout,
};

use super::{answers::json_or, app, own, task};
use crate::gateway::{
    commands::step::{Step, read},
    python::{is_true, json_dumps},
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Plain, Tuple},
    },
};

pub(in crate::gateway) const RULES: &[Rule] = &[
    task!("_exec_buzz", |any,
                         cli_path: String,
                         args: Vec<String>,
                         relay_url: String,
                         private_key: String,
                         auth_tag: String,
                         input_text: Option<String>,
                         timeout: f64| async {
        let mut variables: HashMap<String, String> = any
            .function("terminal_backends.local:hermes_subprocess_env", ())
            .await?;
        let home = variables.get("HERMES_REAL_HOME").cloned();
        let home = home.ok_or_else(|| HermesError::new("builtins:KeyError", "HERMES_REAL_HOME"))?;
        variables.extend([
            ("HOME".to_owned(), home),
            ("BUZZ_RELAY_URL".to_owned(), relay_url),
            ("BUZZ_PRIVATE_KEY".to_owned(), private_key),
        ]);
        variables.remove("BUZZ_AUTH_TAG");
        if !auth_tag.is_empty() {
            variables.insert("BUZZ_AUTH_TAG".to_owned(), auth_tag);
        }
        let folder: String = any.function("os:getcwd", ()).await?;
        let mut command = Command::new(&cli_path);
        command
            .args(&args)
            .env_clear()
            .envs(variables)
            .current_dir(folder);
        let printed = match run(command, input_text, timeout).await {
            Ok(Some(printed)) => printed,
            Ok(None) => {
                let order = args.first().map_or_default(String::as_str);
                let text = format!("buzz {order} timed out after {timeout:?}s");
                let errors =
                    json_dumps(&json!({"error": "timeout", "message": text})).unwrap_or_default();
                Printed {
                    code: 124,
                    text: String::new(),
                    errors,
                }
            }
            Err(error) => return Err(HermesError::os(&error).with("filename", cli_path)),
        };
        Ok(Tuple {
            items: (printed.code, printed.text, printed.errors),
        })
    }),
    app!("_run_cli", |bot, args: Value, input_text: Value| async {
        if !is_true(&bot.field("_private_key").await?) {
            find_key(bot).await?;
        }
        let names = ["cli_path", "relay_url", "_private_key", "_auth_tag"];
        let Tuple {
            items: (program, server, key, tag),
        }: Tuple<(Value, Value, Value, Value)> = read(bot, &names).await?;
        let named = json!({"relay_url": server, "private_key": key, "auth_tag": tag, "input_text": input_text});
        own(bot, "_exec_buzz")
            .call_named::<Value>("", (program, args), named)
            .await
    }),
    app!("_cli_json", |bot, args: Value, default: Plain| async {
        let printed = order(bot, args).await?;
        if printed.code != 0 {
            return Ok(default);
        }
        json_or(bot, &printed.text, default.0).await.map(Plain)
    }),
];

/// What the program printed, and the number at its end.
pub(super) struct Printed {
    pub(super) code: i64,
    pub(super) text: String,
    pub(super) errors: String,
}

/// Takes the private key of the bot and the mark of its owner from the settings.
pub(super) async fn find_key(bot: &Live<'_>) -> Step<()> {
    let extra = bot.child("_extra").await?;
    let key: Value = own(bot, "_resolve_private_key").call("", [&extra]).await?;
    bot.set("_private_key", key).await?;
    let tag: Value = own(bot, "_resolve_auth_tag").call("", [&extra]).await?;
    bot.set("_auth_tag", tag).await
}

/// Runs the program for the bot. `order` is a list of texts.
pub(super) async fn order(bot: &Live<'_>, order: Value) -> Step<Printed> {
    printed(bot.call("_run_cli", [order]).await?)
}

/// The number at the end of the program, its text and its errors.
type Answer = (i64, Option<String>, Option<String>);

/// The answer of `_run_cli`.
pub(super) fn printed(answer: Value) -> Step<Printed> {
    let wrong =
        |error: serde_json::Error| HermesError::new("builtins:TypeError", error.to_string());
    let answer: Tuple<Answer> = serde_json::from_value(answer).map_err(wrong)?;
    let (code, text, errors) = answer.items;
    Ok(Printed {
        code,
        text: text.unwrap_or_default(),
        errors: errors.unwrap_or_default(),
    })
}

/// Gives the program its text and waits for its end. `None` means that it needed too much time.
async fn run(
    mut command: Command,
    input: Option<String>,
    longest: f64,
) -> std::io::Result<Option<Printed>> {
    let stdin = if input.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    };
    let mut child = command
        .stdin(stdin)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let (stdin, stdout, stderr) = (child.stdin.take(), child.stdout.take(), child.stderr.take());
    let write = async move {
        if let (Some(mut stdin), Some(input)) = (stdin, input) {
            // The program can end before it reads the text.
            stdin.write_all(input.as_bytes()).await.ok();
        }
    };
    let work = async { tokio::join!(write, all_of(stdout), all_of(stderr), child.wait()) };
    let longest = Duration::try_from_secs_f64(longest).unwrap_or_default();
    let Ok(((), text, errors, status)) = timeout(longest, work).await else {
        child.kill().await?;
        return Ok(None);
    };
    let status = status?;
    let code = status
        .code()
        .unwrap_or_else(|| -status.signal().unwrap_or_default());
    Ok(Some(Printed {
        code: code.into(),
        text: text?,
        errors: errors?,
    }))
}

async fn all_of(pipe: Option<impl AsyncReadExt + Unpin>) -> std::io::Result<String> {
    let mut bytes = Vec::new();
    if let Some(mut pipe) = pipe {
        pipe.read_to_end(&mut bytes).await?;
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_program_gets_a_text_and_ends_in_time() -> std::io::Result<()> {
        let program = |script: &str| {
            let mut command = Command::new("/bin/sh");
            command.args(["-c", script]);
            command
        };
        let done = run(
            program("cat; echo no >&2; exit 3"),
            Some("hi".to_owned()),
            20.0,
        )
        .await?;
        let done = done.map(|done| (done.code, done.text, done.errors));
        assert_eq!(done, Some((3, "hi".to_owned(), "no\n".to_owned())));
        assert!(run(program("exec sleep 20"), None, 0.05).await?.is_none());
        Ok(())
    }
}
