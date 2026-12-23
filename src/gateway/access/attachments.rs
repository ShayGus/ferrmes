//! The files of a message. A file moves to the folder of the profile that answers, and a note of an image stays out of
//! the saved conversation. It is `gateway/run_inbound_media.py` of Hermes.

use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

use regex::Regex;
use serde_json::{Value, json};

use super::{
    ask::{Done, is_a},
    dictionary::{field, is_dictionary},
    turn_text::without_discord_note,
};
use crate::gateway::{
    python::{first_letters, whole_number},
    rules::{
        HermesError, Rule,
        live::Live,
        values::{HermesPath, Tuple, is_true, to_text},
    },
};

/// The kinds of files, and the folder of each kind in `cache/`.
const FOLDERS: [(&str, &str); 4] = [
    ("document", "documents"),
    ("image", "images"),
    ("audio", "audio"),
    ("video", "videos"),
];
const VISIBLE: &str = "gateway.run_inbound_media:to_agent_visible_cache_path";
const FOLDER: &str = "gateway.run_inbound_media:get_hermes_dir";
const HIDDEN: &str = "unavailable in this sandbox";
/// The words of a voice message, for a message that waits in the queue.
const SPEECH: &str = "_gateway_pending_stt_text";
const VISION_NOTE: &str = "_gateway_vision_note";
/// These lists of a message have one entry for each file.
const LISTS: [&str; 4] = [
    "media_urls",
    "media_types",
    "media_text_inlined",
    "media_filenames",
];

pub(super) const RULES: &[Rule] = &[
    function!(
        "gateway.run_inbound_media:observed_media_text",
        &[],
        |call| {
            let near = Live::name(&call, FOLDER);
            observed(&near, call.get("content")?, &call.get("metadata")?).await
        }
    ),
    Rule::plain("gateway.run_inbound_media:audio_marker", &[], |call| {
        let words: Option<String> = call.get("transcript")?;
        let path: Option<String> = call.get("visible")?;
        Some(sound_note(words.as_deref(), path.as_deref()).into())
    }),
    Rule::plain(
        "gateway.run_inbound_media:unavailable_attachment",
        &[],
        |call| {
            let (text, path): (String, String) = (call.get("text")?, call.get("raw")?);
            Some(without_path(&text, &path)?.into())
        },
    ),
    function!(
        "gateway.run_inbound_media:_render_attachment",
        &[],
        |call| {
            let to: Option<String> = call.get("dest")?;
            let from: String = call.get("raw")?;
            show_path(&Live::argument(&call, "event"), &from, to.as_deref()).await
        }
    ),
    function!("gateway.run_inbound_media:_destination", &[], |call| {
        let [file, launch, active]: [HermesPath; 3] =
            [call.get("src")?, call.get("launch")?, call.get("active")?];
        let near = Live::name(&call, FOLDER);
        let to = new_place(&near, &file.path, &launch.path, &active.path).await;
        to.map(|to| json!(to.map(|path| HermesPath { path })))
    }),
    function!(
        "gateway.run_inbound_media:rehome_inbound_media",
        &[],
        |call| move_files(&Live::argument(&call, "event")).await
    ),
    function!(
        "gateway.run_inbound_media:record_vision_note",
        &[],
        |call| {
            let event = Live::argument(&call, "event");
            let (message, text): (Value, Value) =
                (call.get("message_text")?, call.get("enriched")?);
            let note = match (message.as_str(), text.as_str()) {
                (Some(message), Some(text)) => {
                    text.strip_suffix(message).filter(|note| !note.is_empty())
                }
                _ => None,
            };
            let images: Value = call.get("image_paths")?;
            let note = note.map(|note| Tuple {
                items: (note, images),
            });
            event.set(VISION_NOTE, note).await.map(|()| text)
        }
    ),
    function!("gateway.run_inbound_media:durable_user_text", &[], |call| {
        let event = Live::argument(&call, "event");
        let given: Value = call.get("message_text")?;
        to_save(&event, &given)
            .await
            .map(|text| text.map_or_else(|| json!(event.given("message_text")), Value::from))
    }),
];

/// The path as the agent sees it. `None` is a path that the agent cannot open.
async fn visible(near: &Live<'_>, path: &str) -> Done<Option<String>> {
    let named = json!({"host_spill": true});
    let path: Option<String> = near.other(VISIBLE).call_named("", [path], named).await?;
    Ok(path.filter(|path| !path.is_empty()))
}

