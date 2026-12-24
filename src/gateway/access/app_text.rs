//! Texts that all chat apps use: the numbered answers of a question, plain text from Markdown, tables as lists, and the
//! short form of an id in the log. It is the text part of `gateway/platforms/helpers.py` of Hermes.

use std::{
    fs,
    io::{self, ErrorKind, Write},
    path::Path,
};

use hmac::{Hmac, KeyInit, Mac};
use rustix::rand::{GetRandomFlags, getrandom};
use serde_json::{Value, json};
use sha2::Sha256;
use tempfile::Builder;
use unicode_width::UnicodeWidthChar;

pub(in crate::gateway) use super::event::is_command;
use super::{
    adapters::text,
    ask::{Done, is_a, must},
};
use crate::gateway::{
    delivery::{chunks::Measure, python_text::lines},
    pattern::{Pattern, group},
    python::{NoValue, first_letters, is_space, number, parse, str_of, strip},
    rules::{
        Answer, HermesError, Rule,
        live::Live,
        values::{Bytes, HermesPath, Tuple, is_true},
    },
};

const MODULE: &str = "gateway.platforms.helpers:_STRIP_RULES";
const COUNTS: &[&str] = &["builtins:len", "gateway.platforms.base:utf16_len"];
const SALT_SIZE: usize = 32;
const SALT_FILE: &str = "log_hash_salt";

/// A function of the module that asks Python.
macro_rules! words {
    ($name:literal, |$near:ident, $call:ident| $work:expr) => {
        function!(
            concat!("gateway.platforms.helpers:", $name),
            COUNTS,
            |$call| {
                let $near = Live::name(&$call, MODULE);
                $work.map(|done| json!(done))
            }
        )
    };
}

