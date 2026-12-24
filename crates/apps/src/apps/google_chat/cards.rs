//! Texts and cards in the form of Google Chat.

use serde_json::{Map, Value, json};

use crate::{
    apps::text::text_of,
    commands::{function, step::Step},
    pattern::Pattern,
    python::{is_true, str_of, strip},
    rules::{Answer, HermesError, Rule, live::Live, values::Tuple},
};

pub(super) const RULES: &[Rule] = &[
    Rule::plain(
        "plugins.platforms.google_chat.cards:format_message",
        &[],
        |call| Some(formatted(&call.get("content")?).into()),
    ),
    Rule::plain(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter.format_message",
        &[],
        |call| Some(formatted(&call.get("content")?).into()),
    ),
    Rule::plain(
        "plugins.platforms.google_chat.cards:_required_str",
        &[],
        |call| {
            let context: String = call.get("context")?;
            let key: String = call.get("key")?;
            Some(Answer::result(needed(
                &call.get("mapping")?,
                &key,
                &context,
            )))
        },
    ),
    function!("plugins.platforms.google_chat.cards:_copy_opt", |call| {
        let names: Vec<Tuple<(String, String)>> = call.get("keys")?;
        copy_in_python(&Live::argument(&call, "dst"), names).await
    }),
    Rule::plain(
        "plugins.platforms.google_chat.cards:_required_list",
        &[],
        |call| {
            let (key, error): (String, String) = (call.get("key")?, call.get("error")?);
            let mapping: Map<String, Value> = call.get("mapping")?;
            let list = entries(&mapping, &key, &error);
            Some(Answer::result(list.map(|list| json!(list))))
        },
    ),
    Rule::plain(
        "plugins.platforms.google_chat.cards:_button_to_chat",
        &[],
        |call| Some(Answer::result(button(&call.get("button")?))),
    ),
    Rule::plain(
        "plugins.platforms.google_chat.cards:_text_widget",
        &[],
        |call| Some(Answer::result(text(&call.get("widget")?))),
    ),
    Rule::plain(
        "plugins.platforms.google_chat.cards:_decorated_text_widget",
        &[],
        |call| Some(Answer::result(decorated(&call.get("widget")?))),
    ),
    Rule::plain(
        "plugins.platforms.google_chat.cards:_image_widget",
        &[],
        |call| Some(Answer::result(image(&call.get("widget")?))),
    ),
    Rule::plain(
        "plugins.platforms.google_chat.cards:_buttons_widget",
        &[],
        |call| Some(Answer::result(buttons(&call.get("widget")?))),
    ),
    Rule::plain(
        "plugins.platforms.google_chat.cards:_selection_item",
        &[],
        |call| Some(Answer::result(choice(&call.get("item")?))),
    ),
    Rule::plain(
        "plugins.platforms.google_chat.cards:_selection_widget",
        &[],
        |call| Some(Answer::result(choices(&call.get("widget")?))),
    ),
    Rule::plain(
        "plugins.platforms.google_chat.cards:_widget_to_chat",
        &[],
        |call| Some(Answer::result(widget(&call.get("widget")?))),
    ),
    Rule::plain(
        "plugins.platforms.google_chat.cards:_section_to_chat",
        &[],
        |call| Some(Answer::result(section(&call.get("section")?))),
    ),
    Rule::plain(
        "plugins.platforms.google_chat.cards:_header_to_chat",
        &[],
        |call| Some(Answer::result(header(&call.get("header")?))),
    ),
    Rule::plain(
        "plugins.platforms.google_chat.cards:card_spec_to_cards_v2",
        &[],
        |call| Some(Answer::result(card(&call.get("card_spec")?))),
    ),
];

type Part = Result<Value, HermesError>;

/// Signs that Google Chat shows as an empty box.
fn is_invisible(letter: char) -> bool {
    matches!(
        letter,
        '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{feff}' | '\u{fe00}'..='\u{fe0f}' | '\u{e0100}'..='\u{e01ef}'
    )
}

/// The same as [`copy`] for two dictionaries of Python.
async fn copy_in_python<'a>(to: &Live<'a>, names: Vec<Tuple<(String, String)>>) -> Step<Live<'a>> {
    let from = to.given("src");
    for Tuple { items: (old, new) } in names {
        let value: Value = from.call("get", [old]).await?;
        if is_true(&value) {
            to.put("", new, str_of(&value)).await?;
        }
    }
    to.part("").await
}

