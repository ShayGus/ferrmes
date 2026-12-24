//! The requests of a person who writes a message: a picture, a sound, a video or the pages of a PDF for it, and the
//! answer to a question.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::{
    attachments::{last_name, split_end},
    own,
};
use crate::gateway::{
    busy::NONE,
    clients::module,
    commands::{
        loose::split_lines,
        server::Request,
        step::{Step, except, is_a},
    },
    python::{is_true, str_of, strip},
    rules::{
        Call, Rule,
        live::Live,
        macros::{flow, for_python},
        values::{HermesPath, Set, Tuple},
    },
};

pub(super) const RULES: &[Rule] = &[
    flow!("tui_gateway.methods_prompt:_.image.attach", |call| async {
        attach_picture(&read(call)?).await
    }),
    flow!("tui_gateway.methods_prompt:_.media.attach", |call| async {
        attach_media(&read(call)?).await
    }),
    flow!("tui_gateway.methods_prompt:_.pdf.attach", |call| async {
        attach_pages(&read(call)?).await
    }),
    flow!("tui_gateway.methods_prompt:_.image.detach", |call| async {
        detach(&read(call)?).await
    }),
    flow!(
        "tui_gateway.methods_prompt:_.input.detect_drop",
        |call| async { find_dropped(&read(call)?).await }
    ),
    flow!(
        "tui_gateway.methods_prompt:_.request.answer",
        |call| async { answer(&read(call)?).await }
    ),
    flow!(
        "tui_gateway.methods_prompt:_queue_attached_media",
        |call, kind: String, extra: Value| async {
            let chat = Live::argument(call, "session");
            let HermesPath { path } = call.get("media_path").ok_or_else(for_python)?;
            let path = path.to_string_lossy();
            let mut answer = json!({"attached": true, "kind": kind, "path": path});
            answer["name"] = last_name(&path).into();
            answer["count"] = add(&chat, "attached_media", &path).await?.into();
            if let (Some(answer), Value::Object(extra)) = (answer.as_object_mut(), extra) {
                answer.extend(extra);
            }
            Ok(answer)
        }
    )
    .keeps(&["session"]),
];

fn read(call: &Call) -> Step<Request<'_>> {
    Request::of(call).ok_or_else(for_python)
}

/// The answer to a question of the agent, from a window that did not get the question itself. The question can have
/// ended before.
async fn answer(request: &Request<'_>) -> Step<Value> {
    let id = request.get("id");
    let id = if is_true(id) {
        str_of(id)
    } else {
        String::new()
    };
    let result = request.get("result");
    if id.is_empty() || !result.is_object() {
        return Ok(request.no(4002, "id and an object result required"));
    }
    let frame = json!({"jsonrpc": "2.0", "id": id, "result": result});
    let here = request
        .any
        .other("tui_gateway.server_requests:resolve_response");
    let elsewhere = request.server("_relay_compute_host_response");
    let is_taken = here.part_of("", [&frame]).await?.is_true().await?
        || elsewhere.part_of("", [&frame]).await?.is_true().await?;
    let status = if is_taken { "ok" } else { "expired" };
    Ok(request.ok(json!({"status": status})))
}

/// The chat of the request, or the answer that refuses it. `_sess_building` also starts the agent of the chat.
async fn chat_of<'a>(request: &Request<'a>, find: &str) -> Step<Result<Live<'a>, Value>> {
    let found = request
        .server(find)
        .part_of("", (&request.any, &request.id))
        .await?;
    let refusal: Value = found.value(1).await?;
    if is_true(&refusal) {
        return Ok(Err(refusal));
    }
    let chat = found.item(0).await?;
    chat.map(Ok).ok_or_else(for_python)
}

/// Adds a path to a list of a chat, and gives the new length of the list.
async fn add(chat: &Live<'_>, list: &str, path: &str) -> Step<usize> {
    let empty: [Value; 0] = [];
    let list = chat.part_of("setdefault", (list, empty)).await?;
    list.call::<()>("append", [path]).await?;
    list.length().await
}

/// The number of pictures that wait for the next message.
async fn pictures(chat: &Live<'_>) -> Step<usize> {
    let list = chat.part_of("__getitem__", ["attached_images"]).await?;
    list.length().await
}

