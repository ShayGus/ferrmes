//! `diagnostics.share_nous`: sends the logs and the settings of Hermes, without secrets, to its makers. The client asks
//! the person before.

use serde_json::{Value, json};

use super::{
    super::step::{Step, except},
    Request,
};
use crate::{
    python::{first_letters, strip},
    rules::{
        Rule,
        live::Live,
        values::{Plain, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!("tui_gateway.methods_config:_redact_client_text", |call| {
        let text: String = call.get("text")?;
        let most: usize = call.get("cap")?;
        without_secrets(&Live::argument(&call, "text"), &text, most).await
    }),
    function!("tui_gateway.methods_config:_safe_client_label", |call| {
        let label: String = call.get("label")?;
        Step::Ok(safe_label(&label))
    }),
    function!(
        "tui_gateway.methods_config:_.diagnostics.share_nous",
        |call| { share(&Request::of(&call)?).await }
    ),
];

const REDACT: &str = "hermes_cli.debug_redaction:redact_debug_support_text";

/// Takes the secrets out of a text of the client, and cuts it.
///
/// The search is slow for a long text. So it gets at most three times the length of the answer, up to the end of a
/// line, and a secret at the cut is still whole.
async fn without_secrets(any: &Live<'_>, text: &str, most: usize) -> Step<String> {
    let twice = first_letters(text, 2 * most);
    let more = first_letters(&text[twice.len()..], most);
    let part = match more.find('\n') {
        Some(end) => &text[..=twice.len() + end],
        None => twice,
    };
    any.other(REDACT)
        .call_named("", [part], json!({"max_chars": most}))
        .await
}

/// A name for a file from a name that the client gave. It cannot lead to another folder.
fn safe_label(label: &str) -> String {
    let is_safe = |sign: &char| sign.is_alphanumeric() || "._- ()".contains(*sign);
    let safe: String = label.chars().filter(is_safe).collect();
    let mut safe = first_letters(strip(&safe), 64).to_owned();
    while safe.contains("..") {
        safe = safe.replace("..", ".");
    }
    strip(safe.trim_start_matches('.')).to_owned()
}

async fn share(request: &Request<'_>) -> Step<Value> {
    match except(send(request).await)? {
        Ok(answer) => Ok(answer),
        Err(error) => {
            let error: String = request.any.function(REDACT, [&error]).await?;
            Ok(request.ok(json!({"ok": false, "error": error})))
        }
    }
}

async fn send(request: &Request<'_>) -> Step<Value> {
    const USUAL_LINES: u64 = 200;
    const MOST_FILES: usize = 4;
    const MOST_LETTERS: usize = 524_288;
    const MOST_LETTERS_OF_ERROR: usize = 8_000;

    let lines = request.get("log_lines").as_u64();
    let lines = lines.filter(|lines| (10..=2000).contains(lines));
    let named = json!({"log_lines": lines.unwrap_or(USUAL_LINES), "redact": true});
    let files = request.any.other("hermes_cli.debug:collect_share_bundle");
    let files = files.part_of_named("", (), named).await?;
    let error = request.get("error_context").as_str().map(strip);
    if let Some(error) = error.filter(|error| !error.is_empty()) {
        let error = without_secrets(&files, error, MOST_LETTERS_OF_ERROR).await?;
        files.put("", "error-context.txt", error).await?;
    }
    let more = request.get("extra_files").as_object();
    for (label, text) in more.into_iter().flatten().take(MOST_FILES) {
        let label = safe_label(label);
        let text = text.as_str().filter(|text| !strip(text).is_empty());
        if let Some(text) = text.filter(|_| !label.is_empty()) {
            let text = without_secrets(&files, text, MOST_LETTERS).await?;
            files.put("", format!("client/{label}"), text).await?;
        }
    }
    let pack = files.other("hermes_cli.debug:build_nous_bundle");
    let pack = pack
        .part_of_named("", [&files], json!({"redact": true}))
        .await?;
    let Plain(sent) = files
        .function("hermes_cli.diagnostics_upload:share_to_nous", [pack])
        .await?;
    let either = |one: &str, other: &str| {
        let one = sent.get(one).filter(|value| is_true(value));
        one.or_else(|| sent.get(other)).cloned().unwrap_or_default()
    };
    let address = either("viewUrl", "view_url");
    let id = sent.get("id").cloned().unwrap_or_default();
    if !is_true(&address) && !is_true(&id) {
        let no = "upload succeeded but returned no view URL or id";
        return Ok(request.ok(json!({"ok": false, "error": no})));
    }
    let ends = either("expiresAt", "expires_at");
    let answer = json!({"ok": true, "view_url": address, "upload_id": id, "expires_at": ends});
    Ok(request.ok(Plain(answer)))
}
