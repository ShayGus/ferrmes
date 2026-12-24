//! A mail that comes in: its headers, who may write, and what the agent gets.

use serde_json::{Map, Value, json};

use super::{
    app, hidden, own, say, secret,
    sender::{self, NO_NOTE, NOTE, WRONG_SERVER},
    text,
};
use crate::gateway::rules::values::NEW;
use crate::gateway::{
    apps::kit::text_of,
    commands::step::Step,
    python::{repr, str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Dict, Items, Object, Truth, is_true},
    },
};

pub(in crate::gateway) const RULES: &[Rule] = &[
    app!("_message_metadata", |bot, uid: Value| async {
        about(bot, &bot.given("msg"), uid).await
    }),
    app!("_parse_fetched_headers", |bot, uid: Value| async {
        let headers = bot.other("builtins:bytes");
        let headers = headers.part_of("", [bot.given("raw_headers")]).await?;
        let parser = own(bot, "BytesHeaderParser").part_of("", ()).await?;
        let mail = parser.part_of("parsebytes", [headers]).await?;
        about(bot, &mail, uid).await
    }),
    app!("_parse_fetched_message", |bot, uid: Value| async {
        let read = bot.other("email:message_from_bytes");
        let mail = read.part_of("", [bot.given("raw_email")]).await?;
        let Some(mut about) = about(bot, &mail, uid).await? else {
            return Ok(None);
        };
        about["body"] = json!(text::body(&mail).await?);
        let is_off: Truth = bot.field("_skip_attachments").await?;
        let named = json!({"skip_attachments": is_off.0});
        let find = bot.other("plugins.platforms.email.adapter:_extract_attachments");
        about["attachments"] = find.call_named("", [&mail], named).await?;
        Ok(Some(about))
    }),
    flow!(
        "plugins.platforms.email.adapter:EmailAdapter._allow_all_senders",
        |call| async { is_open(&Live::name(call, "builtins:str")).await }
    ),
    app!("_answers_unknown_senders", |bot| answers_strangers(bot)),
    app!(
        "_sender_accepted",
        |bot, sender_addr: String, msg_data: Dict| async {
            may_write(bot, &sender_addr, &msg_data.0).await
        }
    ),
    app!("_dispatch_message", |bot, msg_data: Dict| async {
        hand_over(bot, &msg_data.0).await
    }),
];

const NO_PROOF_IS_FINE: &str = "set platforms.email.require_authenticated_sender: false (or \
                                EMAIL_TRUST_FROM_HEADER=true) to accept the risk.";

/// What the person can do when the mails of a known sender have no proof.
fn hint_for(reason: &str) -> Option<String> {
    match reason {
        NO_NOTE => Some(format!(
            " If your mail server does not stamp Authentication-Results, {NO_PROOF_IS_FINE}"
        )),
        WRONG_SERVER => Some(
            " Check that platforms.email.authserv_id (EMAIL_AUTHSERV_ID) names your mail server."
                .to_owned(),
        ),
        _ => None,
    }
}

/// What a person can do when no mail server has a name. It goes into the log one time for each address.
pub(super) fn hint_for_server() -> String {
    format!(
        " Set EMAIL_AUTHSERV_ID (or platforms.email.authserv_id) to the receiving MTA's exact authserv-id, or \
         {NO_PROOF_IS_FINE}"
    )
}