/// The folder for a kind of files. An old installation still has the old name.
async fn folder(near: &Live<'_>, kind: &str, name: &str, home: Option<&Path>) -> Done<PathBuf> {
    let new_and_old = (format!("cache/{name}"), format!("{kind}_cache"));
    let named = match home {
        Some(path) => json!({"home": HermesPath { path: path.to_owned() }}),
        None => json!({}),
    };
    let find = near.other(FOLDER);
    let folder: HermesPath = find.call_named("", new_and_old, named).await?;
    Ok(folder.path)
}

/// The text of a message that the bot only saw. It names no path that the agent cannot open.
async fn observed(near: &Live<'_>, content: String, about: &Value) -> Done<String> {
    let media = field(about, "observed_media").filter(|media| is_dictionary(media));
    let length = media
        .and_then(|media| field(media, "length"))
        .filter(|length| length.is_i64() || length.is_boolean())
        .and_then(whole_number);
    let (start, kind) = if let (Some(media), Some(length)) = (media, length) {
        let count = content.chars().count();
        let part = usize::try_from(length.unsigned_abs()).unwrap_or(usize::MAX);
        let part = if length > 0 {
            count.saturating_sub(part)
        } else {
            part
        };
        let kind = field(media, "kind").cloned().unwrap_or_default();
        let name = field(media, "name").cloned().unwrap_or_default();
        let shown = super::adapters::text(near, &kind).await?;
        let name = super::adapters::text(near, &name).await?;
        let start = first_letters(&content, part);
        (format!("{start}[{shown} '{name}'"), kind)
    } else {
        // An older row has only the line at the end. A path in the words of a person must not count.
        let Some((start, place)) = content.rsplit_once(" saved at: ") else {
            return Ok(content);
        };
        if !place.contains("] (not attached inline; to look at it use ") {
            return Ok(content);
        }
        let line = start.rsplit('\n').next().unwrap_or_default();
        let kind = line.split(" '").next().unwrap_or_default();
        let kind = kind.strip_prefix('[').unwrap_or(kind);
        (start.to_owned(), kind.into())
    };
    let known = FOLDERS.iter().find(|(name, _)| kind == *name);
    let Some((kind, name)) = known else {
        return Ok(content);
    };
    let root = HermesPath {
        path: folder(near, kind, name, None).await?,
    };
    let root = super::adapters::text(near, &json!(root)).await?;
    let place: Value = near.other(VISIBLE).call("", [root]).await?;
    Ok(if is_true(&place) {
        content
    } else {
        format!("{start} {HIDDEN}]")
    })
}

fn sound_note(words: Option<&str>, path: Option<&str>) -> String {
    let path = path.filter(|path| !path.is_empty());
    match (words, path) {
        (Some(words), path) => {
            format!("\"{words}\"\n[User sent audio: {}]", path.unwrap_or(HIDDEN))
        }
        (None, Some(path)) => format!(
            "[voice message could not be transcribed automatically; the audio is available at: {path}]"
        ),
        (None, None) => {
            format!("[voice message could not be transcribed automatically; the audio is {HIDDEN}]")
        }
    }
}

/// Takes the path of a file out of the text, because the agent cannot open it.
fn without_path(text: &str, path: &str) -> Option<String> {
    let place = Path::new(path);
    let folder = place.parent().and_then(Path::parent);
    let mut text = text.to_owned();
    if folder
        .and_then(Path::file_name)
        .is_some_and(|name| name == "native-inputs")
    {
        // The path changed there, and only the name stayed. A note about the answered message can have the old path.
        let name = regex::escape(place.file_name()?.to_str()?);
        let note = format!(r"(\[Replied-to \w+ '[^\n]*?') saved at: [^\n\]]*[/\\]{name}\]");
        let note = Regex::new(&note).ok()?;
        text = note
            .replace_all(&text, format!("${{1}} {HIDDEN}]"))
            .into_owned();
    }
    let text = text.replace(&format!("saved at: {path}]"), &format!("{HIDDEN}]"));
    Some(text.replace(path, HIDDEN))
}

