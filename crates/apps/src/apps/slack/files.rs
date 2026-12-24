//! Files that a person sends in Slack: loading them, and what the person learns about a file that did not load.

use serde_json::{Map, Value, json};

use super::{HERE, broken, event, forwards};
use crate::{
    access::app_text::{is_command, not_loaded},
    apps::text::{ending, text_of},
    commands::{
        function,
        loose::dict,
        step::{Step, except},
    },
    pattern::Pattern,
    python::{is_true, str_of, strip},
    rules::{HermesError, Rule, live::Live, values::Tuple},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._note_attachment_failure",
        |call| {
            let detail: Option<String> = call.get("detail")?;
            let me = Live::argument(&call, "self");
            async {
                if let Some(detail) = detail.filter(|detail| !detail.is_empty()) {
                    me.given("notices").call::<()>("append", [&detail]).await?;
                    tracing::warn!("[Slack] {detail}");
                } else {
                    let parts = (me.given("fallback_msg"), me.given("fallback_args"));
                    let text: String = me.function("operator:mod", parts).await?;
                    tracing::warn!("{text}");
                }
                Step::Ok(())
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._resolve_file_stub",
        |call| {
            let (file, channel, team): (Value, Value, Value) = (
                call.get("f")?,
                call.get("channel_id")?,
                call.get("team_id")?,
            );
            let notes = Live::optional(&call, "notices");
            let me = Live::argument(&call, "self");
            async {
                let (file, note) = known_file(
                    &me,
                    dict(&file).ok_or_else(broken)?,
                    &channel,
                    &team,
                    notes.is_some(),
                )
                .await?;
                if let (Some(notes), Some(note)) = (notes, note) {
                    notes.call::<()>("append", [note]).await?;
                }
                Step::Ok(file)
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._describe_slack_api_error",
        |call| {
            let file: Value = call.get("file_obj")?;
            let answer = Live::optional(&call, "response");
            why_refused(answer.as_ref(), &file).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._describe_slack_download_failure",
        |call| {
            let file: Value = call.get("file_obj")?;
            why_not_loaded(&Live::argument(&call, "exc"), &file).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._cache_slack_file",
        |call| {
            let (sort, file, link): (String, Value, String) =
                (call.get("kind")?, call.get("f")?, call.get("url")?);
            let (kind, team): (String, Value) = (call.get("mimetype")?, call.get("team_id")?);
            load(
                &Live::argument(&call, "self"),
                &sort,
                dict(&file)?,
                &link,
                &kind,
                &team,
            )
            .await
            .map(|file| json!(file))
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._cache_slack_document",
        |call| {
            let (file, link): (Value, String) = (call.get("f")?, call.get("url")?);
            let (kind, team): (Option<String>, Value) =
                (call.get("mimetype")?, call.get("team_id")?);
            let kind = kind.unwrap_or_default();
            load_document(
                &Live::argument(&call, "self"),
                dict(&file)?,
                &link,
                &kind,
                &team,
            )
            .await
            .map(|file| json!(file))
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._collect_inbound_media",
        |call| {
            let (event, text): (Value, String) = (call.get("event")?, call.get("text")?);
            let (channel, team): (Value, Value) = (call.get("channel_id")?, call.get("team_id")?);
            let first: Vec<Value> = call.get("thread_root_media_urls")?;
            let kinds: Vec<Value> = call.get("thread_root_media_types")?;
            let mut all = Loaded {
                is_shown: vec![false; first.len()],
                paths: first,
                kinds,
                text,
            };
            let me = Live::argument(&call, "self");
            let done = load_all(&me, dict(&event)?, &channel, &team, &mut all).await;
            done.map(|()| json!({"$tuple": [all.paths, all.kinds, all.is_shown, all.text]}))
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._download_slack_file",
        |call| {
            let (link, ending, team): (Value, Value, Value) =
                (call.get("url")?, call.get("ext")?, call.get("team_id")?);
            let is_sound: bool = call.get("audio")?;
            let me = Live::argument(&call, "self");
            async {
                let named = json!({"team_id": team, "html_label": "media"});
                let content = me
                    .part_of_named("_download_slack_file_bytes", [link], named)
                    .await?;
                let sort = if is_sound { "audio" } else { "image" };
                let store = format!("gateway.platforms.base:cache_{sort}_from_bytes_async");
                me.function::<Value>(&store, (content, ending)).await
            }
            .await
        }
    ),
];

/// The largest file that the bot loads.
const MOST_BYTES: u64 = 20 * 1024 * 1024;
/// The largest text file that goes into the message.
const MOST_TEXT: usize = 100 * 1024;

/// Asks Slack for a file that came with its number only. The second value is a note for the person.
async fn known_file(
    me: &Live<'_>,
    file: &Map<String, Value>,
    channel: &Value,
    team: &Value,
    has_notes: bool,
) -> Step<(Option<Value>, Option<String>)> {
    let Some(id) = file.get("id").filter(|id| is_true(id)) else {
        return Ok((None, None));
    };
    let whole = Value::from(file.clone());
    let ask = async {
        let client = me
            .part_of_named("_get_client", [channel], json!({"team_id": team}))
            .await?;
        client
            .part_of_named("files_info", (), json!({"file": id}))
            .await
    };
    let answer = match except(ask.await)? {
        Ok(answer) => answer,
        Err(_) if !has_notes => return Ok((None, None)),
        Err(error) => {
            let answer = response_of(me, &error).await?;
            let why = why_refused(answer.as_ref(), &whole).await?;
            if let Some(why) = &why {
                tracing::warn!("[Slack] {why}");
            } else {
                tracing::warn!(
                    "[Slack] files.info error for {}: {}",
                    str_of(id),
                    error.text()
                );
            }
            return Ok((None, why));
        }
    };
    if is_true(&answer.call("get", ["ok"]).await?) {
        return Ok((Some(answer.call("__getitem__", ["file"]).await?), None));
    }
    if !has_notes {
        return Ok((None, None));
    }
    let why = why_refused(Some(&answer), &whole).await?;
    if let Some(why) = &why {
        tracing::warn!("[Slack] {why}");
    } else {
        let error: Value = answer.call("get", ["error"]).await?;
        tracing::warn!(
            "[Slack] files.info failed for {}: {}",
            str_of(id),
            str_of(&error)
        );
    }
    Ok((None, why))
}

/// The answer of Slack that an error holds.
async fn response_of<'a>(me: &Live<'a>, error: &HermesError) -> Step<Option<Live<'a>>> {
    me.other("builtins:getattr")
        .make("", (error, "response", Value::Null))
        .await
}

/// What the person can do when Slack refuses a file. `None` is a reason that the person cannot change.
async fn why_refused(answer: Option<&Live<'_>>, file: &Value) -> Step<Option<String>> {
    let Some(answer) = answer else {
        return Ok(None);
    };
    if !answer.function("builtins:hasattr", (answer, "get")).await? {
        return Ok(None);
    }
    let read = async |name: &str| {
        let value: Value = answer.call("get", (name, "")).await?;
        Step::Ok(strip(&text_of(Some(&value))).to_owned())
    };
    let error = read("error").await?;
    let label = forwards::label(file);
    let start = format!("Slack attachment access failed for {label}");
    Ok(match error.as_str() {
        "missing_scope" => {
            let (needed, given) = (read("needed").await?, read("provided").await?);
            let needed = if needed.is_empty() {
                "Missing required Slack scope.".to_owned()
            } else {
                format!("Missing scope: {needed}.")
            };
            let given = if given.is_empty() {
                given
            } else {
                format!(" Current bot scopes: {given}.")
            };
            Some(format!(
                "{start}. {needed}{given} Update the Slack app scopes/settings and reinstall the app to the workspace."
            ))
        }
        "not_authed" | "invalid_auth" | "account_inactive" | "token_revoked" => Some(format!(
            "{start} because the bot token is not authorized ({error}). Refresh the token/reinstall the app."
        )),
        "file_not_found" | "file_deleted" => Some(format!(
            "Slack attachment {label} is no longer available ({error})."
        )),
        "access_denied"
        | "file_access_denied"
        | "no_permission"
        | "not_allowed_token_type"
        | "restricted_action" => Some(format!(
            "{start} because the bot does not have permission ({error}). Check workspace permissions/scopes and \
                 reinstall if needed."
        )),
        _ => None,
    })
}

/// What the person can do when a file does not load.
async fn why_not_loaded(error: &Live<'_>, file: &Value) -> Step<Option<String>> {
    let answer = error
        .other("builtins:getattr")
        .make("", (error, "response", Value::Null))
        .await?;
    if let Some(why) = why_refused(answer.as_ref(), file).await? {
        return Ok(Some(why));
    }
    let label = forwards::label(file);
    let start = format!("Slack attachment access failed for {label}");
    if error.is_one_of(&["httpx:HTTPStatusError"]).await? {
        match error.field("response.status_code").await? {
            401 => {
                return Ok(Some(format!(
                    "{start} with HTTP 401. The bot token is not authorized for this file."
                )));
            }
            403 => {
                return Ok(Some(format!(
                    "{start} with HTTP 403. The bot likely lacks permission or scope to read this file."
                )));
            }
            404 => {
                return Ok(Some(format!(
                    "Slack attachment {label} returned HTTP 404 and is no longer reachable."
                )));
            }
            _ => {}
        }
    }
    let text: String = error.function("builtins:str", [error]).await?;
    let is_page =
        text.contains("Slack returned HTML instead of media") || text.contains("non-image data");
    Ok(is_page.then(|| {
        format!(
            "{start}: Slack returned an HTML/login or non-media response. This usually means a scope, auth, or \
             file-permission problem."
        )
    }))
}

/// A file on this computer: its place, its kind, and its text when it goes into the message.
type File = Tuple<(Value, String, String)>;

/// Loads a file. `None` is a file that is too large.
async fn load(
    me: &Live<'_>,
    sort: &str,
    file: &Map<String, Value>,
    link: &str,
    kind: &str,
    team: &Value,
) -> Step<Option<File>> {
    let file_of = |path: Value, kind: &str| {
        Ok(Some(Tuple {
            items: (path, kind.to_owned(), String::new()),
        }))
    };
    match sort {
        "image" => {
            let ending = kind
                .rsplit('/')
                .next()
                .and_then(|kind| kind.split(';').next())
                .unwrap_or_default();
            let ending = match ending {
                "jpg" | "jpeg" | "png" | "gif" | "webp" => format!(".{ending}"),
                _ => ".jpg".to_owned(),
            };
            let named = json!({"team_id": team});
            file_of(
                me.call_named("_download_slack_file", (link, ending), named)
                    .await?,
                kind,
            )
        }
        "audio" | "voice clip" => {
            let ending = event::sound_ending(file, kind).ok_or_else(broken)?;
            let named = json!({"audio": true, "team_id": team});
            let path: Value = me
                .call_named("_download_slack_file", (link, &ending), named)
                .await?;
            if sort == "audio" {
                return file_of(path, kind);
            }
            // Slack can say that a spoken message is a video. The agent must hear it, not look at it.
            tracing::debug!(
                "[Slack] Cached voice clip (mislabeled {kind}) as audio: {}",
                str_of(&path)
            );
            file_of(path, event::sound_kind(&ending))
        }
        "video" => {
            let known: Map<String, Value> = me
                .other(&format!("{HERE}SUPPORTED_VIDEO_TYPES"))
                .field("")
                .await?;
            let mut ending = ending(&file.get("name").map_or_default(str_of)).to_lowercase();
            if !known.contains_key(&ending) {
                let wanted = kind.split(';').next().unwrap_or_default().to_lowercase();
                // Python keeps the last of two endings with the same kind.
                let found = known.iter().rev().find(|(_, kind)| **kind == *wanted);
                ending = found.map_or_else(|| ".mp4".to_owned(), |(ending, _)| ending.clone());
            }
            let content = me
                .part_of_named(
                    "_download_slack_file_bytes",
                    [link],
                    json!({"team_id": team}),
                )
                .await?;
            let store = me.other(&format!("{HERE}cache_video_from_bytes_async"));
            let path: Value = store
                .call_named("", [content], json!({"ext": ending}))
                .await?;
            tracing::debug!("[Slack] Cached user video: {}", str_of(&path));
            let kind = if kind.is_empty() { "video/mp4" } else { kind };
            file_of(
                path,
                known.get(&ending).and_then(Value::as_str).unwrap_or(kind),
            )
        }
        _ => {
            let args = (file, link, kind, team);
            me.call("_cache_slack_document", args).await
        }
    }
}

static NOT_IN_A_NAME: Pattern = Pattern::new(r"[^\w.\- ]", "");

/// Loads a file of any kind. A small text file goes into the message.
async fn load_document(
    me: &Live<'_>,
    file: &Map<String, Value>,
    link: &str,
    kind: &str,
    team: &Value,
) -> Step<Option<File>> {
    let known: Map<String, Value> = me
        .other(&format!("{HERE}SUPPORTED_DOCUMENT_TYPES"))
        .field("")
        .await?;
    let name = text_of(file.get("name"));
    let mut ending = ending(&name).to_lowercase();
    if ending.is_empty() && !kind.is_empty() {
        let found = known.iter().rev().find(|(_, known)| **known == *kind);
        ending = found.map_or_default(|(ending, _)| ending.clone());
    }
    let size = file.get("size").unwrap_or(&Value::Null);
    if !is_true(size) || is_too_large(size) {
        let size = if file.contains_key("size") {
            str_of(size)
        } else {
            "0".to_owned()
        };
        tracing::warn!("[Slack] Document too large or unknown size: {size}");
        return Ok(None);
    }
    let name_or = |other: &str| match name.as_str() {
        "" => format!(
            "document{}",
            if ending.is_empty() { other } else { &ending }
        ),
        name => name.to_owned(),
    };
    let content = me
        .part_of_named(
            "_download_slack_file_bytes",
            [link],
            json!({"team_id": team}),
        )
        .await?;
    let store = format!("{HERE}cache_document_from_bytes_async");
    let path: Value = me.function(&store, (&content, name_or(".bin"))).await?;
    let shown = known.get(&ending).and_then(Value::as_str);
    let shown = shown.unwrap_or(if kind.is_empty() {
        "application/octet-stream"
    } else {
        kind
    });
    tracing::debug!("[Slack] Cached user document: {} ({shown})", str_of(&path));
    let mut text = String::new();
    let is_text = kind.starts_with("text/")
        || me
            .other(&format!("{HERE}_TEXT_INJECT_EXTENSIONS"))
            .call("__contains__", [&ending])
            .await?;
    if is_text && content.length().await? <= MOST_TEXT {
        match content.call::<String>("decode", ["utf-8"]).await {
            Ok(content) => {
                let name = name_or(".txt");
                text = format!(
                    "[Content of {}]:\n{content}",
                    NOT_IN_A_NAME.replace(&name, |_| "_".to_owned())
                );
            }
            Err(error) if error.is("builtins:UnicodeDecodeError") => {}
            Err(error) => return Err(error),
        }
    }
    Ok(Some(Tuple {
        items: (path, shown.to_owned(), text),
    }))
}

#[expect(
    clippy::cast_precision_loss,
    reason = "the limit is far below the numbers that lose digits"
)]
fn is_too_large(size: &Value) -> bool {
    size.as_f64().is_some_and(|size| size > MOST_BYTES as f64)
}

/// The files of a message, and its text with the small text files in it.
struct Loaded {
    paths: Vec<Value>,
    kinds: Vec<Value>,
    /// Whether the text of the file is in the message.
    is_shown: Vec<bool>,
    text: String,
}

async fn load_all(
    me: &Live<'_>,
    event: &Map<String, Value>,
    channel: &Value,
    team: &Value,
    all: &mut Loaded,
) -> Step<()> {
    let mut notes = Vec::new();
    let of = |name: &str| event.get(name).unwrap_or(&Value::Null);
    let files = forwards::all_files(of("files"), of("attachments")).ok_or_else(broken)?;
    let others = forwards::Others::of(event).ok_or_else(broken)?;
    for (index, mut whole) in files.into_iter().enumerate() {
        let is_other = others.has(index, &whole);
        if whole
            .get("file_access")
            .is_some_and(|access| access == "check_file_info")
        {
            let list = me.other("builtins:list").part_of("", ()).await?;
            let found: Value = me
                .call("_resolve_file_stub", (&whole, channel, team, &list))
                .await?;
            notes.extend(list.field::<Vec<String>>("").await?);
            if found.is_null() {
                continue;
            }
            whole = found;
        }
        let file = dict(&whole).ok_or_else(broken)?;
        let kind = file
            .get("mimetype")
            .map_or_else(|| "unknown".to_owned(), str_of);
        let link = ["url_private_download", "url_private"]
            .iter()
            .find_map(|name| file.get(*name).filter(|link| is_true(link)));
        let Some(link) = link.map(str_of) else {
            continue;
        };
        let sort = event::kind_of_file(file, &kind).ok_or_else(broken)?;
        let loaded: Step<Option<File>> = me
            .call("_cache_slack_file", (sort, file, &link, &kind, team))
            .await;
        match except(loaded)? {
            Ok(None) => {
                let size = file.get("size").unwrap_or(&Value::Null);
                notes.push(not_loaded(
                    "Slack",
                    &forwards::label(&whole),
                    size,
                    &MOST_BYTES.into(),
                    &kind,
                ));
            }
            Ok(Some(Tuple {
                items: (path, kind, content),
            })) => {
                all.paths.push(path);
                all.kinds.push(kind.into());
                // The agent gets only the place of a file from another person.
                let is_shown = !is_other && !content.is_empty() && !is_command(&all.text);
                if is_shown {
                    all.text = if all.text.is_empty() {
                        content
                    } else {
                        format!("{content}\n\n{}", all.text)
                    };
                }
                all.is_shown.push(is_shown);
            }
            Err(error) => {
                let why: Option<String> = me
                    .call_named(
                        "_describe_slack_download_failure",
                        [&error],
                        json!({"file_obj": whole}),
                    )
                    .await?;
                if let Some(why) = why {
                    tracing::warn!("[Slack] {why}");
                    notes.push(why);
                } else {
                    tracing::warn!(
                        "[Slack] Failed to cache {sort} from {link}: {}",
                        error.text()
                    );
                }
            }
        }
    }
    if !notes.is_empty() {
        let notes: Vec<_> = notes.iter().map(|note| format!("- {note}")).collect();
        let notes = format!("[Slack attachment notice]\n{}", notes.join("\n"));
        all.text = if all.text.is_empty() {
            notes
        } else {
            format!("{notes}\n\n{}", all.text)
        };
    }
    Ok(())
}
