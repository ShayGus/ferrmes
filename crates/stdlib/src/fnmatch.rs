//! `fnmatch`: names with `*`, `?` and `[a-z]`.

use regex::Regex;

use crate::prelude::*;

/// A pattern as an expression of the crate `regex`, as `fnmatch.translate` makes it for `re`.
pub(crate) struct Glob(Option<Regex>);

impl Glob {
    pub(crate) fn new(pattern: &str) -> Self {
        let (mut text, mut rest) = ("(?s)^".to_owned(), pattern);
        while let Some(letter) = rest.chars().next() {
            rest = &rest[letter.len_utf8()..];
            match letter {
                '*' => text += ".*",
                '?' => text.push('.'),
                '[' => match set(rest) {
                    Some((set, after)) => {
                        text += &set;
                        rest = after;
                    }
                    None => text += r"\[",
                },
                letter => text += &regex::escape(letter.encode_utf8(&mut [0; 4])),
            }
        }
        text.push('$');
        // A set such as `[b-a]` has no letter, and fits nothing.
        Self(Regex::new(&text).ok())
    }

    pub(crate) fn fits(&self, name: &str) -> bool {
        self.0
            .as_ref()
            .is_some_and(|pattern| pattern.is_match(name))
    }
}

/// The set after a `[`, and the text behind it. `None` means that no `]` closes it.
fn set(text: &str) -> Option<(String, &str)> {
    let (is_other, text) = text
        .strip_prefix('!')
        .map_or((false, text), |text| (true, text));
    // A `]` at the start belongs to the set.
    let first = text.chars().next()?.len_utf8();
    let end = first + text[first..].find(']')?;
    let letters: Vec<_> = text[..end].chars().collect();
    let mut set = if is_other { "[^" } else { "[" }.to_owned();
    for (place, letter) in letters.iter().enumerate() {
        let is_range = *letter == '-' && place > 0 && place + 1 < letters.len();
        if !is_range && !letter.is_alphanumeric() {
            set.push('\\');
        }
        set.push(*letter);
    }
    Some((set + "]", &text[end + 1..]))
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
            let names = crate::any::Generic::items(world, args.need(0, "names")?).await?;
            let good = names
                .into_iter()
                .filter(|name| name.text().is_some_and(|name| pattern.fits(name)));
            Ok(good.collect::<Val>())
        }),
    ),
];