/// Writes the new path of a file into the text of the message. `to` is `None` for a file that is gone.
async fn show_path(event: &Live<'_>, from: &str, to: Option<&str>) -> Done<()> {
    let to = to.filter(|to| !to.is_empty());
    let speech: Value = event.known_field(SPEECH).await?.unwrap_or_default();
    let speech = to_text(&speech).filter(|_| is_true(&speech));
    let written: Option<String> = event.field("text").await?;
    let written = written.unwrap_or_default();
    if to.is_some() && speech.is_none() && written.is_empty() {
        return Ok(());
    }
    let path = match to {
        Some(to) => visible(event, to).await?,
        None => None,
    };
    let show = |text: &str| {
        if to.is_none() && !text.contains(from) {
            return Ok(format!("[File unavailable in this sandbox]\n{text}"));
        }
        match &path {
            None => without_path(text, from).ok_or_else(|| {
                HermesError::new("builtins:ValueError", "the path of the file is not a text")
            }),
            Some(path) if to != Some(from) => Ok(text.replace(from, path)),
            Some(_) => Ok(text.to_owned()),
        }
    };
    event.set("text", show(&written)?).await?;
    let Some(mut speech) = speech else {
        return Ok(());
    };
    // The note about the sound can have a path that counts only for the profile that got the message.
    if let Some(clips) = event.child("_gateway_pending_stt_clips").await?
        && let Some(clip) = clips.make("get", [from]).await?
    {
        let words: Option<String> = clip.value(0).await?;
        let note: String = clip.value(1).await?;
        let new = if words.is_some() || note.contains("the audio is ") {
            sound_note(words.as_deref(), path.as_deref())
        } else {
            note.clone()
        };
        speech = speech.replacen(&note, &new, 1);
        let items = (words, new);
        let entry = (to.unwrap_or(from), Tuple { items });
        clips.call::<Value>("__setitem__", entry).await?;
        if to.is_some_and(|to| to != from) {
            clips.call::<Value>("__delitem__", [from]).await?;
        }
    }
    let speech = (SPEECH, show(&speech)?);
    event.call("__dict__.__setitem__", speech).await
}

/// The place of a file in the folders of the profile that answers. `None` is a file from another place.
async fn new_place(
    near: &Live<'_>,
    file: &Path,
    launch: &Path,
    active: &Path,
) -> Done<Option<PathBuf>> {
    for (kind, name) in FOLDERS {
        let old = [
            launch.join("cache").join(name),
            launch.join(format!("{kind}_cache")),
        ];
        for root in old {
            if let Ok(rest) = file.strip_prefix(&root) {
                let folder = folder(near, kind, name, Some(active)).await?;
                return Ok(Some(folder.join(rest)));
            }
        }
    }
    let rest = file.strip_prefix(launch).ok();
    let rest = rest.filter(|rest| rest.starts_with("cache"));
    Ok(rest.map(|rest| active.join(rest)))
}

/// A path of Python, which can also be a text.
fn path_of(value: &Value) -> Option<PathBuf> {
    match value {
        Value::String(path) => Some(path.into()),
        _ => serde_json::from_value(value.clone())
            .ok()
            .map(|HermesPath { path }| path),
    }
}

async fn home(near: &Live<'_>, name: &str) -> Done<PathBuf> {
    let find = near.other(&format!("gateway.run_inbound_media:{name}"));
    let home: Value = find.call("", ()).await?;
    path_of(&home).ok_or_else(|| HermesError::new("builtins:TypeError", "a home is a path"))
}

/// Moves one file. A `false` means that it stays where it is.
async fn move_file(near: &Live<'_>, from: &Path, to: &Path) -> Done<bool> {
    if !from.is_file() {
        return Ok(false);
    }
    let folder = to.parent().map_or(Ok(()), fs::create_dir_all);
    if folder.is_err() {
        return Ok(false);
    }
    let (Some(from), Some(to)) = (from.to_str(), to.to_str()) else {
        return Ok(false);
    };
    let moved = near.function::<Value>("gateway.run_inbound_media:shutil.move", (from, to));
    match moved.await {
        Err(error) if is_a(near, &error, &["builtins:OSError"]).await? => Ok(false),
        moved => moved.map(|_| true),
    }
}