pub(super) const RULES: &[Rule] = &[
    Rule::plain("gateway.platforms.helpers:display_width", &[], |call| {
        Some(width(&call.get::<String>("text")?).into())
    }),
    words!("numbered_clarify_choices", |near, call| {
        let choices: Vec<Value> = call.get("choices")?;
        let widest: i64 = call.get("max_label_cols")?;
        let most: Option<i64> = call.get("max_chars")?;
        let measure = Measure::of(&call, "len_fn")?;
        let escape = Live::optional(&call, "escape");
        async {
            let answers = Answers::of(&near, escape, &choices).await?;
            answers.numbered(widest, most, measure).await
        }
        .await
    }),
    words!("clarify_text_with_choices", |near, call| {
        let head: String = call.get("head")?;
        let choices: Vec<Value> = call.get("choices")?;
        let most: i64 = call.get("limit")?;
        let widest: i64 = call.get("max_label_cols")?;
        let measure = Measure::of(&call, "len_fn")?;
        let escape = Live::optional(&call, "escape");
        async {
            let answers = Answers::of(&near, escape, &choices).await?;
            let items = answers.below(&head, most, widest, measure).await?;
            Ok(Tuple { items })
        }
        .await
    }),
    Rule::plain(
        "gateway.platforms.helpers:inline_document_text",
        &[],
        |call| {
            let caption: Option<String> = call.get("caption")?;
            let document: Option<String> = call.get("injection")?;
            let flags: Vec<bool> = call.get("inlined")?;
            let caption_text = caption.as_deref().unwrap_or_default();
            let items = match document.filter(|text| !text.is_empty()) {
                Some(text) if !is_command(caption_text) => {
                    let all = if caption_text.is_empty() {
                        text
                    } else {
                        format!("{text}\n\n{caption_text}")
                    };
                    (Some(all), flags)
                }
                _ => (caption, vec![false; flags.len()]),
            };
            Answer::of(&Tuple { items })
        },
    ),
    Rule::plain(
        "gateway.platforms.helpers:caption_is_command",
        &[],
        |call| {
            let caption: Option<String> = call.get("caption")?;
            Some(is_command(&caption.unwrap_or_default()).into())
        },
    ),
    Rule::plain(
        "gateway.platforms.helpers:skipped_attachment_notice",
        &[],
        |call| {
            let (app, label): (String, String) = (call.get("platform")?, call.get("label")?);
            let (size, limit): (Value, Value) = (call.get("size")?, call.get("limit")?);
            let kind: String = call.get("kind")?;
            Some(not_loaded(&app, &label, &size, &limit, &kind).into())
        },
    ),
    Rule::plain("gateway.platforms.helpers:strip_markdown", &[], |call| {
        let text: String = call.get("text")?;
        Some(plain_text(&text, call.get("keep_link_targets")?).into())
    }),
    Rule::plain("gateway.platforms.helpers:redact_phone", &[], |call| {
        let phone: Option<String> = call.get("phone")?;
        Some(hidden_phone(&phone.unwrap_or_default()).into())
    }),
    Rule::plain("gateway.platforms.helpers:append_text", &[], |call| {
        let [old, new]: [Option<String>; 2] = [call.get("existing")?, call.get("new")?];
        Some(match old.filter(|old| !old.is_empty()) {
            Some(old) => format!("{old}\n{}", new.as_deref().unwrap_or("None")).into(),
            None => new.unwrap_or_default().into(),
        })
    }),
    Rule::plain(
        "gateway.platforms.helpers:_read_or_create_log_hash_salt",
        &[],
        |call| {
            let home: HermesPath = call.get("home")?;
            match salt_of(&home.path) {
                Ok(salt) if salt.len() == SALT_SIZE => Answer::of(&Bytes(salt)),
                Ok(_) => Some(Answer::raises(HermesError::new(
                    "builtins:ValueError",
                    "log hash salt is invalid",
                ))),
                Err(error) => Some(Answer::raises(HermesError::os(&error))),
            }
        },
    ),
    words!("_log_hash_salt", |near, call| salt(&near).await),
    words!("hash_for_log", |near, call| {
        let value: Value = call.get("value")?;
        async {
            if value.is_null() || value == "" {
                return Ok("<none>".to_owned());
            }
            let id = text(&near, &value).await?;
            let Bytes(salt) = salt(&near).await?;
            short_sum(&salt, &id)
        }
        .await
    }),
    words!("split_markdown_table_row", |near, call| {
        let line: String = call.get("line")?;
        cells(&near, &line).await
    }),
    words!("_render_table_block", |near, call| {
        let lines: Vec<String> = call.get("table_block")?;
        let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
        as_list(&near, &lines).await
    }),
    words!("convert_table_to_bullets", |near, call| {
        let text: String = call.get("text")?;
        with_lists(&near, &text).await
    }),
    words!("compile_mention_patterns", |near, call| {
        let raw: Value = call.get("raw")?;
        let log = match Live::optional(&call, "logger_") {
            Some(log) => log,
            None => near.other("gateway.platforms.helpers:logger"),
        };
        let place: Value = call.get("log_prefix")?;
        let label: Option<String> = call.get("platform_label")?;
        let shown: Option<String> = call.get("display_label")?;
        let normal: Option<Vec<Value>> = call.get("defaults")?;
        let names = Names { near, log, place };
        if let Some(label) = label {
            let shown = shown.filter(|shown| !shown.is_empty());
            let shown = shown.unwrap_or_else(|| label.clone());
            names.of_settings(&raw, &label, &shown).await
        } else {
            let given = words_of(&raw, normal)?;
            names.of_words(&given).await
        }
    }),
];

/// The columns of the text on a screen. A letter of Chinese, Japanese or Korean takes two. An app cuts the text of a
/// button at the same place.
pub(in crate::gateway) fn width(text: &str) -> i64 {
    let wide = |letter: char| {
        // Python counts these marks as wide too, also when they sit on the letter before.
        matches!(
            letter,
            '\u{302a}'..='\u{302f}' | '\u{3099}' | '\u{309a}' | '\u{3164}'
        ) || letter.width() == Some(2)
    };
    let columns = text.chars().map(|letter| if wide(letter) { 2 } else { 1 });
    columns.sum()
}

/// The answers that a person can choose, without the space around them.
struct Answers<'a> {
    texts: Vec<Vec<char>>,
    escape: Escape<'a>,
}

/// Makes the signs of an app harmless.
enum Escape<'a> {
    None,
    Python(Live<'a>),
    Rust(fn(&str) -> String),
}

