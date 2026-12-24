//! The arguments of `send` and `edit` as the content of a message.

use super::{given, parts::reply_to, text_of};
use crate::{
    embed::Embed,
    http::File,
    send::{AllowedMentions, Draft, Field, flags},
    ui::View,
};
use ferrmes_objects::{Args, Error, Object, Result, Val};
use std::sync::Arc;

fn wrong(text: &str) -> Error {
    Error::new("builtins:TypeError", text)
}

/// A value of a type of this package.
fn as_a<T: Object>(value: &Val, name: &str) -> Result<Arc<T>> {
    value
        .as_object()
        .ok_or_else(|| wrong(&format!("{name} has the wrong type: {}", value.repr())))
}

fn list(value: &Val) -> Vec<Val> {
    match value {
        Val::List(list) => list.items().clone(),
        Val::Tuple(items) => items.to_vec(),
        _ => Vec::new(),
    }
}

/// The view in a value: the view itself, or an object of Hermes that keeps one as `__view__`.
pub fn view_of(value: &Val) -> Result<Arc<View>> {
    match value {
        Val::Object(object) if let Some(view) = object.get("__view__") => as_a(&view, "view"),
        value => as_a(value, "view"),
    }
}

/// The arguments of a new message. `None` for a card or for buttons is the same as no argument.
pub fn draft(args: &Args) -> Result<Draft> {
    let mut draft = changes(args)?;
    if let Some(content) = args.items.first() {
        draft.content = text_of(Some(content)).into();
    }
    if args.named("embed").is_none() && args.named("embeds").is_none() {
        draft.embeds = None;
    }
    if matches!(draft.view, Field::Nothing) {
        draft.view = Field::Missing;
    }
    Ok(draft)
}

/// The arguments of a message in a chat. `discord.py` always sends a list of buttons with it, also an empty one.
pub fn message(args: &Args) -> Result<Draft> {
    let mut draft = draft(args)?;
    if draft.view.is_missing() {
        draft.view = Field::Nothing;
    }
    Ok(draft)
}

/// The arguments that change a message. `None` takes a part away.
pub fn changes(args: &Args) -> Result<Draft> {
    let mut draft = Draft::default();
    if let Some(content) = given(args, "content") {
        draft.content = text_of(Some(content)).into();
    }
    match (args.named("embed"), args.named("embeds")) {
        (Some(_), Some(_)) => return Err(wrong("Cannot mix embed and embeds keyword arguments.")),
        (Some(embed), None) => draft.embeds = Some(vec![as_a::<Embed>(embed, "embed")?]),
        (None, Some(embeds)) => {
            draft.embeds = Some(
                list(embeds)
                    .iter()
                    .map(|embed| as_a(embed, "embeds"))
                    .collect::<Result<_>>()?,
            );
        }
        (None, None)
            if given(args, "embed")
                .or_else(|| given(args, "embeds"))
                .is_some() =>
        {
            draft.embeds = Some(Vec::new());
        }
        (None, None) => {}
    }
    if let Some(view) = given(args, "view") {
        draft.view = if view.is_none() {
            Field::Nothing
        } else {
            Field::Value(view_of(view)?)
        };
    }
    let files = match (args.named("file"), args.named("files")) {
        (Some(_), Some(_)) => return Err(wrong("Cannot mix file and files keyword arguments.")),
        (Some(file), None) => Some(vec![file.clone()]),
        (None, files) => files.map(list),
    };
    if let Some(files) = files {
        let files = files
            .iter()
            .map(|file| as_a::<File>(file, "file").map(|file| File::clone(&file)));
        draft.files = Some(files.collect::<Result<_>>()?);
    }
    draft.reply = args.named("reference").map(reply_to).transpose()?;
    let mentions = args
        .named("allowed_mentions")
        .map(|value| as_a::<AllowedMentions>(value, "allowed_mentions"));
    draft.allowed_mentions = mentions
        .transpose()?
        .map(|mentions| AllowedMentions::clone(&mentions));
    if args.named("silent").is_some_and(Val::is_true) {
        draft.flags = Some(flags::SILENT);
    }
    Ok(draft)
}
