//! The files and pictures that a person adds to a message: their size, their names, and where the agent finds them.

use std::{
    fs,
    io::{self, Write as _},
    os::unix::fs::DirBuilderExt as _,
    path::{Path, PathBuf},
    sync::LazyLock,
};

use base64::{
    Engine as _,
    alphabet::STANDARD,
    engine::{GeneralPurpose, GeneralPurposeConfig},
};
use regex::{Regex, RegexBuilder};
use serde_json::{Value, json};

use super::own;
use crate::gateway::{
    busy::{NONE, made},
    clients::module,
    commands::step::{Step, except, is_a},
    python::{is_space, is_true, pattern, str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        log::blocking,
        macros::{flow, for_python, plain},
        values::{Bytes, HermesPath, Tuple},
    },
};

/// `re.IGNORECASE`.
const ANY_CASE: u64 = 2;
const NO_SETTINGS: &str = "hermes_cli.config_backend:ConfigBackendUnavailable";
const NOT_READABLE: &str = "tui_gateway.prompt_attachments:AttachmentReadPermissionError";
const TOO_MUCH: &str = "builtins:OverflowError";
/// How much of a file goes to its copy in one step.
const STEP: usize = 1024 * 1024;

pub(super) const RULES: &[Rule] = &[
    plain!(
        "tui_gateway.prompt_attachments:_too_large",
        &[],
        |call, label: String, size: isize, max_bytes: usize| too_large(&label, size, max_bytes)
    ),
    flow!(
        "tui_gateway.prompt_attachments:_b64_payload",
        |call, raw: Value, data_url_re: String, flags: u64, max_bytes: usize, label: String| async {
            let any = Live::name(call, "base64:b64decode");
            let form = RegexBuilder::new(&data_url_re)
                .dot_matches_new_line(true)
                .case_insensitive(flags & ANY_CASE != 0)
                .build()
                .map_err(|_| for_python())?;
            let raw = text_of(&raw).ok_or_else(for_python)?;
            payload(&any, raw, &form, max_bytes, &label).await
        }
    ),
    flow!(
        "tui_gateway.prompt_attachments:_decode_attach_base64",
        |call, raw: Value, mime_prefix: String, max_bytes: usize, label: String| async {
            let any = Live::name(call, "base64:b64decode");
            let kind = regex::escape(&mime_prefix);
            let form = RegexBuilder::new(&format!("^data:{kind}[a-zA-Z0-9.+-]*;base64,(.*)$"))
                .dot_matches_new_line(true)
                .build()
                .map_err(|_| for_python())?;
            let raw = text_of(&raw).ok_or_else(for_python)?;
            match except(payload(&any, raw, &form, max_bytes, &label).await)? {
                Err(error) if error.is(TOO_MUCH) => Err(error),
                done => Ok(done.ok()),
            }
        }
    ),
    flow!(
        "tui_gateway.prompt_attachments:_decode_inline_attachment_data_url",
        |call, data_url: String, max_bytes: Option<usize>| async {
            static FORM: LazyLock<Regex> =
                LazyLock::new(|| pattern("(?is)^data:[^;,]*(?:;[^;,=]+=[^;,]+)*;base64,(.*)$"));
            let any = Live::name(call, "tui_gateway.server:_ATTACHMENT_MAX_BYTES");
            let most: usize = any.field("").await?;
            let most = max_bytes.map_or(most, |wanted| wanted.min(most));
            match payload(&any, &data_url, &FORM, most, "attachment").await {
                Err(error) if is_a(&any, &error, &["builtins:ValueError"]).await? => {
                    let text = "invalid data_url payload";
                    Err(HermesError::new("builtins:ValueError", text).because(&error))
                }
                done => done,
            }
        }
    ),
    plain!(
        "tui_gateway.prompt_attachments:_sniff_image_ext",
        &[],
        |call, img_bytes: Bytes, filename: String| {
            let end = split_end(last_name(&filename)).1;
            if end.is_empty() {
                end_of_picture(&img_bytes.0).to_owned()
            } else {
                end.to_lowercase()
            }
        }
    ),
    plain!(
        "tui_gateway.prompt_attachments:_format_ref_value",
        &[],
        |call, value: String| quoted(value)
    ),
    plain!(
        "tui_gateway.prompt_attachments:_sanitize_attachment_name",
        &[],
        |call, name: Value| safe_name(&name)
    ),
    flow!(
        "tui_gateway.prompt_attachments:_session_home_dir",
        |call, name: String| async {
            let chat = Live::argument(call, "session");
            let home: Value = chat.call("get", ["profile_home"]).await?;
            if name == "attachments" {
                let place = own(&chat, "_profile_attachments_storage");
                let place: String = place.call("", [&home]).await?;
                let find = own(&chat, "_session_attachments_workspace");
                if place == "workspace"
                    && let Some(folder) = find.make("", [&chat]).await?
                {
                    return folder.make("joinpath", [".hermes", "attachments"]).await;
                }
            }
            let join = chat.other("operator:truediv");
            join.make("", (home_or_own(&chat, &home), name)).await
        }
    )
    .keeps(&["session"]),
    flow!(
        "tui_gateway.prompt_attachments:_profile_attachments_storage",
        |call, profile_home: Value| async {
            let any = Live::name(call, "tui_gateway.server:logger");
            let home = home_or_own(&any, &profile_home);
            match storage(&any, &home).await {
                Err(error) if is_a(&any, &error, &[NO_SETTINGS]).await? => {
                    let form =
                        "attachments.storage for %s unavailable (%s); staging in the profile home";
                    let line = (form, home, error.field("code"));
                    any.call::<()>("warning", line).await?;
                    Ok(Value::from(""))
                }
                place => Ok(except(place)?.ok().flatten().unwrap_or_else(|| "".into())),
            }
        }
    ),
    flow!(
        "tui_gateway.prompt_attachments:_session_attachments_workspace",
        |call| async {
            let chat = Live::argument(call, "session");
            let home: Value = chat.call("get", ["profile_home"]).await?;
            let is_far = own(&chat, "_cwd_is_remote").part_of("", [home]).await?;
            if is_far.is_true().await? {
                return Ok(None);
            }
            Ok(except(writable(&chat).await)?.ok().flatten())
        }
    )
    .keeps(&["session"]),
    flow!(
        "tui_gateway.prompt_attachments:stage_image_bytes",
        |call, directory: Value, img_bytes: Bytes, ext: String, prefix: String| async {
            let folder = serde_json::from_value(directory.clone())
                .map(|HermesPath { path }| path)
                .ok()
                .or_else(|| directory.as_str().map(PathBuf::from))
                .filter(|folder| folder.is_absolute())
                .ok_or_else(for_python)?;
            let work = move || stage(&folder, &img_bytes.0, &ext, &prefix);
            let path = blocking(work)
                .await?
                .map_err(|error| HermesError::os(&error))?;
            Ok(HermesPath { path })
        }
    ),
    flow!(
        "tui_gateway.prompt_attachments:_attachment_ref_path",
        |call| async {
            let target = Live::argument(call, "target");
            let folder = workspace(&target.given("session")).await?;
            let HermesPath { path: folder } = folder.field("").await?;
            let HermesPath { path } = target.call("resolve", NONE).await?;
            let shown = match path.strip_prefix(&folder) {
                Ok(rest) if rest == Path::new("") => Path::new("."),
                Ok(rest) => rest,
                Err(_) => &path,
            };
            Ok(shown.to_string_lossy().into_owned())
        }
    )
    .keeps(&["session"]),
    flow!(
        "tui_gateway.prompt_attachments:_read_attachment_bytes",
        |call, max_bytes: usize| async {
            let path = Live::argument(call, "path");
            let file = path.open("open", ["rb"], json!({})).await?;
            let source = file.object()?;
            let read = async {
                let part = source.part_of("read", [max_bytes + 1]).await?;
                if part.length().await? > max_bytes {
                    let state = made("os:fstat", &[source.call::<i64>("fileno", NONE).await?]);
                    let size: isize = path
                        .function("builtins:getattr", (state, "st_size"))
                        .await?;
                    let text = too_large("attachment", size, max_bytes);
                    return Err(HermesError::new("builtins:ValueError", text));
                }
                Ok(part)
            };
            let done = read.await;
            file.leave(done).await
        }
    ),
    flow!(
        "tui_gateway.prompt_attachments:_stage_browser_file_attachment",
        |call| async {
            let chat = Live::argument(call, "session");
            let parse = chat.other("hermes_cli.staged_uploads:parse_staged_upload");
            let Tuple {
                items: (home, path),
            }: Tuple<(String, Value)> = parse.call("", [chat.given("staged_upload")]).await?;
            let source: HermesPath = chat
                .other("hermes_cli.staged_uploads:resolve_staged_upload")
                .call("", (made("pathlib:Path", &[home]), path))
                .await?;
            let named = json!({
                "raw_path": source.path.to_string_lossy(),
                "data_url": "",
                "name": chat.given("name"),
                "max_bytes": chat.other("hermes_constants:WEBAPP_ATTACHMENT_MAX_BYTES"),
                "staged": true,
            });
            own(&chat, "_stage_session_file_attachment")
                .make_named("", [&chat], named)
                .await
        }
    )
    .keeps(&["session"]),
    flow!(
        "tui_gateway.prompt_attachments:_referenced_in_place",
        |call, staged: bool| async {
            let path = Live::argument(call, "path");
            let (chat, folder) = (path.given("session"), path.given("workspace"));
            if staged || !path.call::<bool>("is_relative_to", [folder]).await? {
                return Ok(false);
            }
            match module(&path, "hermes_cli.staged_uploads").await {
                // A Hermes without the web page has no way to load a file up.
                Err(error) if is_a(&path, &error, &["builtins:ImportError"]).await? => {
                    return Ok(true);
                }
                uploads => uploads?,
            };
            let home: Value = chat.call("get", ["profile_home"]).await?;
            let is_upload = path.other("hermes_cli.staged_uploads:is_staged_upload");
            let is_upload: bool = is_upload
                .call("", (home_or_own(&path, &home), &path))
                .await?;
            Ok(!is_upload)
        }
    )
    .keeps(&["session"]),
    flow!(
        "tui_gateway.prompt_attachments:_stage_session_file_attachment",
        |call,
         raw_path: Value,
         data_url: Value,
         name: Value,
         max_bytes: Option<usize>,
         staged: bool| async {
            let chat = Live::argument(call, "session");
            let wanted = Wanted {
                raw_path,
                data_url,
                name,
                most: max_bytes,
                is_staged: staged,
            };
            let items = wanted.store(&chat).await?;
            Ok(Tuple { items })
        }
    )
    .keeps(&["session"]),
    flow!(
        "tui_gateway.prompt_attachments:AttachmentReadPermissionError.__init__",
        |call, exc: HermesError| async {
            let this = Live::argument(call, "self");
            let path = this.given("path");
            let parts = (
                &this,
                exc.field("errno"),
                exc.field("strerror"),
                made("builtins:str", &[&path]),
            );
            this.other("builtins:PermissionError.__init__")
                .call::<()>("", parts)
                .await?;
            this.set("source_path", path).await
        }
    ),
];

