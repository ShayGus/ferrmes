//! The chat app IRC. The connection and the passwords stay in Python, and Rust reads the lines and decides what the bot
//! does.

use serde::de::IgnoredAny;
use serde_json::{Map, Value, json};
use uuid::Uuid;

use crate::gateway::{
    apps::{
        text::{length, strip_end, strip_start},
        things::{failed, result},
    },
    commands::{
        function,
        step::{Step, except},
    },
    pattern::{Pattern, group},
    python::{strip, words},
    rules::{Rule, live::Live, values::members},
};

pub(in crate::gateway) const RULES: &[Rule] = &[
    Rule::plain(
        "plugins.platforms.irc.adapter:_parse_irc_message",
        &[],
        |call| {
            let raw: String = call.get("raw")?;
            let line = Line::of(&raw);
            Some(
                json!({"prefix": line.from, "command": line.command, "params": line.params}).into(),
            )
        },
    ),
    Rule::plain("plugins.platforms.irc.adapter:_extract_nick", &[], |call| {
        Some(name_in(&call.get::<String>("prefix")?).into())
    }),
    Rule::plain(
        "plugins.platforms.irc.adapter:_chunk_paragraph",
        &[],
        |call| {
            let text: String = call.get("paragraph")?;
            Some(parts(&text, call.get("limit")?).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.irc.adapter:_privmsg_budget",
        &[],
        |call| Some(room_for(&call.get::<String>("target")?).into()),
    ),
    Rule::plain("plugins.platforms.irc.adapter:_split_lines", &[], |call| {
        let limit: i64 = call.get("limit")?;
        let texts: Vec<String> = call.get("paragraphs")?;
        let lines: Vec<_> = texts.iter().flat_map(|text| parts(text, limit)).collect();
        Some(lines.into())
    }),
    Rule::plain(
        "plugins.platforms.irc.adapter:_strip_irc_control_chars",
        &[],
        |call| Some(in_one_line(&call.get::<String>("text")?).into()),
    ),
    Rule::plain(
        "plugins.platforms.irc.adapter:_is_irc_channel",
        &[],
        |call| {
            let target: String = call.get("target")?;
            Some(target.starts_with(['#', '&', '+', '!']).into())
        },
    ),
    function!("plugins.platforms.irc.adapter:IRCAdapter.send", |call| {
        let (chat, text): (String, Value) = (call.get("chat_id")?, call.get("content")?);
        send(&Live::argument(&call, "self"), &chat, &text).await
    }),
    Rule::plain(
        "plugins.platforms.irc.adapter:IRCAdapter.get_chat_info",
        &[],
        |call| {
            let chat: String = call.get("chat_id")?;
            let kind = if is_channel(&chat) { "group" } else { "dm" };
            Some(json!({"name": chat, "type": kind}).into())
        },
    ),
    function!(
        "plugins.platforms.irc.adapter:IRCAdapter._split_message",
        |call| {
            let (text, target): (String, String) = (call.get("content")?, call.get("target")?);
            let me = Live::argument(&call, "self");
            async {
                let most: i64 = me.field("max_message_length").await?;
                let most = most.min(room_for(&target));
                let mut lines: Vec<_> = without_marks(&text)
                    .split('\n')
                    .map(in_one_line)
                    .filter(|line| !strip(line).is_empty())
                    .flat_map(|line| parts(&line, most))
                    .collect();
                if lines.is_empty() {
                    lines.push(String::new());
                }
                Step::Ok(lines)
            }
            .await
        }
    ),
    Rule::plain(
        "plugins.platforms.irc.adapter:IRCAdapter._strip_markdown",
        &[],
        |call| Some(without_marks(&call.get::<String>("text")?).into()),
    ),
    function!(
        "plugins.platforms.irc.adapter:IRCAdapter._handle_line",
        |call| {
            let raw: String = call.get("raw")?;
            take(&Live::argument(&call, "self"), &Line::of(&raw)).await
        }
    ),
    function!(
        "plugins.platforms.irc.adapter:IRCAdapter._handle_privmsg",
        |call| {
            let (from, target): (String, String) = (call.get("sender_nick")?, call.get("target")?);
            let text: String = call.get("text")?;
            receive(&Live::argument(&call, "self"), &from, &target, text).await
        }
    ),
    function!(
        "plugins.platforms.irc.adapter:IRCAdapter._dispatch_message",
        |call| { dispatch(&Live::argument(&call, "self")).await }
    ),
];

/// The module with the adapter. In a running gateway it has another name, see `rules/rules.py`.
const HERE: &str = "plugins.platforms.irc.adapter:";

/// One line of the server.
pub(super) struct Line {
    from: String,
    pub(super) command: String,
    pub(super) params: Vec<String>,
}

impl Line {
    pub(super) fn of(raw: &str) -> Self {
        let (from, rest) = match raw.strip_prefix(':') {
            Some(raw) => raw.split_once(' ').unwrap_or((raw, "")),
            None => ("", raw),
        };
        let (rest, last) = rest.split_once(" :").unwrap_or((rest, ""));
        let mut params: Vec<_> = words(rest).map(ToOwned::to_owned).collect();
        let command = if params.is_empty() {
            String::new()
        } else {
            params.remove(0)
        };
        if !last.is_empty() {
            params.push(last.to_owned());
        }
        Self {
            from: from.to_owned(),
            command,
            params,
        }
    }
}

/// The name in `name!user@host`.
fn name_in(from: &str) -> &str {
    from.split('!').next().unwrap_or_default()
}

fn is_channel(chat: &str) -> bool {
    chat.starts_with(['#', '&'])
}

/// The bytes that are left for the text. A line of IRC has 512 bytes with its end.
pub(super) fn room_for(target: &str) -> i64 {
    let start = i64::try_from("PRIVMSG  :".len() + target.len()).unwrap_or(i64::MAX);
    508_i64.saturating_sub(start)
}

/// Cuts a line into parts with at most `limit` bytes, when possible at a space.
pub(super) fn parts(text: &str, limit: i64) -> Vec<String> {
    let limit = usize::try_from(limit).unwrap_or(0);
    let mut parts = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        if rest.len() <= limit {
            parts.push(rest.to_owned());
            break;
        }
        // One letter goes out also when it is longer than the limit.
        let first = rest.chars().next().map_or(0, char::len_utf8);
        let mut at = rest.floor_char_boundary(limit).max(first);
        if let Some(space) = rest[..at].rfind(' ')
            && length(&rest[..space]) > length(&rest[..at]) / 3
        {
            at = space;
        }
        parts.push(strip_end(&rest[..at]).to_owned());
        rest = strip_start(&rest[at..]);
    }
    parts
}

/// The text without an end of a line. Such an end in a text would start a new command for the server.
pub(super) fn in_one_line(text: &str) -> String {
    text.replace(['\r', '\n'], " ").replace('\0', "")
}

pub(super) fn without_marks(text: &str) -> String {
    static MARKS: [(Pattern, usize); 7] = [
        (Pattern::new(r"\*\*(.+?)\*\*", ""), 1),
        (Pattern::new("__(.+?)__", ""), 1),
        (Pattern::new(r"\*(.+?)\*", ""), 1),
        (Pattern::new(r"(?<!\w)_(.+?)_(?!\w)", ""), 1),
        (Pattern::new("`(.+?)`", ""), 1),
        (Pattern::new(r"```\w*\n?", ""), 1),
        // A picture is a link with a sign before it, so it comes first.
        (Pattern::new(r"!\[([^\]]*)\]\(([^)]+)\)", ""), 2),
    ];
    static LINK: Pattern = Pattern::new(r"\[([^\]]+)\]\(([^)]+)\)", "");
    let mut text = text.to_owned();
    for (mark, inside) in &MARKS {
        text = mark.replace(&text, |found| {
            group(found, *inside).unwrap_or_default().to_owned()
        });
    }
    LINK.replace(&text, |found| format!("{} ({})", &found[1], &found[2]))
}

async fn send(me: &Live<'_>, chat: &str, text: &Value) -> Step<Value> {
    let is_open = match me.child("_writer").await? {
        Some(writer) => writer.is_true().await? && !writer.call::<bool>("is_closing", ()).await?,
        None => false,
    };
    if !is_open {
        return Ok(failed("Not connected"));
    }
    let lines: Vec<String> = me.call("_split_message", (text, chat)).await?;
    for line in lines {
        let work = async {
            me.call::<IgnoredAny>("_send_raw", [format!("PRIVMSG {chat} :{line}")])
                .await?;
            // The server closes the connection of a client that writes too fast.
            me.function::<IgnoredAny>(&format!("{HERE}asyncio.sleep"), [0.3])
                .await
        };
        if let Err(error) = except(work.await)? {
            return Ok(failed(&error.text()));
        }
    }
    let id: String = me.function(&format!("{HERE}_ms_id"), ()).await?;
    Ok(result(json!({"success": true, "message_id": id})))
}

/// The next name for the bot when another person has its name.
fn other_name(first: &str, now: &str) -> String {
    static NUMBER: Pattern = Pattern::new(r"_(\d+)$", "");
    let number = NUMBER.first_from(now, 0).map(|found| {
        let number = group(&found, 1).unwrap_or_default();
        number.parse::<u64>().unwrap_or_default()
    });
    let is_mark = |letter: char| letter == '_' || letter.is_ascii_digit();
    match number {
        Some(number) => format!(
            "{}_{}",
            first.trim_end_matches(is_mark),
            number.saturating_add(1)
        ),
        None if now == first => format!("{first}_"),
        None => format!("{first}_1"),
    }
}

async fn take(me: &Live<'_>, line: &Line) -> Step<()> {
    let params = &line.params;
    match line.command.as_str() {
        "PING" => {
            let word = params.first().map_or("", String::as_str);
            me.call::<IgnoredAny>("_send_raw", [format!("PONG :{word}")])
                .await?;
        }
        // The server knows the bot now, and it can give it another name.
        "001" => {
            me.set("_registered", true).await?;
            me.call::<IgnoredAny>("_registration_event.set", ()).await?;
            if let Some(name) = params.first() {
                me.set("_current_nick", name).await?;
            }
        }
        // Another person has the name.
        "433" => {
            let now: String = me.field("_current_nick").await?;
            let first: String = me.field("nickname").await?;
            let new = other_name(&first, &now);
            me.set("_current_nick", &new).await?;
            me.call::<IgnoredAny>("_send_raw", [format!("NICK {new}")])
                .await?;
        }
        "PRIVMSG" if params.len() >= 2 => {
            let args = (name_in(&line.from), &params[0], &params[1]);
            me.call::<IgnoredAny>("_handle_privmsg", args).await?;
        }
        "NICK" if !params.is_empty() => {
            let now: String = me.field("_current_nick").await?;
            if name_in(&line.from).to_lowercase() == now.to_lowercase() {
                me.set("_current_nick", &params[0]).await?;
            }
        }
        _ => {}
    }
    Ok(())
}

/// The text after the name of the bot. In a channel the bot reads only a message that starts with its name.
fn after_name(text: &str, name: &str) -> Option<String> {
    let small = text.to_lowercase();
    let is_named = [':', ',', ' ']
        .iter()
        .any(|end| small.starts_with(&format!("{name}{end}").to_lowercase()));
    is_named.then(|| {
        let rest: String = text.chars().skip(length(name) + 1).collect();
        strip(&rest).to_owned()
    })
}

async fn receive(me: &Live<'_>, from: &str, target: &str, mut text: String) -> Step<()> {
    let own: String = me.field("_current_nick").await?;
    if from.to_lowercase() == own.to_lowercase() {
        return Ok(());
    }
    let action = text.strip_prefix("\u{1}ACTION ");
    if let Some(action) = action.filter(|action| action.ends_with('\u{1}')) {
        text = format!("* {from} {}", &action[..action.len() - 1]);
    }
    if text.starts_with('\u{1}') {
        return Ok(());
    }
    let is_channel = is_channel(target);
    if is_channel {
        let Some(rest) = after_name(&text, &own) else {
            return Ok(());
        };
        text = rest;
    }
    let allowed: Value = me.field("_allowed_users_lower").await?;
    let small = from.to_lowercase();
    let is_out = |names: &Vec<Value>| !names.is_empty() && !names.iter().any(|name| *name == small);
    if members(&allowed).is_some_and(is_out) {
        tracing::debug!("IRC: ignoring message from unauthorized user {from}");
        return Ok(());
    }
    let named = json!({
        "text": text, "chat_id": if is_channel { target } else { from },
        "chat_type": if is_channel { "group" } else { "dm" }, "user_id": from, "user_name": from,
    });
    me.call_named::<IgnoredAny>("_dispatch_message", (), named)
        .await
        .map(|_| ())
}

async fn dispatch(me: &Live<'_>) -> Step<()> {
    let is_ready: bool = me
        .function("builtins:bool", [me.given("self._message_handler")])
        .await?;
    if !is_ready {
        return Ok(());
    }
    let chat = me.given("chat_id");
    let mut named = Map::new();
    for (name, value) in [
        ("chat_id", json!(chat)),
        ("chat_name", json!(chat)),
        ("chat_type", json!(me.given("chat_type"))),
        ("user_id", json!(me.given("user_id"))),
        ("user_name", json!(me.given("user_name"))),
    ] {
        named.insert(name.to_owned(), value);
    }
    let source = me.part_of_named("build_source", (), named.into()).await?;
    let now = me
        .other(&format!("{HERE}datetime.datetime"))
        .part_of("now", ())
        .await?;
    // The gateway leaves out a message with a known id, and two lines can come in the same millisecond.
    let named = json!({
        "text": me.given("text"), "message_type": me.other(&format!("{HERE}MessageType.TEXT")), "source": source,
        "message_id": Uuid::new_v4().simple().to_string(), "timestamp": now,
    });
    let event = me
        .other(&format!("{HERE}MessageEvent"))
        .part_of_named("", (), named)
        .await?;
    me.call::<IgnoredAny>("handle_message", [event])
        .await
        .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The results come from the functions of Hermes with the same texts.
    #[test]
    fn a_long_text_becomes_lines_that_fit() {
        assert_eq!(parts("one two three", 8), ["one two", "three"]);
        assert_eq!(parts("éééé", 5), ["éé", "éé"]);
        assert_eq!(parts("a bcdefghijkl", 8), ["a bcdefg", "hijkl"]);
        assert_eq!(room_for("#test"), 493);
    }

    #[test]
    fn the_bot_takes_another_name() {
        assert_eq!(other_name("hermes", "hermes"), "hermes_");
        assert_eq!(other_name("hermes", "hermes_"), "hermes_1");
        assert_eq!(other_name("hermes", "hermes_1"), "hermes_2");
    }
}
