//! `fnmatch`: names with `*`, `?` and `[a-z]`.

use glob::Pattern;

use crate::prelude::*;

/// A pattern of the crate `glob`. That crate refuses two things that Python allows: a `[` without its
/// `]`, which is a letter, and `**`, which is the same as `*`.
pub(crate) struct Glob(Option<Pattern>);

impl Glob {
    pub(crate) fn new(pattern: &str) -> Self {
        let (mut text, mut rest) = (String::new(), pattern);
        while let Some(letter) = rest.chars().next() {
            let length = match letter {
                '[' => set_length(rest),
                letter => Some(letter.len_utf8()),
            };
            match length {
                None => text += "[[]",
                Some(_) if letter == '*' && text.ends_with('*') => {}
                Some(length) => text += &rest[..length],
            }
            rest = &rest[length.unwrap_or(1)..];
        }
        Self(Pattern::new(&text).ok())
    }

    pub(crate) fn fits(&self, name: &str) -> bool {
        self.0.as_ref().is_some_and(|pattern| pattern.matches(name))
    }
}

/// The length of a set such as `[!a-z]`. A `]` at its start is a letter of the set.
fn set_length(text: &str) -> Option<usize> {
    let first = if text[1..].starts_with('!') { 2 } else { 1 };
    let next = first + text[first..].chars().next()?.len_utf8();
    Some(next + text[next..].find(']')? + 1)
}

fn fits(args: &Args) -> Result<bool> {
    Ok(Glob::new(args.text(1, "pat")?).fits(args.text(0, "name")?))
}

pub(crate) static NAMES: Names = &[
    ("fnmatch:fnmatch", quick!(fits)),
    ("fnmatch:fnmatchcase", quick!(fits)),
    (
        "fnmatch:filter",
        calls!(async |args: Args, world: &World| {
            let pattern = Glob::new(args.text(1, "pat")?);
            let names = world.items(args.need(0, "names")?).await?;
            let good = names
                .into_iter()
                .filter(|name| name.text().is_some_and(|name| pattern.fits(name)));
            Ok(good.collect::<Val>())
        }),
    ),
];