fn too_large(label: &str, size: isize, most: usize) -> String {
    let most = most / (1024 * 1024);
    format!("{label} too large ({size} bytes; cap is {most} MB)")
}

/// `value or ""` for a text. `None` is another thing than a text.
fn text_of(value: &Value) -> Option<&str> {
    if value.is_null() {
        return Some("");
    }
    value.as_str()
}

/// The bytes in a text, with or without the start of a `data:` address. A text that is too long is not decoded.
pub(super) async fn payload(
    any: &Live<'_>,
    raw: &str,
    form: &Regex,
    most: usize,
    label: &str,
) -> Step<Bytes> {
    /// Python takes a last sign with more bits than the file needs.
    const AS_PYTHON: GeneralPurpose = GeneralPurpose::new(
        &STANDARD,
        GeneralPurposeConfig::new().with_decode_allow_trailing_bits(true),
    );
    let text = strip(raw);
    let inner = form.captures(text).and_then(|found| found.get(1));
    let text: String = inner
        .map_or(text, |inner| inner.as_str())
        .split(is_space)
        .collect();
    let length = text.chars().count();
    if length > 4 * (most.saturating_add(2) / 3) {
        let padding = text.len() - text.trim_end_matches('=').len();
        let size = (length * 3 / 4).cast_signed() - padding.cast_signed();
        return Err(HermesError::new(TOO_MUCH, too_large(label, size, most)));
    }
    let Ok(bytes) = AS_PYTHON.decode(&text) else {
        // Python has the words of the error.
        let named = json!({"validate": true});
        return any
            .other("base64:b64decode")
            .call_named("", [text], named)
            .await;
    };
    if bytes.len() > most {
        let text = too_large(label, bytes.len().cast_signed(), most);
        return Err(HermesError::new(TOO_MUCH, text));
    }
    Ok(Bytes(bytes))
}