fn formatted(content: &Value) -> Value {
    if is_true(content) {
        format(&str_of(content)).into()
    } else {
        content.clone()
    }
}

/// Changes Markdown to the marks of Google Chat. Code stays as it is.
pub(super) fn format(content: &str) -> String {
    static BLOCK: Pattern = Pattern::new(r"(```(?:[^\n]*\n)?[\s\S]*?```)", "");
    static CODE: Pattern = Pattern::new(r"(`[^`]+`)", "");
    static TITLE: Pattern = Pattern::new(r"^#{1,6}\s+(.+)$", "m");
    static BOTH: Pattern = Pattern::new(r"\*\*\*(.+?)\*\*\*", "");
    static BOLD: Pattern = Pattern::new(r"\*\*(.+?)\*\*", "");
    static LINK: Pattern = Pattern::new(r"\[([^\]]+)\]\(([^)]+)\)", "");
    static SPACES: Pattern = Pattern::new("  +", "");
    let mut kept: Vec<String> = Vec::new();
    let mut keep = |text: String| {
        let key = format!("\0GC{}\0", kept.len());
        kept.push(text);
        key
    };
    let text = BLOCK.replace(content, |found| keep(found[0].to_owned()));
    let text = CODE.replace(&text, |found| keep(found[0].to_owned()));
    let text = TITLE.replace(&text, |found| keep(format!("*{}*", strip(&found[1]))));
    let text = BOTH.replace(&text, |found| keep(format!("*_{}_*", &found[1])));
    let text = BOLD.replace(&text, |found| keep(format!("*{}*", &found[1])));
    let text = LINK.replace(&text, |found| {
        keep(format!("<{}|{}>", &found[2], &found[1]))
    });
    let text: String = text
        .chars()
        .filter(|letter| !is_invisible(*letter))
        .collect();
    let mut text = SPACES.replace(&text, |_| " ".to_owned());
    for (index, value) in kept.iter().enumerate() {
        text = text.replace(&format!("\0GC{index}\0"), value);
    }
    text
}

fn wrong(text: impl Into<String>) -> HermesError {
    HermesError::new("builtins:ValueError", text.into())
}

/// A text that must be there.
fn needed(from: &Map<String, Value>, key: &str, context: &str) -> Result<String, HermesError> {
    let value = from.get(key).filter(|value| !value.is_null());
    let value = value.map_or_default(|value| strip(&str_of(value)).to_owned());
    if value.is_empty() {
        return Err(wrong(format!("{context}.{key} is required")));
    }
    Ok(value)
}

/// A list that must have an entry.
fn entries<'a>(
    from: &'a Map<String, Value>,
    key: &str,
    problem: &str,
) -> Result<&'a Vec<Value>, HermesError> {
    from.get(key)
        .and_then(Value::as_array)
        .filter(|list| !list.is_empty())
        .ok_or_else(|| wrong(problem))
}

fn object<'a>(value: &'a Value, problem: &str) -> Result<&'a Map<String, Value>, HermesError> {
    value.as_object().ok_or_else(|| wrong(problem))
}

/// Takes the texts that are there.
fn copy(to: &mut Value, from: &Map<String, Value>, names: &[(&str, &str)]) {
    for (name, new) in names {
        if let Some(value) = from.get(*name).filter(|value| is_true(value)) {
            to[*new] = str_of(value).into();
        }
    }
}

fn button(value: &Value) -> Part {
    let button = object(value, "button must be an object")?;
    let text = needed(button, "text", "button")?;
    let action = needed(button, "action", "button")?;
    let more = button.get("parameters").filter(|value| is_true(value));
    let mut more = match more {
        Some(more) => object(more, "button.parameters must be an object")?.clone(),
        None => Map::new(),
    };
    more.sort_keys();
    let more: Vec<_> = more
        .iter()
        .map(|(key, value)| json!({"key": key, "value": str_of(value)}))
        .collect();
    Ok(json!({"text": text, "onClick": {"action": {"function": action, "parameters": more}}}))
}

