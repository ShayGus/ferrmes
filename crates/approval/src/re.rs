//! The patterns of Hermes in the syntax of Python's `re`, so that they can be compared with the ones of Hermes.

use ferrmes_redact::pattern::{Flags, Found, Pattern, Result, anywhere};

use crate::detection::parser_budget::give_up;

/// A pattern of Hermes.
pub(crate) struct Re(Pattern);

impl Re {
    pub(crate) fn new(pattern: &str) -> Self {
        Self::with(pattern, Flags::NONE)
    }

    pub(crate) fn with(pattern: &str, flags: Flags) -> Self {
        Self(anywhere(pattern, flags))
    }

    /// A pattern for `re.fullmatch`.
    #[expect(
        clippy::expect_used,
        reason = "the patterns of Hermes never change, and the tests read all of them"
    )]
    pub(crate) fn whole(pattern: &str, flags: Flags) -> Self {
        Self(Pattern::whole(pattern, flags).expect("a pattern of Hermes"))
    }

    /// `re.search(text) is not None`
    pub(crate) fn is_match(&self, text: &str) -> bool {
        known(self.0.is_match(text)).unwrap_or(false)
    }

    /// `re.search(text, from)`
    pub(crate) fn find<'t>(&self, text: &'t str, from: usize) -> Option<Found<'t>> {
        known(self.0.find(text, from)).flatten()
    }

    /// `re.match(text, at)`
    pub(crate) fn match_at<'t>(&self, text: &'t str, at: usize) -> Option<Found<'t>> {
        known(self.0.find_at(text, at)).flatten()
    }

    /// `re.finditer(text)`
    pub(crate) fn find_all<'t>(&self, text: &'t str) -> impl Iterator<Item = Found<'t>> {
        self.0.find_all(text).map_while(known)
    }

    /// `re.sub(new, text)`
    pub(crate) fn replace_all(
        &self,
        text: &str,
        mut new: impl FnMut(&Found<'_>) -> String,
    ) -> String {
        let mut changed = String::with_capacity(text.len());
        let mut end = 0;
        for found in self.find_all(text) {
            let place = found.place(0);
            changed.push_str(&text[end..place.start]);
            changed.push_str(&new(&found));
            end = place.end;
        }
        changed.push_str(&text[end..]);
        changed
    }
}

/// `re.escape(text)`
pub(crate) fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for ch in text.chars() {
        if "()[]{}?*+-|^$\\.&~# \t\n\r\x0b\x0c".contains(ch) {
            escaped.push('\\');
        }
        escaped.push(ch);
    }
    escaped
}

/// A search has no result when it needs more than a million ways back, which Python does not limit. The scan of the
/// command then counts as not finished, so that a person has to allow the command.
fn known<T>(result: Result<T>) -> Option<T> {
    result.inspect_err(|_| give_up()).ok()
}
