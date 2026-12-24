//! Who a message in a group speaks to (`telegram_addressing.py` of Hermes).
//!
//! Only the names at the start of a message address somebody. A name of another bot later in the text only speaks about
//! that bot. `/command@our_bot` is the form that the menu of commands in a group makes.

use std::collections::BTreeSet;

use serde_json::Value;

use super::{
    message::{Message, Source, fields, handle, handle_in},
    words::{Entity, byte, units},
};
use crate::gateway::{
    pattern::{Captures, Pattern, escape, group, place},
    python::{is_space, strip},
    rules::{
        Rule,
        macros::{flow, plain},
        values::Set,
    },
};

static FIRST: Pattern = Pattern::new(r"(?:/[A-Za-z0-9_]+)?@([A-Za-z0-9_]{2,31})\b", "");
static ANYWHERE: Pattern = Pattern::new(r"(?<![A-Za-z0-9_`/])@([A-Za-z0-9_]{2,31})\b", "i");
static OTHER_BOT: Pattern = Pattern::new("[a-z0-9_]{2,29}bot", "i");
static AFTER_COMMAND: Pattern = Pattern::new(r"^[,:-]*\s*", "");

/// These functions also do the work of the helpers that only they call:
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._entity_span` of Hermes
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._entity_type` of Hermes
pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.telegram.telegram_addressing:foreign_command_target",
        fields!(".message.", words),
        |call, bot_username: String| async {
            Ok(other_target(
                &Message::new(call, ".message.").sources()?,
                &bot_username,
            ))
        }
    ),
    plain!(
        "plugins.platforms.telegram.telegram_addressing:clean_bot_trigger_text",
        &[],
        |call, text: Option<String>, bot_username: String| {
            text.map(|text| without_name(&text, &bot_username))
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._extract_bot_mention_usernames",
        fields!(".message.", words),
        |call, self_username: String| async {
            let sources = Message::new(call, ".message.").sources()?;
            let items = bots(&sources, &handle(&self_username))
                .into_iter()
                .collect();
            Ok(Set::<String> {
                items,
                is_frozen: false,
            })
        }
    ),
    plain!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._telegram_entity_text",
        &[],
        |call, source_text: String, offset: i64, length: i64| {
            Entity::at(offset, length)
                .part(&source_text)
                .unwrap_or_default()
                .to_owned()
        }
    ),
];

/// Whether a name is one of a bot. The own name of the bot does not have to end with `bot`.
fn is_bot(name: &str, own: &str) -> bool {
    !name.is_empty() && (name == own || OTHER_BOT.fits(name).is_some())
}

/// The name in a part of a text. A command without a name speaks to nobody.
fn name_in(kind: &str, part: &str) -> Option<String> {
    let part = strip(part);
    if kind == "mention" {
        return Some(handle(part));
    }
    let (_, name) = part.split_once('@')?;
    Some(strip(name).to_lowercase())
}

/// The names at the start of a text, with only signs between them. With entities, a name counts only where Telegram
/// found one, so a name in a code speaks to nobody.
fn first_names(text: &str, entities: &[Entity]) -> Vec<String> {
    let most = units(text);
    let name_at = |at: usize| {
        if entities.is_empty() {
            let found = FIRST.fits_at(text, at)?;
            return Some((place(&found).end, group(&found, 1)?.to_lowercase()));
        }
        let is_name = |entity: &&Entity| {
            ["mention", "bot_command"].contains(&&*entity.kind)
                && entity.start >= 0
                && entity.length > 0
                && entity.end() <= most
                && letter_at(text, entity.start) == Some(at)
        };
        let entity = entities.iter().find(is_name)?;
        let end = letter_at(text, entity.end())?;
        Some((end, name_in(&entity.kind, text.get(at..end)?)?))
    };
    let mut names = Vec::new();
    let mut at = text.len() - text.trim_start_matches(is_space).len();
    while at < text.len() {
        let Some((end, name)) = name_at(at).filter(|(end, _)| *end > at) else {
            break;
        };
        names.push(name);
        let rest = text[end..].trim_start_matches([' ', '\t', '\n', '\r', ',', ':', ';']);
        at = text.len() - rest.len();
    }
    names
}

/// The byte of the letter at a place of Telegram. A place inside a letter counts as its start.
fn letter_at(text: &str, place: i64) -> Option<usize> {
    byte(text, place).or_else(|| byte(text, place - 1))
}

/// The bots that the start of the message speaks to.
pub(super) fn addressed(sources: &[Source], own: &str) -> BTreeSet<String> {
    let names = sources
        .iter()
        .flat_map(|(text, entities)| first_names(text, entities));
    names.filter(|name| is_bot(name, own)).collect()
}

/// A command at the start, or after our own name: the command and the name of the bot after it.
fn command<'t>(text: &'t str, own: &str, has_entities: bool) -> Option<Captures<'t>> {
    let end = if has_entities {
        r"(?![/\\])"
    } else {
        r"(?=$|[\s,:;-])"
    };
    let source = format!(
        r"\s*(?:@{}\b[,:-]*\s*)*(/[A-Za-z0-9_-]++)(?:@([A-Za-z0-9_]{{1,32}}))?{end}",
        escape(own)
    );
    Pattern::built(source, "i").fits_at(text, 0)
}