/// The answers to a question with their numbers, for an app that Rust writes to. `None` means that each one fits on
/// its button.
pub(in crate::gateway) async fn numbered(
    answers: &[String],
    widest: i64,
    most: i64,
    escape: fn(&str) -> String,
) -> Done<Option<String>> {
    let answers = Answers {
        texts: answers.iter().map(|text| text.chars().collect()).collect(),
        escape: Escape::Rust(escape),
    };
    answers.numbered(widest, Some(most), Measure::Letters).await
}

impl<'a> Answers<'a> {
    async fn of(near: &Live<'a>, escape: Option<Live<'a>>, choices: &[Value]) -> Done<Self> {
        let mut texts = Vec::new();
        for choice in choices {
            texts.push(strip(&text(near, choice).await?).chars().collect());
        }
        let escape = escape.map_or(Escape::None, Escape::Python);
        Ok(Self { texts, escape })
    }

    /// All answers with their numbers, one in each line. `None` means that each one fits on its button.
    ///
    /// When the list is too long, each long answer loses its middle, but no answer goes away. The rest of an answer
    /// still shows where it differs from the others.
    async fn numbered(
        &self,
        widest: i64,
        most: Option<i64>,
        measure: Measure,
    ) -> Done<Option<String>> {
        let whole: Vec<String> = self
            .texts
            .iter()
            .map(|text| text.iter().collect())
            .collect();
        if whole.iter().all(|text| width(text) <= widest) {
            return Ok(None);
        }
        let mut list = self.list(&whole).await?;
        let mut room = self.texts.iter().map(Vec::len).max().unwrap_or_default();
        let is_too_long = |list: &str| most.is_some_and(|most| measure.size(list) > most);
        while is_too_long(&list) && room > 1 {
            room = (room - 1).min(room * 4 / 5).max(1);
            list = self.list(&self.shorter(room)).await?;
        }
        Ok(Some(list))
    }

    async fn list(&self, texts: &[String]) -> Done<String> {
        let mut lines = Vec::new();
        for (index, text) in texts.iter().enumerate() {
            let number = index + 1;
            lines.push(match &self.escape {
                Escape::Python(escape) => {
                    let text: Value = escape.call("", (text,)).await?;
                    format!("{number}. {}", str_of(&text))
                }
                Escape::Rust(escape) => format!("{number}. {}", escape(text)),
                Escape::None => format!("{number}. {text}"),
            });
        }
        Ok(lines.join("\n"))
    }

    /// The question with the answers below it, and whether the buttons have only numbers. The answers get their room
    /// first, so a long question loses its end.
    async fn below(
        &self,
        head: &str,
        most: i64,
        widest: i64,
        measure: Measure,
    ) -> Done<(String, bool)> {
        let plain = Self {
            texts: self.texts.clone(),
            escape: Escape::None,
        };
        if plain.numbered(widest, None, measure).await?.is_none() {
            return Ok((cut(head, most, measure), false));
        }
        let room = (most - 2 - measure.size(head)).max(most.div_euclid(2));
        let list = self.numbered(0, Some(room), measure).await?;
        let list = list.unwrap_or_default();
        let head = cut(head, (most - 2 - measure.size(&list)).max(0), measure);
        Ok((format!("{head}\n\n{list}"), true))
    }

    /// Each answer in about `room` letters. Answers that would look the same get another cut.
    fn shorter(&self, room: usize) -> Vec<String> {
        let texts = &self.texts;
        let same = |one: usize, other: usize| {
            let pairs = texts[one].iter().zip(&texts[other]);
            pairs.take_while(|(one, other)| one == other).count()
        };
        let all = 0..texts.len();
        let mut shorter: Vec<String> = all
            .clone()
            .map(|one| {
                let others = all.clone().filter(|other| *other != one);
                let differs_at = others.map(|other| same(one, other)).max();
                shortened(&texts[one], room, differs_at.unwrap_or_default())
            })
            .collect();
        for _ in texts {
            let mut groups: Vec<Vec<usize>> = Vec::new();
            for one in all.clone() {
                let looks_like = |group: &&mut Vec<usize>| shorter[group[0]] == shorter[one];
                match groups.iter_mut().find(looks_like) {
                    Some(group) => group.push(one),
                    None => groups.push(vec![one]),
                }
            }
            groups.retain(|group| group.iter().any(|one| texts[*one] != texts[group[0]]));
            if groups.is_empty() {
                break;
            }
            for group in groups {
                let pairs = group
                    .iter()
                    .flat_map(|one| group.iter().map(move |other| (*one, *other)));
                let differ = pairs.filter(|(one, other)| texts[*one] != texts[*other]);
                let differs_at = differ.map(|(one, other)| same(one, other)).min();
                for one in group {
                    shorter[one] = shortened(&texts[one], room, differs_at.unwrap_or_default());
                }
            }
        }
        shorter
    }
}

