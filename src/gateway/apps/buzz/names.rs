//! Who is who: the ids of people, their names, and whether a text calls the bot.

use serde_json::{Value, json};

use super::{answers::json_or, app, fact, keys::from_hex, own};
use crate::gateway::{
    access::nostr::{to_hex, to_npub},
    commands::step::{Step, read},
    pattern::{Pattern, escape, group, place},
    python::{is_true, str_of, strip},
    rules::{
        Rule,
        live::Live,
        macros::flow,
        values::{Plain, Set, Tuple, members},
    },
};

pub(in crate::gateway) const RULES: &[Rule] = &[
    fact!(
        "_escape_unresolved_presentation_mention",
        |call, content: String, error: Option<String>| {
            quiet(&content, &error.unwrap_or_default())
        }
    ),
    fact!("hex_to_npub", |call, pubkey_hex: String| npub(&pubkey_hex)),
    fact!("_pubkey_set", |call, raw: Value| Set {
        items: ids(&raw)?,
        is_frozen: false
    }),
    // The name of the argument is a word of Rust.
    Rule::plain(
        "plugins.platforms.buzz.adapter:_normalize_user_ref",
        &[],
        |call| {
            let id: Option<String> = call.get("ref")?;
            Some(id_of(&id.unwrap_or_default()).into())
        },
    ),
    fact!("BuzzAdapter.normalize_user_id", |call,
                                            user_id: Option<
        String,
    >| {
        id_of(&user_id.unwrap_or_default())
    }),
    fact!("BuzzAdapter.name", || "Buzz"),
    flow!(
        "plugins.platforms.buzz.adapter:_add_pubkey",
        |call, raw: Value| async {
            let ids = Live::argument(call, "bucket");
            let mut known: Vec<String> = ids.field("").await?;
            let count = known.len();
            add(&mut known, &raw);
            for id in known.drain(count..) {
                ids.call::<Value>("append", [id]).await?;
            }
            Ok(())
        }
    ),
    flow!(
        "plugins.platforms.buzz.adapter:_ttl_get",
        |call, key: Value, ttl: f64| async {
            young(&Live::argument(call, "cache"), &key, ttl).await
        }
    ),
    app!("_channel_member_pubkeys", |bot, chat_id: Value| async {
        people_in(bot, &str_of(&chat_id)).await
    }),
    app!("_profile_display_name", |bot, pubkey: String| async {
        name_of(bot, &pubkey).await
    }),
    app!(
        "_mention_pubkeys_for",
        |bot, chat_id: Value, content: String| async {
            called(bot, &str_of(&chat_id), content).await
        }
    ),
    app!("_resolve_user_name", |bot, pubkey: String| async {
        short_name(bot, &pubkey).await
    }),
    app!("_is_mentioned", |bot, content: String| async {
        Ok(Me::of(bot).await?.is_in(&content))
    }),
    app!("_is_addressed", |bot, event: Plain| async {
        Ok(Me::of(bot).await?.is_called(&event.0))
    }),
    app!("_strip_mention", |bot, content: String| async {
        Ok(Me::of(bot).await?.without(&content))
    }),
    app!("_p_tagged_to_self", |bot, event: Plain| async {
        Ok(Me::of(bot).await?.has_tag(&event.0))
    }),
];

/// How long an answer about the members of a channel and about a name counts, in seconds.
const MEMBERS_COUNT: f64 = 60.0;
const NAME_COUNTS: f64 = 300.0;

/// The id in 64 hex digits, from both forms.
pub(super) fn id_of(id: &str) -> Option<String> {
    let id = strip(id).to_lowercase();
    if id.starts_with("npub1") {
        return to_hex(&id);
    }
    is_id(&id).then_some(id)
}

/// Whether the text is 64 hex digits in small letters.
pub(super) fn is_id(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|digit| matches!(digit, b'0'..=b'9' | b'a'..=b'f'))
}