/// `Path(text).name`.
pub(super) fn last_name(path: &str) -> &str {
    let mut parts = path.split('/');
    parts
        .rfind(|part| !matches!(*part, "" | "."))
        .unwrap_or_default()
}

/// A name without its end, and the end, such as `.txt`. A dot at the start of a name begins no end.
pub(super) fn split_end(name: &str) -> (&str, &str) {
    let start = name.len() - name.trim_start_matches('.').len();
    let dot = name[start..]
        .rfind('.')
        .map_or(name.len(), |dot| start + dot);
    name.split_at(dot)
}

/// The end of the name for a picture without a name.
fn end_of_picture(picture: &[u8]) -> &'static str {
    match picture {
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => ".webp",
        [0xff, 0xd8, 0xff, ..] => ".jpg",
        [b'G', b'I', b'F', b'8', b'7' | b'9', b'a', ..] => ".gif",
        [b'B', b'M', ..] => ".bmp",
        _ => ".png",
    }
}

/// Quotes a name that a reference such as `@file:name` cannot hold as it is.
fn quoted(value: String) -> String {
    static NEEDS_QUOTES: LazyLock<Regex> =
        LazyLock::new(|| pattern(r#"[\s\x1c-\x1f()\[\]{}<>"'`]|:\d+(?:-\d+)?$|[,.;!?]$"#));
    if !NEEDS_QUOTES.is_match(&value) {
        return value;
    }
    match ['`', '"', '\'']
        .into_iter()
        .find(|quote| !value.contains(*quote))
    {
        Some(quote) => format!("{quote}{value}{quote}"),
        None => value,
    }
}

/// The name of a file without a folder and without hidden signs.
fn safe_name(name: &Value) -> String {
    static HIDDEN: LazyLock<Regex> = LazyLock::new(|| pattern(r"[\x00-\x1f]+"));
    let name = if is_true(name) {
        str_of(name)
    } else {
        String::new()
    };
    let name = HIDDEN.replace_all(last_name(strip(&name)), "_");
    match strip(&name).trim_matches('.') {
        "" => "attachment".to_owned(),
        name => name.to_owned(),
    }
}

/// Writes a picture into a file with a new name that only the owner can read.
fn stage(folder: &Path, picture: &[u8], end: &str, start: &str) -> io::Result<PathBuf> {
    if let Some(parent) = folder.parent() {
        fs::create_dir_all(parent)?;
    }
    match fs::DirBuilder::new().mode(0o700).create(folder) {
        Err(error) if !folder.is_dir() => return Err(error),
        _ => {}
    }
    let mut file = tempfile::Builder::new()
        .prefix(&format!("{start}_"))
        .suffix(end)
        .rand_bytes(8)
        .tempfile_in(folder)?;
    file.write_all(picture)?;
    file.as_file().sync_all()?;
    let (_, path) = file.keep().map_err(|error| error.error)?;
    Ok(path)
}

/// The home of the profile of a chat, or the one of this server.
fn home_or_own(any: &Live<'_>, home: &Value) -> Value {
    if is_true(home) {
        made("pathlib:Path", &[home])
    } else {
        json!(own(any, "_hermes_home"))
    }
}

/// The folder in which a chat works.
async fn workspace<'a>(chat: &Live<'a>) -> Step<Live<'a>> {
    let folder = own(chat, "_session_cwd").part_of("", [chat]).await?;
    let folder = chat.other("pathlib:Path").part_of("", [folder]).await?;
    folder.part_of("resolve", NONE).await
}