/// A file that a person dropped into the terminal, or whose path the person wrote.
struct Dropped {
    path: PathBuf,
    /// The words behind the path.
    rest: String,
    is_picture: bool,
}

impl Dropped {
    async fn read(any: &Live<'_>, text: &str) -> Step<Option<Self>> {
        let find = module(any, "cli").await?;
        let found: Option<Map<String, Value>> = find.call("_detect_file_drop", [text]).await?;
        let Some(mut found) = found.filter(|found| !found.is_empty()) else {
            return Ok(None);
        };
        let mut take = |name: &str| found.remove(name).unwrap_or_default();
        let path = serde_json::from_value(take("path"));
        let HermesPath { path } = path.map_err(|_| for_python())?;
        Ok(Some(Self {
            path,
            is_picture: is_true(&take("is_image")),
            rest: take("remainder").as_str().unwrap_or_default().to_owned(),
        }))
    }

    /// The same for a path with a text behind it. An error is the text that is no path.
    async fn or_written(any: &Live<'_>, text: &str) -> Step<Result<Self, String>> {
        if let Some(found) = Self::read(any, text).await? {
            return Ok(Ok(found));
        }
        let cli = module(any, "cli").await?;
        let split = cli.call("_split_path_input", [text]).await?;
        let Tuple {
            items: (token, rest),
        }: Tuple<(String, String)> = split;
        let path: Option<HermesPath> = cli.call("_resolve_attachment_path", [&token]).await?;
        Ok(match path {
            Some(HermesPath { path }) => Ok(Self {
                path,
                rest,
                is_picture: false,
            }),
            None => Err(token),
        })
    }

    fn shown(&self) -> String {
        self.path.to_string_lossy().into_owned()
    }

    fn end(&self) -> String {
        split_end(last_name(&self.shown())).1.to_lowercase()
    }

    /// The words of the person, or a line that names the file.
    fn text(&self, kind: &str) -> String {
        if self.rest.is_empty() {
            format!("[User attached {kind}: {}]", last_name(&self.shown()))
        } else {
            self.rest.clone()
        }
    }
}

async fn attach_picture(request: &Request<'_>) -> Step<Value> {
    let chat = match chat_of(request, "_sess_building").await? {
        Ok(chat) => chat,
        Err(refusal) => return Ok(refusal),
    };
    let raw = request.text("path");
    if raw.is_empty() {
        return Ok(request.no(4015, "path required"));
    }
    let attach = async {
        let known: Set<String> = request.any.other("cli:_IMAGE_EXTENSIONS").field("").await?;
        let found = match Dropped::or_written(&request.any, &raw).await? {
            Ok(found) => found,
            Err(token) => return Ok(request.no(4016, format!("image not found: {token}"))),
        };
        let path = found.shown();
        if !known.items.contains(&found.end()) {
            let text = format!("unsupported image: {}", last_name(&path));
            return Ok(request.no(4016, text));
        }
        add(&chat, "attached_images", &path).await?;
        let named = json!({"remainder": found.rest, "text": found.text("image")});
        let path = HermesPath { path: found.path };
        let answer = request
            .server("_attached_image_result")
            .part_of_named("", (&chat, path), named)
            .await?;
        Ok(request.ok(answer))
    };
    Ok(match except(attach.await)? {
        Ok(answer) => answer,
        Err(error) => request.no(5027, error.text()),
    })
}

async fn attach_media(request: &Request<'_>) -> Step<Value> {
    let any = &request.any;
    let chat = match chat_of(request, "_sess_building").await? {
        Ok(chat) => chat,
        Err(refusal) => return Ok(refusal),
    };
    let raw = request.text("path");
    if raw.is_empty() {
        return Ok(request.no(4015, "path required"));
    }
    let attach = async {
        let found = match Dropped::or_written(any, &raw).await? {
            Ok(found) => found,
            Err(token) => return Ok(request.no(4016, format!("media not found: {token}"))),
        };
        let path = HermesPath {
            path: found.path.clone(),
        };
        let kind: Option<String> = any
            .function("agent.media_input:media_kind", [&path])
            .await?;
        let Some(kind) = kind else {
            let text = format!("unsupported media: {}", last_name(&found.shown()));
            return Ok(request.no(4016, text));
        };
        let named = json!({"remainder": found.rest, "text": found.text(&kind)});
        let answer = any
            .other("tui_gateway.methods_prompt:_queue_attached_media")
            .part_of_named("", (&chat, path, kind), named)
            .await?;
        Ok(request.ok(answer))
    };
    match attach.await {
        Err(error) if is_a(any, &error, &["builtins:OSError", "builtins:ValueError"]).await? => {
            Ok(request.no(5027, error.text()))
        }
        answer => answer,
    }
}