/// The start and the end of a text. When the part from `differs_at` would be in the cut, the text keeps that part too.
fn shortened(text: &[char], room: usize, differs_at: usize) -> String {
    let size = text.len();
    if size <= room {
        return text.iter().collect();
    }
    let part = |letters: &[char]| letters.iter().collect::<String>();
    let ends = |head: usize, tail: usize| {
        let (head, tail) = (part(&text[..head]), part(&text[size - tail..]));
        let tail = tail.trim_start_matches(is_space).to_owned();
        (head.trim_end_matches(is_space).to_owned(), tail)
    };
    let (long_head, long_tail) = (room.div_ceil(2), room / 2);
    let two_parts = || {
        let (head, tail) = ends(long_head, long_tail);
        format!("{head}…{tail}")
    };
    if differs_at < long_head || differs_at >= size - long_tail {
        return two_parts();
    }
    let edge = room / 4;
    let middle = room - 2 * edge;
    let start = differs_at.saturating_sub(middle / 2).max(edge + 1);
    let start = start.min(size - edge - middle - 1);
    if start <= edge {
        return two_parts();
    }
    let (head, tail) = ends(edge, edge);
    let middle = part(&text[start..start + middle]);
    format!("{head}…{}…{tail}", strip(&middle))
}

/// `gateway.platforms.helpers:_shorten_choice` of Hermes is [`shortened`], and
/// `gateway.platforms.helpers:_distinct_shortenings` of Hermes is [`Answers::shorter`].
///
/// This is `gateway.platforms.helpers:_clip_text` of Hermes: the text with a sign for its cut end.
fn cut(text: &str, most: i64, measure: Measure) -> String {
    if measure.size(text) <= most {
        text.to_owned()
    } else {
        format!("{}…", measure.start(text, most - 1))
    }
}

/// The line about a file that is too large to load, so that the agent knows about it. A name with `@` must not look
/// like a reference to another file.
pub(in crate::gateway) fn not_loaded(
    app: &str,
    label: &str,
    size: &Value,
    limit: &Value,
    kind: &str,
) -> String {
    let limit = bytes(limit);
    let has_size = is_true(size);
    let known = if has_size {
        bytes(size)
    } else {
        "size unknown".to_owned()
    };
    let detail = if kind.is_empty() {
        known
    } else {
        format!("{known}, {kind}")
    };
    let reason = if has_size {
        format!("it is over the {limit} attachment limit")
    } else {
        format!("no size was reported, and files over {limit} are skipped")
    };
    let label = label.replace('@', "_");
    format!("{app} attachment {label} ({detail}) was not downloaded: {reason}.")
}

/// A size for a person, such as `1.2 MB`. It is `hermes_cli.sizefmt:format_bytes` of Hermes.
fn bytes(size: &Value) -> String {
    let Some(mut size) = number(size) else {
        return "?".to_owned();
    };
    if size < 1024.0 {
        return format!("{:.0} B", size.trunc());
    }
    for unit in ["KB", "MB", "GB"] {
        size /= 1024.0;
        if size < 1024.0 {
            return format!("{size:.1} {unit}");
        }
    }
    format!("{:.1} TB", size / 1024.0)
}

