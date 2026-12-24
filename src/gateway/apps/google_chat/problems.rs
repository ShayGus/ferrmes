//! What went wrong at Google, and what a person may read about it.

use serde::de::IgnoredAny;
use serde_json::{Value, json};

use super::HERE;
use crate::gateway::{
    commands::{
        function,
        loose::Float,
        step::{Step, except, is_a},
    },
    pattern::Pattern,
    python::{is_true, str_of},
    rules::{HermesError, Rule, live::Live, values::members},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.google_chat.adapter:_http_status",
        |call| { status_in(&Live::argument(&call, "exc")).await }
    ),
    function!(
        "plugins.platforms.google_chat.adapter:_is_retryable_error",
        |call| {
            let error = Live::argument(&call, "exc");
            async {
                let status = status_in(&error).await?;
                let text: String = error.function("builtins:str", [&error]).await?;
                Step::Ok(can_pass(&status, &text))
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.google_chat.adapter:_is_google_owned_host",
        |call| { is_of_google(&Live::argument(&call, "url")).await }
    ),
    Rule::plain(
        "plugins.platforms.google_chat.adapter:_redact_sensitive",
        &[],
        |call| {
            let text: Value = call.get("text")?;
            Some(match text.as_str() {
                Some(text) => without_names(text).into(),
                None => text.into(),
            })
        },
    ),
    function!(
        "plugins.platforms.google_chat.adapter:_proxy_error",
        |call| {
            let targets: Value = call.get("targets")?;
            proxy_problem(&Live::argument(&call, "exc"), &targets).await
        }
    ),
    function!("plugins.platforms.google_chat.adapter:_exc_text", |call| {
        let targets: Value = call.get("targets")?;
        shown(&Live::argument(&call, "exc"), &targets).await
    }),
    function!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter._connect_failed",
        |call| {
            let (format, code): (String, String) = (call.get("log_fmt")?, call.get("code")?);
            let me = Live::argument(&call, "self");
            async {
                let text = shown(&me.given("exc"), &Value::Null).await?;
                tracing::error!("{}", format.replacen("%s", &text, 1));
                let named =
                    json!({"code": code, "message": text, "retryable": me.given("retryable")});
                me.call_named::<Value>("_set_fatal_error", (), named)
                    .await?;
                Step::Ok(false)
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter._call_with_retry",
        |call| {
            let name: String = call.get("op_name")?;
            again(&Live::argument(&call, "self"), &name).await
        }
    ),
];

/// The numbers of a server that has a problem for a short time.
const SHORT_PROBLEMS: [i64; 5] = [429, 500, 502, 503, 504];

/// The number of the answer in an error of the library.
async fn status_in(error: &Live<'_>) -> Step<Value> {
    let status: Option<Value> = error.known_field("resp.status").await?;
    Ok(status.unwrap_or_default())
}

/// Whether another try can help.
fn can_pass(status: &Value, text: &str) -> bool {
    if let Some(status) = status.as_i64() {
        return SHORT_PROBLEMS.contains(&status);
    }
    let text = text.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|word| text.contains(word));
    has(&["timeout", "timed out", "broken pipe", "remote disconnected"])
        || has(&["connection"]) && has(&["reset", "refused", "aborted"])
}

/// An error of a call to Google: its number, the text for a person, and whether another try can help.
pub(super) struct Problem {
    pub(super) status: Value,
    pub(super) text: String,
    pub(super) can_pass: bool,
    /// Whether it is the error class of the library for an answer of the server.
    pub(super) is_answer: bool,
}

pub(super) async fn problem(me: &Live<'_>, error: &HermesError) -> Step<Problem> {
    let read = async |name: &str| {
        me.function::<Value>(&format!("{HERE}{name}"), [error])
            .await
    };
    Ok(Problem {
        status: read("_http_status").await?,
        text: str_of(&read("_exc_text").await?),
        can_pass: is_true(&read("_is_retryable_error").await?),
        is_answer: is_an_answer(me, error).await?,
    })
}

/// Writes a line about a problem to the log of the owner, with the place in the code. That part repeats the text of the
/// problem, so it stays out when the text has the address of the proxy, which can have a password in it.
pub(super) async fn note(me: &Live<'_>, error: &HermesError, line: Vec<Value>) -> Step<()> {
    let hidden: Value = me.function(&format!("{HERE}_proxy_error"), [error]).await?;
    let place = if is_true(&hidden) {
        false.into()
    } else {
        json!(error)
    };
    me.other(&format!("{HERE}logger"))
        .call_named::<IgnoredAny>("debug", line, json!({"exc_info": place}))
        .await
        .map(|_| ())
}

pub(super) async fn is_an_answer(me: &Live<'_>, error: &HermesError) -> Step<bool> {
    is_a(me, error, &[&format!("{HERE}HttpError")]).await
}

/// The key of Google goes only to a server of Google, with `https`.
async fn is_of_google(address: &Live<'_>) -> Step<bool> {
    const HOSTS: [&str; 8] = [
        "googleapis.com",
        "chat.google.com",
        "drive.google.com",
        "docs.google.com",
        "lh3.googleusercontent.com",
        "lh4.googleusercontent.com",
        "lh5.googleusercontent.com",
        "lh6.googleusercontent.com",
    ];
    let parts = address
        .other(&format!("{HERE}urlparse"))
        .part_of("", [address])
        .await;
    let Ok(parts) = except(parts)? else {
        return Ok(false);
    };
    let kind: String = parts.field("scheme").await?;
    let host: Option<String> = parts.field("hostname").await?;
    let host = host.unwrap_or_default().to_lowercase();
    let is_known = HOSTS.iter().any(|known| {
        host.strip_suffix(known)
            .is_some_and(|start| start.is_empty() || start.ends_with('.'))
    });
    Ok(kind == "https" && is_known)
}

/// The text without the names of the project and of the account.
fn without_names(text: &str) -> String {
    static LISTS: Pattern = Pattern::new(r"projects/[^/\s]+/subscriptions/[^/\s]+", "");
    static TOPICS: Pattern = Pattern::new(r"projects/[^/\s]+/topics/[^/\s]+", "");
    static ACCOUNTS: Pattern = Pattern::new(
        r"[a-zA-Z0-9_.+-]+@[a-zA-Z0-9-]+\.iam\.gserviceaccount\.com",
        "",
    );
    let rows = [
        (&LISTS, "projects/<redacted>/subscriptions/<redacted>"),
        (&TOPICS, "projects/<redacted>/topics/<redacted>"),
        (&ACCOUNTS, "<sa>@<project>.iam.gserviceaccount.com"),
    ];
    let mut text = text.to_owned();
    for (pattern, new) in rows {
        text = pattern.replace(&text, |_| new.to_owned());
    }
    text
}

/// A problem of the proxy without its password, or `None` for another problem.
async fn proxy_problem(error: &Live<'_>, targets: &Value) -> Step<Value> {
    let targets = members(targets).map_or(&[][..], Vec::as_slice);
    let usual = ["chat", "oauth2", "pubsub", "www"];
    let usual = usual.map(|name| format!("https://{name}.googleapis.com").into());
    let targets = if targets.is_empty() {
        &usual[..]
    } else {
        targets
    };
    let ways: Value = error
        .function(&format!("{HERE}env_proxy_for_redaction"), targets)
        .await?;
    error
        .function(&format!("{HERE}describe_proxy_error"), (error, ways))
        .await
}

/// The text of an error for a person.
async fn shown(error: &Live<'_>, targets: &Value) -> Step<String> {
    let problem = proxy_problem(error, targets).await?;
    if is_true(&problem) {
        return Ok(str_of(&problem));
    }
    let text: String = error.function("builtins:str", [error]).await?;
    Ok(without_names(&text))
}

/// Calls Google up to three times, with a pause that grows.
async fn again(me: &Live<'_>, name: &str) -> Step<Value> {
    const MOST: u32 = 3;
    const LONGEST: f64 = 8.0;
    const EXTRA: f64 = 0.3;
    let mut pause: f64 = 1.0;
    let mut tries = 1;
    loop {
        let done = me
            .other(&format!("{HERE}asyncio.to_thread"))
            .make("", [me.given("sync_fn")])
            .await;
        let error = match except(done)? {
            Ok(done) => return Ok(json!(done)),
            Err(error) => error,
        };
        let can_pass: bool = me
            .function(&format!("{HERE}_is_retryable_error"), [&error])
            .await?;
        if !can_pass || tries >= MOST {
            return Err(error);
        }
        let part: Float = me.function(&format!("{HERE}random.random"), ()).await?;
        let wait = (pause * EXTRA).mul_add(part.0, pause).min(LONGEST + EXTRA);
        let text: String = me.function(&format!("{HERE}_exc_text"), [&error]).await?;
        tracing::warn!(
            "[GoogleChat] {name} attempt {tries}/{MOST} failed ({text}); retrying in {wait:.2}s"
        );
        me.function::<Value>(&format!("{HERE}asyncio.sleep"), [wait])
            .await?;
        pause = (pause * 2.0).min(LONGEST);
        tries += 1;
    }
}
