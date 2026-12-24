//! Finds the files that the agent names in its text with `MEDIA:<path>`. The chat gets the file and not this text.
//!
//! All places in a text are bytes. Python counts code points, so each rule that takes or gives a place changes it.

use std::{collections::HashSet, ops::Range, sync::LazyLock};

use serde_json::Value;

use super::{AUDIO, Result, ending, is_file, tidy, with_home};
use crate::gateway::{
    delivery::{
        pattern::{Captures, Pattern, group, place},
        python_text::{after_letters, len, rstrip, strip},
    },
    rules::{
        Rule,
        live::Live,
        values::{AnyText, Tuple, members},
    },
};

const CHECK: &str = "gateway.platforms.base:validate_media_delivery_path";
const VOICE: &str = "[[audio_as_voice]]";
const DOCUMENT: &str = "[[as_document]]";
/// A model service can leave this sign of its own at the end of the text.
const END_SIGN: &str = "<|eos|>";
const QUOTES: [char; 3] = ['`', '"', '\''];
/// The kinds of files that go to the chat without a look at the disk.
const ENDINGS: [&str; 56] = [
    "png", "jpg", "jpeg", "gif", "webp", "bmp", "tiff", "svg", "mp4", "mov", "avi", "mkv", "webm",
    "3gp", "mp3", "m2a", "wav", "ogg", "opus", "m4a", "flac", "pdf", "docx", "doc", "odt", "rtf",
    "txt", "md", "epub", "xlsx", "xls", "ods", "csv", "tsv", "json", "xml", "yaml", "yml", "kmz",
    "kml", "geojson", "gpx", "pptx", "ppt", "odp", "key", "zip", "tar", "gz", "tgz", "bz2", "xz",
    "7z", "rar", "apk", "ipa",
];
const WEB_ENDINGS: [&str; 2] = ["html", "htm"];

macro_rules! cjk_ends {
    () => {
        "（）〈〉《》：，。；！？、“”‘’【】"
    };
}

/// All endings, the longest first, so that a short one never takes the start of a long one.
static ANY_ENDING: LazyLock<String> = LazyLock::new(|| {
    let mut endings = [&ENDINGS[..], &WEB_ENDINGS].concat();
    endings.sort_by_key(|ending| std::cmp::Reverse(ending.len()));
    endings.join("|")
});

/// A tag with a known kind of file.
pub(super) static TAG: LazyLock<Pattern> = LazyLock::new(|| {
    let known = format!(
        r"(?:~/|/|[A-Za-z]:[/\\])(?:(?!MEDIA:)\S)+?(?:[^\S\n]+(?:(?!MEDIA:)\S)+?)*?\.(?:{})",
        *ANY_ENDING
    );
    let start = r#"[`"'*_]{0,3}MEDIA:\s*(?P<path>`[^`\n]+?`|"[^"\n]+?"|'[^'\n]+?'|"#;
    let end = concat!(
        r#"(?:(?=_{0,3}(?:[\s`"'*,;:)\]}\["#,
        cjk_ends!(),
        r#"]|MEDIA:|\.(?:\s|$)|$))[`"'*_]{0,3}\.?|(?:\\[nrt])+(?=[\s`"'*_,;:)\]}\["#,
        cjk_ends!(),
        r"]|MEDIA:|$))",
    );
    Pattern::built(
        format!(r"{start}{known}|{known}_(?:(?!MEDIA:)\S)+?){end}"),
        "i",
    )
});
/// A tag with any path. It counts only when the file is there and may go out.
static ANY_TAG: Pattern = Pattern::new(
    concat!(
        r#"[`"'*_]{0,3}MEDIA:\s*(?P<path>`[^`\n]+`|"[^"\n]+"|'[^'\n]+'|(?:~/|/|[A-Za-z]:[/\\])[^\s\n`"']+?)"#,
        r#"(?=[`"'\s,;:)\]}"#,
        cjk_ends!(),
        r#"]|MEDIA:|$)[`"'*_]{0,3}\s*"#,
    ),
    "i",
);
/// `report.pdf_backup` in a longer path.
static BACKUP: LazyLock<Pattern> =
    LazyLock::new(|| Pattern::built(format!(r"\.(?:{})_\S+(?=\s)", *ANY_ENDING), "i"));
