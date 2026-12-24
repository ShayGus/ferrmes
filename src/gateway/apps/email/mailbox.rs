//! The mailbox: how the bot asks for new mails (IMAP).

use serde_json::{Value, json};

use super::{app, said, servers};
use crate::gateway::{
    commands::step::{Step, except, is_a},
    python::{integer, repr, str_of},
    rules::{
        Rule,
        live::Live,
        macros::flow,
        values::{Bytes, Items, Set, Truth},
    },
};

pub(in crate::gateway) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.email.adapter:_close_imap",
        |call| async { close(&Live::argument(call, "imap")).await }
    ),
    flow!(
        "plugins.platforms.email.adapter:_send_imap_id",
        |call| async { introduce(&Live::argument(call, "imap")).await }
    ),
    flow!(
        "plugins.platforms.email.adapter:_imap_payload",
        |call| async { payload(&Live::argument(call, "data")).await }
    )
    .keeps(&["data"]),
    app!("_connect_imap", |bot| to_read(bot)),
    app!("_trim_seen_uids", |bot| trim(bot)),
    flow!(
        "plugins.platforms.email.adapter:EmailAdapter._mark_uid_consumed",
        |call, uid: Value| async {
            let imap = Live::argument(call, "imap");
            mark(&Live::argument(call, "self"), &imap, &uid).await
        }
    ),
    app!("_fetch_new_messages", |bot| async {
        fetch(bot, &bot.given("preauthorize")).await
    }),
];

const LONGEST_WAIT: u8 = 30;

/// The most bytes of the headers that the bot reads before it knows whether the sender may write.
const MOST_HEADERS: usize = 64 * 1024;
/// It asks for one byte more, so that headers that are too long do not look whole.
const HEADERS: &str = "(BODY.PEEK[HEADER.FIELDS (FROM AUTHENTICATION-RESULTS AUTO-SUBMITTED PRECEDENCE \
                       X-AUTO-RESPONSE-SUPPRESS LIST-UNSUBSCRIBE)]<0.65537>)";

/// The numbers of the mails that the bot knows. The server gives them, and they only grow.
const KNOWN: &str = "_seen_uids";

/// Ends a connection. When the server does not answer any more, `logout` fails before it closes the socket.
async fn close(imap: &Live<'_>) -> Step<()> {
    if except(imap.call::<Value>("logout", ()).await)?.is_err() {
        except(imap.call::<Value>("shutdown", ()).await)?.ok();
    }
    Ok(())
}

/// Tells the name of this program. Some servers, such as `NetEase`, want it after the login. Others close the connection,
/// so the server must say first that it knows this order.
async fn introduce(imap: &Live<'_>) -> Step<()> {
    let known = imap.part("capabilities").await?;
    if !imap
        .function::<bool>("operator:contains", (known, "ID"))
        .await?
    {
        tracing::debug!("[Email] Server does not advertise IMAP ID capability; skipping ID");
        return Ok(());
    }
    let version = async {
        let read = imap.other("hermes_cli.version_info:get_version_info");
        read.part_of("", ())
            .await?
            .field::<String>("base_version")
            .await
    };
    let version = except(version.await)?.unwrap_or_else(|_| "0".to_owned());
    let name = format!(
        "(\"name\" \"hermes-agent\" \"version\" \"{version}\" \"vendor\" \"NousResearch\" \"support-email\" \
         \"noreply@nousresearch.com\")"
    );
    if let Err(error) = except(imap.call::<Value>("xatom", ("ID", name)).await)? {
        let error = said(imap, &error).await?;
        tracing::debug!("[Email] IMAP ID command not accepted: {error}");
    }
    Ok(())
}

/// The bytes in the answer for one mail. `None` means that the answer has another form.
async fn payload<'a>(answer: &Live<'a>) -> Step<Option<Live<'a>>> {
    let inside = async {
        match answer.item(0).await? {
            Some(first) => first.item(1).await,
            None => Ok(None),
        }
    };
    let bytes = match inside.await {
        Err(error) => {
            let is_other = ["builtins:IndexError", "builtins:TypeError"];
            return if is_a(answer, &error, &is_other).await? {
                Ok(None)
            } else {
                Err(error)
            };
        }
        Ok(None) => return Ok(None),
        Ok(Some(bytes)) => bytes,
    };
    if !bytes
        .is_one_of(&["builtins:bytes", "builtins:bytearray"])
        .await?
    {
        return Ok(None);
    }
    answer
        .other("builtins:bytes")
        .part_of("", [bytes])
        .await
        .map(Some)
}

