//! Who is who on Signal. A person has a number and an id, and `signal-cli` works better with the id. The bot also
//! knows its own last messages, because they come back to it.

use serde_json::{Map, Value, json};

use crate::gateway::{
    commands::step::Step,
    python::{str_of, strip},
    rules::{
        Rule,
        live::Live,
        macros::{flow, plain},
        values::is_true,
    },
};

/// A function of the chat app.
macro_rules! app {
    ($name:literal, |$bot:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        flow!(
            concat!("plugins.platforms.signal.adapter:SignalAdapter.", $name),
            |call $(, $param: $type)*| async move {
                let $bot = &Live::argument(call, "self");
                $work.await
            }
        )
    };
}

pub(in crate::gateway) const RULES: &[Rule] = &[
    plain!(
        "plugins.platforms.signal.adapter:_is_signal_service_id",
        &[],
        |call, value: Option<String>| value.is_some_and(|value| is_id(&value))
    ),
    plain!(
        "plugins.platforms.signal.adapter:_looks_like_e164_number",
        &[],
        |call, value: Option<String>| value.is_some_and(|value| is_number(&value))
    ),
    app!(
        "_remember_recipient_identifiers",
        |bot, number: Value, service_id: Value| remember(bot, &number, &service_id)
    ),
    plain!(
        "plugins.platforms.signal.adapter:SignalAdapter._extract_quote_author",
        &[],
        |call, quote_data: Value| quote_data.as_object().and_then(author_of)
    ),
    app!(
        "_quote_references_own_message",
        |bot, reply_to_id: Option<String>, reply_to_author: Option<String>| async {
            let (id, author) = (reply_to_id.as_deref(), reply_to_author.as_deref());
            is_own(bot, id, author).await
        }
    ),
    app!(
        "_remember_sent_message_timestamp",
        |bot, timestamp: Value| note(bot, &timestamp)
    ),
    app!("_track_sent_timestamp", |bot, rpc_result: Value| track(
        bot,
        rpc_result.get("timestamp")
    )),
    app!("_consume_sent_timestamp", |bot, ts: Value| is_echo(
        bot, &ts
    )),
    plain!(
        "plugins.platforms.signal.adapter:SignalAdapter._extract_contact_uuid",
        &[],
        |call, contact: Value, phone_number: String| id_of(&contact, &phone_number).cloned()
    ),
    app!("_resolve_recipient", |bot, chat_id: String| receiver(
        bot, chat_id
    )),
    app!("_with_target", |bot,
                          params: Value,
                          chat_id: String,
                          resolve: Value| async {
        let _ = params;
        let target = target(bot, &chat_id, is_true(&resolve)).await?;
        let params = bot.given("params");
        params.call::<Value>("update", [target]).await?;
        Ok(json!(params))
    }),
];

/// The other names of the sender of a quoted message.
const AUTHORS: &[&str] = &[
    "author",
    "authorNumber",
    "authorUuid",
    "authorAci",
    "authorServiceId",
    "authorServiceIdString",
];
const IDS: &str = "_recipient_uuid_by_number";
const NUMBERS: &str = "_recipient_number_by_uuid";
const SENT: &str = "_sent_message_timestamps";
const RECENT: &str = "_recent_sent_timestamps";

/// Whether the text is an id of Signal and no number.
fn is_id(text: &str) -> bool {
    if text.starts_with("PNI:") || text.starts_with("u:") {
        return true;
    }
    let text = text.replace("urn:", "").replace("uuid:", "");
    let text = text.trim_matches(['{', '}']).replace('-', "");
    text.len() == 32 && text.bytes().all(|letter| letter.is_ascii_hexdigit())
}

/// Whether the text can be a phone number such as `+15551234567`.
fn is_number(text: &str) -> bool {
    text.strip_prefix('+').is_some_and(|digits| {
        (7..=15).contains(&digits.len()) && digits.bytes().all(|digit| digit.is_ascii_digit())
    })
}

/// Keeps which number has which id.
pub(super) async fn remember(bot: &Live<'_>, number: &Value, id: &Value) -> Step<()> {
    if is_true(number) && id.as_str().is_some_and(is_id) {
        bot.put(IDS, number, id).await?;
        bot.put(NUMBERS, id, number).await?;
    }
    Ok(())
}

/// The person who wrote the quoted message.
pub(super) fn author_of(quote: &Map<String, Value>) -> Option<String> {
    let mut names = AUTHORS.iter().filter_map(|name| quote.get(*name));
    names.find(|name| is_true(name)).map(str_of)
}

/// Whether a quoted message is one of the bot.
pub(super) async fn is_own(
    bot: &Live<'_>,
    quoted: Option<&str>,
    author: Option<&str>,
) -> Step<bool> {
    if let Some(quoted) = quoted.filter(|quoted| !quoted.is_empty())
        && bot
            .call::<bool>(&format!("{SENT}.__contains__"), [quoted])
            .await?
    {
        return Ok(true);
    }
    let Some(author) = author.filter(|author| !author.is_empty()).map(strip) else {
        return Ok(false);
    };
    let own: String = bot.field("_account_normalized").await?;
    if own.is_empty() || author == own {
        return Ok(!own.is_empty());
    }
    let known = async |map: &str, key: &str| {
        let get = format!("{map}.get");
        bot.call::<Value>(&get, [key]).await
    };
    Ok(known(IDS, &own).await? == author || known(NUMBERS, author).await? == own.as_str())
}

