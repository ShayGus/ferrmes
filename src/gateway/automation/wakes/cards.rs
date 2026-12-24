//! What a message of the gateway shows to a person: a short line, and if it is only a warning.

use serde_json::Value;

use super::super::tools::{has_only, refusal};
use crate::gateway::{
    access::{ask::Done, dictionary::Dictionary},
    python::{str_of, strip},
    rules::{
        Rule,
        live::Live,
        macros::{flow, plain},
        values::members,
    },
};

/// The longest line that a card can have.
const LONGEST: usize = 2000;

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_automation:automation_notification_metadata",
        |call, metadata: Dictionary| async { category(&metadata) }
    ),
    flow!(
        "gateway.session_automation:automation_display_metadata",
        |call, metadata: Dictionary| async {
            card(&Live::argument(call, "metadata"), &metadata).await
        }
    )
    .keeps(&["metadata"]),
    flow!(
        "gateway.session_automation:_tick_metadata",
        |call, metadata: Dictionary| async { tick(&metadata) }
    ),
    plain!(
        "gateway.session_automation:admission_display",
        &[],
        |call, payload: Value| shown_card(&payload)
    ),
];

/// A warning has its own word, because a chat can switch warnings off. The normal case has no word, as in old rows.
pub(in crate::gateway::automation) fn category(data: &Dictionary) -> Done<Dictionary> {
    const KEY: &str = "notification_category";
    let mut row = Dictionary::default();
    match data.named(KEY).map(Value::as_str) {
        None | Some(Some("result")) => {}
        Some(Some("diagnostic")) => row.put(KEY, "diagnostic"),
        Some(_) => return Err(refusal("invalid_params")),
    }
    Ok(row)
}

/// The kind and the line of a card. Only the parts of the gateway that make cards can name a kind.
pub(super) async fn card(near: &Live<'_>, data: &Dictionary) -> Done<Dictionary> {
    let mut row = Dictionary::default();
    if !data.has("display_kind") && !data.has("display_text") {
        return Ok(row);
    }
    let (kind, text) = (data.value("display_kind"), data.value("display_text"));
    let kinds = "gateway.response_filters:PRODUCER_CARD_KINDS";
    let kinds: Value = near.other(kinds).field("").await?;
    let is_known = members(&kinds).is_some_and(|kinds| kinds.contains(&kind));
    let is_line = text
        .as_str()
        .is_some_and(|text| !strip(text).is_empty() && text.chars().count() <= LONGEST);
    let is_plugin = kind == "plugin_card";
    if !is_known || !is_line || is_plugin != data.has("plugin_card") {
        return Err(refusal("invalid_params"));
    }
    row.put("display_kind", kind);
    row.put("display_text", text);
    if is_plugin {
        let check = "gateway.plugin_cards:card_descriptor";
        let card: Value = near.function(check, [data.value("plugin_card")]).await?;
        if card.is_null() {
            return Err(refusal("invalid_params"));
        }
        row.put("plugin_card", card);
    }
    Ok(row)
}

/// The output of a program that still runs. The next note takes it from here.
pub(super) fn tick(data: &Dictionary) -> Done<Dictionary> {
    let mut row = Dictionary::default();
    let tick = data.value("heartbeat_tick");
    if tick.is_null() {
        return Ok(row);
    }
    let parts = Dictionary::or_empty(Some(&tick));
    let is_good = has_only(&parts, &["output", "omitted"])
        && parts.value("output").is_string()
        && parts.value("omitted").as_u64().is_some();
    if !is_good {
        return Err(refusal("invalid_params"));
    }
    row.put("tick", tick);
    Ok(row)
}

/// The card for a person who looks at the chat but did not write this message. The card of a plugin is not one of them,
/// because it starts no turn.
fn shown_card(payload: &Value) -> Dictionary {
    let row = super::identity::descriptor(payload);
    let (kind, text) = (row.some("display_kind"), row.value("display_text"));
    let mut card = Dictionary::default();
    let is_line = text.as_str().is_some_and(|text| !strip(text).is_empty());
    if let Some(kind) = kind
        && kind != "plugin_card"
        && is_line
    {
        let words = Dictionary::or_empty(Some(payload));
        card.put("display_kind", kind.clone());
        card.put("display_text", text);
        card.put("text", words.some("text").map_or_default(str_of));
        if row.value("notification_category") == "diagnostic" {
            card.put("notification_category", "diagnostic");
        }
    }
    card
}

/// All three parts together, as a row in the database has them.
pub(super) async fn all(near: &Live<'_>, data: &Dictionary) -> Done<Dictionary> {
    let mut row = category(data)?;
    row.update(card(near, data).await?);
    row.update(tick(data)?);
    Ok(row)
}
