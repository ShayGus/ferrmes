//! A picture, a sound or a film that a client sends for the next message. The gateway saves it as a file.

use serde_json::{Value, json};

use super::{
    super::{
        loose::text,
        step::{Step, is_a, refusal},
    },
    Params, authorize, chat_id, check_names, home, in_thread,
};
use crate::gateway::{
    python::strip,
    rules::{HermesError, Rule, live::Live, values::is_true},
};

pub(super) const RULES: &[Rule] = &[
    function!("gateway.session_images:attach_bytes", |call| {
        let client = Live::argument(&call, "connection");
        let chat = Live::argument(&call, "ref");
        attach(&client, &chat, &call.get("params")?, call.get("media")?).await
    })
    .in_step(),
    function!(DISCARD, |call| {
        remove(&Live::argument(&call, "path")).await
    }),
    function!(PICTURE, |call| {
        let folder = Live::argument(&call, "directory");
        picture(&folder, &call.get("params")?).await
    }),
    function!(MEDIA, |call| {
        let folder = Live::argument(&call, "directory");
        media(&folder, &call.get("params")?).await
    }),
];

const DISCARD: &str = "gateway.session_images:_discard";
const PICTURE: &str = "gateway.session_images:_stage";
const MEDIA: &str = "gateway.session_images:_stage_media";
const PICTURES: [(&str, &str); 5] = [
    (".png", "image/png"),
    (".jpg", "image/jpeg"),
    (".jpeg", "image/jpeg"),
    (".gif", "image/gif"),
    (".webp", "image/webp"),
];
/// The sounds and the films that an agent can read.
const CLIPS: [(&str, &str); 23] = [
    (".mp3", "audio/mpeg"),
    (".wav", "audio/wav"),
    (".m4a", "audio/mp4"),
    (".aac", "audio/aac"),
    (".ogg", "audio/ogg"),
    (".oga", "audio/ogg"),
    (".opus", "audio/opus"),
    (".flac", "audio/flac"),
    (".weba", "audio/webm"),
    (".aiff", "audio/aiff"),
    (".aif", "audio/aiff"),
    (".amr", "audio/amr"),
    (".mp4", "video/mp4"),
    (".m4v", "video/mp4"),
    (".mov", "video/quicktime"),
    (".mkv", "video/x-matroska"),
    (".avi", "video/x-msvideo"),
    (".mpeg", "video/mpeg"),
    (".mpg", "video/mpeg"),
    (".3gp", "video/3gpp"),
    (".wmv", "video/x-ms-wmv"),
    (".flv", "video/x-flv"),
    (".webm", "video/webm"),
];

fn kind_of<'k>(kinds: &[(&str, &'k str)], end: &str) -> Option<&'k str> {
    let found = kinds.iter().find(|(name, _)| *name == end);
    found.map(|(_, kind)| *kind)
}

fn wrong_file(error: &HermesError) -> HermesError {
    refusal("invalid_params").because(error)
}

async fn attach(
    client: &Live<'_>,
    chat: &Live<'_>,
    params: &Params,
    is_media: bool,
) -> Step<Value> {
    let id = chat_id(chat).await?;
    let known = [
        "session_id",
        "profile",
        "content_base64",
        "data",
        "filename",
        "ext",
    ];
    check_names(params, &known)?;
    if !params.values().all(Value::is_string) {
        return Err(refusal("invalid_params"));
    }
    let is_open = async || client.call("subscriptions.__contains__", [&id]).await;
    if !is_open().await? {
        return Err(super::super::client::not_open(client).await?);
    }
    authorize(client, chat, params, "session:submit").await?;
    let explicit: Value = client.call("explicit_attachments_client", ()).await?;
    let is_waiting = !is_true(&explicit);
    let most = client.other("gateway.session_ingress_media:_ATTACHMENT_LIMIT");
    let most: usize = most.field("").await?;
    let is_full = async || {
        let staged = client.make("staged_images.get", [&id]).await?;
        Step::Ok(match staged {
            Some(staged) => staged.length().await? >= most,
            None => most == 0,
        })
    };
    if is_waiting && is_full().await? {
        return Err(refusal("invalid_params"));
    }
    // The gateway chooses the folder, and never the client.
    let folder = client.other("hermes_constants:get_hermes_dir");
    let named = json!({"home": home(&client.part("authority").await?).await?});
    let folder = folder
        .part_of_named("", ("cache/images", "image_cache"), named)
        .await?;
    let work = client.other(if is_media { MEDIA } else { PICTURE });
    let mut stored: Params = in_thread(client, (work, folder, params)).await?;
    let discard = async || {
        let args = (client.other(DISCARD), &stored["path"]);
        in_thread::<Value>(client, args).await
    };
    if !is_open().await? {
        discard().await?;
        return Err(refusal("permission_denied"));
    }
    if is_waiting {
        if is_full().await? {
            discard().await?;
            return Err(refusal("invalid_params"));
        }
        let staged = client.part_of("staged_images.setdefault", (&id, json!([])));
        let staged = staged.await?;
        let file = json!({"path": stored["path"], "mime": stored["mime"]});
        staged.call::<Value>("append", [file]).await?;
        stored.insert("count".to_owned(), staged.length().await?.into());
    }
    Ok(stored.into())
}