fn text(widget: &Map<String, Value>) -> Part {
    let text = format(&needed(widget, "text", "widget")?);
    Ok(json!({"textParagraph": {"text": text}}))
}

fn decorated(widget: &Map<String, Value>) -> Part {
    let text = format(&needed(widget, "text", "widget")?);
    let mut part = json!({"text": text, "wrapText": widget.get("wrap_text").is_none_or(is_true)});
    let names = [("top_label", "topLabel"), ("bottom_label", "bottomLabel")];
    copy(&mut part, widget, &names);
    Ok(json!({"decoratedText": part}))
}

fn image(widget: &Map<String, Value>) -> Part {
    let mut part = json!({"imageUrl": needed(widget, "image_url", "widget")?});
    copy(&mut part, widget, &[("alt_text", "altText")]);
    Ok(json!({"image": part}))
}

fn buttons(widget: &Map<String, Value>) -> Part {
    let problem = "button widgets require at least one button";
    let all = entries(widget, "buttons", problem)?.iter().map(button);
    let all: Vec<_> = all.collect::<Result<_, _>>()?;
    Ok(json!({"buttonList": {"buttons": all}}))
}

fn choice(item: &Value) -> Part {
    let item = object(item, "selection items must be objects")?;
    Ok(json!({
        "text": needed(item, "text", "selection item")?, "value": needed(item, "value", "selection item")?,
        "selected": item.get("selected").is_some_and(is_true),
    }))
}

fn choices(widget: &Map<String, Value>) -> Part {
    let name = needed(widget, "name", "widget")?;
    let problem = "selection widgets require at least one item";
    let items = entries(widget, "items", problem)?.iter().map(choice);
    let items: Vec<_> = items.collect::<Result<_, _>>()?;
    let or = |key: &str, other: &str| match text_of(widget.get(key)) {
        text if text.is_empty() => other.to_owned(),
        text => text,
    };
    Ok(json!({"selectionInput": {
        "name": name, "label": or("label", &name), "type": or("selection_type", "CHECK_BOX"), "items": items,
    }}))
}

fn widget(value: &Value) -> Part {
    let widget = object(value, "card widgets must be objects")?;
    let kind = text_of(widget.get("type"));
    match strip(&kind) {
        "text" | "text_paragraph" => text(widget),
        "decorated_text" => decorated(widget),
        "buttons" | "button_list" => buttons(widget),
        "selection" | "selection_input" => choices(widget),
        "image" => image(widget),
        "divider" => Ok(json!({"divider": {}})),
        kind => {
            let kind = if kind.is_empty() { "<missing>" } else { kind };
            Err(wrong(format!("unsupported widget type: {kind}")))
        }
    }
}

fn section(value: &Value) -> Part {
    let section = object(value, "card sections must be objects")?;
    let problem = "card section widgets must contain at least one widget";
    let widgets = entries(section, "widgets", problem)?.iter().map(widget);
    let mut part = json!({"widgets": widgets.collect::<Result<Vec<_>, _>>()?});
    copy(&mut part, section, &[("header", "header")]);
    Ok(part)
}

fn header(value: &Value) -> Part {
    let header = object(value, "card.header must be an object")?;
    let mut part = json!({"title": needed(header, "title", "card.header")?});
    copy(&mut part, header, &[("subtitle", "subtitle")]);
    let address = text_of(header.get("image_url"));
    if !address.is_empty() {
        part["imageUrl"] = address.into();
        part["imageType"] = "SQUARE".into();
        copy(&mut part, header, &[("image_type", "imageType")]);
    }
    copy(&mut part, header, &[("image_alt_text", "imageAltText")]);
    Ok(part)
}

/// A card in the form of Google Chat.
pub(super) fn card(value: &Value) -> Part {
    let value = object(value, "card must be an object")?;
    let problem = "card.sections must contain at least one section";
    let sections = entries(value, "sections", problem)?.iter().map(section);
    let mut card = json!({"sections": sections.collect::<Result<Vec<_>, _>>()?});
    if let Some(title) = value.get("header").filter(|title| is_true(title)) {
        card["header"] = header(title)?;
    }
    let id = match text_of(value.get("card_id")) {
        id if id.is_empty() => "hermes-card".to_owned(),
        id => id,
    };
    Ok(json!({"cardId": id, "card": card}))
}