/// The text without the signs of Markdown, for an app that shows them as they are. With `has_targets`, the address of
/// a link stays below its text, because some apps make a plain address a link.
pub(in crate::gateway) fn plain_text(text: &str, has_targets: bool) -> String {
    static RULES: [(Pattern, bool); 7] = [
        (Pattern::new(r"\*\*(.+?)\*\*", "s"), true),
        (Pattern::new(r"\*(.+?)\*", "s"), true),
        (Pattern::new(r"\b__(?![\s_])(.+?)(?<![\s_])__\b", "s"), true),
        (Pattern::new(r"\b_(?![\s_])(.+?)(?<![\s_])_\b", "s"), true),
        (Pattern::new(r"```[a-zA-Z0-9_+-]*\n?", ""), false),
        (Pattern::new(r"`(.+?)`", ""), true),
        (Pattern::new(r"^#{1,6}\s+", "m"), false),
    ];
    static LINK: Pattern = Pattern::new(r"\[([^\]]+)\]\(([^\)]+)\)", "");
    static EMPTY_LINES: Pattern = Pattern::new(r"\n{3,}", "");
    let mut text = text.to_owned();
    for (rule, keeps_content) in &RULES {
        text = rule.replace(&text, |found| {
            let content = group(found, 1).filter(|_| *keeps_content);
            content.unwrap_or_default().to_owned()
        });
    }
    let text = LINK.replace(&text, |found| {
        let [label, target] = [1, 2].map(|number| group(found, number).unwrap_or_default());
        if has_targets {
            link(label, target)
        } else {
            label.to_owned()
        }
    });
    strip(&EMPTY_LINES.replace(&text, |_| "\n\n".to_owned())).to_owned()
}

/// `gateway.platforms.helpers:_keep_link_target` of Hermes.
fn link(label: &str, target: &str) -> String {
    static WEB: Pattern = Pattern::new("https?://", "i");
    let (short, target) = (strip(label), strip(target));
    if WEB.fits_at(target, 0).is_none() {
        label.to_owned()
    } else if short == target {
        target.to_owned()
    } else {
        format!("{short}\n{target}")
    }
}

/// The phone number for the log: only its first and its last digits.
pub(in crate::gateway) fn hidden_phone(phone: &str) -> String {
    let size = phone.chars().count();
    let shown = match size {
        0 => return "<none>".to_owned(),
        1..=4 => return "****".to_owned(),
        5..=8 => 2,
        _ => 4,
    };
    let start = first_letters(phone, shown);
    let end = &phone[first_letters(phone, size - shown).len()..];
    format!("{start}****{end}")
}

/// The first letters of the sum of an id for the log. Two lines about the same chat have the same letters. The salt
/// stops a person who tries all phone numbers.
fn short_sum(salt: &[u8], id: &str) -> Done<String> {
    let mut sum = Hmac::<Sha256>::new_from_slice(salt)
        .map_err(|error| HermesError::new("builtins:ValueError", error.to_string()))?;
    sum.update(id.as_bytes());
    let sum = base16ct::lower::encode_string(&sum.finalize().into_bytes());
    Ok(format!("h:{}", &sum[..10]))
}

/// The salt of the home that works now. A problem with the file must not stop a line of the log. Then the salt of this
/// run counts, and nobody tries the file again.
async fn salt(near: &Live<'_>) -> Done<Bytes> {
    let is_expected = async |error: &HermesError| {
        is_a(near, error, &["builtins:OSError", "builtins:ValueError"]).await
    };
    let of_run = near.other("gateway.platforms.helpers:_PROCESS_LOG_HASH_SALT");
    let home = async {
        let home: Value = near
            .function("hermes_constants:get_hermes_home", ())
            .await?;
        let key: Value = near
            .function("hermes_constants:hermes_home_key", (&home,))
            .await?;
        Ok((home, key))
    };
    let (home, key) = match home.await {
        Ok(home) => home,
        Err(error) if is_expected(&error).await? => return of_run.field("").await,
        Err(error) => return Err(error),
    };
    let known = near.other("gateway.platforms.helpers:_LOG_HASH_SALTS");
    if let Some(salt) = known.call("get", (&key,)).await? {
        return Ok(salt);
    }
    let file = "gateway.platforms.helpers:_read_or_create_log_hash_salt";
    let salt: Bytes = match near.function(file, (home,)).await {
        Ok(salt) => salt,
        Err(error) if is_expected(&error).await? => of_run.field("").await?,
        Err(error) => return Err(error),
    };
    known.call::<()>("__setitem__", (key, &salt)).await?;
    Ok(salt)
}

