//! Sends one message without a gateway, for example the result of a timed job.

use serde::Deserialize;
use serde_json::{Value, json};

use super::{
    answers::{problem, receipt_of, short},
    names::quiet,
    orders::printed,
    own,
    settings::{Extra, extra_of, home_channel, program, reply_mode, server},
};
use crate::gateway::{
    commands::step::{Step, is_a},
    python::{is_true, str_of, strip},
    rules::{
        Rule,
        live::Live,
        macros::{flow, for_python},
        values::{AnyPath, Plain},
    },
};

/// The files of a message, or none.
type Files = Option<Vec<Value>>;

pub(in crate::gateway) const RULES: &[Rule] = &[flow!(
    "plugins.platforms.buzz.adapter:_standalone_send",
    |call, chat_id: Option<String>, message: String, thread_id: Value, media_files: Files| async {
        let config = Live::argument(call, "pconfig");
        let extra = extra_of(&config).await?;
        let files = media_files.unwrap_or_default();
        let files: Option<Vec<String>> = files.iter().map(place_of).collect();
        let files = files.ok_or_else(for_python)?;
        let has_files = !files.is_empty();
        let mut args = vec![
            "messages".to_owned(),
            "send".to_owned(),
            "--channel".to_owned(),
        ];
        args.push(strip(&chat_id.unwrap_or_default()).to_owned());
        args.extend(["--content".to_owned(), "-".to_owned()]);
        if is_true(&thread_id) && reply_mode(&config, &extra).await? != "off" {
            args.extend(["--reply-to".to_owned(), str_of(&thread_id)]);
        }
        args.extend(
            files
                .into_iter()
                .flat_map(|file| ["--file".to_owned(), file]),
        );
        match send(&config, &extra, args, &message).await? {
            Ok(id) if has_files => {
                Ok(json!({"success": true, "message_id": id, "media_delivered": true}))
            }
            Ok(id) => Ok(json!({"success": true, "message_id": id})),
            Err(problem) => {
                own(&config, "send_error")
                    .call("", [format!("Buzz standalone send{problem}")])
                    .await
            }
        }
    }
)];

/// The place of a file. Some callers give a pair, and then the first part has the place.
fn place_of(file: &Value) -> Option<String> {
    let pair = file.get("$tuple").unwrap_or(file).as_array();
    let file = pair.and_then(|pair| pair.first()).unwrap_or(file);
    let AnyPath(path) = AnyPath::deserialize(file).ok()?;
    path.into_os_string().into_string().ok()
}

/// Sends the message. The answer is its id, or the end of a sentence that says what went wrong.
async fn send(
    config: &Live<'_>,
    extra: &Extra,
    mut args: Vec<String>,
    text: &str,
) -> Step<Result<String, String>> {
    let settings = Plain(extra.clone().into());
    let server = server(config, extra).await?;
    let key: String = own(config, "_resolve_private_key")
        .call("", [&settings])
        .await?;
    let owner = match own(config, "_resolve_auth_tag")
        .call::<String>("", [&settings])
        .await
    {
        Err(error) if is_a(config, &error, &["builtins:ValueError"]).await? => {
            return Ok(Err(format!(": {}", error.text())));
        }
        owner => owner?,
    };
    let program = program(config, extra).await?;
    let wrong = |text: &str| Ok(Err(format!(": {text}")));
    if server.is_empty() || key.is_empty() {
        return wrong("BUZZ_RELAY_URL and BUZZ_PRIVATE_KEY must be configured");
    }
    if program.is_empty() {
        return wrong("buzz CLI binary not found");
    }
    if args[3].is_empty() {
        args[3] = home_channel(config, extra).await?;
    }
    if args[3].is_empty() {
        return wrong("no target channel (set BUZZ_HOME_CHANNEL)");
    }
    let run = async |text: &str, owner: Option<&str>| {
        let mut named = json!({"relay_url": server, "private_key": key, "input_text": text});
        if let Some(owner) = owner {
            named["auth_tag"] = json!(owner);
        }
        printed(
            own(config, "_exec_buzz")
                .call_named("", (&program, &args), named)
                .await?,
        )
    };
    let work = async {
        let done = run(text, Some(&owner)).await?;
        match quiet(text, &done.errors).filter(|_| done.code != 0) {
            Some(quiet) => {
                tracing::info!(
                    "Buzz: retrying standalone message after unresolved presentation-mention preflight"
                );
                // Hermes does not give the mark of the owner here.
                run(&quiet, None).await
            }
            None => Ok(done),
        }
    };
    let done = match work.await {
        Err(error) if is_a(config, &error, &["builtins:OSError"]).await? => {
            return Ok(Err(format!(
                " failed to launch CLI: {}",
                short(error.text(), None)
            )));
        }
        done => done?,
    };
    if done.code != 0 {
        return Ok(Err(format!(
            " failed: {}",
            problem(config, &done.errors, done.code, None).await?
        )));
    }
    let receipt = receipt_of(config, &done.text).await?;
    Ok(receipt.map_err(|problem| format!(" failed: {problem}")))
}