async fn detach(request: &Request<'_>) -> Step<Value> {
    let chat = match chat_of(request, "_sess_building").await? {
        Ok(chat) => chat,
        Err(refusal) => return Ok(refusal),
    };
    let raw = request.text("path");
    if raw.is_empty() {
        return Ok(request.no(4015, "path required"));
    }
    let empty: [Value; 0] = [];
    let mut images: Vec<Value> = chat.call("setdefault", ("attached_images", empty)).await?;
    let before = images.len();
    images.retain(|path| *path != raw);
    let count = images.len();
    chat.put("", "attached_images", images).await?;
    let clips: Option<Vec<Value>> = chat.call("get", ["attached_media"]).await?;
    let mut clips = clips.unwrap_or_default();
    // The same file can be there twice, and the person takes one of them away.
    let last = clips.iter().rposition(|path| *path == raw);
    if let Some(last) = last {
        clips.remove(last);
    }
    chat.put("", "attached_media", clips).await?;
    let is_away = count != before || last.is_some();
    Ok(request.ok(json!({"detached": is_away, "count": count})))
}

async fn find_dropped(request: &Request<'_>) -> Step<Value> {
    let chat = match chat_of(request, "_sess_nowait").await? {
        Ok(chat) => chat,
        Err(refusal) => return Ok(refusal),
    };
    let text = request.get("text");
    let text = if is_true(text) {
        str_of(text)
    } else {
        String::new()
    };
    let find = async {
        let Some(found) = Dropped::read(&request.any, &text).await? else {
            return Ok(request.ok(json!({"matched": false})));
        };
        let path = found.shown();
        if !found.is_picture {
            let mut text = format!("[User attached file: {path}]");
            if !found.rest.is_empty() {
                text = format!("{text}\n{}", found.rest);
            }
            return Ok(request.ok(json!({
                "matched": true, "is_image": false, "path": path, "name": last_name(&path), "text": text,
            })));
        }
        let count = add(&chat, "attached_images", &path).await?;
        let mut answer = json!({
            "matched": true, "is_image": true, "path": path, "count": count, "text": found.text("image"),
        });
        extend(&mut answer, about(request, &found.path).await?);
        Ok(request.ok(answer))
    };
    Ok(match except(find.await)? {
        Ok(answer) => answer,
        Err(error) => request.no(5027, error.text()),
    })
}

/// The name of a picture, its size, and about how much of the room of a model it takes.
async fn about(request: &Request<'_>, path: &Path) -> Step<Map<String, Value>> {
    let path = HermesPath {
        path: path.to_owned(),
    };
    request.server("_image_meta").call("", [path]).await
}

fn extend(answer: &mut Value, more: Map<String, Value>) {
    if let Some(answer) = answer.as_object_mut() {
        answer.extend(more);
    }
}

/// Makes a picture of each page of a PDF with the program `pdftoppm`, and adds them to the next message.
async fn attach_pages(request: &Request<'_>) -> Step<Value> {
    let any = &request.any;
    let chat = match chat_of(request, "_sess_building").await? {
        Ok(chat) => chat,
        Err(refusal) => return Ok(refusal),
    };
    let program: Value = any.function("shutil:which", ["pdftoppm"]).await?;
    if program.is_null() {
        let text = "pdftoppm not installed (poppler-utils package required)";
        return Ok(request.no(5028, text));
    }
    let path = request.text("path");
    let bytes = match request.text("content_base64") {
        bytes if request.is_set("content_base64") => bytes,
        _ => request.text("data"),
    };
    if path.is_empty() && bytes.is_empty() {
        return Ok(request.no(4015, "path or content_base64 required"));
    }
    let named = json!({"prefix": "pdf_attach_"});
    let folder = any.other("tempfile:TemporaryDirectory");
    let folder = folder.open("", NONE, named).await?;
    let place: String = folder.object()?.field("").await?;
    let done = render(request, &chat, &place, &path, &bytes).await;
    folder.leave(done).await
}