/// The form of an id for people.
pub(super) fn npub(id: &str) -> Option<String> {
    to_npub(&from_hex(id)?.try_into().ok()?)
}

/// The ids in a list, or in a text with commas. `None` is no list.
pub(super) fn ids(raw: &Value) -> Option<Vec<String>> {
    if let Value::String(text) = raw {
        return Some(text.split(',').filter_map(id_of).collect());
    }
    let entries = members(raw)?.iter().filter_map(Value::as_str);
    Some(entries.filter_map(id_of).collect())
}

/// Adds an id one time.
fn add(ids: &mut Vec<String>, raw: &Value) {
    if is_true(raw) {
        let id = str_of(raw).to_lowercase();
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
}

async fn time(any: &Live<'_>) -> Step<f64> {
    own(any, "time.monotonic").call("", ()).await
}

/// The value in a store when it is not too old. An entry is the time and the value.
async fn young(store: &Live<'_>, key: &Value, longest: f64) -> Step<Value> {
    let entry: Option<Tuple<(f64, Value)>> = store.call("get", [key]).await?;
    match entry {
        Some(Tuple {
            items: (start, value),
        }) if time(store).await? - start < longest => Ok(value),
        _ => Ok(Value::Null),
    }
}

/// Who can be called in a channel: its members, or else the people in its last messages.
async fn people_in(bot: &Live<'_>, chat: &str) -> Step<Vec<String>> {
    let store = bot.part("_member_cache").await?;
    let known: Option<Vec<String>> =
        serde_json::from_value(young(&store, &json!(chat), MEMBERS_COUNT).await?).ok();
    if let Some(known) = known {
        return Ok(known);
    }
    let ask =
        |order: Value| async move { bot.call::<Plain>("_cli_json", (order, json!([]))).await };
    let rows = ask(json!(["channels", "members", "--channel", chat])).await?;
    let mut ids = Vec::new();
    for row in rows.0.as_array().into_iter().flatten() {
        let id = if row.is_object() {
            row.get("pubkey")
        } else {
            Some(row)
        };
        add(&mut ids, id.unwrap_or(&Value::Null));
    }
    if ids.is_empty() {
        let messages = ask(json!([
            "messages",
            "get",
            "--channel",
            chat,
            "--limit",
            "50"
        ]))
        .await?;
        for message in messages.0.as_array().into_iter().flatten() {
            add(&mut ids, message.get("pubkey").unwrap_or(&Value::Null));
            for tag in message
                .get("tags")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                if let Some([kind, id, ..]) = tag.as_array().map(Vec::as_slice)
                    && kind == "p"
                {
                    add(&mut ids, &json!(str_of(id)));
                }
            }
        }
    }
    if !ids.is_empty() {
        let entry = Tuple {
            items: (time(bot).await?, &ids),
        };
        store.put("", chat, entry).await?;
    }
    Ok(ids)
}

/// The name of a person as other people see it, or an empty text.
async fn name_of(bot: &Live<'_>, id: &str) -> Step<String> {
    let store = bot.part("_profile_name_cache").await?;
    if let Value::String(name) = young(&store, &json!(id), NAME_COUNTS).await? {
        return Ok(name);
    }
    let order = json!(["users", "get", "--pubkey", id]);
    let people: Plain = bot.call("_cli_json", (order, json!([]))).await?;
    let first = |of: &Value| {
        let names = ["display_name", "name"]
            .map(|name| of.get(name).filter(|name| is_true(name)).map(str_of));
        strip(&names.into_iter().flatten().next().unwrap_or_default()).to_owned()
    };
    let mut name = String::new();
    if let Some(person) = people.0.get(0).filter(|person| person.is_object()) {
        name = first(person);
        if let Some(content) = person
            .get("content")
            .filter(|content| name.is_empty() && is_true(content))
        {
            name = first(&json_or(bot, &str_of(content), json!({})).await?);
        }
    }
    store
        .put(
            "",
            id,
            Tuple {
                items: (time(bot).await?, &name),
            },
        )
        .await?;
    Ok(name)
}

