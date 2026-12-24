//! Which text in a row with more than one turn is from which turn. `_merged_turn_spans` has the number of each turn
//! and the length of its text.

use serde_json::{Value, json};

use super::{
    content::{Message, drop_stale, field},
    repair::is_composite,
    uids::uid_of,
};
use crate::python::first_letters;

pub(super) const SPANS: &str = "_merged_turn_spans";
const BETWEEN: &str = "\n\n";

/// The number of a turn, if it is known, and the count of the letters of its text.
pub(super) type Span = (Option<String>, usize);

fn spans_of(message: &Message) -> Option<Vec<Span>> {
    let spans = field(message, SPANS)
        .as_array()
        .filter(|spans| !spans.is_empty())?;
    let span = |span: &Value| match span.as_array()?.as_slice() {
        [Value::Null, length] => Some((None, usize::try_from(length.as_u64()?).ok()?)),
        [Value::String(uid), length] => {
            Some((Some(uid.clone()), usize::try_from(length.as_u64()?).ok()?))
        }
        _ => None,
    };
    spans.iter().map(span).collect()
}

/// The turns of a row and their texts. It is `None` when the lengths do not fit to the content.
fn texts<'a>(message: &Message, content: &'a str) -> Option<Vec<(Option<String>, &'a str)>> {
    let mut rest = content;
    let mut texts = Vec::new();
    for (index, (uid, length)) in spans_of(message)?.into_iter().enumerate() {
        if index > 0 {
            rest = rest.strip_prefix(BETWEEN)?;
        }
        let text = first_letters(rest, length);
        if text.chars().count() != length {
            return None;
        }
        texts.push((uid, text));
        rest = &rest[text.len()..];
    }
    rest.is_empty().then_some(texts)
}

/// The turns of a row before another one goes into it.
pub(super) fn parts_of(message: &Message, content: &str) -> Vec<Span> {
    if texts(message, content).is_some()
        && let Some(spans) = spans_of(message)
    {
        return spans;
    }
    let uid = uid_of(message).filter(|_| !is_composite(message));
    vec![(uid.map(str::to_owned), content.chars().count())]
}

/// Puts another text in the place of the text of one turn. An empty text takes the turn away.
pub(super) fn replace(
    message: &Message,
    content: &str,
    text: &str,
    uid: &str,
) -> Option<(String, Vec<Span>)> {
    let mut texts = texts(message, content)?;
    let mut own = texts
        .iter_mut()
        .filter(|(owner, _)| owner.as_deref() == Some(uid));
    let (Some(turn), None) = (own.next(), own.next()) else {
        return None;
    };
    turn.1 = text;
    texts.retain(|(_, text)| !text.is_empty());
    let content: Vec<_> = texts.iter().map(|(_, text)| *text).collect();
    let content = content.join(BETWEEN);
    let spans = texts
        .into_iter()
        .map(|(uid, text)| (uid, text.chars().count()));
    Some((content, spans.collect()))
}

/// Gives a row another content. The places of the turns stay known when only one of them changes.
pub(super) fn rewrite(message: &mut Message, content: Value) {
    let old = field(message, "content").as_str().map(str::to_owned);
    let known = old.as_ref().and_then(|old| texts(message, old));
    let spans = match (&known, &content, &old) {
        (Some(texts), Value::String(new), Some(old)) => moved(texts, old, new),
        _ => None,
    };
    message.insert("content".to_owned(), content);
    drop_stale(message);
    match spans {
        Some(spans) => message.insert(SPANS.to_owned(), json!(spans)),
        None => message.shift_remove(SPANS),
    };
}

fn moved(texts: &[(Option<String>, &str)], old: &str, new: &str) -> Option<Vec<Span>> {
    let (old, new): (Vec<_>, Vec<_>) = (old.chars().collect(), new.chars().collect());
    let limit = old.len().min(new.len());
    let from = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let ends = old.iter().rev().zip(new.iter().rev()).take(limit - from);
    let to = old.len() - ends.take_while(|(a, b)| a == b).count();
    let mut spans: Vec<_> = texts
        .iter()
        .map(|(uid, text)| (uid.clone(), text.chars().count()))
        .collect();
    let mut start = 0;
    for (_, length) in &mut spans {
        if start <= from && to <= start + *length {
            *length = (*length + new.len()).checked_sub(old.len())?;
            return Some(spans);
        }
        start += *length + BETWEEN.len();
    }
    None
}