/// A connection to the mailbox, before the login.
async fn to_read<'a>(bot: &Live<'a>) -> Step<Live<'a>> {
    let host: String = bot.field("_imap_host").await?;
    let place = (&host, bot.field::<Value>("_imap_port").await?);
    let security: String = bot.field("_imap_security").await?;
    let tls = async || {
        let is_checked: Truth = bot.field("_imap_tls_verify").await?;
        servers::tls(bot, is_checked.0, &host).await
    };
    if security == "tls" {
        let named = json!({"timeout": LONGEST_WAIT, "ssl_context": tls().await?});
        return bot
            .other("imaplib:IMAP4_SSL")
            .part_of_named("", place, named)
            .await;
    }
    let named = json!({"timeout": LONGEST_WAIT});
    let imap = bot
        .other("imaplib:IMAP4")
        .part_of_named("", place, named)
        .await?;
    if security == "starttls" {
        let start = async {
            let named = json!({"ssl_context": tls().await?});
            imap.call_named::<Value>("starttls", (), named).await
        };
        if let Err(error) = except(start.await)? {
            close(&imap).await?;
            return Err(error);
        }
    }
    Ok(imap)
}

/// Forgets the lower half of the known numbers when there are too many. The server gives only unread mails, so an old
/// one does not come again.
pub(super) async fn trim(bot: &Live<'_>) -> Step<()> {
    let most: usize = bot.field("_seen_uids_max").await?;
    let known = bot.part(KNOWN).await?;
    if known.length().await? <= most {
        return Ok(());
    }
    let mut all: Vec<Value> = bot.function("builtins:list", [known]).await?;
    let numbers: Option<Vec<_>> = all.iter().map(number_of).collect();
    let kept = if numbers.is_some() {
        all.sort_by_cached_key(number_of);
        most / 2
    } else {
        most.div_ceil(2)
    };
    // In Python, the last 0 things of a list are the whole list.
    if kept > 0 {
        all.drain(..all.len().saturating_sub(kept));
    }
    let count = all.len();
    bot.set(
        KNOWN,
        Set {
            items: all,
            is_frozen: false,
        },
    )
    .await?;
    if numbers.is_some() {
        tracing::debug!("[Email] Trimmed seen UIDs to {count} entries");
    }
    Ok(())
}

fn number_of(uid: &Value) -> Option<i64> {
    match uid {
        Value::String(uid) => integer(uid),
        uid => {
            let Bytes(uid) = serde_json::from_value(uid.clone()).ok()?;
            integer(str::from_utf8(&uid).ok()?)
        }
    }
}

/// The numbers in the answer to a search.
pub(super) fn found(answer: Items<Value>) -> Vec<Value> {
    let mut answer = answer.0.into_iter();
    if answer.next().is_none_or(|status| status != "OK") {
        return Vec::new();
    }
    let first = answer.next().and_then(|data| data.get(0).cloned());
    let words = |bytes: &[u8]| {
        let is_space = |byte: &u8| byte.is_ascii_whitespace() || *byte == b'\x0b';
        let words = bytes.split(is_space).filter(|word| !word.is_empty());
        words.map(<[u8]>::to_vec).collect::<Vec<_>>()
    };
    match first.unwrap_or_default() {
        Value::String(text) => {
            let words = crate::gateway::python::words(&text);
            words.map(Value::from).collect()
        }
        first => match serde_json::from_value::<Bytes>(first) {
            Ok(Bytes(bytes)) => words(&bytes)
                .into_iter()
                .map(|word| json!(Bytes(word)))
                .collect(),
            Err(_) => Vec::new(),
        },
    }
}

/// Keeps the known numbers for the next object of this chat app. After a lost connection, Hermes makes a new one.
pub(super) async fn remember(bot: &Live<'_>) -> Step<()> {
    let address: Value = bot.field("_address").await?;
    let known = bot.part(KNOWN).await?;
    let copy = bot.other("builtins:set").part_of("", [known]).await?;
    bot.put("_seen_uids_snapshot", address, copy).await
}

/// Marks a mail that the bot does not take as read, without its text.
async fn mark(bot: &Live<'_>, imap: &Live<'_>, uid: &Value) -> Step<()> {
    bot.call::<Value>("_seen_uids.add", [uid]).await?;
    trim(bot).await?;
    let order = ("store", uid, "+FLAGS.SILENT", r"(\Seen)");
    let Items(answer): Items<Value> = imap.call("uid", order).await?;
    if answer.first().is_none_or(|status| status != "OK") {
        let uid = name_of(uid);
        tracing::warn!("[Email] Could not mark rejected UID {uid} seen");
    }
    Ok(())
}

/// A number for the log, as Python writes it.
fn name_of(uid: &Value) -> String {
    match serde_json::from_value::<Bytes>(uid.clone()) {
        Ok(Bytes(uid)) => format!("b{}", repr(&json!(String::from_utf8_lossy(&uid)))),
        Err(_) => str_of(uid),
    }
}

