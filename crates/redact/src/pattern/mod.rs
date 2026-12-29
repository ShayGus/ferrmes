//! The patterns of Hermes. They keep the syntax of Python, so that they can be compared with the ones of Hermes.

mod syntax;

use std::{ops::Range, sync::OnceLock};

use fancy_regex::{Captures, Error, Match, Regex, RegexBuilder, RegexInput};

pub use syntax::{Flags, PatternError};
use syntax::{Precision, translate};

/// A search fails if it has more than a million ways back. The patterns of Hermes have one for each part of a value at
/// most, but the ones of a plugin can have one for each letter.
pub type Result<T> = std::result::Result<T, Error>;

/// A pattern of Python's `re` that is ready to search.
#[derive(Debug)]
pub struct Pattern {
    exact: Search,
    /// Finds each place where `exact` can start, and some more. Most texts have no such place.
    rough: Option<Search>,
}

/// A pattern in the syntax of `fancy-regex`. It is built for its first search, since many need a lot of memory and
/// few texts need them.
#[derive(Debug)]
struct Search {
    pattern: String,
    built: OnceLock<Regex>,
}

impl Search {
    fn new(pattern: String) -> Self {
        Self {
            pattern,
            built: OnceLock::new(),
        }
    }

    fn get(&self) -> Result<&Regex> {
        if let Some(built) = self.built.get() {
            return Ok(built);
        }
        // Python has no limit for the steps of a search, and none for the size of a pattern.
        let built = RegexBuilder::new(&self.pattern)
            .backtrack_limit(usize::MAX)
            .delegate_size_limit(usize::MAX)
            .build()?;
        Ok(self.built.get_or_init(|| built))
    }
}

/// A pattern of Hermes that searches in a text.
#[must_use]
pub fn anywhere(pattern: &str, flags: Flags) -> Pattern {
    known(Pattern::new(pattern, flags))
}

/// A pattern of Hermes that is for the whole text, as in `re.fullmatch`.
pub(crate) fn whole(pattern: &str, flags: Flags) -> Pattern {
    known(Pattern::whole(pattern, flags))
}

#[expect(
    clippy::expect_used,
    reason = "the patterns of Hermes never change, and the tests read all of them"
)]
fn known(pattern: std::result::Result<Pattern, PatternError>) -> Pattern {
    pattern.expect("a pattern of Hermes")
}

impl Pattern {
    /// A pattern that searches in a text.
    ///
    /// # Errors
    ///
    /// Gives the error of Python for a pattern that is wrong.
    pub fn new(pattern: &str, flags: Flags) -> std::result::Result<Self, PatternError> {
        Ok(Self::from_translated(
            translate(pattern, flags, Precision::Exact)?,
            translate(pattern, flags, Precision::Rough)?,
        ))
    }

    /// A pattern for the whole text, as in `re.fullmatch`.
    ///
    /// # Errors
    ///
    /// Gives the error of Python for a pattern that is wrong.
    pub fn whole(pattern: &str, flags: Flags) -> std::result::Result<Self, PatternError> {
        let whole = |precision| {
            translate(pattern, flags, precision).map(|pattern| format!(r"\A(?:{pattern})\z"))
        };
        Ok(Self::from_translated(
            whole(Precision::Exact)?,
            whole(Precision::Rough)?,
        ))
    }

    fn from_translated(exact: String, rough: String) -> Self {
        let rough = (rough != exact).then(|| Search::new(rough));
        Self {
            exact: Search::new(exact),
            rough,
        }
    }

    /// If `fancy-regex` can use the pattern.
    pub(crate) fn check(&self) -> std::result::Result<(), PatternError> {
        self.exact.get()?;
        Ok(())
    }

    /// The first place at `from` or after it where a match can start.
    fn first_place(&self, text: &str, from: usize) -> Result<Option<usize>> {
        let Some(rough) = &self.rough else {
            return Ok(Some(from));
        };
        let found = rough.get()?.find_from_pos(text, from)?;
        Ok(found.map(|found| found.start()))
    }

    /// If the pattern matches a part of the text.
    ///
    /// # Errors
    ///
    /// Gives an error if the search has too many ways back.
    pub fn is_match(&self, text: &str) -> Result<bool> {
        Ok(match self.first_place(text, 0)? {
            Some(from) => self
                .exact
                .get()?
                .is_match_input(RegexInput::new(text).from_pos(from))?,
            None => false,
        })
    }

    /// The first match that starts at `from` or later. The pattern sees the text before `from` too.
    ///
    /// # Errors
    ///
    /// Gives an error if the search has too many ways back.
    pub fn find<'t>(&self, text: &'t str, from: usize) -> Result<Option<Found<'t>>> {
        let Some(from) = self.first_place(text, from)? else {
            return Ok(None);
        };
        let groups = self.exact.get()?.captures_from_pos(text, from)?;
        Ok(groups.map(|groups| Found { text, groups }))
    }

    /// The match that starts at `at`.
    ///
    /// # Errors
    ///
    /// Gives an error if the search has too many ways back.
    pub fn find_at<'t>(&self, text: &'t str, at: usize) -> Result<Option<Found<'t>>> {
        let input = RegexInput::new(text).from_pos(at).anchored(true);
        let groups = self.exact.get()?.captures_input(input)?;
        Ok(groups.map(|groups| Found { text, groups }))
    }

    /// The matches that share no letter, as `re.finditer` gives them.
    pub fn find_all<'t>(&self, text: &'t str) -> impl Iterator<Item = Result<Found<'t>>> {
        let mut from = Some(0);
        std::iter::from_fn(move || {
            let found = self.find(text, from?).transpose()?;
            from = found.as_ref().ok().and_then(|found| {
                let place = found.place(0);
                if place.is_empty() {
                    let letter = text[place.end..].chars().next()?;
                    Some(place.end + letter.len_utf8())
                } else {
                    Some(place.end)
                }
            });
            Some(found)
        })
    }

    /// Changes each match for which `change` gives a new text.
    pub(crate) fn replace(
        &self,
        text: String,
        mut change: impl FnMut(&Found<'_>) -> Result<Option<String>>,
    ) -> Result<String> {
        let mut changed = None::<String>;
        let mut end = 0;
        for found in self.find_all(&text) {
            let found = found?;
            if let Some(new) = change(&found)? {
                let place = found.place(0);
                let changed = changed.get_or_insert_default();
                changed.push_str(&text[end..place.start]);
                changed.push_str(&new);
                end = place.end;
            }
        }
        Ok(match changed {
            Some(changed) => changed + &text[end..],
            None => text,
        })
    }
}

/// A match and the text in which it is.
pub struct Found<'t> {
    pub(crate) text: &'t str,
    groups: Captures<'t, str>,
}

impl<'t> Found<'t> {
    #[must_use]
    pub fn get(&self, group: usize) -> Option<Match<'t>> {
        self.groups.get(group)
    }

    /// The text of a group. It is empty if the group has no part in the match.
    pub(crate) fn group(&self, group: usize) -> &'t str {
        self.get(group).map_or("", |found| found.as_str())
    }

    #[must_use]
    pub fn place(&self, group: usize) -> Range<usize> {
        self.get(group).map_or(0..0, |found| found.range())
    }

    #[must_use]
    pub fn named(&self, name: &str) -> Option<Match<'t>> {
        self.groups.name(name)
    }

    /// The text of the match, with `new` in place of the part at `place`.
    pub(crate) fn with(&self, place: Range<usize>, new: &str) -> String {
        let whole = self.place(0);
        [
            &self.text[whole.start..place.start],
            new,
            &self.text[place.end..whole.end],
        ]
        .concat()
    }
}
