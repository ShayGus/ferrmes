//! `/curator` looks after the skills, and `/debug` makes a report about a problem.

use serde_json::{Value, json};

use super::{
    command::{Place, text},
    quoting,
    step::{Step, except},
};
use crate::gateway::{
    python::words,
    rules::{HermesError, Rule, live::Live, values::is_true},
};

pub(super) const RULES: &[Rule] = &[
    command!(
        "gateway.slash_commands:GatewaySlashCommandsMixin._handle_curator_command",
        curator
    ),
    function!(CURATE, |call| {
        let any = Live::argument(&call, "self");
        curate(&any, call.get("tokens")?).await
    }),
    command!(
        "gateway.slash_commands:GatewaySlashCommandsMixin._handle_debug_command",
        debug
    ),
    function!(COLLECT, |call| {
        let any = Live::argument(&call, "self");
        local_report(&any).await
    }),
    function!(UPLOAD, |call| {
        let any = Live::argument(&call, "self");
        upload_report(&any).await
    }),
];

const CURATE: &str =
    "gateway.slash_commands:GatewaySlashCommandsMixin._handle_curator_command.<locals>._run";
const COLLECT: &str = "gateway.slash_commands:GatewaySlashCommandsMixin._handle_debug_command.<locals>._collect_local";
const UPLOAD: &str = "gateway.slash_commands:GatewaySlashCommandsMixin._handle_debug_command.<locals>._collect_and_upload";

/// Runs a function of Rust in a thread of Python that knows the profile of the chat.
async fn in_thread(place: &Place<'_>, name: &str, mut known: Value) -> Step<Value> {
    let gateway = &place.gateway;
    known["self"] = json!(gateway);
    let work = gateway.callback(name, known, &[]).await?;
    place.ask("_run_in_executor_with_context", [work]).await
}

async fn curator(place: &Place<'_>) -> Step<Value> {
    let args: Option<String> = place.event().call("get_command_args", ()).await?;
    let mut words = quoting::split(&args.unwrap_or_default())
        .map_err(|problem| HermesError::new("builtins:ValueError", problem.to_string()))?;
    if words.is_empty() {
        words.push("status".to_owned());
    }
    in_thread(place, CURATE, json!({"tokens": words})).await
}

/// Runs the command of the terminal, and takes what it prints as the answer.
async fn curate(any: &Live<'_>, words: Value) -> Step<String> {
    let out = any.other("io:StringIO").part_of("", ()).await?;
    let run = async {
        let main = any.other("hermes_cli.curator:cli_main");
        match main.call::<Value>("", [words]).await {
            Ok(_) => Ok(()),
            // The parser of the terminal ends the program after its help and after a wrong word. Its text is the answer.
            Err(error) if error.is("builtins:SystemExit") => Ok(()),
            Err(error) if error.is_cancel() => Err(error),
            Err(error) => {
                let values = json!({"error": error});
                let line = text(any, "cli.commands.curator.failed", values).await?;
                out.call::<Value>("write", [line + "\n"]).await.map(drop)
            }
        }
    };
    let errors = any.other("contextlib:redirect_stderr");
    let errors = errors.within("", [&out], run);
    any.other("contextlib:redirect_stdout")
        .within("", [&out], errors)
        .await?;
    let printed: String = out.call("getvalue", ()).await?;
    Ok(printed.trim_end().to_owned())
}

/// Says what a report has in it. Only `/debug upload` sends one, and `/debug local` shows it on this computer.
async fn debug(place: &Place<'_>) -> Step<Value> {
    let args: Option<String> = place.event().call("get_command_args", ()).await?;
    let args = args.unwrap_or_default().to_lowercase();
    let has = |wanted| words(&args).any(|word| word == wanted);
    let has_other = words(&args).any(|word| word != "upload" && word != "nous");
    let is_local = place.from.app() == "local";
    let say = async |key| Ok(place.text(key, json!({})).await?.into());
    if has("local") {
        if !is_local {
            return say("gateway.debug.local_refused").await;
        }
        return in_thread(place, COLLECT, json!({})).await;
    }
    if !has("upload") || has_other {
        // "Do not upload" has the word too, but it is no yes.
        let hint = if is_local {
            "gateway.debug.upload_hint_local"
        } else {
            "gateway.debug.upload_hint"
        };
        let hint = place.text(hint, json!({})).await?;
        return Ok(format!("{}\n\n{hint}", privacy(&place.gateway).await?).into());
    }
    if has("nous") {
        // The person said yes to another place than the public one.
        return say("gateway.debug.nous_refused").await;
    }
    in_thread(place, UPLOAD, json!({})).await
}

/// What a report has in it, and who can read it.
async fn privacy(any: &Live<'_>) -> Step<String> {
    let text = any.other("hermes_cli.debug:_GATEWAY_PRIVACY_NOTICE");
    text.field("").await
}

const LOG_LINES: u32 = 200;

async fn local_report(any: &Live<'_>) -> Step<Value> {
    let report = any
        .other("hermes_cli.debug:collect_share_bundle")
        .part_of_named("", (), json!({"log_lines": LOG_LINES}))
        .await?;
    report.call("__getitem__", ["report"]).await
}

/// Puts a report without log lines and messages in a public place, and gives its address.
async fn upload_report(any: &Live<'_>) -> Step<String> {
    any.function::<Value>("hermes_cli.debug:_best_effort_sweep_expired_pastes", ())
        .await?;
    let report: Value = any
        .other("hermes_cli.debug_summary:collect_public_summary")
        .call_named("", (), json!({"log_lines": LOG_LINES}))
        .await?;
    let label = text(any, "gateway.debug.report_label", json!({})).await?;
    let sent = any.function::<String>("hermes_cli.debug:upload_to_pastebin", [report]);
    let address = match except(sent.await)? {
        Ok(address) => address,
        Err(error) => {
            let hide = "hermes_cli.debug_redaction:redact_debug_support_text";
            let error: Value = any.function(hide, [error]).await?;
            return text(any, "gateway.debug.upload_failed", json!({"error": error})).await;
        }
    };
    any.function::<Value>("hermes_cli.debug:_schedule_auto_delete", [[&address]])
        .await?;
    // The second place does not delete the report after six hours.
    let is_second: Value = any
        .function("hermes_cli.debug:_is_dpaste_url", [&address])
        .await?;
    let mut lines = vec![
        privacy(any).await?,
        String::new(),
        text(any, "gateway.debug.header", json!({})).await?,
        String::new(),
        format!("`{label}`  {address}"),
        String::new(),
    ];
    let mut keys = vec!["gateway.debug.full_logs_hint", "gateway.debug.share_hint"];
    if !is_true(&is_second) {
        keys.insert(0, "gateway.debug.auto_delete");
    }
    for key in keys {
        lines.push(text(any, key, json!({})).await?);
    }
    Ok(lines.join("\n"))
}