/// Reads the salt of this computer, or makes it.
fn salt_of(home: &Path) -> io::Result<Vec<u8>> {
    let path = home.join(SALT_FILE);
    match fs::read(&path) {
        Err(error) if error.kind() == ErrorKind::NotFound => new_salt(home, &path),
        read => read,
    }
}

/// When two programs make the salt at the same time, both use that of the first one.
fn new_salt(home: &Path, path: &Path) -> io::Result<Vec<u8>> {
    let mut salt = [0; SALT_SIZE];
    // The system never gives a part of so few bytes.
    getrandom(&mut salt, GetRandomFlags::empty())?;
    let mut file = Builder::new().prefix(".log_hash_salt.").tempfile_in(home)?;
    file.write_all(&salt)?;
    file.as_file().sync_all()?;
    match file.persist_noclobber(path) {
        Ok(_) => Ok(salt.to_vec()),
        Err(error) if error.error.kind() == ErrorKind::AlreadyExists => fs::read(path),
        Err(error) => Err(error.error),
    }
}

async fn cells(near: &Live<'_>, line: &str) -> Done<Vec<String>> {
    near.function("agent.markdown_tables:split_table_row", (line,))
        .await
}

/// A table as a list: each line of the table becomes a title with its values below it.
async fn as_list(near: &Live<'_>, lines: &[&str]) -> Done<String> {
    let names = match lines {
        [head, _, _, ..] => cells(near, head).await?,
        _ => Vec::new(),
    };
    if names.len() < 2 {
        return Ok(lines.join("\n"));
    }
    let has_titles = cells(near, lines[2]).await?.len() == names.len() + 1;
    let mut groups = Vec::new();
    for (index, line) in lines[2..].iter().enumerate() {
        let mut values = cells(near, line).await?;
        let title = if has_titles {
            values.first().filter(|value| !value.is_empty()).cloned()
        } else {
            values.iter().find(|value| !value.is_empty()).cloned()
        };
        let title = title.unwrap_or_else(|| format!("Row {}", index + 1));
        if has_titles && !values.is_empty() {
            values.remove(0);
        }
        values.resize(names.len(), String::new());
        let rows = names.iter().zip(&values);
        let rows = rows.filter(|(_, value)| has_titles || **value != title);
        let mut group = vec![format!("**{title}**")];
        group.extend(rows.map(|(name, value)| format!("• {name}: {value}")));
        groups.push(group.join("\n"));
    }
    Ok(groups.join("\n\n"))
}

/// The line of dashes below the head of a table.
pub(in crate::gateway) static DASHES: Pattern =
    Pattern::new(r"^\s*\|?\s*:?-+:?\s*(?:\|\s*:?-+:?\s*){1,}\|?\s*$", "");

/// The text with a list in the place of each table. A table in a block of code stays.
pub(in crate::gateway) async fn with_lists(near: &Live<'_>, text: &str) -> Done<String> {
    if !text.contains('|') || !text.contains('-') {
        return Ok(text.to_owned());
    }
    let lines: Vec<&str> = text.split('\n').collect();
    let (mut result, mut index, mut is_code) = (Vec::new(), 0, false);
    while let Some(line) = lines.get(index) {
        let is_fence = line.trim_start_matches(is_space).starts_with("```");
        is_code ^= is_fence;
        let has_dashes = |line: &&str| DASHES.fits_at(line, 0).is_some();
        let is_table = !is_code
            && !is_fence
            && line.contains('|')
            && lines.get(index + 1).is_some_and(has_dashes);
        let end = if is_table {
            let rows = lines[index + 2..]
                .iter()
                .take_while(|line| line.contains('|'));
            let end = index + 2 + rows.count();
            result.push(as_list(near, &lines[index..end]).await?);
            end
        } else {
            result.push((*line).to_owned());
            index + 1
        };
        index = end;
    }
    Ok(result.join("\n"))
}