/// The people that a text calls with `@name`. A longer name goes first and takes its place in the text. A name that two
/// people have calls nobody.
async fn called(bot: &Live<'_>, chat: &str, mut text: String) -> Step<Vec<String>> {
    if !text.contains('@') {
        return Ok(Vec::new());
    }
    let me: Option<Value> = bot.known_field("_self_pubkey").await?;
    let all: Vec<String> = bot.call("_channel_member_pubkeys", [chat]).await?;
    let mut people: Vec<(String, String, Vec<String>)> = Vec::new();
    for id in all {
        if me.as_ref().is_some_and(|me| *me == id.as_str()) {
            continue;
        }
        let name: String = bot.call("_profile_display_name", [&id]).await?;
        if name.is_empty() {
            continue;
        }
        let key = name.to_lowercase();
        match people.iter_mut().find(|(other, ..)| *other == key) {
            Some((_, _, ids)) if ids.contains(&id) => {}
            Some((_, _, ids)) => ids.push(id),
            None => people.push((key, name, vec![id])),
        }
    }
    people.sort_by_key(|(key, ..)| std::cmp::Reverse(key.chars().count()));
    let mut found: Vec<String> = Vec::new();
    for (_, name, ids) in people {
        let pattern = Pattern::built(format!(r"(?<![\w@])@{}(?!\w)", escape(&name)), "i");
        if !pattern.is_in(&text) {
            continue;
        }
        if let [id] = ids.as_slice()
            && !found.contains(id)
        {
            found.push(id.clone());
        }
        text = pattern.replace(&text, |_| "\0".to_owned());
    }
    Ok(found)
}

/// The name of a person for the gateway, or the start of the id. The bot asks one time for each person.
async fn short_name(bot: &Live<'_>, id: &str) -> Step<String> {
    let store = bot.part("_user_names").await?;
    if let Some(name) = store.call::<Option<String>>("get", [id]).await? {
        return Ok(name);
    }
    let order = json!(["users", "get", "--pubkey", id]);
    let Tuple {
        items: (code, text, _),
    }: Tuple<(i64, String, Value)> = bot.call("_run_cli", [order]).await?;
    let mut name = String::new();
    if code == 0 {
        let people = json_or(bot, &text, json!([])).await?;
        let person = super::answers::objects(&people).next();
        let person = person.and_then(|person| person.get("display_name"));
        let known = person.filter(|name| is_true(name)).map_or_default(str_of);
        strip(&known).clone_into(&mut name);
    }
    if name.is_empty() {
        name = npub(id)
            .unwrap_or_else(|| id.to_owned())
            .chars()
            .take(16)
            .collect();
    }
    store.put("", id, &name).await?;
    Ok(name)
}

/// `@name` in a text that only looks like a call. The program `buzz` refuses a message that calls somebody who is not in
/// the channel, so a sign that nobody sees comes behind the `@`.
pub(super) fn quiet(text: &str, problem: &str) -> Option<String> {
    static REFUSED: Pattern = Pattern::new(
        r"mention '@([^']+)' does not match a current channel member",
        "",
    );
    let found = REFUSED.all(problem).next()?;
    let name = escape(group(&found, 1)?);
    let call = Pattern::built(format!(r"(?<!\S)@{name}(?=$|[^A-Za-z0-9._-])"), "i");
    let new = call.replace(text, |found| {
        format!("@\u{200b}{}", &text[place(found)][1..])
    });
    call.is_in(text).then_some(new)
}

/// The three names of the bot. An empty one is not known.
pub(super) struct Me {
    pub(super) id: String,
    npub: String,
    name: String,
}

/// After a name comes the end, a space or one of these signs.
const NAME_ENDS: &str = r"(?=$|[\s,;.!?:)\]}])";

