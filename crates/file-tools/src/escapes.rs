//! Repairs a text of the model that was escaped one time too often (`tools/builtin/files/escapes.py`).
//!
//! A repair needs the proof of the file: the repaired `old_string` has to be in it. Backslashes in new code have no such
//! proof, because two of them can be meant. Then the edit fails with a text that asks the model for a clear one.

/// The `old_string` and `new_string` to use, and the note for the result if they are repaired ones.
pub(crate) type Repaired = (String, String, Option<&'static str>);

pub(crate) const HALVED_NOTE: &str = "escape-drift auto-corrected: halved doubled backslash runs in old_string \
     before matching; new_string has no backslashes and was left unchanged.";

/// `maybe_correct_escape_drift`
///
/// # Errors
///
/// The text for the model if the file proves `old_string` only, and `new_string` can be meant in two ways.
pub(crate) fn repair(old: &str, new: &str, content: &str) -> Result<Repaired, String> {
    if let Some((old, new)) = repair_quotes(old, new, content)? {
        let note = "escape-drift auto-corrected: stripped a spurious backslash before a quote/apostrophe \
                    in old_string/new_string (a JSON-double-escaping wire artifact) before matching.";
        return Ok((old, new, Some(note)));
    }
    if let Some(old) = halved(old, content) {
        if new.contains('\\') {
            return Err(
                "Escape-drift detected: halving old_string's backslashes matches the file, \
                        but correcting new_string could remove intentional backslashes. \
                        Re-read the file and resend old_string/new_string with their intended escaping."
                    .to_owned(),
            );
        }
        return Ok((old, new.to_owned(), Some(HALVED_NOTE)));
    }
    Ok((old.to_owned(), new.to_owned(), None))
}

/// The lengths of the runs of backslashes, in order.
pub(crate) fn backslash_runs(text: &str) -> Vec<usize> {
    text.split(|ch| ch != '\\')
        .map(str::len)
        .filter(|length| *length > 0)
        .collect()
}

/// `maybe_correct_backslash_doubling`: `old` with half of its backslashes, if the file has that text.
pub(crate) fn halved(old: &str, content: &str) -> Option<String> {
    if !old.contains('\\')
        || content.contains(old)
        || !backslash_runs(old)
            .iter()
            .all(|length| length.is_multiple_of(2))
    {
        return None;
    }
    let halved = old.replace("\\\\", "\\");
    content.contains(&halved).then_some(halved)
}

pub(crate) const QUOTES: [(char, &str); 2] = [('\'', "\\'"), ('"', "\\\"")];

/// `maybe_correct_quote_escaping`
fn repair_quotes(old: &str, new: &str, content: &str) -> Result<Option<(String, String)>, String> {
    let is_suspect = QUOTES
        .iter()
        .any(|(_, escaped)| old.contains(escaped) && new.contains(escaped));
    if !is_suspect || content.contains(old) || !are_all_spurious(&[old, new]) {
        return Ok(None);
    }
    let strip = |text: &str| text.replace("\\'", "'").replace("\\\"", "\"");
    let stripped = strip(old);
    if !content.contains(&stripped) {
        return Ok(None);
    }
    let unproven = QUOTES.iter().map(|(_, escaped)| *escaped);
    let unproven: Vec<_> = unproven
        .filter(|escaped| new.contains(escaped) && !old.contains(escaped))
        .collect();
    if !unproven.is_empty() {
        return Err(format!(
            "Escape-drift detected: removing the spurious quote escapes in old_string matches \
             the file, but new_string also contains {}, which old_string gives no evidence \
             for. Re-read the file and resend old_string/new_string with their intended escaping.",
            unproven.join(" and ")
        ));
    }
    Ok(Some((stripped, strip(new))))
}

/// `_quote_escapes_all_spurious`: the extra escape puts exactly one backslash before each quote of a kind. A quote
/// without one, or with more, shows that somebody wrote the backslashes on purpose.
fn are_all_spurious(texts: &[&str]) -> bool {
    QUOTES.iter().all(|&(quote, escaped)| {
        !texts.iter().any(|text| text.contains(escaped))
            || texts.iter().all(|text| is_spurious(quote, text))
    })
}

/// If each quote of this kind has exactly one backslash.
pub(crate) fn is_spurious(quote: char, text: &str) -> bool {
    text.match_indices(quote).all(|(at, _)| {
        let before = &text[..at];
        before.len() - before.trim_end_matches('\\').len() == 1
    })
}