/// The other bot that the command at the start of the message is for.
pub(super) fn other_target(sources: &[Source], own: &str) -> Option<String> {
    sources.iter().find_map(|(text, entities)| {
        let found = command(text, own, !entities.is_empty())?;
        let name = group(&found, 2)
            .map(str::to_lowercase)
            .filter(|name| *name != own.to_lowercase())?;
        let first = found.get(1)?;
        let (start, length) = (
            units(&text[..first.start()]),
            units(&text[first.start()..place(&found).end]),
        );
        // Telegram ends a command before a `-`.
        let is_whole = |entity: &Entity| {
            entity.length == length
                || usize::try_from(entity.length)
                    .is_ok_and(|end| first.as_str().as_bytes().get(end) == Some(&b'-'))
        };
        let is_command = |entity: &Entity| {
            entity.kind == "bot_command" && entity.start == start && is_whole(entity)
        };
        (entities.is_empty() || entities.iter().any(is_command)).then_some(name)
    })
}

/// The text without our own name. A command keeps one space before its arguments.
pub(super) fn without_name(text: &str, own: &str) -> String {
    if text.is_empty() || own.is_empty() {
        return text.to_owned();
    }
    let name = escape(own);
    let at_start = Pattern::built(format!(r"^(\s*)(?:@{name}\b[,:-]*\s*)+"), "i");
    let found = command(text, own, false);
    let is_ours = |found: &Captures<'_>| {
        group(found, 2).is_none_or(|name| name.to_lowercase() == own.to_lowercase())
    };
    if let Some(found) = found.filter(is_ours) {
        let mut rest = text[place(&found).end..].to_owned();
        if group(&found, 2).is_some() {
            rest = format!(" {}", AFTER_COMMAND.remove(&rest));
        }
        rest = at_start.replace(&rest, |found| {
            group(found, 1).unwrap_or_default().to_owned()
        });
        let at_end = format!(r"(?:@{name}\b[,:-]*\s*+)+(?=$|[-–—]++\w)");
        rest = Pattern::built(at_end, "i").remove(&rest);
        let whole = group(&found, 1).unwrap_or_default().to_owned() + &rest;
        return strip(&whole).to_owned();
    }
    let anywhere = Pattern::built(format!(r"@{name}\b[,:\-]*\s*"), "i");
    let old_form = Pattern::built(format!(r"\s*(/[A-Za-z0-9_]+)@{name}\b[,:\-]*\s*"), "i");
    if let Some(found) = old_form.fits_at(text, 0) {
        let rest = anywhere.remove(&text[place(&found).end..]);
        let command = group(&found, 1).unwrap_or_default();
        return strip(&format!("{command} {}", strip(&rest))).to_owned();
    }
    let clean = strip(&anywhere.remove(text)).to_owned();
    if clean.is_empty() {
        text.to_owned()
    } else {
        clean
    }
}

/// The names of all bots in the message. What Telegram found counts. Only a text without any entity is searched.
pub(super) fn bots(sources: &[Source], own: &str) -> BTreeSet<String> {
    let mut all = BTreeSet::new();
    for (text, entities) in sources {
        for entity in entities
            .iter()
            .filter(|entity| ["mention", "bot_command"].contains(&&*entity.kind))
        {
            all.extend(
                entity
                    .part(text)
                    .and_then(|part| name_in(&entity.kind, part)),
            );
        }
        if entities.is_empty() {
            let found = ANYWHERE.all(text);
            all.extend(found.filter_map(|found| Some(group(&found, 1)?.to_lowercase())));
        }
    }
    all.retain(|name| is_bot(name, own));
    all
}

/// Whether the message names this bot. `id` is its number.
pub(super) fn names_us(sources: &[Source], own: &str, id: &Value) -> bool {
    let is_us = |(text, entity): (&str, &Entity)| match entity.kind.as_str() {
        "mention" => entity.part(text).is_some_and(|part| {
            strip(part).to_lowercase().strip_prefix('@') == Some(own) && !own.is_empty()
        }),
        "text_mention" => !entity.person.is_null() && entity.person == *id,
        _ => false,
    };
    let mut entities = sources
        .iter()
        .flat_map(|(text, all)| all.iter().map(move |entity| (text.as_str(), entity)));
    entities.any(is_us) || (!own.is_empty() && bots(sources, own).contains(own))
}

/// Whether an entity names a person or a bot, and not us.
pub(super) fn names_other(text: &str, entity: &Entity, own: &str, id: &Value) -> bool {
    if entity.kind == "text_mention" {
        return !entity.person.is_null() && entity.person != *id;
    }
    let name = entity.part(text).map_or_default(handle_in);
    entity.kind == "mention" && !name.is_empty() && name != own
}