impl Me {
    pub(super) async fn of(bot: &Live<'_>) -> Step<Self> {
        let names = ["_self_pubkey", "_self_npub", "_display_name"];
        let Tuple {
            items: (id, npub, name),
        } = read(bot, &names).await?;
        Ok(Self { id, npub, name })
    }

    /// Whether the text calls the bot.
    pub(super) fn is_in(&self, text: &str) -> bool {
        let text = text.to_lowercase();
        let mut patterns = Vec::with_capacity(3);
        if is_id(&self.id) {
            patterns.push(format!("(?<![0-9a-f]){}(?![0-9a-f])", self.id));
        }
        if !self.npub.is_empty() {
            patterns.push(format!(
                "(?<![a-z0-9]){}(?![a-z0-9])",
                escape(&self.npub.to_lowercase())
            ));
        }
        if !self.name.is_empty() {
            patterns.push(format!(
                r"(?<![\w@])@{}{NAME_ENDS}",
                escape(&self.name.to_lowercase())
            ));
        }
        patterns
            .into_iter()
            .any(|pattern| Pattern::built(pattern, "").is_in(&text))
    }

    /// Whether an event has the mark that it is for the bot.
    pub(super) fn has_tag(&self, event: &Value) -> bool {
        !self.id.is_empty() && super::events::is_for(event, &self.id)
    }

    /// Whether an event calls the bot with words or with a mark.
    pub(super) fn is_called(&self, event: &Value) -> bool {
        let text = event.get("content").and_then(Value::as_str);
        text.is_some_and(|text| self.is_in(text) || self.has_tag(event))
    }

    /// The text without the name of the bot at its start. So a command after the name still is a command.
    pub(super) fn without(&self, text: &str) -> String {
        let text = strip(text);
        let mut names = Vec::with_capacity(3);
        if !self.name.is_empty() {
            names.push(format!("@{}{NAME_ENDS}", escape(&self.name)));
        }
        if !self.npub.is_empty() {
            names.push(format!("@?{}(?![a-z0-9])", escape(&self.npub)));
        }
        if !self.id.is_empty() {
            names.push(format!("@?{}(?![0-9a-f])", escape(&self.id)));
        }
        if names.is_empty() {
            return text.to_owned();
        }
        let start = Pattern::built(format!(r"(?:{})[\s:,]*", names.join("|")), "i");
        let end = start.fits_at(text, 0).map_or(0, |found| place(&found).end);
        strip(&text[end..]).to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn me() -> Me {
        Me {
            id: "a".repeat(64),
            npub: "npub1x".to_owned(),
            name: "Chip".to_owned(),
        }
    }

    #[test]
    fn a_text_calls_the_bot_with_each_name() {
        let me = me();
        for text in ["hi @chip!", "(@Chip)", &me.id, "nostr:NPUB1X ok"] {
            assert!(me.is_in(text), "{text}");
        }
        for text in [
            "chip",
            "@chipper",
            "a@chip",
            "@@chip",
            &format!("{}b", me.id),
        ] {
            assert!(!me.is_in(text), "{text}");
        }
    }

    #[test]
    fn only_the_name_at_the_start_goes() {
        let me = me();
        assert_eq!(me.without(" @chip: /whoami @Chip "), "/whoami @Chip");
        assert_eq!(me.without("npub1x, hi"), "hi");
        assert_eq!(me.without("@chipper hi"), "@chipper hi");
    }

    #[test]
    fn a_refused_call_becomes_words() {
        let problem = "mention '@Session:1' does not match a current channel member";
        assert_eq!(quiet("see @session:1.", problem), None);
        assert_eq!(
            quiet("see @session:1, ok", problem).as_deref(),
            Some("see @\u{200b}session:1, ok")
        );
        assert_eq!(quiet("see", "other"), None);
    }
}