async fn remove(path: &Live<'_>) -> Step<Value> {
    let path: String = path.function("builtins:str", [path]).await?;
    match tokio::fs::remove_file(path).await {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(HermesError::os(&error)),
        _ => Ok(Value::Null),
    }
}

/// The content of the file as the client sent it.
fn content(params: &Params) -> String {
    let get = |name| params.get(name).map_or_else(String::new, text);
    let content = get("content_base64");
    if content.is_empty() {
        get("data")
    } else {
        content
    }
}

/// The end of the name of the file, as the client says it, without its point.
fn hint(params: &Params) -> String {
    let hint = params.get("ext").and_then(Value::as_str);
    let hint = strip(hint.unwrap_or_default()).to_lowercase();
    hint.trim_start_matches('.').to_owned()
}

fn of_files<'a>(any: &Live<'a>, name: &str) -> Live<'a> {
    any.other(&format!("tui_gateway.prompt_attachments:{name}"))
}

/// Saves the content under a new name.
async fn save<'a>(folder: &Live<'a>, data: &Live<'a>, end: &str, start: &str) -> Step<Live<'a>> {
    let save = of_files(folder, "stage_image_bytes");
    let named = json!({"prefix": start});
    match save.part_of_named("", (folder, data, end), named).await {
        Err(error) if is_a(folder, &error, &["builtins:OSError"]).await? => {
            Err(refusal("storage_unavailable").because(&error))
        }
        saved => saved,
    }
}

async fn picture(folder: &Live<'_>, params: &Params) -> Step<Value> {
    let most = of_files(folder, "_ATTACH_BYTES_MAX_BYTES");
    let named = json!({"mime_prefix": "image/", "max_bytes": most});
    let decode = of_files(folder, "_decode_attach_base64");
    let data = match decode.make_named("", [content(params)], named).await {
        Err(error) if is_a(folder, &error, &["builtins:OverflowError"]).await? => {
            return Err(wrong_file(&error));
        }
        data => data?,
    };
    let size = match &data {
        Some(data) => data.length().await?,
        None => 0,
    };
    let Some(data) = data.filter(|_| size > 0) else {
        return Err(refusal("invalid_params"));
    };
    let name = params.get("filename").map_or_else(String::new, text);
    let hint = hint(params);
    let name = match (name.as_str(), hint.as_str()) {
        ("", "") => String::new(),
        ("", hint) => format!("x.{hint}"),
        _ => name,
    };
    // The content says what it is, and the name only helps.
    let end = of_files(folder, "_sniff_image_ext");
    let end: Value = end.call("", (&data, name)).await?;
    let end = end.as_str().unwrap_or_default();
    let Some(kind) = kind_of(&PICTURES, end) else {
        return Err(refusal("invalid_params"));
    };
    let path = save(folder, &data, end, "upload").await?;
    let name: String = path.field("name").await?;
    let path: Value = path.function("builtins:str", [&path]).await?;
    Ok(json!({
        "attached": true, "path": path, "mime": kind, "name": name, "count": 1, "remainder": "",
        "text": format!("[User attached image: {name}]"), "bytes": size,
    }))
}

/// The end of a file name with its point, in small letters.
fn end_of(name: &str) -> String {
    let end = std::path::Path::new(name).extension();
    end.map_or_else(String::new, |end| {
        format!(".{}", end.to_string_lossy().to_lowercase())
    })
}

async fn media(folder: &Live<'_>, params: &Params) -> Step<Value> {
    let hint = hint(params);
    let end = if hint.is_empty() {
        let name = params.get("filename").and_then(Value::as_str);
        end_of(name.unwrap_or_default())
    } else {
        format!(".{hint}")
    };
    let Some(kind_of_name) = kind_of(&CLIPS, &end) else {
        return Err(refusal("invalid_params"));
    };
    let most = of_files(folder, "_MEDIA_ATTACH_BYTES_MAX_BYTES");
    let args = (
        content(params),
        "^data:[^;,]*;base64,(.*)$",
        folder.other("re:DOTALL"),
    );
    let named = json!({"max_bytes": most, "label": "media"});
    let decode = of_files(folder, "_b64_payload");
    let data = match decode.make_named("", args, named).await {
        Err(error)
            if is_a(
                folder,
                &error,
                &["builtins:OverflowError", "builtins:ValueError"],
            )
            .await? =>
        {
            return Err(wrong_file(&error));
        }
        data => data?,
    };
    let size = match &data {
        Some(data) => data.length().await?,
        None => 0,
    };
    let Some(data) = data.filter(|_| size > 0) else {
        return Err(refusal("invalid_params"));
    };
    let path = save(folder, &data, &end, "clip").await?;
    let kind: Option<String> = folder
        .function("agent.media_input:media_kind", [&path])
        .await?;
    let Some(kind) = kind else {
        path.function::<Value>(DISCARD, [&path]).await?;
        return Err(refusal("invalid_params"));
    };
    let mime = if kind_of_name.starts_with(&kind) {
        kind_of_name.to_owned()
    } else {
        format!("{kind}/{}", end.trim_start_matches('.'))
    };
    let name: String = path.field("name").await?;
    let path: Value = path.function("builtins:str", [&path]).await?;
    Ok(json!({
        "attached": true, "kind": kind, "path": path, "mime": mime, "name": name, "count": 1, "remainder": "",
        "text": format!("[User attached {kind}: {name}]"), "bytes": size,
    }))
}