/// What the program wrote last, on one line.
fn last_lines(output: &str) -> String {
    let lines = split_lines(strip(output));
    lines[lines.len().saturating_sub(3)..].join(" | ")
}

async fn render(
    request: &Request<'_>,
    chat: &Live<'_>,
    place: &str,
    path: &str,
    bytes: &str,
) -> Step<Value> {
    let any = &request.any;
    let folder = HermesPath { path: place.into() };
    let source = (&request.id, &request.any, &folder, path, bytes);
    let source = own(any, "_pdf_attach_source").part_of("", source).await?;
    let refusal: Value = source.value(2).await?;
    if !refusal.is_null() {
        return Ok(refusal);
    }
    let file: HermesPath = source.value(0).await?;
    let name: String = source.value(1).await?;
    let pages = own(any, "_pdf_page_range")
        .call("", (&request.id, &request.any))
        .await?;
    let Tuple {
        items: (first, last, refusal),
    }: Tuple<(Value, Value, Value)> = pages;
    if !refusal.is_null() {
        return Ok(refusal);
    }
    let first = first.as_u64().ok_or_else(for_python)?;
    let pages = folder.path.join("page");
    let command = [
        "pdftoppm",
        "-png",
        "-r",
        "150",
        "-f",
        &first.to_string(),
        "-l",
        &last.to_string(),
        &file.path.to_string_lossy(),
        &pages.to_string_lossy(),
    ];
    let flags = any.other("hermes_cli._subprocess_compat:windows_hide_flags");
    let named = json!({
        "capture_output": true, "text": true, "timeout": 120, "stdin": any.other("subprocess:DEVNULL"),
        "encoding": "utf-8", "errors": "replace", "creationflags": flags.call::<Value>("", NONE).await?,
        "check": false,
    });
    let run = any.other("subprocess:run");
    let done = match run.part_of_named("", [command], named).await {
        Err(error) if is_a(any, &error, &["subprocess:TimeoutExpired"]).await? => {
            return Ok(request.no(5028, "pdftoppm timed out (>120s)"));
        }
        done => done?,
    };
    if done.field::<i64>("returncode").await? != 0 {
        let mut output: Option<String> = done.field("stderr").await?;
        if output.as_ref().is_none_or(String::is_empty) {
            output = done.field("stdout").await?;
        }
        let lines = last_lines(&output.unwrap_or_default());
        return Ok(request.no(5028, format!("pdftoppm failed: {lines}")));
    }
    let pages = any.other("pathlib:Path").part_of("", [&folder]).await?;
    let pages = pages.part_of("glob", ["page-*.png"]).await?;
    let pages: Vec<HermesPath> = any.function("builtins:sorted", [pages]).await?;
    if pages.is_empty() {
        let text = "pdftoppm produced no pages (corrupt PDF?)";
        return Ok(request.no(5028, text));
    }
    let mut attached = Vec::new();
    for (index, page) in (first..).zip(&pages) {
        let file = page.path.to_string_lossy();
        let stem = split_end(last_name(&file)).0;
        let shown = stem.split_once('-').map_or(stem, |(_, number)| number);
        let number = shown.trim().parse::<u64>().unwrap_or(index);
        let picture = any.other("pathlib:Path").part_of("", [page]).await?;
        let picture = picture.part_of("read_bytes", NONE).await?;
        let named = json!({"prefix": format!("pdf_p{shown}")});
        let HermesPath { path } = own(any, "_queue_attached_image")
            .call_named("", (chat, picture, ".png"), named)
            .await?;
        let mut entry = json!({"path": path.to_string_lossy(), "page": number});
        extend(&mut entry, about(request, &path).await?);
        attached.push(entry);
    }
    let count = attached.len();
    Ok(request.ok(json!({
        "attached": true, "filename": name, "pages_attached": count, "pages": attached,
        "count": pictures(chat).await?, "text": format!("[User attached PDF: {name} ({count} page(s))]"),
    })))
}
