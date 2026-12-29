//! Edits with an `old_string` or a `new_string` that is no text.
//!
//! Hermes does not check the type. The first step of Python that needs a text raises the error, so the answer depends on the
//! file and on the other text. A list can even give a good edit: the dashes and quotes that an edit keeps come from the file
//! alone.

use serde_json::Value;

use super::{
    BLANK_ERROR, EMPTY_ERROR, Edit, Endings, Exact, NO_MATCH_ERROR, PRECISE, Replaced, SIMILAR,
    Shape, Span, Strategy, UnicodeNormalized, UnicodePlan, first_found, indents, is_doubled,
    loses_line_feeds, matched_regions, no_match_hint, starts_in_line, unescapable,
    unicode_normalize, without_gutter,
};
use crate::{
    difflib::{SequenceMatcher, Tag},
    escapes::{self, QUOTES},
    python::{
        is_blank, is_true, length, no_attribute, no_container, no_string, not_hashable, strip,
        type_name,
    },
};

/// `old_string` or `new_string` of a call.
#[derive(Clone, Debug)]
pub(crate) enum Argument {
    Text(String),
    Other(Value),
}

/// The edit, or the text for the model if nothing was replaced.
type Answer = Result<Replaced, String>;

/// The text for the model if `old` is no text.
///
/// # Errors
///
/// The error of Python.
pub(crate) fn with_other_old(content: &str, old: &Value, new: &Argument) -> Result<String, String> {
    if is_true(old) {
        return Err(no_attribute(old, "strip"));
    }
    match new {
        // `is_already_applied` looks for `old` last.
        Argument::Text(new) if length(strip(new)) >= 8 && content.contains(new) => Err(format!(
            "'in <string>' requires string as left operand, not {}",
            type_name(old)
        )),
        Argument::Other(new) if is_true(new) => Err(no_attribute(new, "strip")),
        _ => Ok(EMPTY_ERROR.to_owned()),
    }
}

/// `patch_replace` up to the new content, if `new` is no text.
///
/// # Errors
///
/// The error of Python.
pub(crate) fn with_other_new(
    content: &str,
    old: &str,
    new: &Value,
    replace_all: bool,
    notes: &mut Vec<String>,
) -> Result<Answer, String> {
    // `is_already_applied` comes before the answer.
    let miss = |error: &str| {
        if is_true(new) {
            return Err(no_attribute(new, "strip"));
        }
        let hint = no_match_hint(error, old, content);
        Ok(Err(format!("{error}{hint}")))
    };
    if old.is_empty() {
        return miss(EMPTY_ERROR);
    }
    if is_blank(old) {
        return miss(BLANK_ERROR);
    }

    let mut old = old.to_owned();
    if has_quote(&old, new)? && !content.contains(&old) && reads_quotes(&old, new)? {
        return Err(no_string(new));
    }
    let mut repair_note = None;
    if let Some(halved) = escapes::halved(&old, content) {
        if has(new, "\\")? {
            return miss("");
        }
        old = halved;
        repair_note = Some(escapes::HALVED_NOTE);
    }

    let (strategy, mut found) = match first_found(content, &old, &PRECISE) {
        Some(found) => found,
        None if without_gutter(content, &old)?.is_some() => {
            return Err(no_attribute(new, "split"));
        }
        None => match first_found(content, &old, &SIMILAR) {
            Some(found) => found,
            None => return miss(NO_MATCH_ERROR),
        },
    };
    let edit = Edit {
        content,
        replace_all,
        endings: Endings::Keep,
    };
    if let Err(error) = edit.check_count(strategy, &found) {
        return miss(&error);
    }

    let regions = matched_regions(content, &found);
    if strategy != Exact && (has(new, "\\'")? || has(new, "\\\"")? || old.contains('\\')) {
        for (_, quote) in QUOTES {
            if has(new, quote)? && old.contains(quote) && !regions.contains(quote) {
                return miss("");
            }
        }
        if has(new, "\\n")? && loses_line_feeds(content, &found, &old) {
            return miss("");
        }
        if is_doubled(&regions, &old) {
            return Err(no_string(new));
        }
    }
    let (has_tab, has_return) = (has(new, "\\t")?, has(new, "\\r")?);
    if unescapable(&regions, &old)
        .any(|(literal, _)| literal == "\\t" && has_tab || literal == "\\r" && has_return)
    {
        return Err(no_attribute(new, "replace"));
    }

    found.sort_by_key(|span| span.start);
    let content = new_content(&edit, strategy, &found, &old, new)?;
    notes.extend(repair_note.map(str::to_owned));
    Ok(Ok(Replaced {
        content,
        count: found.len(),
        strategy,
    }))
}

