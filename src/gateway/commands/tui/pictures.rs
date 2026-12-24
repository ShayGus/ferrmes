//! Pictures, sounds and videos in a stored message, in the form that a client can show.

use std::{path::Path, sync::LazyLock};

use base64::{
    Engine,
    alphabet::STANDARD,
    engine::{GeneralPurpose, GeneralPurposeConfig},
};
use regex::Regex;
use serde_json::{Value, json};

use super::{
    super::{
        loose::{dict, split_lines},
        step::{Step, except, is_a, new},
    },
    shown::link_of,
};
use crate::gateway::{
    python::{pattern, strip},
    rules::{HermesError, Rule, live::Live, values::HermesPath},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "tui_gateway.session_history:_user_media_display_text",
        |call| {
            let content: Value = call.get("content")?;
            Step::Ok(of_sounds(&content))
        }
    ),
    function!(
        "tui_gateway.session_history:_user_image_display_text",
        |call| {
            let any = Live::name(&call, "hermes_cli.web_server:__dict__");
            let content: Value = call.get("content")?;
            of_pictures(&any, &content).await
        }
    ),
];

/// The texts that stand for a message without words.
const NO_PICTURE_TEXT: &str = "What do you see in this image?";
const NO_WORDS: [&str; 2] = ["What's in this attachment?", NO_PICTURE_TEXT];

/// The patterns for a whole line.
const HINT: &str = r"^\[Image attached at: ([^\n\]]+)\]$";
const MEDIA: &str = r"^\[(Audio|Video) attached at: ([^\n\]|]+?)(?: \| [^\n\]]*)?\]$";
const NOTE: &str = r"^\[The user attached (an audio file|a video) at: ([^\n\]]+)\]$";
const NOTE_OF_APP: &str = r"^\[The user sent (an audio file|a video) attachment: '[^\n]*?'\. It is saved at: ([^\n]+?)\. Its content is not inlined here\.[^\n]*\]$";

/// The words of a message with a sound or a video, and then one line for each file. `None` when it has no such file.
pub(super) fn of_sounds(content: &Value) -> Option<String> {
    // The same patterns, for any place in the text.
    static ANY: LazyLock<[Regex; 3]> =
        LazyLock::new(|| [MEDIA, NOTE, NOTE_OF_APP].map(|line| pattern(&line[1..line.len() - 1])));
    static LINES: LazyLock<[Regex; 5]> = LazyLock::new(|| {
        let picture = r"^\[The user attached an image: [^\n\]]+\]$";
        [MEDIA, NOTE, NOTE_OF_APP, HINT, picture].map(pattern)
    });
    let text = match content {
        Value::Array(parts) => text_part(parts.first()?)?,
        content => content.as_str()?,
    };
    if !ANY.iter().any(|media| media.is_match(text)) {
        return None;
    }
    let [media, note, note_of_app, picture, picture_note] = &*LINES;
    let (mut words, mut files) = (Vec::new(), Vec::new());
    for line in text.split('\n') {
        let short = strip(line);
        if media.is_match(short) {
            files.push(short.to_owned());
        } else if let Some(found) = note.captures(short).or_else(|| note_of_app.captures(short)) {
            let kind = if found[1].contains("audio") {
                "Audio"
            } else {
                "Video"
            };
            files.push(format!("[{kind} attached at: {}]", strip(&found[2])));
        } else if let Some(found) = picture.captures(short) {
            files.push(format!("@image:{}", reference(&found[1])));
        } else if !picture_note.is_match(short)
            && !short.starts_with("[Examine it with the vision_analyze tool")
        {
            words.push(line);
        }
    }
    let words = words.join("\n");
    let words = Some(strip(&words)).filter(|words| !NO_WORDS.contains(words));
    let files = files.join("\n");
    let parts = [words.unwrap_or_default(), &files];
    let parts: Vec<_> = parts.into_iter().filter(|part| !part.is_empty()).collect();
    Some(parts.join("\n\n"))
}

/// The text in a part of a message.
fn text_part(part: &Value) -> Option<&str> {
    let part = dict(part).filter(|part| part.get("type").is_some_and(|kind| kind == "text"))?;
    part.get("text")?.as_str()
}

/// The words of a message with pictures, and then one line for each picture. `None` when a picture in the message is
/// not the file of its line, because the client would then show another picture.
pub(super) async fn of_pictures(any: &Live<'_>, content: &Value) -> Step<Option<String>> {
    let Some((shown, paths, parts)) = named_pictures(content) else {
        return Ok(None);
    };
    let most: usize = any
        .other("hermes_cli.web_server:_FS_DATA_URL_MAX_BYTES")
        .field("")
        .await?;
    for (path, part) in paths.iter().zip(parts) {
        if !is_file(any, path, part, most).await? {
            return Ok(None);
        }
    }
    Ok(Some(shown))
}

/// The text for the client, the path of each picture, and the parts of the message with the pictures.
fn named_pictures(content: &Value) -> Option<(String, Vec<String>, &[Value])> {
    let parts = content.as_array().filter(|parts| parts.len() > 1)?;
    let text = text_part(&parts[0])?;
    let (shown, paths, stand_ins) = match text.find("\n\n[Image attached at: ") {
        Some(end) => of_hints(&text[..end], &text[end + 2..])?,
        None => of_references(text)?,
    };
    let pictures = parts.get(1..=paths.len())?;
    if stand_ins != 0 && stand_ins != paths.len() {
        return None;
    }
    match &parts[paths.len() + 1..] {
        [] => {}
        // What the agent remembers can stand behind the pictures.
        [memory] if strip(&without_memory(text_part(memory)?)).is_empty() => {}
        _ => return None,
    }
    Some((shown, paths, pictures))
}