/// Where the settings of a profile put the files.
async fn storage(any: &Live<'_>, home: &Value) -> Step<Option<Value>> {
    let path = any
        .other("operator:truediv")
        .part_of("", (home, "config.yaml"))
        .await?;
    let is_there = any.other("hermes_cli.config_backend:config_exists");
    if !is_there.part_of("", [&path]).await?.is_true().await? {
        return Ok(None);
    }
    let settings = any
        .other("hermes_cli.config_effective:load_user_config_effective")
        .part_of("", [path])
        .await?;
    let Some(files) = settings.make("get", ["attachments"]).await? else {
        return Ok(None);
    };
    if !files.is_one_of(&["builtins:dict"]).await? {
        return Ok(None);
    }
    let section = any.other("hermes_cli.config_schema:AttachmentsSection");
    let section = section.part_of("parse", [files]).await?;
    section.field("storage").await
}

/// The folder of a chat, if this computer can keep files in it.
async fn writable<'a>(chat: &Live<'a>) -> Step<Option<Live<'a>>> {
    let folder = workspace(chat).await?;
    let store = folder
        .part_of("joinpath", [".hermes", "attachments"])
        .await?
        .part_of("resolve", NONE)
        .await?;
    // The files of a project can bring a link that leads out of it.
    if !store.call::<bool>("is_relative_to", [&folder]).await? {
        return Ok(None);
    }
    let own_home: Value = chat.call("get", ["attachment_own_home"]).await?;
    if is_true(&own_home) {
        chat.other("agent.context_references:_ensure_own_profile_path")
            .call::<Value>("", (store, own_home))
            .await?;
    }
    let is_folder: bool = folder.call("is_dir", NONE).await?;
    Ok(is_folder.then_some(folder))
}

