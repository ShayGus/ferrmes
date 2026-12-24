//! Messages that a person forwards or links in Slack, and the other text in a message that its sender did not write.
//!
//! The gateway opens references such as `@file:notes.txt` in the words of the sender. So a text of another person has
//! no working references: a name, a link preview, a forwarded file.

use std::{
    collections::{HashMap, HashSet},
    ops::Range,
};

use serde_json::{Map, Value, json};

use super::blocks;
use crate::{
    apps::text::{elide, inert, inert_within, length, longest_mark, text_of},
    commands::{
        function,
        loose::{Items, dict},
        step::{Step, each},
    },
    pattern::{Captures, Pattern, group, place},
    python::{is_true, strip, words},
    rules::{Answer, Rule, live::Live, macros::inner},
};

/// All forwards of one message share this many letters.
const MOST: usize = 8000;
/// A shorter text can be in the message by accident, so it is always shown.
const LEAST_TO_COMPARE: usize = 20;

const OF_OTHER: &str =
    "plugins.platforms.slack.adapter_authorship:not_senders_file.<locals>.<lambda>";

pub(super) const RULES: &[Rule] = &[
    Rule::plain(
        "plugins.platforms.slack.adapter_forwarded:slack_file_marker",
        &[],
        |call| {
            let file: Value = call.get("file_obj")?;
            Some(marker(dict(&file)?).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter_forwarded:is_forward",
        &[],
        |call| Some(is_forward(&call.get("att")?).into()),
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter_forwarded:own_bot_ids",
        &[],
        |call| {
            let first: Option<String> = call.get("primary")?;
            let teams: Map<String, Value> = call.get("per_team")?;
            let ids = first
                .map(Value::from)
                .into_iter()
                .chain(teams.into_iter().map(|(_, id)| id));
            let ids: HashSet<_> = ids.filter(is_true).collect();
            Some(json!({"$set": ids, "frozen": true}).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter_forwarded:is_linked_message",
        &[],
        |call| {
            let own = call.get::<Items<String>>("own_ids")?.into_vec();
            Some(is_linked(&call.get("att")?, &own).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter_forwarded:is_shared_message",
        &[],
        |call| {
            let own = call.get::<Items<String>>("own_ids")?.into_vec();
            Some(is_shared(&call.get("att")?, &own).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter_forwarded:files_with_forwarded",
        &[],
        |call| all_files(&call.get("files")?, &call.get("attachments")?).map(Answer::from),
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter_forwarded:_inline",
        &[],
        |call| Some(one_line(Some(&call.get("value")?)).into()),
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter_forwarded:_forward_blocks",
        &[],
        |call| {
            let attachment: Value = call.get("att")?;
            Some(
                blocks_of(dict(&attachment)?)?
                    .into_iter()
                    .cloned()
                    .collect::<Vec<_>>()
                    .into(),
            )
        },
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter_forwarded:_file_line",
        &[],
        |call| {
            let attachment: Value = call.get("att")?;
            file_line(dict(&attachment)?).map(Answer::from)
        },
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter_forwarded:_message_refs",
        &[],
        |call| {
            let attachment: Value = call.get("att")?;
            Some(json!({"$set": names(dict(&attachment)?), "frozen": false}).into())
        },
    ),
    function!(
        "plugins.platforms.slack.adapter_forwarded:_block_text",
        |call| {
            let block: Value = call.get("block")?;
            with_python(&Live::argument(&call, "render_blocks"), &mut |show| {
                block_text(&block, show)
            })
            .await?
        }
    ),
    function!(
        "plugins.platforms.slack.adapter_forwarded:forward_body",
        |call| {
            let attachment: Value = call.get("att")?;
            with_python(&Live::argument(&call, "render_blocks"), &mut |show| {
                body(dict(&attachment)?, show)
            })
            .await?
        }
    ),
    function!(
        "plugins.platforms.slack.adapter_forwarded:forward_section",
        |call| {
            let (attachment, limit): (Value, usize) = (call.get("att")?, call.get("limit")?);
            let known: Option<String> = call.get("body")?;
            with_python(&Live::argument(&call, "render_blocks"), &mut |show| {
                let body = known
                    .clone()
                    .map_or_else(|| body(dict(&attachment)?, show), Some)?;
                section(&attachment, limit, &body)
            })
            .await?
        }
    ),
    function!(
        "plugins.platforms.slack.adapter_forwarded:shared_message_sections",
        |call| {
            let (attachments, seen): (Value, Option<String>) =
                (call.get("attachments")?, call.get("seen_text")?);
            let own = call.get::<Items<String>>("own_ids")?.into_vec();
            let seen = seen.unwrap_or_default();
            with_python(&Live::argument(&call, "render_blocks"), &mut |show| {
                sections(list(&attachments)?, &own, &seen, show)
            })
            .await?
        }
    ),
    function!(
        "plugins.platforms.slack.adapter_forwarded:append_forwards",
        |call| {
            let (attachments, text): (Value, String) =
                (call.get("attachments")?, call.get("text")?);
            let own = call.get::<Items<String>>("own_ids")?.into_vec();
            with_python(&Live::argument(&call, "render_blocks"), &mut |show| {
                with_forwards(&text, &attachments, &own, show)
            })
            .await?
        }
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter_authorship:special_label_spans",
        &[],
        |call| {
            let text: String = call.get("text")?;
            let letters = |place: usize| length(&text[..place]);
            let places = labels(&text).into_iter();
            let places =
                places.map(|place| json!({"$tuple": [letters(place.start), letters(place.end)]}));
            Some(places.collect::<Vec<_>>().into())
        },
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter_authorship:inert_special_labels",
        &[],
        |call| Some(without_label_references(&call.get::<String>("text")?).into()),
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter_authorship:splice_mentions",
        &[],
        |call| {
            // The caller found each mention in the text, and so does Rust.
            let (text, names): (String, HashMap<String, String>) =
                (call.get("text")?, call.get("names")?);
            let is_known = MENTION
                .all(&text)
                .all(|found| names.contains_key(user(&found)));
            is_known.then(|| with_names(&text, &|user| names[user].clone()).into())
        },
    ),
    inner!(
        "plugins.platforms.slack.adapter_authorship:not_senders_file",
        |call| async {
            let event = Live::argument(call, "event");
            event
                .callback(OF_OTHER, json!({"event": event}), &["i", "f"])
                .await
        }
    ),
    Rule::plain(OF_OTHER, &[], |call| {
        let (event, file): (Value, Value) = (call.get("event")?, call.get("f")?);
        Some(Others::of(dict(&event)?)?.has(call.get("i")?, &file).into())
    }),
    Rule::plain(
        "plugins.platforms.slack.adapter_authorship:unfurl_part",
        &[],
        |call| {
            let attachment: Value = call.get("att")?;
            let shown = call.get::<Items<Value>>("shown")?.into_vec();
            let is_preview = shown.iter().any(is_true);
            preview(
                dict(&attachment)?,
                &call.get::<String>("section")?,
                is_preview,
            )
            .map(Answer::from)
        },
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter_authorship:attachment_label",
        &[],
        |call| {
            let file: Option<Value> = call.get("file_obj")?;
            Some(label(&file.unwrap_or_default()).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter_reactions_context:slack_reactions_marker",
        &[],
        |call| {
            let message: Value = call.get("msg")?;
            Some(reactions(dict(&message)?).into())
        },
    ),
];

/// Shows blocks that are no simple text.
type Show<'s> = dyn FnMut(&Value) -> Option<String> + 's;

/// Does the work with a function of Python that shows a block. The first round finds the blocks and gets the texts of
/// all of them in one step, and the second round uses the texts. `None` means that Python does the whole work.
async fn with_python<T>(
    python: &Live<'_>,
    work: &mut (dyn for<'s> FnMut(&mut Show<'s>) -> Option<T> + Send),
) -> Option<Step<T>> {
    let mut found = Vec::new();
    let first = work(&mut |block| {
        found.push(json!([block]));
        Some(String::new())
    })?;
    if found.is_empty() {
        return Some(Ok(first));
    }
    let texts = match each(python, found).await {
        Ok(texts) => texts.field::<Vec<String>>("").await,
        Err(error) => Err(error),
    };
    match texts {
        Ok(texts) => {
            let mut texts = texts.into_iter();
            work(&mut |_| texts.next()).map(Ok)
        }
        Err(error) => Some(Err(error)),
    }
}

/// The members of `value or []`.
fn list(value: &Value) -> Option<&[Value]> {
    if is_true(value) {
        value.as_array().map(Vec::as_slice)
    } else {
        Some(&[])
    }
}

fn list_in<'a>(from: &'a Map<String, Value>, name: &str) -> Option<&'a [Value]> {
    from.get(name).map_or(Some(&[]), list)
}

fn has(from: &Map<String, Value>, name: &str) -> bool {
    from.get(name).is_some_and(is_true)
}

/// The first of these fields that has a value, as a text.
fn first_text(from: &Map<String, Value>, names: &[&str]) -> String {
    text_of(
        names
            .iter()
            .filter_map(|name| from.get(*name))
            .find(|value| is_true(value)),
    )
}

static BREAKS: Pattern = Pattern::new(r"[\r\n\[\]]+", "");

/// A person can choose this text. So it is one line without brackets, and it cannot look like a part of the context.
fn one_line(value: Option<&Value>) -> String {
    strip(&BREAKS.replace(&text_of(value), |_| " ".to_owned())).to_owned()
}

/// A short mark for a file, such as `[image: plan.png]`.
pub(super) fn marker(file: &Map<String, Value>) -> String {
    let name = ["name", "title", "id"]
        .iter()
        .filter_map(|name| file.get(*name))
        .find(|name| is_true(name));
    let name = Some(one_line(name))
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "file".to_owned());
    let kind = text_of(file.get("mimetype"));
    match ["image", "video", "audio"]
        .iter()
        .find(|part| kind.starts_with(&format!("{part}/")))
    {
        Some(part) => format!("[{part}: {name}]"),
        None if kind.is_empty() => format!("[file: {name}]"),
        None => format!("[file: {name} ({kind})]"),
    }
}

pub(super) fn is_forward(attachment: &Value) -> bool {
    dict(attachment).is_some_and(|attachment| has(attachment, "is_share"))
}

/// A link to a message of another person. Slack sends the text of that message, also when the bot cannot read its
/// chat. A message of the bot itself is only an echo.
fn is_linked(attachment: &Value, own: &[String]) -> bool {
    dict(attachment).is_some_and(|attachment| {
        let author = text_of(attachment.get("author_id"));
        !has(attachment, "is_share")
            && has(attachment, "is_msg_unfurl")
            && !author.is_empty()
            && !own.contains(&author)
    })
}

pub(super) fn is_shared(attachment: &Value, own: &[String]) -> bool {
    is_forward(attachment) || is_linked(attachment, own)
}

/// The files of a message and of the messages that it forwards, each one time.
pub(super) fn all_files(files: &Value, attachments: &Value) -> Option<Vec<Value>> {
    let id = |file: &Value| file.get("id").filter(|id| is_true(id)).cloned();
    let mut all: Vec<_> = list(files)?
        .iter()
        .filter(|file| dict(file).is_some())
        .cloned()
        .collect();
    let mut known: HashSet<_> = all.iter().filter_map(id).collect();
    for attachment in list(attachments)?
        .iter()
        .filter(|attachment| is_forward(attachment))
    {
        for file in list_in(dict(attachment)?, "files")?
            .iter()
            .filter(|file| dict(file).is_some())
        {
            if id(file).is_none_or(|id| known.insert(id)) {
                all.push(file.clone());
            }
        }
    }
    Some(all)
}

fn blocks_of(attachment: &Map<String, Value>) -> Option<Vec<&Value>> {
    fn dicts(blocks: Option<&Value>) -> impl Iterator<Item = &Value> {
        let blocks = blocks.and_then(Value::as_array).into_iter().flatten();
        blocks.filter(|block| dict(block).is_some())
    }

    let messages = list_in(attachment, "message_blocks")?.iter();
    let messages = messages.filter_map(|entry| dict(dict(entry)?.get("message")?));
    let blocks: Vec<_> = messages
        .flat_map(|message| dicts(message.get("blocks")))
        .collect();
    Some(if blocks.is_empty() {
        dicts(attachment.get("blocks")).collect()
    } else {
        blocks
    })
}

fn block_text(block: &Value, show: &mut Show<'_>) -> Option<String> {
    let block_ = dict(block)?;
    let kind = block_
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if !["section", "header", "context"].contains(&kind) {
        return show(block).map(|text| strip(&text).to_owned());
    }
    let parts = block_.get("text").into_iter();
    let parts = parts
        .chain(list_in(block_, "fields")?)
        .chain(list_in(block_, "elements")?);
    let texts = parts
        .filter_map(|part| dict(part)?.get("text")?.as_str())
        .map(strip);
    Some(
        texts
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join("\n"),
    )
}

/// What the author of the first message wrote.
fn body(attachment: &Map<String, Value>, show: &mut Show<'_>) -> Option<String> {
    let blocks = blocks_of(attachment)?.into_iter();
    let mut texts = blocks
        .map(|block| block_text(block, show))
        .collect::<Option<Vec<_>>>()?;
    texts.retain(|text| !text.is_empty());
    let mut body = texts.join("\n");
    if body.is_empty() {
        body = String::from(strip(&blocks::unescape(&text_of(attachment.get("text")))));
    }
    if body.is_empty() {
        body = String::from(strip(&text_of(attachment.get("fallback"))));
    }
    Some(body)
}

fn file_line(attachment: &Map<String, Value>) -> Option<String> {
    let files = list_in(attachment, "files")?
        .iter()
        .filter_map(dict)
        .map(|file| {
            let is_there = has(file, "url_private_download")
                || has(file, "url_private")
                || file
                    .get("file_access")
                    .is_some_and(|access| access == "check_file_info");
            marker(file) + if is_there { "" } else { " (not downloadable)" }
        });
    let files: Vec<_> = files.collect();
    Some(if files.is_empty() {
        String::new()
    } else {
        format!("Files: {}", files.join(" "))
    })
}

/// One forward for the agent: who wrote it and where, its address, its text and its files. A forward without a text
/// still has a line.
fn section(attachment: &Value, limit: usize, body: &str) -> Option<String> {
    let parts = dict(attachment)?;
    let author = ["author_name", "author_subname", "author_id"]
        .iter()
        .filter_map(|name| parts.get(*name));
    let author = one_line(author.into_iter().find(|name| is_true(name)));
    let author = if author.is_empty() {
        author
    } else {
        format!(" from {author}")
    };
    let place = match parts.get("channel_name").filter(|name| is_true(name)) {
        Some(name) => format!(" in #{}", one_line(Some(name))),
        None => String::new(),
    };
    let kind = if is_forward(attachment) {
        "Forwarded"
    } else {
        "Linked"
    };
    let title = format!("{kind} Slack message{author}{place}");
    let address = one_line(parts.get("from_url"));
    let files = file_line(parts)?;
    if body.is_empty() && files.is_empty() {
        let address = if address.is_empty() {
            address
        } else {
            format!(": {address}")
        };
        return Some(format!(
            "[{title} is present but its content is not available{address}]"
        ));
    }
    let address = if address.is_empty() {
        address
    } else {
        format!("Link: {address}")
    };
    let body = elide(body, limit.max(longest_mark()));
    let end = "[End of forwarded message]".to_owned();
    let mut lines = vec![format!("[{title}]"), address, body, files, end];
    lines.retain(|line| !line.is_empty());
    Some(lines.join("\n"))
}

/// The ways to name the message: its address, and its place with its time.
fn names(attachment: &Map<String, Value>) -> HashSet<String> {
    let address = text_of(attachment.get("from_url"));
    let address = address.split('?').next().unwrap_or_default().to_owned();
    let place = (has(attachment, "channel_id") && has(attachment, "ts")).then(|| {
        format!(
            "{}/{}",
            text_of(attachment.get("channel_id")),
            text_of(attachment.get("ts"))
        )
    });
    let names = [Some(address), place].into_iter().flatten();
    names.filter(|name| !name.is_empty()).collect()
}

/// All forwards and links of a message. A text that the message already quotes is not there a second time, and a
/// message that is also forwarded is there only as a forward.
pub(super) fn sections(
    attachments: &[Value],
    own: &[String],
    seen: &str,
    show: &mut Show<'_>,
) -> Option<Vec<String>> {
    let seen = words(seen).collect::<Vec<_>>().join(" ");
    let forwards = attachments
        .iter()
        .filter(|attachment| is_forward(attachment));
    let links = attachments
        .iter()
        .filter(|attachment| is_linked(attachment, own));
    let (mut room, mut known, mut sections) = (MOST, HashSet::new(), Vec::new());
    for attachment in forwards.chain(links) {
        let parts = dict(attachment)?;
        let names = names(parts);
        if is_forward(attachment) {
            known.extend(names);
        } else if !names.is_disjoint(&known) {
            continue;
        }
        let mut body = body(parts, show)?;
        if length(&body) >= LEAST_TO_COMPARE
            && seen.contains(&words(&body).collect::<Vec<_>>().join(" "))
        {
            "(content quoted in the message above)".clone_into(&mut body);
        }
        sections.push(section(attachment, room, &body)?);
        room = room.saturating_sub(length(&body));
    }
    Some(sections)
}

/// The text of the person, and then all forwards and links.
pub(super) fn with_forwards(
    text: &str,
    attachments: &Value,
    own: &[String],
    show: &mut Show<'_>,
) -> Option<String> {
    let sections = sections(list(attachments)?, own, text, show)?;
    Some(if sections.is_empty() {
        text.to_owned()
    } else {
        strip(&format!("{}\n\n{}", strip(text), sections.join("\n\n"))).to_owned()
    })
}

/// A mention with a text that Slack adds, such as `<!subteam^S1|@group>`.
static LABEL: Pattern = Pattern::new(r"<![^<>|]*\|[^<>]*>", "");
/// The mention of a person, with or without a name.
static MENTION: Pattern = Pattern::new(r"<@([A-Z0-9]+)(?:\|[^<>]*)?>", "");

fn labels(text: &str) -> Vec<Range<usize>> {
    LABEL.all(text).map(|found| place(&found)).collect()
}

/// The person who made a group chose its name, not the sender. So a reference in it does not work.
pub(super) fn without_label_references(text: &str) -> String {
    inert_within(text, labels(text))
}

/// The numbers of the persons in a text.
pub(super) fn people_in(text: &str) -> Vec<String> {
    MENTION
        .all(text)
        .map(|found| user(&found).to_owned())
        .collect()
}

/// The text with the names of the persons in place of their numbers.
pub(super) fn with_names(text: &str, name: &dyn Fn(&str) -> String) -> String {
    let mut places = Vec::new();
    let (mut result, mut done) = (String::with_capacity(text.len()), 0);
    for found in MENTION.all(text) {
        let whole = place(&found);
        result += &text[done..whole.start];
        let start = result.len();
        result.push('@');
        result += &name(user(&found));
        places.push(start..result.len());
        done = whole.end;
    }
    result += &text[done..];
    places.extend(labels(&result));
    inert_within(&result, places)
}

/// The number of the person in a fit of [`MENTION`].
fn user<'t>(found: &Captures<'t>) -> &'t str {
    group(found, 1).unwrap_or_default()
}

/// A part that Slack adds for a link. The page behind the link wrote it, so its references do not work. A table that
/// the sender pasted has the same form, but nothing else is in it.
pub(super) fn preview(
    attachment: &Map<String, Value>,
    section: &str,
    has_text: bool,
) -> Option<String> {
    let is_table = |block: &Value| {
        dict(block).is_some_and(|block| block.get("type").is_some_and(|kind| kind == "table"))
    };
    let is_preview = has_text
        || has(attachment, "original_url")
        || has(attachment, "app_unfurl_url")
        || !list_in(attachment, "blocks")?.iter().all(is_table);
    Some(if is_preview {
        inert(section)
    } else {
        section.to_owned()
    })
}

/// The files of a message that another person made: a forwarded one, or one that the sender only shared. The agent gets
/// only the place of such a file.
pub(super) struct Others<'e> {
    /// The number of files in the message itself. They come first.
    own: usize,
    forwarded: HashSet<Value>,
    sender: &'e Value,
}

impl<'e> Others<'e> {
    pub(super) fn of(event: &'e Map<String, Value>) -> Option<Self> {
        let own = list_in(event, "files")?.iter();
        let attachments = event.get("attachments").unwrap_or(&Value::Null);
        let forwarded = all_files(&Value::Null, attachments)?.into_iter();
        let ids = forwarded.filter_map(|mut file| Some(file.get_mut("id")?.take()));
        Some(Self {
            own: own.filter(|file| dict(file).is_some()).count(),
            forwarded: ids.filter(is_true).collect(),
            sender: event.get("user").unwrap_or(&Value::Null),
        })
    }

    /// Whether the file at this place in [`all_files`] is such a file.
    pub(super) fn has(&self, index: usize, file: &Value) -> bool {
        let user = file
            .get("user")
            .filter(|user| !user.is_null() && *user != "");
        index >= self.own
            || file.get("id").is_some_and(|id| self.forwarded.contains(id))
            || user.is_some_and(|user| user != self.sender)
    }
}

/// The name of a file for a note to the person. The note becomes a part of the message, so it has no `@`.
pub(super) fn label(file: &Value) -> String {
    let nothing = Map::new();
    let label = first_text(dict(file).unwrap_or(&nothing), &["name", "id"]);
    if label.is_empty() {
        "this attachment".to_owned()
    } else {
        label.replace('@', "_")
    }
}

static NOT_IN_A_NAME: Pattern = Pattern::new(r"[^\w+'\-:]+", "");

/// A short mark for the reactions to a message. Without it, a message that twelve persons agreed to looks like one
/// that nobody answered.
pub(super) fn reactions(message: &Map<String, Value>) -> String {
    const MOST: usize = 8;
    let reactions = message
        .get("reactions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten();
    let marks = reactions.filter_map(dict).filter_map(|reaction| {
        let name = NOT_IN_A_NAME.remove(&text_of(reaction.get("name")));
        let name = name.trim_matches(':');
        let mark = match reaction.get("count").and_then(Value::as_i64) {
            Some(count @ 2..) => format!(":{name}:×{count}"),
            _ => format!(":{name}:"),
        };
        (!name.is_empty()).then_some(mark)
    });
    let mut marks: Vec<_> = marks.collect();
    if marks.is_empty() {
        return String::new();
    }
    if let Some(more) = marks.len().checked_sub(MOST).filter(|more| *more > 0) {
        marks.truncate(MOST);
        marks.push(format!("+{more} more"));
    }
    format!("[reactions: {}]", marks.join(" "))
}