/// Keeps the time of a message of the bot. The time is also its id, so the bot knows later that a person answers it.
async fn note(bot: &Live<'_>, time: &Value) -> Step<()> {
    if time.is_null() {
        return Ok(());
    }
    let key = str_of(time);
    let sent = bot.part(SENT).await?;
    // The newest one goes to the end, so the oldest one leaves first.
    sent.call::<Value>("pop", (&key, Value::Null)).await?;
    sent.put("", &key, Value::Null).await?;
    let most: usize = bot.field("_max_sent_message_timestamps").await?;
    shorten(&sent, most).await
}

/// Removes the oldest things until only `most` are left.
async fn shorten(things: &Live<'_>, most: usize) -> Step<()> {
    for _ in most..things.length().await? {
        things
            .call_named::<Value>("popitem", (), json!({"last": false}))
            .await?;
    }
    Ok(())
}

/// Keeps the time of a message that `signal-cli` took. The same message comes back as one of another device.
pub(super) async fn track(bot: &Live<'_>, time: Option<&Value>) -> Step<()> {
    let Some(time) = time.filter(|time| is_true(time)) else {
        return Ok(());
    };
    note(bot, time).await?;
    let now = "plugins.platforms.signal.adapter:time.monotonic";
    let now: f64 = bot.function(now, ()).await?;
    let recent = bot.part(RECENT).await?;
    recent.call::<Value>("pop", (time, Value::Null)).await?;
    recent.put("", time, now).await?;
    let oldest = now - bot.field::<f64>("_recent_sent_ttl_seconds").await?;
    let times = recent.part_of("values", ()).await?;
    let times: Vec<f64> = bot.function("builtins:list", [times]).await?;
    let old = times.iter().take_while(|time| **time < oldest).count();
    let most: usize = bot.field("_max_recent_timestamps").await?;
    shorten(&recent, most.min(times.len() - old)).await
}

/// Whether the bot itself sent a message with this time. It comes back only one time.
pub(super) async fn is_echo(bot: &Live<'_>, time: &Value) -> Step<bool> {
    if !is_true(time) {
        return Ok(false);
    }
    let pop = format!("{RECENT}.pop");
    let known: Value = bot.call(&pop, (time, Value::Null)).await?;
    Ok(!known.is_null())
}

/// The id of a contact, if the contact has this number.
fn id_of<'a>(contact: &'a Value, number: &str) -> Option<&'a Value> {
    let contact = contact.as_object()?;
    let find = |fields: &'a Map<String, Value>, names: [&str; 2]| {
        let mut values = names.into_iter().filter_map(|name| fields.get(name));
        values.find(|value| is_true(value))
    };
    let profile = contact.get("profile").and_then(Value::as_object);
    let id = find(contact, ["uuid", "serviceId"])
        .or_else(|| find(profile?, ["serviceId", "uuid"]))
        .filter(|id| id.as_str().is_some_and(is_id))?;
    let mut numbers = ["number", "recipient"].iter();
    let is_same = numbers.any(|name| contact.get(*name).is_some_and(|known| known == number));
    is_same.then_some(id)
}

/// The id of the person with this number. The bot asks `signal-cli` for it only one time.
async fn receiver(bot: &Live<'_>, chat: String) -> Step<String> {
    if !is_number(&chat) {
        return Ok(chat);
    }
    let get = format!("{IDS}.get");
    let known = async || bot.call::<Option<String>>(&get, [&chat]).await;
    let filled = |id: Option<String>| id.filter(|id| !id.is_empty());
    if let Some(id) = filled(known().await?) {
        return Ok(id);
    }
    let ask = async {
        if let Some(id) = filled(known().await?) {
            return Ok(id);
        }
        let all = json!({"account": bot.field::<Value>("account").await?, "allRecipients": true});
        let contacts: Value = bot.call("_rpc", ("listContacts", all)).await?;
        for contact in contacts.as_array().into_iter().flatten() {
            let number = contact.get("number").filter(|number| is_true(number));
            if let (Some(number), Some(id)) = (number, id_of(contact, &chat)) {
                remember(bot, number, id).await?;
            }
        }
        known().await.map(|id| id.unwrap_or_else(|| chat.clone()))
    };
    bot.hold("_recipient_cache_lock", ask).await
}

/// The fields of a message that say where it goes.
pub(super) async fn target(bot: &Live<'_>, chat: &str, resolve: bool) -> Step<Map<String, Value>> {
    let (name, to) = match chat.strip_prefix("group:") {
        Some(group) => ("groupId", json!(group)),
        None if resolve => {
            let to: Value = bot.call("_resolve_recipient", [chat]).await?;
            ("recipient", json!([to]))
        }
        None => ("recipient", json!([chat])),
    };
    Ok(Map::from_iter([(name.to_owned(), to)]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_is_no_number() {
        assert!(is_id("PNI:1"));
        assert!(is_id("7b1e4a52-4f0c-4c3c-9f0e-0123456789ab"));
        assert!(!is_id("+15551234567"));
        assert!(is_number("+15551234567"));
        assert!(!is_number("15551234567"));
        assert!(!is_number("+1555"));
    }

    #[test]
    fn a_contact_has_its_id_in_one_of_four_places() {
        let id = "7b1e4a52-4f0c-4c3c-9f0e-0123456789ab";
        let contact = json!({"number": "+15551234567", "uuid": null, "profile": {"uuid": id}});
        assert_eq!(id_of(&contact, "+15551234567"), Some(&json!(id)));
        assert_eq!(id_of(&contact, "+15550000000"), None);
    }
}