/// A file that a person adds to a message. It is on this computer, or its bytes come with the request.
struct Wanted {
    raw_path: Value,
    data_url: Value,
    name: Value,
    most: Option<usize>,
    is_staged: bool,
}

/// What goes into the new file.
enum Source<'a> {
    File(Live<'a>),
    Bytes(Live<'a>),
}

impl Wanted {
    /// Where the agent finds the file, and whether this is a copy.
    async fn store<'a>(&self, chat: &Live<'a>) -> Step<(Live<'a>, bool)> {
        let folder = workspace(chat).await?;
        let found = match self.find(chat).await? {
            Some(path) => match self.open(chat, &path, &folder).await {
                Err(error) if is_a(chat, &error, &["builtins:PermissionError"]).await? => {
                    if !is_true(&self.data_url) {
                        let refusal = chat.other(NOT_READABLE);
                        let refusal = refusal.part_of("", (path, &error)).await?;
                        return Err(HermesError::made(NOT_READABLE, &refusal).because(&error));
                    }
                    None
                }
                opened => {
                    let Some(source) = opened? else {
                        return Ok((path, false));
                    };
                    let name: String = path.field("name").await?;
                    Some((source, name))
                }
            },
            None => None,
        };
        let (source, name) = match found {
            Some(found) => found,
            None => self.sent_bytes(chat).await?,
        };
        let target = copy(chat, &source, &name).await;
        if let Source::File(file) = &source {
            file.call::<Value>("close", NONE).await?;
        }
        Ok((target?.part_of("resolve", NONE).await?, true))
    }

    /// The path that the person wrote, if there is such a file.
    async fn find<'a>(&self, chat: &Live<'a>) -> Step<Option<Live<'a>>> {
        if !is_true(&self.raw_path) {
            return Ok(None);
        }
        let Ok(cli) = except(module(chat, "cli").await)? else {
            return Ok(None);
        };
        let dropped = cli.make("_detect_file_drop", [&self.raw_path]).await?;
        let found = match dropped {
            Some(dropped) if dropped.is_true().await? => {
                Some(dropped.part_of("__getitem__", ["path"]).await?)
            }
            _ => {
                let Tuple { items: (path, _) }: Tuple<(Value, Value)> =
                    cli.call("_split_path_input", [&self.raw_path]).await?;
                cli.make("_resolve_attachment_path", [path]).await?
            }
        };
        let Some(found) = found else {
            return Ok(None);
        };
        let path = chat.other("pathlib:Path").part_of("", [found]).await?;
        path.make("resolve", NONE).await
    }

    /// Opens a file of this computer. `None` is a file that the agent can use where it is.
    async fn open<'a>(
        &self,
        chat: &Live<'a>,
        path: &Live<'a>,
        folder: &Live<'a>,
    ) -> Step<Option<Source<'a>>> {
        let stays: bool = own(chat, "_referenced_in_place")
            .call_named("", (chat, path, folder), json!({"staged": self.is_staged}))
            .await?;
        if stays {
            // Not each file that is there can be read.
            path.within("open", ["rb"], async { Ok(()) }).await?;
            return Ok(None);
        }
        Ok(Some(match self.most {
            None => Source::File(path.part_of("open", ["rb"]).await?),
            Some(most) => {
                let read = own(chat, "_read_attachment_bytes");
                Source::Bytes(read.part_of("", (path, most)).await?)
            }
        }))
    }

    /// The bytes that came with the request, and a name for them.
    async fn sent_bytes<'a>(&self, chat: &Live<'a>) -> Step<(Source<'a>, String)> {
        if !is_true(&self.data_url) {
            let text = "file not found on gateway and no data_url provided";
            return Err(HermesError::new("builtins:ValueError", text));
        }
        let bytes = own(chat, "_decode_inline_attachment_data_url")
            .part_of_named("", [&self.data_url], json!({"max_bytes": self.most}))
            .await?;
        let name = if is_true(&self.name) {
            safe_name(&self.name)
        } else if is_true(&self.raw_path) {
            safe_name(&last_name(&str_of(&self.raw_path)).into())
        } else {
            safe_name(&Value::Null)
        };
        Ok((Source::Bytes(bytes), name))
    }
}