/// Reads the unread mails of the people who may write. `gate` says who may, and gets only the headers.
async fn fetch(bot: &Live<'_>, gate: &Live<'_>) -> Step<Vec<Value>> {
    let mut mails = Vec::new();
    let work = async {
        let scope = bot.open("_inbox", (), json!({})).await?;
        let imap = scope.object()?;
        let done = read_all(bot, &imap, gate, &mut mails).await;
        scope.leave(done).await
    };
    if let Err(error) = except(work.await)? {
        let error = said(bot, &error).await?;
        tracing::error!("[Email] IMAP fetch error: {error}");
        bot.set("_last_fetch_failed", true).await?;
        bot.set("_last_fetch_error", error).await?;
    }
    remember(bot).await?;
    Ok(mails)
}

async fn read_all(
    bot: &Live<'_>,
    imap: &Live<'_>,
    gate: &Live<'_>,
    mails: &mut Vec<Value>,
) -> Step<()> {
    let answer = imap.call("uid", ("search", Value::Null, "UNSEEN")).await?;
    for uid in found(answer) {
        if bot.call("_seen_uids.__contains__", [&uid]).await? {
            continue;
        }
        let answer = imap.part_of("uid", ("fetch", &uid, HEADERS)).await?;
        if answer.value::<Value>(0).await? != "OK" {
            continue;
        }
        if !is_welcome(bot, &answer, gate, &uid).await? {
            mark(bot, imap, &uid).await?;
            continue;
        }
        let answer = imap.part_of("uid", ("fetch", &uid, "(RFC822)")).await?;
        if answer.value::<Value>(0).await? != "OK" {
            // The mail stays unread, and the bot asks again the next time.
            continue;
        }
        bot.call::<Value>("_seen_uids.add", [&uid]).await?;
        trim(bot).await?;
        let Some(mail) = second(&answer).await? else {
            let uid = name_of(&uid);
            tracing::warn!("[Email] Unexpected IMAP response structure for UID {uid}, skipping");
            continue;
        };
        // One broken mail must not stop the others.
        let read = bot
            .call::<Option<Value>>("_parse_fetched_message", (&uid, mail))
            .await;
        match except(read)? {
            Ok(mail) => mails.extend(mail),
            Err(error) => {
                let (uid, error) = (name_of(&uid), said(bot, &error).await?);
                tracing::error!("[Email] Failed to process message UID {uid}, skipping: {error}");
            }
        }
    }
    Ok(())
}

/// The bytes in the second part of an answer.
async fn second<'a>(answer: &Live<'a>) -> Step<Option<Live<'a>>> {
    match answer.item(1).await? {
        Some(data) => payload(&data).await,
        None => Ok(None),
    }
}

/// Whether the bot wants the whole mail. The answer has only its headers.
async fn is_welcome(bot: &Live<'_>, answer: &Live<'_>, gate: &Live<'_>, uid: &Value) -> Step<bool> {
    let headers = match second(answer).await? {
        Some(headers) if headers.length().await? <= MOST_HEADERS => headers,
        _ => {
            let uid = name_of(uid);
            tracing::warn!("[Email] Unusable pre-authorization headers for UID {uid}, skipping");
            return Ok(false);
        }
    };
    let check = async {
        let mail: Option<Value> = bot.call("_parse_fetched_headers", (uid, headers)).await?;
        match mail {
            Some(mail) => gate.call::<Truth>("", [mail]).await,
            None => Ok(Truth(false)),
        }
    };
    match except(check.await)? {
        Ok(Truth(is_welcome)) => Ok(is_welcome),
        Err(error) => {
            let (uid, error) = (name_of(uid), said(bot, &error).await?);
            tracing::error!("[Email] Failed to authorize message UID {uid}, skipping: {error}");
            Ok(false)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOTHING: [Value; 0] = [];

    #[test]
    fn an_answer_to_a_search_gives_its_numbers() {
        let bytes = |text: &str| json!(Bytes(text.into()));
        let answer = |data: Value| Items(vec![json!("OK"), data]);
        assert_eq!(
            found(answer(json!([bytes("7 12")]))),
            [bytes("7"), bytes("12")]
        );
        assert_eq!(found(answer(json!([null]))), NOTHING);
        assert_eq!(found(answer(json!([]))), NOTHING);
        assert_eq!(
            found(Items(vec![json!("NO"), json!([bytes("7")])])),
            NOTHING
        );
        assert_eq!(number_of(&bytes("12")), Some(12));
        assert_eq!(name_of(&bytes("12")), "b'12'");
    }
}