/// The words that call the bot in a group, from the settings or from the environment.
///
/// A list in JSON, a list with commas or lines, a list, or one value. `None` is a text that only Python can read.
fn words_of(raw: &Value, normal: Option<Vec<Value>>) -> Option<Vec<Value>> {
    Some(match raw {
        Value::Null => normal.unwrap_or_default(),
        Value::String(text) => {
            let text = strip(text);
            let list = match parse(text) {
                _ if text.is_empty() => return Some(Vec::new()),
                Ok(Value::Array(list)) => Some(list),
                Ok(_) | Err(NoValue::Broken) => None,
                Err(NoValue::OnlyPython) => return None,
            };
            list.unwrap_or_else(|| {
                let parts = lines(text).into_iter().flat_map(|line| line.split(','));
                parts.map(|part| strip(part).into()).collect()
            })
        }
        Value::Array(list) => list.clone(),
        value => vec![value.clone()],
    })
}

/// Makes the patterns for the words that call the bot.
struct Names<'a> {
    near: Live<'a>,
    log: Live<'a>,
    /// The name of the bot in the log.
    place: Value,
}

impl<'a> Names<'a> {
    /// The words of the settings of an app: a list of texts, or one text.
    async fn of_settings(&self, raw: &Value, label: &str, shown: &str) -> Done<Vec<Live<'a>>> {
        let words = match raw {
            Value::Null => return Ok(Vec::new()),
            Value::String(_) => vec![raw.clone()],
            Value::Array(words) => words.clone(),
            _ => {
                let kind = must(self.near.made_by("builtins:type", (raw,)).await?)?;
                let text = "[%s] %s mention_patterns must be a list or string; got %s";
                let kind: String = kind.field("__name__").await?;
                let args = (text, &self.place, label, kind);
                self.log.call::<()>("warning", args).await?;
                return Ok(Vec::new());
            }
        };
        let is_word = |word: &Value| word.as_str().is_some_and(|word| !strip(word).is_empty());
        let words: Vec<Value> = words.into_iter().filter(is_word).collect();
        let text = "[%s] Invalid %s mention pattern %r: %s";
        let patterns = self.patterns(&words, text, Some(shown)).await?;
        if !patterns.is_empty() {
            let text = "[%s] Loaded %d %s mention pattern(s)";
            let args = (text, &self.place, patterns.len(), shown);
            self.log.call::<()>("info", args).await?;
        }
        Ok(patterns)
    }

    /// The words of an app that has its own normal words.
    async fn of_words(&self, given: &[Value]) -> Done<Vec<Live<'a>>> {
        let mut words = Vec::new();
        for word in given {
            let word = text(&self.near, word).await?;
            let word = strip(&word);
            if !word.is_empty() {
                words.push(word.into());
            }
        }
        let text = "[%s] Invalid mention pattern %r: %s";
        self.patterns(&words, text, None).await
    }

    /// The patterns stay in Python, because the adapter of the app searches with them.
    async fn patterns(
        &self,
        words: &[Value],
        problem: &str,
        shown: Option<&str>,
    ) -> Done<Vec<Live<'a>>> {
        let flags = self.near.other("re:IGNORECASE");
        let mut patterns = Vec::new();
        for word in words {
            let pattern = self.near.made_by("re:compile", (word, &flags)).await;
            match pattern {
                Ok(pattern) => patterns.extend(pattern),
                Err(error) if is_a(&self.near, &error, &["re:error"]).await? => {
                    let mut args = vec![json!(problem), self.place.clone()];
                    args.extend(shown.map(Value::from));
                    args.extend([word.clone(), error.text().into()]);
                    self.log.call::<()>("warning", args).await?;
                }
                Err(error) => return Err(error),
            }
        }
        Ok(patterns)
    }
}

/// Hermes has a test for this too, but it replaces a function of Python, and Rust does not see that.
#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;

    #[test]
    fn the_second_program_uses_the_salt_of_the_first_one() {
        let home = TempDir::new().unwrap();
        let path = home.path().join(SALT_FILE);
        let first = salt_of(home.path()).unwrap();
        assert_eq!(first.len(), SALT_SIZE);
        assert_eq!(new_salt(home.path(), &path).unwrap(), first);
        assert_eq!(salt_of(home.path()).unwrap(), first);
        assert_eq!(fs::read_dir(home.path()).unwrap().count(), 1);
    }
}