/// Writes the file into the folder for the files of a chat, under a name that is free.
async fn copy<'a>(chat: &Live<'a>, source: &Source<'a>, name: &str) -> Step<Live<'a>> {
    let root = own(chat, "_session_home_dir")
        .part_of("", (chat, "attachments"))
        .await?;
    root.call_named::<()>("mkdir", NONE, json!({"parents": true, "exist_ok": true}))
        .await?;
    let name = safe_name(&name.into());
    let (stem, end) = split_end(&name);
    let mut target = root.part_of("__truediv__", [&name]).await?;
    let mut number = 2;
    let file = loop {
        // A link is a name in use, also when it leads to nothing.
        if !own(chat, "os.path.lexists")
            .call::<bool>("", [&target])
            .await?
        {
            match target.part_of("open", ["xb"]).await {
                Err(error) if is_a(chat, &error, &["builtins:FileExistsError"]).await? => {}
                file => break file?,
            }
        }
        let name = format!("{stem}-{number}{end}");
        target = root.part_of("__truediv__", [name]).await?;
        number += 1;
    };
    let write = async {
        match source {
            Source::File(from) => {
                let copy = chat.other("shutil:copyfileobj");
                copy.call::<()>("", (from, &file, STEP)).await
            }
            Source::Bytes(bytes) => file.call::<Value>("write", [bytes]).await.map(drop),
        }
    };
    if let Err(error) = except(file.hold("", write).await)? {
        target
            .call_named::<()>("unlink", NONE, json!({"missing_ok": true}))
            .await?;
        return Err(error);
    }
    Ok(target)
}
