//! One message to iMessage, through the helper program of a gateway that runs.

use std::path::Path;

use serde::de::IgnoredAny;
use serde_json::{Map, Value, json};

use super::App;
use crate::gateway::{
    commands::step::{Step, except},
    python::{first_letters, is_true, str_of},
    rules::{Rule, live::Live, macros::flow, values::members},
};

pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.photon.adapter:_standalone_send",
        |call, chat_id: Value, message: Option<String>, media_files: Option<Vec<Value>>| {
            let files = media_files.unwrap_or_default();
            send(
                App::of(call, HERE),
                chat_id,
                message.unwrap_or_default(),
                files,
            )
        }
    ),
    flow!(
        "plugins.platforms.photon.adapter:_standalone_error",
        |call| async { refused(&Live::argument(call, "resp")).await }
    ),
];

const HERE: &str = "plugins.platforms.photon.adapter:";

/// What the helper program said, or its answer when it did not do the work.
type Said<'a> = Result<Map<String, Value>, Live<'a>>;

/// The helper program of a gateway.
struct Helper<'a> {
    client: Live<'a>,
    address: String,
    /// It has the key, so it stays in Python.
    head: Value,
}

impl<'a> Helper<'a> {
    async fn ask(&self, path: &str, body: Value) -> Step<Said<'a>> {
        let address = [format!("{}{path}", self.address)];
        let named = json!({"json": body, "headers": self.head});
        let answer = self.client.part_of_named("post", address, named).await?;
        if answer.field::<i64>("status_code").await? != 200 {
            return Ok(Err(answer));
        }
        let said: Option<Map<String, Value>> = answer.call("json", ()).await?;
        let said = said.filter(|said| said.get("ok").is_some_and(is_true));
        Ok(said.ok_or(answer))
    }
}

async fn send(app: App<'_>, chat: Value, message: String, files: Vec<Value>) -> Step<Value> {
    if !app.own("HTTPX_AVAILABLE").is_true().await? {
        return app.problem("httpx not installed").await;
    }
    let mut port = app.extra().await?.get("sidecar_port").await?;
    if port.is_none() {
        let read = app.own("_get_scoped_secret");
        port = read.call("", ["PHOTON_SIDECAR_PORT"]).await?;
    }
    let usual = app.own("_DEFAULT_SIDECAR_PORT");
    let mut port: Value = app.own("_coerce_port").call("", (port, usual)).await?;
    let mut key = app.secret("PHOTON_SIDECAR_TOKEN").await?;
    if key.is_none() {
        // A gateway that runs writes the key and the place of its helper program into a file.
        let read = app.own("_standalone_token_from_record");
        let known = read.part_of("", [port]).await?;
        port = known.value(1).await?;
        key = super::filled(known.item(0).await?).await?;
        if key.is_none() {
            return app.problem(&known.value::<String>(2).await?).await;
        }
    }
    let host: String = app.own("_DEFAULT_SIDECAR_BIND").field("").await?;
    let address = format!("http://{host}:{}", str_of(&port));
    let work = async {
        let make = app.own("httpx.AsyncClient");
        let scope = make
            .open("", (), json!({"timeout": 30.0, "trust_env": false}))
            .await?;
        let talk = async {
            let helper = Helper {
                client: scope.object()?,
                address,
                head: json!({"X-Hermes-Sidecar-Token": key}),
            };
            all(&app, &helper, &chat, &message, files).await
        };
        let done = talk.await;
        scope.leave(done).await
    };
    let answer = match except(work.await)? {
        Ok(Ok(id)) => return Ok(json!({"success": true, "message_id": id})),
        Ok(Err(answer)) => answer,
        Err(error) => {
            let text = format!("Photon standalone send failed: {}", error.text());
            return app.problem(&text).await;
        }
    };
    app.own("_standalone_error").call("", [answer]).await
}