static BARE_PATH: LazyLock<Pattern> = LazyLock::new(|| {
    let endings = [&ENDINGS[..], &WEB_ENDINGS].concat().join("|");
    Pattern::built(
        format!(
            r"(?<![/:\w.])(?:~/|/|[A-Za-z]:[/\\])(?:[\w.\-]+[/\\])*[\w.\-]+\.(?:{endings})(?!\w)"
        ),
        "i",
    )
});
static CODE_BLOCK: Pattern = Pattern::new(r"```[^\n]*\n.*?```", "s");
static CODE: Pattern = Pattern::new(r"`[^`\n]+`", "");
static CITATION: Pattern = Pattern::new(r"^>.*$", "m");
static TAG_BEFORE: Pattern = Pattern::new(r"MEDIA:\s*$", "");
static JSON_TEXT: Pattern = Pattern::new(r#"(?<=[:,{\[])\s*"((?:[^"\\\n]|\\.)*)""#, "");
static JSON_TAG: Pattern = Pattern::new(r"MEDIA:\s*(?:~/|/|[A-Za-z]:[/\\])", "");
static MANY_LINES: Pattern = Pattern::new(r"\n{3,}", "");
static NEXT_WORD: Pattern = Pattern::new(r"[ \t]*[^ \t]+", "");

type Places = Vec<Range<usize>>;

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.platforms.base:_match_extensionless_path",
        &[],
        |call, scan_text: String| async {
            let found = Live::argument(call, "match");
            let path: Value = found.call("group", ["path"]).await?;
            let start: usize = found.call("start", ["path"]).await?;
            let end: usize = found.call("end", ["path"]).await?;
            let place = after_letters(&scan_text, start)..after_letters(&scan_text, end);
            let path = path.as_str().unwrap_or_default();
            let found = path_on_disk(&found, &scan_text, path, place).await?;
            Ok(found.map(|(path, end)| Tuple {
                items: (path, len(&scan_text[..end])),
            }))
        }
    ),
    plain!(
        "gateway.platforms.base:_normalize_media_tag_path",
        &[],
        |_call, raw: Option<String>| path_of(&raw.unwrap_or_default()).to_owned()
    ),
    plain!(
        "gateway.platforms.base:_path_lacks_deliverable_extension",
        &[],
        |_call, path: String| is_unknown_kind(&path)
    ),
    plain!(
        "gateway.platforms.base:_has_media_directives",
        &[],
        |_call, text: String| has_tags(&text)
    ),
    plain!(
        "gateway.platforms.base:_terminal_sentinel_start",
        &[],
        |_call, text: String| match end_sign(&text) {
            Some(place) => i64::try_from(len(&text[..place.start])).ok()?,
            None => -1,
        }
    ),
    flow!(
        "gateway.platforms.base:_mask_media_scan_text",
        &[],
        |call, text: String| async {
            let base = Live::argument(call, "text");
            let hidden = hidden_places(&base, &text).await?;
            Ok(blank(&text, &hidden, |_| 1))
        }
    ),
    flow!(
        "gateway.platforms.base:_deliverable_tag_spans",
        &[],
        |call, text: String| async {
            let places = tags_to_remove(&Live::argument(call, "text"), &text).await?;
            Ok(in_letters(&text, places))
        }
    ),
    flow!(
        "gateway.platforms.base:_real_media_tag_spans",
        &[],
        |call, masked: String| async {
            let places = tag_places(&Live::argument(call, "masked"), &masked).await?;
            Ok(in_letters(&masked, places))
        }
    ),
    plain!(
        "gateway.platforms.base:_code_spans",
        &[],
        |_call, content: String| in_letters(&content, code_places(&content))
    ),
    plain!(
        "gateway.platforms.base:_blank_spans",
        &[],
        |_call, text: String, spans: Value| {
            let spans = in_bytes(&text, &spans)?;
            blank(&text, &spans, |_| 1)
        }
    ),
    plain!(
        "gateway.platforms.base:_delete_spans",
        &[],
        |_call, text: String, spans: Value| {
            let spans = in_bytes(&text, &spans)?;
            without(&text, spans)
        }
    ),
    flow!(
        "gateway.platforms.base:_strip_media_tag_directives",
        &[],
        |call, text: Option<String>| async {
            let Some(text) = text else {
                return Ok(None);
            };
            let base = Live::argument(call, "text");
            without_tags(&base, text).await.map(Some)
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._mask_protected_spans",
        &[],
        |call, content: String| async {
            let hidden = example_places(&Live::argument(call, "content"), &content).await?;
            Ok(blank(&content, &hidden, |_| 1))
        }
    ),
    plain!(
        "gateway.platforms.base:BasePlatformAdapter._mask_json_string_media",
        &[],
        |_call, content: String| blank(&content, &json_places(&content), |_| 1)
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter.extract_media",
        &[],
        |call, content: String| async {
            let (files, rest) = take_files(&Live::argument(call, "content"), content).await?;
            let files: Vec<_> = files.into_iter().map(|items| Tuple { items }).collect();
            Ok(Tuple {
                items: (files, rest),
            })
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter.strip_media_directives_for_display",
        &[],
        |call, text: String| async {
            if !has_tags(&text) {
                return Ok(text);
            }
            let text = without_tags(&Live::argument(call, "text"), text).await?;
            Ok(rstrip(&fewer_lines(&text)).to_owned())
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter.extract_local_files",
        &[],
        |call, content: String| async {
            let base = Live::argument(call, "content");
            Ok(Tuple {
                items: take_paths(&base, content).await?,
            })
        }
    ),
];

fn has_tags(text: &str) -> bool {
    text.contains("MEDIA:") || text.contains(VOICE) || text.contains(DOCUMENT)
}

fn in_letters(text: &str, places: Places) -> Vec<Tuple<(usize, usize)>> {
    let letters = |place: usize| len(&text[..place]);
    let places = places.into_iter();
    places
        .map(|place| Tuple {
            items: (letters(place.start), letters(place.end)),
        })
        .collect()
}

fn in_bytes(text: &str, places: &Value) -> Option<Places> {
    let place = |place: &Value| {
        let [start, end] = members(place)?.as_slice() else {
            return None;
        };
        let at = |count: &Value| Some(after_letters(text, usize::try_from(count.as_u64()?).ok()?));
        let start = at(start)?;
        Some(start..at(end)?.max(start))
    };
    members(places)?.iter().map(place).collect()
}

/// The text with spaces at these places. Line breaks stay. `count` gives the number of spaces for a letter.
fn blank(text: &str, places: &[Range<usize>], count: impl Fn(char) -> usize) -> String {
    let is_hidden = |at: &usize| places.iter().any(|place| place.contains(at));
    let mut result = String::with_capacity(text.len());
    for (at, letter) in text.char_indices() {
        if letter != '\n' && is_hidden(&at) {
            result.extend(std::iter::repeat_n(' ', count(letter)));
        } else {
            result.push(letter);
        }
    }
    result
}

/// The text without these places. Two places can have a common part.
fn without(text: &str, mut places: Places) -> String {
    places.sort_by_key(|place| (place.start, place.end));
    let (mut result, mut done) = (String::with_capacity(text.len()), 0);
    for place in places {
        if place.start > done {
            result += &text[done..place.start];
        }
        done = done.max(place.end);
    }
    result + &text[done..]
}

fn fewer_lines(text: &str) -> String {
    MANY_LINES.replace(text, |_| "\n\n".to_owned())
}

/// The path of a tag without quotes and without the signs of the sentence.
pub(super) fn path_of(raw: &str) -> &str {
    let mut path = strip(raw);
    for quote in QUOTES {
        if let Some(inner) = path.strip_prefix(quote)
            && let Some(inner) = inner.strip_suffix(quote)
        {
            path = strip(inner);
            break;
        }
    }
    path.trim_start_matches(QUOTES)
        .trim_end_matches(['`', '"', '\'', ',', '.', ';', ':', ')', '}', ']'])
}

/// Whether the path has no ending, or one that is not in the list.
fn is_unknown_kind(path: &str) -> bool {
    let path = tidy(std::path::Path::new(path));
    let ending = ending(&path.to_string_lossy());
    let ending = ending.strip_prefix('.').unwrap_or_default();
    !ENDINGS.contains(&ending) && !WEB_ENDINGS.contains(&ending)
}

/// The place of the signs `<|eos|>` at the end of the text.
pub(super) fn end_sign(text: &str) -> Option<Range<usize>> {
    let all = rstrip(text);
    let rest = all.trim_end_matches(END_SIGN);
    (rest.len() < all.len()).then_some(rest.len()..all.len())
}

fn code_places(text: &str) -> Places {
    let places = [&CODE_BLOCK, &CODE].map(|code| code.all(text).map(|found| place(&found)));
    places.into_iter().flatten().collect()
}

/// The places with examples: code and citations. A tag in code counts when its file is there and may go out.
async fn example_places(any: &Live<'_>, text: &str) -> Result<Places> {
    let mut places: Places = CODE_BLOCK.all(text).map(|found| place(&found)).collect();
    for found in CODE.all(text) {
        let place = place(&found);
        let before = &text[..place.start];
        let near = before.char_indices().rev().nth(19).map_or(0, |(at, _)| at);
        if TAG_BEFORE.is_in(&before[near..]) {
            continue; // The path of a tag has these quotes.
        }
        let code = strip(&text[place.start + 1..place.end - 1]);
        if let Some(start) = code.get(..6)
            && start.eq_ignore_ascii_case("MEDIA:")
        {
            let path = path_of(&code[6..]);
            if !path.is_empty() && may_send(any, path).await?.is_some() {
                continue;
            }
        }
        places.push(place);
    }
    places.extend(CITATION.all(text).map(|found| place(&found)));
    Ok(places)
}

/// The places of tags in a text of JSON. They are the old result of a tool.
fn json_places(text: &str) -> Places {
    if !text.contains('"') || !text.contains("MEDIA:") {
        return Vec::new();
    }
    let texts = JSON_TEXT.all(text).filter_map(|found| found.get(1));
    let tags = texts.filter(|inner| JSON_TAG.is_in(inner.as_str()));
    tags.map(|inner| inner.range()).collect()
}

/// All places where a tag does not count.
async fn hidden_places(any: &Live<'_>, text: &str) -> Result<Places> {
    let mut hidden = example_places(any, text).await?;
    let masked = blank(text, &hidden, char::len_utf8);
    hidden.extend(json_places(&masked));
    hidden.extend(end_sign(text));
    Ok(hidden)
}

/// The text without the places where a tag does not count. Each place in it is the same as in the text.
async fn masked(any: &Live<'_>, text: &str) -> Result<String> {
    let hidden = hidden_places(any, text).await?;
    Ok(blank(text, &hidden, char::len_utf8))
}

/// The real path of a file that may go out.
pub(super) async fn may_send(any: &Live<'_>, path: &str) -> Result<Option<String>> {
    any.function(CHECK, [path]).await
}

pub(super) fn path_in<'t>(found: &Captures<'t>) -> &'t str {
    group(found, 1).unwrap_or_default()
}