/// What the headers of a mail say. `None` means that the bot does not want the mail.
async fn about(bot: &Live<'_>, mail: &Live<'_>, uid: Value) -> Step<Option<Value>> {
    let headers = mail.part_of("items", ()).await?;
    let headers: Vec<Items<Value>> = mail.function("builtins:list", [headers]).await?;
    let headers: Vec<_> = headers
        .into_iter()
        .filter_map(|Items(pair)| {
            let [name, value] = <[Value; 2]>::try_from(pair).ok()?;
            Some((str_of(&name), value))
        })
        .collect();
    let find = |name: &str| {
        let found = headers
            .iter()
            .find(|(other, _)| other.eq_ignore_ascii_case(name));
        found.map(|(_, value)| value)
    };
    let first = |name: &str, default: &str| find(name).cloned().unwrap_or_else(|| json!(default));
    let from = first("From", "");
    let address = sender::address(bot, &from).await?;
    if address.is_empty() {
        let from = repr(&from);
        tracing::debug!("[Email] Dropping message with no parseable From address: {from}");
        return Ok(None);
    }
    let mut name = text::header(bot, &from).await?;
    if let Some((start, _)) = name.split_once('<') {
        name = strip(start).trim_matches('"').to_owned();
    }
    let subject = text::header(bot, &first("Subject", "(no subject)")).await?;
    let is_program = sender::is_program(&address, &headers.iter().cloned().collect());
    if is_program.ok_or_else(|| {
        let text = "'Header' object has no attribute 'lower'";
        HermesError::new("builtins:AttributeError", text)
    })? {
        tracing::debug!("[Email] Skipping automated sender: {address}");
        return Ok(None);
    }
    let note = match find(NOTE) {
        Some(note) => Some(say(bot, note).await?),
        None => None,
    };
    let server: String = bot.field("_authserv_id").await?;
    let (is_real, reason) = sender::proof(note.as_deref(), &address, &server);
    Ok(Some(json!({
        "uid": uid,
        "sender_addr": address,
        "sender_name": name,
        "subject": subject,
        "message_id": first("Message-ID", ""),
        "in_reply_to": first("In-Reply-To", ""),
        "date": first("Date", ""),
        "sender_authenticated": is_real,
        "auth_reason": reason,
    })))
}

