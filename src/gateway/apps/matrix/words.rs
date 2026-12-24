//! Texts of Matrix: commands with `!`, the quote in an answer, and the names of files.

use serde_json::{Value, json};

use super::HERE;
use crate::gateway::{
    apps::{text::ending, things::fields},
    commands::{
        function,
        step::{Step, except, is_a},
    },
    pattern::{Pattern, group},
    python::{is_space, is_true, json_compact_line, number, repr, str_of, strip},
    rules::{Rule, live::Live},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.matrix.adapter:_resolve_matrix_bang_command",
        |call| {
            let name: Option<String> = call.get("name")?;
            let any = Live::name(&call, "plugins.platforms.matrix.adapter:logger");
            known_command(&any, &name.unwrap_or_default()).await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:_normalize_matrix_bang_command",
        |call| {
            let text: Option<String> = call.get("text")?;
            let any = Live::name(&call, "plugins.platforms.matrix.adapter:logger");
            match text {
                Some(text) => as_command(&any, text).await.map(Some),
                None => Ok(None),
            }
        }
    ),
    Rule::plain(
        "plugins.platforms.matrix.adapter:_extract_reply_fallback",
        &[],
        |call| {
            let (text, author) = quoted(&call.get::<Option<String>>("body")?.unwrap_or_default());
            Some(json!({"$tuple": [text, author]}).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.matrix.adapter:_strip_reply_fallback",
        &[],
        |call| {
            let body: Option<String> = call.get("body")?;
            Some(body.map(|body| without_quote(&body)).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.matrix.adapter:_split_reply_fallback",
        &[],
        |call| {
            let body: String = call.get("body")?;
            let (quote, answer) = split_quote(&body);
            Some(json!({"$tuple": [quote, answer]}).into())
        },
    ),
    function!(
        "plugins.platforms.matrix.adapter:_looks_like_transport_filename",
        |call| {
            let text: Value = call.get("text")?;
            let has_no_space: bool = call.get("reject_spaces")?;
            let kinds = Live::argument(&call, "mime_prefixes");
            async {
                let Some(name) = name_of(&text, has_no_space) else {
                    return Ok(false);
                };
                let guess = kinds
                    .other(&format!("{HERE}mimetypes.guess_type"))
                    .part_of("", [name])
                    .await?;
                let kind: Option<String> = guess.value(0).await?;
                if let Some(kind) = kind.filter(|kind| !kind.is_empty())
                    && kinds
                        .function::<bool>("builtins:str.startswith", (kind, &kinds))
                        .await?
                {
                    return Ok(true);
                }
                kinds
                    .given("exts")
                    .call::<bool>("__contains__", [ending(name).to_lowercase()])
                    .await
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:_looks_like_matrix_image_filename",
        |call| {
            let text: Value = call.get("text")?;
            let any = Live::name(&call, "plugins.platforms.matrix.adapter:logger");
            is_only_a_name(&any, "m.image", &text).await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:_looks_like_matrix_media_filename",
        |call| {
            let text: Value = call.get("text")?;
            let any = Live::name(&call, "plugins.platforms.matrix.adapter:logger");
            is_only_a_name(&any, "m.file", &text).await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:_is_bare_media_filename",
        |call| {
            let (kind, text): (String, Value) = (call.get("msgtype")?, call.get("body")?);
            let any = Live::name(&call, "plugins.platforms.matrix.adapter:logger");
            is_only_a_name(&any, &kind, &text).await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:_matrix_event_timestamp_seconds",
        |call| { time_of(&Live::argument(&call, "event")).await }
    ),
    Rule::plain("plugins.platforms.matrix.adapter:_utf8_len", &[], |call| {
        Some(call.get::<String>("text")?.len().into())
    }),
    Rule::plain(
        "plugins.platforms.matrix.adapter:_content_bytes",
        &[],
        |call| Some(size_of(&call.get("content")?)?.into()),
    ),
    Rule::plain(
        "plugins.platforms.matrix.adapter:_redact_url_for_log",
        &[],
        |call| Some(address_for_log(&str_of(&call.get("url")?))?.into()),
    ),
    Rule::plain(
        "plugins.platforms.matrix.send_targets:_parse_send_target",
        &[],
        |call| {
            let target: String = call.get("ref")?;
            let target = strip(&target);
            let place = target.rfind(":$").filter(|at| *at > 0);
            let parts = place.map(|at| json!({"$tuple": [target[..at], target[at + 1..]]}));
            Some(parts.into())
        },
    ),
    Rule::plain(
        "plugins.platforms.matrix.adapter:_thread_root",
        &[],
        |call| Some(thread_of(&call.get("relates_to")?).into()),
    ),
];

/// The name of a command that the gateway or a skill has. A Matrix program keeps `/` for its own commands.
async fn known_command(any: &Live<'_>, name: &str) -> Step<Option<String>> {
    if name.is_empty() {
        return Ok(None);
    }
    let name = name.to_lowercase();
    let mut names = vec![name.replace('_', "-")];
    if names[0] != name {
        names.insert(0, name.clone());
    }
    let is_known = async {
        for name in &names {
            if any
                .function("hermes_cli.commands:is_command_on_input", [name])
                .await?
            {
                return Ok(Some(name.clone()));
            }
        }
        Step::Ok(None)
    };
    match except(is_known.await)? {
        Ok(None) => {}
        Ok(found) => return Ok(found),
        Err(_) => tracing::debug!(
            "Matrix: is_command_on_input failed for {}",
            repr(&name.as_str().into())
        ),
    }
    let is_skill = async {
        let Some(skills) = any
            .made_by("agent.skill_commands:get_skill_commands", ())
            .await?
        else {
            return Ok(None);
        };
        for name in &names {
            if skills.call("__contains__", [format!("/{name}")]).await? {
                return Ok(Some(name.clone()));
            }
        }
        Step::Ok(None)
    };
    match except(is_skill.await)? {
        Ok(found) => Ok(found),
        Err(_) => {
            tracing::debug!(
                "Matrix: get_skill_commands failed for {}",
                repr(&name.as_str().into())
            );
            Ok(None)
        }
    }
}

/// `/command` for a text that begins with a known `!command`. Another text stays as it is.
pub(super) async fn as_command(any: &Live<'_>, text: String) -> Step<String> {
    static COMMAND: Pattern = Pattern::new(r"^!([A-Za-z][A-Za-z0-9_-]*)(?=$|\s)(.*)$", "s");
    if !text.starts_with('!') {
        return Ok(text);
    }
    let Some(found) = COMMAND.fits_at(&text, 0) else {
        return Ok(text);
    };
    let name = known_command(any, group(&found, 1).unwrap_or_default()).await?;
    let rest = group(&found, 2).unwrap_or_default();
    Ok(match name {
        Some(name) => format!("/{name}{rest}"),
        None => text,
    })
}

/// The text of a quote and its author. A Matrix program writes it before an answer as `> <@person:server> text`.
pub(super) fn quoted(body: &str) -> (Option<String>, Option<String>) {
    static AUTHOR: Pattern = Pattern::new(r"^>\s*<(@[^>]+)>\s*(.*)$", "");
    let mut author = None;
    let mut lines = Vec::new();
    for line in body.split('\n') {
        let Some(text) = line.strip_prefix("> ") else {
            break;
        };
        let found = match author {
            None => AUTHOR.fits_at(line, 0),
            Some(_) => None,
        };
        lines.push(match &found {
            Some(found) => {
                author = group(found, 1).map(str::to_owned);
                group(found, 2).unwrap_or_default().to_owned()
            }
            None => text.to_owned(),
        });
    }
    let text = strip(&lines.join("\n")).to_owned();
    (Some(text).filter(|text| !text.is_empty()), author)
}

/// The answer without the quote before it.
pub(super) fn without_quote(body: &str) -> String {
    if !body.starts_with("> ") {
        return body.to_owned();
    }
    let mut lines = body
        .split('\n')
        .skip_while(|line| line.starts_with("> ") || *line == ">")
        .peekable();
    lines.next_if_eq(&"");
    let answer: Vec<&str> = lines.collect();
    if answer.is_empty() {
        body.to_owned()
    } else {
        answer.join("\n")
    }
}

/// The quote and the answer. The two parts together are the whole text.
pub(super) fn split_quote(body: &str) -> (&str, &str) {
    if !body.starts_with("> ") {
        return ("", body);
    }
    let mut end = 0;
    let mut rest = body;
    loop {
        let (line, after) = match rest.split_once('\n') {
            Some((line, after)) => (line, Some(after)),
            None => (rest, None),
        };
        if !line.starts_with("> ") && line != ">" {
            // The empty line between the two parts belongs to the quote.
            if line.is_empty() {
                end += after.map_or(0, |_| 1);
            }
            return body.split_at(end);
        }
        let Some(after) = after else {
            return (body, "");
        };
        end += line.len() + 1;
        rest = after;
    }
}

/// The text when it can be the name of a file.
fn name_of(text: &Value, has_no_space: bool) -> Option<&str> {
    let name = strip(text.as_str()?);
    let is_name = !name.is_empty()
        && !name.contains(['\n', '/'])
        && !(has_no_space && name.contains(is_space))
        && !ending(name).is_empty();
    is_name.then_some(name)
}

/// Whether the text of a message with a file is only the name of the file, so that the person wrote nothing.
pub(super) async fn is_only_a_name(any: &Live<'_>, kind: &str, text: &Value) -> Step<bool> {
    const PICTURES: &[&str] = &[
        ".jpg", ".jpeg", ".png", ".gif", ".webp", ".bmp", ".svg", ".heic", ".heif", ".avif",
    ];
    const SOUNDS: &[&str] = &[
        ".ogg", ".oga", ".opus", ".m4a", ".mp3", ".wav", ".flac", ".aac", ".amr", ".mp4", ".webm",
        ".mov", ".mkv",
    ];
    let (endings, kinds, has_no_space): (_, &[&str], _) = match kind {
        "m.image" => (PICTURES, &["image/"], false),
        "m.audio" | "m.file" | "m.video" => (SOUNDS, &["audio/", "video/"], true),
        _ => return Ok(false),
    };
    let Some(name) = name_of(text, has_no_space) else {
        return Ok(false);
    };
    if endings.contains(&ending(name).to_lowercase().as_str()) {
        return Ok(true);
    }
    let guess = any
        .other(&format!("{HERE}mimetypes.guess_type"))
        .part_of("", [name])
        .await?;
    let guess: Option<String> = guess.value(0).await?;
    Ok(guess.is_some_and(|guess| kinds.iter().any(|kind| guess.starts_with(kind))))
}

/// The time of an event in seconds. Matrix gives milliseconds, but some objects have seconds.
pub(super) async fn time_of(event: &Live<'_>) -> Step<f64> {
    let times = fields(event, &["timestamp", "server_timestamp"]).await?;
    let Some(time) = times.iter().find(|time| is_true(time)) else {
        return Ok(0.0);
    };
    let seconds = match number(time) {
        Some(seconds) => seconds,
        None => match event.function("builtins:float", [time]).await {
            Ok(crate::gateway::commands::loose::Float(seconds)) => seconds,
            Err(error)
                if is_a(
                    event,
                    &error,
                    &["builtins:TypeError", "builtins:ValueError"],
                )
                .await? =>
            {
                return Ok(0.0);
            }
            Err(error) => return Err(error),
        },
    };
    Ok(if seconds > 10_000_000_000.0 {
        seconds / 1000.0
    } else {
        seconds
    })
}

/// The size of a message as the server counts it.
pub(super) fn size_of(content: &Value) -> Option<usize> {
    json_compact_line(content).ok().map(|line| line.len())
}

/// An address without its end, because that can have a key in it. `None` is an address that needs the rules of Python.
pub(super) fn address_for_log(address: &str) -> Option<String> {
    let is_simple = address.is_ascii()
        && !address.contains(['[', ']', '\t', '\r', '\n'])
        && !address.starts_with(|letter| letter <= ' ')
        && !address.ends_with(|letter| letter <= ' ');
    if !is_simple {
        return None;
    }
    let short = address.split(['?', '#']).next()?;
    let Some((scheme, rest)) = short.split_once(':') else {
        return Some(short.to_owned());
    };
    // Python writes the scheme in small letters.
    let is_scheme = scheme.starts_with(|first: char| first.is_ascii_alphabetic())
        && scheme
            .bytes()
            .all(|letter| letter.is_ascii_alphanumeric() || b"+-.".contains(&letter));
    let is_simple = is_scheme && rest.starts_with("//");
    is_simple.then(|| format!("{}:{rest}", scheme.to_ascii_lowercase()))
}

/// The same for each address. Python reads one that is not simple.
pub(super) async fn address_in_log(any: &Live<'_>, address: &str) -> Step<String> {
    match address_for_log(address) {
        Some(address) => Ok(address),
        None => {
            any.function(&format!("{HERE}_redact_url_for_log"), [address])
                .await
        }
    }
}

/// The first message of the thread that a message is in.
pub(super) fn thread_of(relation: &Value) -> Option<Value> {
    let is_in_a_thread = relation
        .get("rel_type")
        .is_some_and(|kind| kind == "m.thread");
    relation.get("event_id").filter(|_| is_in_a_thread).cloned()
}

#[cfg(test)]
mod tests {
    use super::{address_for_log, quoted, split_quote, without_quote};

    #[test]
    fn a_quote_has_an_author_and_a_text() {
        let body = "> <@anna:example.org> one\n> two\n\nthe answer\n\nend";
        assert_eq!(
            quoted(body),
            (
                Some("one\ntwo".to_owned()),
                Some("@anna:example.org".to_owned())
            )
        );
        assert_eq!(without_quote(body), "the answer\n\nend");
        assert_eq!(
            split_quote(body),
            ("> <@anna:example.org> one\n> two\n\n", "the answer\n\nend")
        );
        assert_eq!(quoted("no quote"), (None, None));
        assert_eq!(split_quote("> only a quote"), ("> only a quote", ""));
        assert_eq!(split_quote("> a\nb"), ("> a\n", "b"));
        assert_eq!(split_quote("> a\n"), ("> a\n", ""));
        assert_eq!(without_quote("> a"), "> a");
    }

    #[test]
    fn an_address_in_the_log_has_no_key() {
        let short = |address: &str| address_for_log(address);
        assert_eq!(
            short("HTTPS://Host.org/a.png?key=1#x").as_deref(),
            Some("https://Host.org/a.png")
        );
        assert_eq!(short("a/b?key=1").as_deref(), Some("a/b"));
        assert_eq!(short("http://[::1]/a"), None);
    }
}