/// A message of an older version: the words, and then a hint for the model for each picture.
fn of_hints(words: &str, hints: &str) -> Option<(String, Vec<String>, usize)> {
    static LINE: LazyLock<Regex> = LazyLock::new(|| pattern(HINT));
    if words.is_empty() || words == NO_PICTURE_TEXT {
        return None;
    }
    let (hints, stand_ins) = without_stand_ins(hints);
    let path = |line| LINE.captures(line).map(|found| found[1].to_owned());
    let paths: Vec<_> = hints.split('\n').map(path).collect::<Option<_>>()?;
    let lines: Vec<_> = paths
        .iter()
        .map(|path| format!("@image:{}", reference(path)))
        .collect();
    Some((format!("{words}\n\n{}", lines.join("\n")), paths, stand_ins))
}

/// A message that has the lines for the client already, at its end.
fn of_references(text: &str) -> Option<(String, Vec<String>, usize)> {
    static LINE: LazyLock<Regex> =
        LazyLock::new(|| pattern(r#"^@image:(`[^`\n]+`|"[^"\n]+"|'[^'\n]+'|\S+)$"#));
    let (text, stand_ins) = without_stand_ins(text);
    let lines = split_lines(&text);
    let first = lines.iter().position(|line| line.starts_with("@image:"))?;
    let path = |line: &&str| {
        let written = LINE.captures(line)?;
        let written = &written[1];
        let is_quoted = written.starts_with(['`', '"', '\'']);
        let inner = || written.get(1..written.len() - 1);
        let path = if is_quoted { inner()? } else { written };
        (reference(path) == written).then(|| path.to_owned())
    };
    let paths = lines[first..].iter().map(path).collect::<Option<_>>()?;
    Some((text, paths, stand_ins))
}

/// The text without the lines `[screenshot]` at its end, and their number. The database writes one for each picture
/// when it stores only the text. It is `tui_gateway.session_history:_strip_trailing_screenshot_placeholders` of Hermes.
fn without_stand_ins(text: &str) -> (String, usize) {
    let mut lines: Vec<_> = text.split('\n').collect();
    let all = lines.len();
    while lines.last() == Some(&"[screenshot]") {
        lines.pop();
    }
    (lines.join("\n"), all - lines.len())
}

/// Whether the picture in this part is the file at this path.
async fn is_file(any: &Live<'_>, path: &str, part: &Value, most: usize) -> Step<bool> {
    static DATA: LazyLock<Regex> =
        LazyLock::new(|| pattern(r"^data:image/[^;,]+;base64,([A-Za-z0-9+/=]+)$"));
    // Python takes a picture also when the last letter has bits that say nothing.
    const LETTERS: GeneralPurpose = GeneralPurpose::new(
        &STANDARD,
        GeneralPurposeConfig::new().with_decode_allow_trailing_bits(true),
    );
    let Some(part) = dict(part).filter(|part| part.get("type") == Some(&json!("image_url"))) else {
        return Ok(false);
    };
    let link = link_of(part);
    let Some(data) = DATA
        .captures(link)
        .filter(|_| Path::new(path).is_absolute())
    else {
        return Ok(false);
    };
    if data[1].len() > most.div_ceil(3) * 4 {
        return Ok(false);
    }
    let check = async {
        // It refuses a file that the client must not see, such as one with keys.
        let file = any.other("hermes_cli.web_routers.files:_fs_regular_file");
        let path = new("pathlib:Path", [path], json!({}));
        let file = file.part_of("", [path]).await?;
        let path: HermesPath = file.value(0).await?;
        let Some(numbers) = file.item(1).await? else {
            return Ok(false);
        };
        let size: usize = numbers.field("st_size").await?;
        if size > most {
            return Ok(false);
        }
        let Ok(sent) = LETTERS.decode(&data[1]) else {
            return Ok(false);
        };
        let stored = tokio::fs::read(path.path).await;
        Ok(stored.is_ok_and(|stored| stored == sent))
    };
    match except(check.await)? {
        Ok(is_same) => Ok(is_same),
        Err(error) if is_refusal(any, &error).await? => Ok(false),
        Err(error) => Err(error),
    }
}

async fn is_refusal(any: &Live<'_>, error: &HermesError) -> Step<bool> {
    let classes = [
        "builtins:OSError",
        "builtins:ValueError",
        "fastapi:HTTPException",
    ];
    is_a(any, error, &classes).await
}

/// The text without what the agent remembers.
fn without_memory(text: &str) -> String {
    static PARTS: LazyLock<[Regex; 3]> = LazyLock::new(|| {
        [
            r"(?i)<\s*memory-context\s*>[\s\S]*?</\s*memory-context\s*>",
            r"(?i)\[System note:\s*The following is recalled memory context,\s*NOT new user input\.\s*Treat as (?:informational background data|authoritative reference data[^\]]*)\.\]\s*",
            r"(?i)</?\s*memory-context\s*>",
        ]
        .map(pattern)
    });
    let mut text = text.to_owned();
    for part in &*PARTS {
        text = part.replace_all(&text, "").into_owned();
    }
    text
}

/// A path behind `@image:`, in quotes when it has a space or a bracket.
fn reference(path: &str) -> String {
    let is_special = |letter: char| {
        letter.is_whitespace() || "()[]{}<>\"'`\u{1c}\u{1d}\u{1e}\u{1f}".contains(letter)
    };
    if !path.contains(is_special) {
        return path.to_owned();
    }
    let quote = ['`', '"', '\'']
        .into_iter()
        .find(|quote| !path.contains(*quote));
    quote.map_or_else(|| path.to_owned(), |quote| format!("{quote}{path}{quote}"))
}