/// The tags with a known kind of file. It is `gateway.platforms.base:_media_tag_matches` of Hermes.
async fn known_tags<'t>(any: &Live<'_>, masked: &'t str) -> Result<Vec<Captures<'t>>> {
    let mut tags = Vec::new();
    for mut found in TAG.all(masked) {
        let raw = path_in(&found);
        // A path with spaces can go on into the text after it. A real file with the whole name wins. After it comes a
        // file such as `report.pdf_backup`.
        if let Some(end) = BACKUP.find(raw)
            && !is_file(any, path_of(raw)).await?
        {
            let start = found.get(1).map_or(0, |path| path.start());
            let shorter = TAG.fits_at(&masked[..start + end.end], place(&found).start);
            if let Some(shorter) = shorter
                && is_file(any, path_of(path_in(&shorter))).await?
            {
                found = shorter;
            }
        }
        tags.push(found);
    }
    Ok(tags)
}

/// The tags with another kind of file, with the real path and the end of the tag.
/// It is `gateway.platforms.base:_extensionless_media_matches` of Hermes.
async fn other_tags(
    any: &Live<'_>,
    masked: &str,
    known: &[Captures<'_>],
) -> Result<Vec<(Range<usize>, String)>> {
    let mut tags = Vec::new();
    let mut real = None;
    for found in ANY_TAG.all(masked) {
        let path = path_of(path_in(&found));
        if path.is_empty() || !is_unknown_kind(path) {
            continue;
        }
        if real.is_none() {
            let mut places = Vec::new();
            for tag in known {
                let raw = path_in(tag);
                if !raw.contains("MEDIA:") && is_file(any, path_of(raw)).await? {
                    places.push(place(tag));
                }
            }
            real = Some(places);
        }
        let start = place(&found).start;
        let mut places = real.iter().flatten();
        if places.any(|place| place.contains(&start)) {
            continue;
        }
        let at = found.get(1).map_or(0..0, |path| path.range());
        if let Some((path, end)) = path_on_disk(any, masked, path_in(&found), at).await? {
            tags.push((start..end, path));
        }
    }
    Ok(tags)
}

/// The path of a tag with any kind of file, when the file may go out, and its end. A path with spaces is longer than the
/// tag: each next word can be a part of it.
async fn path_on_disk(
    any: &Live<'_>,
    text: &str,
    raw: &str,
    place: Range<usize>,
) -> Result<Option<(String, usize)>> {
    let path = path_of(raw);
    if path.is_empty() {
        return Ok(None);
    }
    if let Some(path) = may_send(any, path).await? {
        return Ok(Some((path, place.end)));
    }
    let line = text[place.start..].split('\n').next().unwrap_or_default();
    let first = line.chars().next().map_or(0, char::len_utf8);
    let next = line[first..].find("MEDIA:").map(|next| next + first);
    let line = &line[..next.unwrap_or(line.len())];
    let mut end = place.end - place.start;
    for _ in 0..8 {
        let Some(word) = line.get(end..).and_then(|rest| NEXT_WORD.fits_at(rest, 0)) else {
            break;
        };
        end += self::place(&word).end;
        if let Some(path) = may_send(any, path_of(&line[..end])).await? {
            return Ok(Some((path, place.start + end)));
        }
    }
    Ok(None)
}

async fn tag_places(any: &Live<'_>, masked: &str) -> Result<Places> {
    let known = known_tags(any, masked).await?;
    let others = other_tags(any, masked, &known).await?;
    let others = others.into_iter().map(|(place, _)| place);
    Ok(known.iter().map(place).chain(others).collect())
}

async fn tags_to_remove(any: &Live<'_>, text: &str) -> Result<Places> {
    let masked = masked(any, text).await?;
    let mut places = tag_places(any, &masked).await?;
    if !places.is_empty() {
        places.extend(end_sign(text));
    }
    Ok(places)
}

async fn without_tags(any: &Live<'_>, text: String) -> Result<String> {
    if !has_tags(&text) {
        return Ok(text);
    }
    let text = text.replace(VOICE, "").replace(DOCUMENT, "");
    let places = tags_to_remove(any, &text).await?;
    Ok(without(&text, places))
}

/// The files of the tags, each with the word whether it is a voice message, and the text without the tags.
pub(super) async fn take_files(
    any: &Live<'_>,
    text: String,
) -> Result<(Vec<(String, bool)>, String)> {
    let is_voice = text.contains(VOICE);
    let mut rest = text.replace(VOICE, "").replace(DOCUMENT, "");
    let masked = masked(any, &text).await?;
    let known = known_tags(any, &masked).await?;
    let mut paths = Vec::new();
    for tag in &known {
        let path = path_of(path_in(tag));
        if path.contains('\0') {
            paths.push(path.to_owned());
        } else if !path.is_empty() {
            paths.push(with_home(any, path.to_owned()).await?);
        }
    }
    let others = other_tags(any, &masked, &known).await?;
    paths.extend(others.into_iter().map(|(_, path)| path));
    let has_tag = !paths.is_empty();
    let (mut files, mut seen) = (Vec::new(), HashSet::new());
    for path in paths {
        // No file has a path with a zero in it, but its tag still leaves the text.
        if !path.contains('\0') && seen.insert(path.clone()) {
            let is_voice = is_voice && AUDIO.contains(&ending(&path).as_str());
            files.push((path, is_voice));
        }
    }
    if has_tag {
        let places = tags_to_remove(any, &rest).await?;
        if !places.is_empty() {
            let shorter = fewer_lines(&without(&rest, places));
            rest.clear();
            rest.push_str(strip(&shorter));
        }
    }
    Ok((files, rest))
}

/// The paths of files that are in the text without a tag, and the text without them.
async fn take_paths(any: &Live<'_>, text: String) -> Result<(Vec<String>, String)> {
    let code = code_places(&text);
    let mut files: Vec<(String, &str)> = Vec::new();
    for found in BARE_PATH.all(&text) {
        let place = place(&found);
        if code.iter().any(|code| code.contains(&place.start)) {
            continue;
        }
        let raw = &text[place];
        let AnyText(path) = any.function("os.path:expanduser", [raw]).await?;
        if any.function("os.path:isfile", [&path]).await? {
            if !files.iter().any(|(known, _)| *known == path) {
                files.push((path, raw));
            }
        } else {
            let hidden: String = any
                .function("gateway.platforms.base:_log_safe_path", [raw])
                .await?;
            tracing::info!("Skipping bare file path in reply (no file on disk): {hidden}");
        }
    }
    if files.is_empty() {
        return Ok((Vec::new(), text));
    }
    let mut rest = text.clone();
    for (_, raw) in &files {
        rest = rest.replace(raw, "");
    }
    let rest = strip(&fewer_lines(&rest)).to_owned();
    Ok((files.into_iter().map(|(path, _)| path).collect(), rest))
}
