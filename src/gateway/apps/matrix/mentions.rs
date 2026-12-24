//! People that a message names. A Matrix program shows such a name as a link, and it calls the person only when the
//! message lists the person too.

use serde_json::{Value, json};

use crate::gateway::{
    commands::{function, step::Step},
    pattern::{Pattern, escape, group},
    python::{is_true, str_of, strip},
    rules::{Rule, live::Live, values::is_word},
};

pub(super) const RULES: &[Rule] = &[
    Rule::plain(
        "plugins.platforms.matrix.adapter:MatrixAdapter._extract_outbound_mentions",
        &[],
        |call| {
            let text: Option<String> = call.get("text")?;
            Some(people(&text.unwrap_or_default()).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.matrix.adapter:MatrixAdapter._has_outbound_room_mention",
        &[],
        |call| {
            let text: Option<String> = call.get("text")?;
            Some(names_the_room(&text.unwrap_or_default()).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.matrix.adapter:MatrixAdapter._inject_outbound_mention_links",
        &[],
        |call| {
            let text: Option<String> = call.get("text")?;
            Some(text.map(|text| with_links(&text)).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.matrix.adapter:MatrixAdapter._protect_outbound_mention_regions",
        &[],
        |call| {
            let text: Option<String> = call.get("text")?;
            let (text, kept) = protected(&text.unwrap_or_default());
            Some(json!({"$tuple": [text, kept]}).into())
        },
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._is_bot_mentioned",
        |call| {
            let (body, html): (Option<String>, Option<String>) =
                (call.get("body")?, call.get("formatted_body")?);
            let listed: Value = call.get("mention_user_ids")?;
            let own = own_id(&Live::argument(&call, "self")).await;
            own.map(|own| {
                own.is_named(
                    &body.unwrap_or_default(),
                    &html.unwrap_or_default(),
                    &listed,
                )
            })
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._content_mentions_bot",
        |call| {
            let (body, content): (String, Value) = (call.get("body")?, call.get("content")?);
            let own = own_id(&Live::argument(&call, "self")).await;
            own.map(|own| own.is_named_in(&body, &content))
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._user_localpart",
        |call| {
            let own = own_id(&Live::argument(&call, "self")).await;
            own.map(|own| own.name().to_owned())
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._strip_mention",
        |call| {
            let body: Option<String> = call.get("body")?;
            let own = own_id(&Live::argument(&call, "self")).await;
            own.map(|own| own.without_name(&body.unwrap_or_default()))
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._is_self_sender",
        |call| {
            let sender: String = call.get("sender")?;
            let own = own_id(&Live::argument(&call, "self")).await;
            own.map(|own| own.is(&sender))
        }
    ),
    Rule::plain(
        "plugins.platforms.matrix.adapter:MatrixAdapter._is_system_or_bridge_sender",
        &[],
        |call| {
            let sender: Option<String> = call.get("sender")?;
            Some(is_a_bridge(&sender.unwrap_or_default()).into())
        },
    ),
];

/// The id of a person in a text, such as `@anna:example.org`.
static PERSON: Pattern = Pattern::new(
    r"(?<![\w/])(@[0-9A-Za-z._=/-]+:[0-9A-Za-z.-]+(?::\d+)?)",
    "",
);

/// The text with a mark in place of code and links, where a name is only a text.
fn protected(text: &str) -> (String, Vec<String>) {
    static CODE: Pattern = Pattern::new(r"```[\s\S]*?```", "");
    static WORDS: Pattern = Pattern::new(r"`[^`\n]+`", "");
    static LINK: Pattern = Pattern::new(r"\[[^\]]+\]\([^)]+\)", "");
    let mut kept = Vec::new();
    let mut text = text.to_owned();
    for pattern in [&CODE, &WORDS, &LINK] {
        text = pattern.replace(&text, |found| {
            kept.push(found[0].to_owned());
            format!("\0MENTION_PROTECTED{}\0", kept.len() - 1)
        });
    }
    (text, kept)
}

/// The people in a text that the bot sends.
pub(super) fn people(text: &str) -> Vec<String> {
    let mut people: Vec<String> = Vec::new();
    for found in PERSON.all(&protected(text).0) {
        if let Some(person) = group(&found, 1)
            && !people.iter().any(|known| known == person)
        {
            people.push(person.to_owned());
        }
    }
    people
}

/// Whether a text calls all people of the room.
pub(super) fn names_the_room(text: &str) -> bool {
    static ROOM: Pattern = Pattern::new(r"(?<![\w/])@room(?![\w:.-])", "");
    ROOM.is_in(&protected(text).0)
}

/// The text with a link for each person.
pub(super) fn with_links(text: &str) -> String {
    let (text, kept) = protected(text);
    let mut text = PERSON.replace(&text, |found| {
        let person = &found[0];
        format!("[{person}](https://matrix.to/#/{person})")
    });
    for (index, part) in kept.iter().enumerate() {
        text = text.replace(&format!("\0MENTION_PROTECTED{index}\0"), part);
    }
    text
}

/// The id of the bot, such as `@hermes:example.org`. It is empty until the server says it.
pub(super) struct Own(String);

pub(super) async fn own_id(me: &Live<'_>) -> Step<Own> {
    let own: Value = me.field("_user_id").await?;
    Ok(Own(if is_true(&own) {
        str_of(&own)
    } else {
        String::new()
    }))
}

impl Own {
    fn name(&self) -> &str {
        match self.0.split_once(':') {
            Some((name, _)) => name.trim_start_matches('@'),
            None => "",
        }
    }

    /// Whether the bot itself wrote a message. Some servers write a name in small letters only. As long as the bot
    /// does not know its id, each message counts as its own, because an answer to itself has no end.
    pub(super) fn is(&self, sender: &str) -> bool {
        let own = strip(&self.0).to_lowercase();
        own.is_empty() || strip(sender).to_lowercase() == own
    }

    fn is_named(&self, body: &str, html: &str, listed: &Value) -> bool {
        let own = &self.0;
        if !own.is_empty()
            && listed
                .as_array()
                .is_some_and(|people| people.iter().any(|person| is_word(person, own)))
        {
            return true;
        }
        if body.is_empty() && html.is_empty() {
            return false;
        }
        if !own.is_empty() && body.contains(own.as_str()) {
            return true;
        }
        let name = self.name();
        if !name.is_empty() {
            let word = Pattern::built(format!(r"\b{}\b", escape(name)), "i");
            if word.is_in(body) {
                return true;
            }
        }
        !own.is_empty() && html.contains(&format!("matrix.to/#/{own}"))
    }

    /// Whether a message names the bot. The list in the message counts even when the text has no name.
    pub(super) fn is_named_in(&self, body: &str, content: &Value) -> bool {
        let html = content.get("formatted_body").and_then(Value::as_str);
        let listed = content
            .get("m.mentions")
            .and_then(|mentions| mentions.get("user_ids"));
        self.is_named(
            body,
            html.unwrap_or_default(),
            listed.unwrap_or(&Value::Null),
        )
    }

    /// The text without the id of the bot and without `@name`. The name alone stays, because "Hermes Agent" must not
    /// become "Agent".
    pub(super) fn without_name(&self, body: &str) -> String {
        static SPACES: Pattern = Pattern::new(r"[ \t]{2,}", "");
        static BEFORE_A_SIGN: Pattern = Pattern::new(r"\s+([,.;:!?])", "");
        if body.is_empty() {
            return String::new();
        }
        let mut text = if self.0.is_empty() {
            body.to_owned()
        } else {
            body.replace(&self.0, "")
        };
        let name = self.name();
        if !name.is_empty() {
            let named = Pattern::built(format!(r"(?<![\w])@{}\b", escape(name)), "i");
            text = named.remove(&text);
        }
        let text = SPACES.replace(&text, |_| " ".to_owned());
        let text = BEFORE_A_SIGN.replace(&text, |found| found[1].to_owned());
        strip(&text).to_owned()
    }
}

/// Whether a sender is a bridge to another app, such as `@_telegram_1:server`. A bridge that may write would send each
/// answer of the bot back to the bot.
pub(super) fn is_a_bridge(sender: &str) -> bool {
    let name = strip(sender).trim_start_matches('@');
    let name = name.split(':').next().unwrap_or_default();
    name.is_empty() || name.starts_with('_')
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Own, is_a_bridge, names_the_room, people, with_links};

    #[test]
    fn a_name_in_code_calls_nobody() {
        let text = "hi @anna:example.org and `@ben:example.org`, @anna:example.org";
        assert_eq!(people(text), ["@anna:example.org"]);
        assert_eq!(
            with_links("ask @a:b.org or `@c:d.org`"),
            "ask [@a:b.org](https://matrix.to/#/@a:b.org) or `@c:d.org`"
        );
        assert!(names_the_room("hello @room!"));
        assert!(!names_the_room("hello `@room` and @room.org"));
    }

    #[test]
    fn the_bot_finds_its_name() {
        let own = Own("@hermes:example.org".to_owned());
        assert!(own.is_named_in("Hey HERMES!", &json!({})));
        assert!(!own.is_named_in("Hey hermesson", &json!({})));
        let listed = json!({"m.mentions": {"user_ids": ["@hermes:example.org"]}});
        assert!(own.is_named_in("", &listed));
        assert_eq!(
            own.without_name("@hermes:example.org , what is  Hermes Agent?"),
            ", what is Hermes Agent?"
        );
        assert_eq!(own.without_name("@Hermes help !"), "help!");
        assert!(own.is(" @HERMES:example.org"));
        assert!(Own(String::new()).is("@anna:example.org"));
        assert!(is_a_bridge("@_telegram_1:example.org"));
        assert!(!is_a_bridge("@anna:example.org"));
    }
}