/// Sends the text and then each file. The result is the id of the last message.
async fn all<'a>(
    app: &App<'a>,
    helper: &Helper<'a>,
    chat: &Value,
    message: &str,
    files: Vec<Value>,
) -> Step<Result<Value, Live<'a>>> {
    let keep = app.own("_record_sent_text_async");
    let mut last = Value::Null;
    if !message.is_empty() {
        let link: Option<String> = app.own("_richlink_candidate").call("", [message]).await?;
        let link = link.filter(|link| !link.is_empty());
        let mut said = None;
        if let Some(link) = &link {
            let body = json!({"spaceId": chat, "url": link});
            said = helper.ask("/send-richlink", body).await?.ok();
        }
        // Also when the card of a link does not go out, the text does.
        let said = match said {
            Some(said) => said,
            None => {
                let is_markdown =
                    app.own("_markdown_enabled").call("", ()).await? && link.is_none();
                let text = app.own("_sidecar_payload_text");
                let text: String = text.call("", (message, is_markdown)).await?;
                let most: usize = app.own("_MAX_MESSAGE_LENGTH").field("").await?;
                let mut body = json!({"spaceId": chat, "text": first_letters(&text, most)});
                if is_markdown {
                    body["format"] = "markdown".into();
                }
                match helper.ask("/send", body).await? {
                    Ok(said) => said,
                    Err(answer) => return Ok(Err(answer)),
                }
            }
        };
        last = said.get("messageId").cloned().unwrap_or_default();
        keep.call::<IgnoredAny>("", (chat, &last, message)).await?;
    }
    for file in files {
        let [path, is_voice] = members(&file).map_or(&[][..], Vec::as_slice) else {
            continue;
        };
        let check = app.own("BasePlatformAdapter.validate_media_delivery_path");
        let path: Option<String> = check.call("", [str_of(path)]).await?;
        let Some(path) = path.filter(|path| !path.is_empty()) else {
            tracing::warn!("[photon] standalone send skipping unsafe path");
            continue;
        };
        let kind = if is_true(is_voice) {
            "voice"
        } else {
            "attachment"
        };
        let mime: Value = app.own("_guess_mime").call("", [&path]).await?;
        let make = app.own("_attachment_body");
        let named = json!({"kind": kind, "mime_type": mime});
        let body: Value = make.call_named("", (chat, &path), named).await?;
        let said = match helper.ask("/send-attachment", body).await? {
            Ok(said) => said,
            Err(answer) => return Ok(Err(answer)),
        };
        let id = said.get("messageId").cloned().unwrap_or_default();
        let name = Path::new(&path).file_name().unwrap_or_default();
        let label = app.own("_attachment_label");
        let label: String = label.call("", (kind, name.to_string_lossy())).await?;
        keep.call::<IgnoredAny>("", (chat, &id, label)).await?;
        if is_true(&id) {
            last = id;
        }
    }
    Ok(Ok(last))
}

/// What the helper program could not do. `retryable` says that nothing came to the chat. The program can also say it
/// after a time without an answer, and then the message can be there, so this never says yes.
async fn refused(answer: &Live<'_>) -> Step<Value> {
    let own = |name: &str| answer.other(&format!("{HERE}{name}"));
    let said = except(answer.call::<Value>("json", ()).await)?.unwrap_or_default();
    let known = |name: &str| said.get(name).filter(|value| is_true(value)).map(str_of);
    let class = known("error_class").unwrap_or_else(|| "sidecar_error".to_owned());
    let status: i64 = answer.field("status_code").await?;
    let text = if class == "target_not_allowed" {
        own("_TARGET_NOT_ALLOWED_MESSAGE").field("").await?
    } else if status == 200 {
        known("error").unwrap_or_else(|| "sidecar reported failure".to_owned())
    } else {
        let text: String = answer.field("text").await?;
        format!("sidecar returned {status}: {}", first_letters(&text, 200))
    };
    let mut result: Map<String, Value> = own("send_error").call("", [text]).await?;
    result.insert("error_class".to_owned(), class.into());
    result.insert("retryable".to_owned(), false.into());
    Ok(Value::Object(result))
}