/// Whether the person lets everybody write. Each profile has its own setting.
async fn is_open(any: &Live<'_>) -> Step<bool> {
    for name in ["EMAIL_ALLOW_ALL_USERS", "GATEWAY_ALLOW_ALL_USERS"] {
        let word = secret(any, name).await?;
        if ["true", "1", "yes"].contains(&strip(&word).to_lowercase().as_str()) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether a stranger gets an answer: a code to connect, or a no.
async fn answers_strangers(bot: &Live<'_>) -> Step<bool> {
    let extra: Value = bot.field("config.extra").await?;
    let answer = extra
        .get("unauthorized_dm_behavior")
        .and_then(Value::as_str);
    let answer = answer.map(|answer| strip(answer).to_lowercase());
    Ok(matches!(answer.as_deref(), Some("pair" | "decline")))
}

/// The addresses in the lists of the settings, for this app and for all apps. The first value says whether this app has
/// a list.
async fn listed(bot: &Live<'_>) -> Step<(bool, Vec<String>)> {
    let own_list = secret(bot, "EMAIL_ALLOWED_USERS").await?;
    let own_list = strip(&own_list).to_owned();
    let has_list = !own_list.is_empty();
    let mut all = Vec::new();
    for list in [own_list, secret(bot, "GATEWAY_ALLOWED_USERS").await?] {
        let list = own(bot, "decode_json_list_literal")
            .call("", [list])
            .await?;
        let words = match list {
            Value::Array(words) => words.iter().map(str_of).collect(),
            list => str_of(&list)
                .split(',')
                .map(str::to_owned)
                .collect::<Vec<_>>(),
        };
        let words = words.iter().map(|word| strip(word).to_ascii_lowercase());
        all.extend(words.filter(|word| !word.is_empty()));
    }
    Ok((has_list, all))
}

/// Whether this sender may write to the bot.
async fn may_write(bot: &Live<'_>, address: &str, mail: &Map<String, Value>) -> Step<bool> {
    let own_address: String = bot.field("_address").await?;
    if address == own_address.to_ascii_lowercase() {
        return Ok(false);
    }
    if sender::is_program(address, &Map::new()) == Some(true) {
        tracing::debug!("[Email] Dropping automated sender at dispatch: {address}");
        return Ok(false);
    }
    let (has_list, listed) = listed(bot).await?;
    let is_listed = listed.iter().any(|other| other == address);
    let name = address.split('@').next().unwrap_or_default();
    let may = if is_listed {
        true
    } else if listed.iter().any(|other| other == name) {
        // Anyone can have this name at another domain.
        tracing::debug!(
            "[Email] Dropping sender whose local part alone matches an allowlist entry: {address}"
        );
        return Ok(false);
    } else {
        // The gateway also knows the people who connected with a code.
        let asked: Value = bot
            .call("_is_sender_authorized", (address, "dm", address))
            .await?;
        if asked.is_null() {
            !has_list && bot.call::<Truth>("_allow_all_senders", ()).await?.0
        } else {
            is_true(&asked)
        }
    };
    if !may && !bot.call::<Truth>("_answers_unknown_senders", ()).await?.0 {
        tracing::debug!(
            "[Email] Dropping unauthorized sender at dispatch (unknown senders are ignored): {address}"
        );
        return Ok(false);
    }
    // Also a bot for everybody needs the proof. Its answer goes to the address in `From`.
    let needs_proof: Truth = bot.field("_require_authenticated_sender").await?;
    if !needs_proof.0 || mail.get("sender_authenticated").is_some_and(is_true) {
        return Ok(true);
    }
    let reason = mail.get("auth_reason").map_or("no verdict".into(), str_of);
    let hint = hint_for(&reason);
    if is_listed || may && hint.is_some() {
        let hint = hint.unwrap_or_default();
        let sum = hidden(bot, address).await?;
        tracing::warn!("[Email] Dropping sender {sum} with unauthenticated From ({reason}).{hint}");
        tracing::debug!("[Email] Unauthenticated From address: {address}");
    } else {
        let who = if may { "authorized" } else { "unknown" };
        tracing::debug!(
            "[Email] Dropping {who} sender with unauthenticated From: {address} ({reason})"
        );
    }
    Ok(false)
}

/// Makes a message for the agent from a mail.
async fn hand_over(bot: &Live<'_>, mail: &Map<String, Value>) -> Step<()> {
    let part = |name: &str| {
        let value = mail.get(name);
        value.ok_or_else(|| HermesError::new("builtins:KeyError", name))
    };
    let address = str_of(part("sender_addr")?);
    if !bot
        .call::<Truth>("_sender_accepted", (&address, mail))
        .await?
        .0
    {
        return Ok(());
    }
    let (subject, body, id) = (part("subject")?, str_of(part("body")?), part("message_id")?);
    let body = strip(&body);
    let title = text_of(Some(subject));
    let text = if title.is_empty() || title.starts_with("Re:") {
        body.to_owned()
    } else {
        format!("[Subject: {title}]\n\n{body}")
    };
    let text = if text.is_empty() {
        "(empty email)"
    } else {
        &text
    };
    let files = part("attachments")?.as_array().cloned().unwrap_or_default();
    let all = |name: &str| {
        files
            .iter()
            .map(|file| file[name].clone())
            .collect::<Vec<_>>()
    };
    let has = |kind: &str| files.iter().any(|file| file["type"] == kind);
    // The agent gets the text of a document only for this kind of message. An image shows in both.
    let kind = if has("document") {
        "gateway.platforms.event:MessageType.DOCUMENT"
    } else if has("image") {
        "gateway.platforms.event:MessageType.PHOTO"
    } else {
        "gateway.platforms.event:MessageType.TEXT"
    };
    let thread = json!({"subject": subject, "message_id": id});
    bot.put("_thread_context", &address, thread).await?;
    let name = part("sender_name")?;
    let name = if is_true(name) {
        name.clone()
    } else {
        json!(address)
    };
    let source = json!({
        "chat_id": address, "chat_name": name, "chat_type": "dm", "user_id": address, "user_name": name,
        "message_id": id,
    });
    let source = bot.part_of_named("build_source", (), source).await?;
    let event = json!({
        (NEW.as_str()): "plugins.platforms.email.adapter:MessageEvent", "args": [], "named": {
            "text": text,
            "message_id": id,
            "message_type": Object::name(kind),
            "source": source,
            "media_urls": all("path"),
            "media_types": all("media_type"),
            "reply_to_message_id": Some(part("in_reply_to")?).filter(|id| is_true(id)),
        },
    });
    let (sum, length, count) = (
        hidden(bot, &address).await?,
        body.chars().count(),
        files.len(),
    );
    tracing::info!("[Email] New message from {sum} ({length} chars, {count} attachments)");
    tracing::debug!("[Email] Message from {address}, subject: {title}");
    bot.call::<Value>("handle_message", [event]).await?;
    Ok(())
}