/// `_apply_replacements`, from the last place to the first
fn new_content(
    edit: &Edit<'_>,
    strategy: Strategy,
    found: &[Span],
    old: &str,
    new: &Value,
) -> Result<String, String> {
    let content = edit.content;
    let plan = if strategy == UnicodeNormalized {
        Some(plan(old, new)?)
    } else {
        None
    };
    for span in found.iter().rev() {
        let region = &content[span.clone()];
        if let Some(plan) = &plan
            && plan.old == unicode_normalize(region)
        {
            check_parts(plan, new)?;
            continue;
        }
        let is_moved = strategy != Exact
            && is_true(new)
            && !starts_in_line(content, span.clone())
            && indents(region, old).is_some();
        if is_moved {
            return Err(no_attribute(new, "split"));
        }
        let is_half_ending =
            content[..span.end].ends_with('\r') && content[span.end..].starts_with('\n');
        return Err(match new {
            Value::Object(_) if is_half_ending => {
                "unsupported operand type(s) for +: 'dict' and 'str'".to_owned()
            }
            _ if is_half_ending => "can only concatenate list (not \"str\") to list".to_owned(),
            _ if has(new, "\n")? => no_string(new),
            _ => format!(
                "can only concatenate str (not \"{}\") to str",
                type_name(new)
            ),
        });
    }
    let shape = Shape { old, plan };
    Ok(edit.splice(found, "", Some(&shape)))
}

/// `text in value`
fn has(value: &Value, text: &str) -> Result<bool, String> {
    match value {
        Value::Array(items) => Ok(items.iter().any(|item| item == text)),
        Value::Object(fields) => Ok(fields.contains_key(text)),
        _ => Err(no_container(value)),
    }
}

/// If a quote with a backslash is in both.
fn has_quote(old: &str, new: &Value) -> Result<bool, String> {
    for (_, quote) in QUOTES {
        if old.contains(quote) && has(new, quote)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// If `_quote_escapes_all_spurious` comes to the quotes of `new`. A quote of `old` without a backslash ends it before.
fn reads_quotes(old: &str, new: &Value) -> Result<bool, String> {
    for (quote, escaped) in QUOTES {
        if old.contains(escaped) || has(new, escaped)? {
            return Ok(escapes::is_spurious(quote, old));
        }
    }
    Ok(false)
}

/// `_unicode_edit_plan`. An item or a key of one character can be a part of `old`.
fn plan(old: &str, new: &Value) -> Result<UnicodePlan, String> {
    let character = |text: &str| {
        let mut chars = text.chars();
        chars.next().filter(|_| chars.as_str().is_empty())
    };
    let old = unicode_normalize(old);
    let old_chars: Vec<_> = old.chars().map(Some).collect();
    let new_chars: Vec<_> = match new {
        Value::Object(fields) => fields.keys().map(|key| character(key)).collect(),
        Value::Array(items) => items
            .iter()
            .map(|item| match not_hashable(item, "dict key") {
                Some(error) => Err(error),
                None => Ok(item.as_str().and_then(character)),
            })
            .collect::<Result<_, _>>()?,
        _ => Vec::new(),
    };
    let matcher = SequenceMatcher::new(&old_chars, &new_chars);
    if new.is_object() {
        // `SequenceMatcher` reads the neighbours of the first match by their number, and a `dict` has no such keys.
        let ends = ((0, old_chars.len()), (0, new_chars.len()));
        let (at_old, at_new, size) = matcher.longest_run(ends.0, ends.1);
        if at_old > 0 && at_new > 0 {
            return Err((at_new - 1).to_string());
        }
        if at_old + size < old_chars.len() && at_new + size < new_chars.len() {
            return Err((at_new + size).to_string());
        }
    }
    Ok(UnicodePlan {
        codes: matcher.opcodes(),
        new: Vec::new(),
        old,
    })
}

/// Python joins the parts of the file and of `new`, and a part of a list is no text.
fn check_parts(plan: &UnicodePlan, new: &Value) -> Result<(), String> {
    let parts = plan.codes.iter().filter(|code| code.tag != Tag::Delete);
    let Some((at, code)) = parts.enumerate().find(|(_, code)| code.tag != Tag::Equal) else {
        return Ok(());
    };
    Err(if new.is_array() {
        format!("sequence item {at}: expected str instance, list found")
    } else {
        format!("slice({}, {}, None)", code.new.0, code.new.1)
    })
}