/// The bot stores a file before the gateway knows the profile. The agent of the profile sees only the folders of its
/// own home, so the file must move there.
async fn move_files(event: &Live<'_>) -> Done<()> {
    let files: Option<Vec<Option<String>>> = event.field("media_urls").await?;
    let mut files = files.unwrap_or_default();
    if files.is_empty() {
        return Ok(());
    }
    let active = home(event, "get_hermes_home").await?;
    let launch = home(event, "get_routing_process_hermes_home").await?;
    let key = |path: &PathBuf| {
        let path = path.clone();
        event.function::<Value>(
            "gateway.run_inbound_media:hermes_home_key",
            [HermesPath { path }],
        )
    };
    let is_same = key(&active).await? == key(&launch).await?;
    let mut gone = HashSet::new();
    for (index, file) in files.iter_mut().enumerate() {
        let Some(from) = file.as_deref().filter(|file| !file.is_empty()) else {
            continue;
        };
        let place: PathBuf = Path::new(from).components().collect();
        let to = if is_same {
            None
        } else {
            new_place(event, &place, &launch, &active).await?
        };
        let Some(to) = to else {
            show_path(event, from, Some(from)).await?;
            continue;
        };
        if move_file(event, &place, &to).await? {
            let to = to.to_string_lossy().into_owned();
            show_path(event, from, Some(&to)).await?;
            *file = Some(to);
            continue;
        }
        tracing::warn!("Could not move inbound attachment {from} into the routed profile's cache");
        if place.is_file() {
            show_path(event, from, Some(from)).await?;
        } else {
            show_path(event, from, None).await?;
            gone.insert(index);
        }
    }
    event.set("media_urls", files).await?;
    if gone.is_empty() {
        return Ok(());
    }
    for name in LISTS {
        let list: Vec<Value> = event.field(name).await?;
        let left = list.into_iter().enumerate();
        let left = left.filter(|(index, _)| !gone.contains(index));
        let left: Vec<_> = left.map(|(_, thing)| thing).collect();
        event.set(name, left).await?;
    }
    Ok(())
}

/// Whether Python ends a line there.
fn ends_line(letter: char) -> bool {
    matches!(letter, '\n'..='\r' | '\u{1c}'..='\u{1e}' | '\u{85}' | '\u{2028}' | '\u{2029}')
}

/// The text for the saved conversation: the words of the person, with a reference in place of the note of an image.
/// `None` is a text that stays as it is.
async fn to_save(event: &Live<'_>, given: &Value) -> Done<Option<String>> {
    let rest = without_discord_note(event, given).await?;
    let note: Value = event.known_field(VISION_NOTE).await?.unwrap_or_default();
    let note: Option<Tuple<(String, Vec<String>)>> =
        serde_json::from_value(note).unwrap_or_default();
    let (Some(text), Some(Tuple { items })) = (rest.as_deref().or(given.as_str()), note) else {
        return Ok(rest);
    };
    let (note, images) = items;
    if !text.contains(&note) {
        return Ok(rest);
    }
    let written = text.replacen(&note, "", 1);
    let written = written.trim_end_matches('\n');
    let lines: HashSet<_> = written.split(ends_line).collect();
    let mut references = Vec::new();
    for image in images {
        if Path::new(&image).exists() {
            let write = "agent.context_references:format_reference_value";
            let value: String = event.function(write, [image]).await?;
            let reference = format!("@image:{value}");
            if !lines.contains(reference.as_str()) && !references.contains(&reference) {
                references.push(reference);
            }
        }
    }
    Ok(match (written.is_empty(), references.is_empty()) {
        (true, true) => rest,
        (false, true) => Some(written.to_owned()),
        (true, false) => Some(references.join("\n")),
        (false, false) => Some(format!("{written}\n{}", references.join("\n"))),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_names_no_file_that_the_agent_cannot_open() {
        let path = "/h/native-inputs/ab12/a+b.png";
        let text = "[Replied-to image 'a' saved at: /old/a+b.png] [x saved at: /h/native-inputs/ab12/a+b.png] /old/a+b.png";
        let shown = format!("[Replied-to image 'a' {HIDDEN}] [x {HIDDEN}] /old/a+b.png");
        assert_eq!(without_path(text, path), Some(shown));
    }

    #[test]
    fn a_voice_message_without_words_still_has_its_file() {
        let note = "[voice message could not be transcribed automatically; the audio is available at: /a.ogg]";
        assert_eq!(sound_note(None, Some("/a.ogg")), note);
        let note = "\"hi\"\n[User sent audio: unavailable in this sandbox]";
        assert_eq!(sound_note(Some("hi"), None), note);
    }
}
