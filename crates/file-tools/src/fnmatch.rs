//! `fnmatch.fnmatchcase` of Python.

/// `*` takes any text, also a line end and a slash. `?` takes one character, and `[…]` one of a set.
pub(crate) fn matches(text: &str, pattern: &str) -> bool {
    let text: Vec<char> = text.chars().collect();
    let pattern: Vec<char> = pattern.chars().collect();
    let (mut at, mut token) = (0, 0);
    // Where the last star is, and how far it reached.
    let mut star: Option<(usize, usize)> = None;
    loop {
        if token < pattern.len() && pattern[token] == '*' {
            star = Some((token + 1, at));
            token += 1;
            continue;
        }
        if at == text.len() {
            return token == pattern.len();
        }
        let next = (token < pattern.len())
            .then(|| step(text[at], &pattern, token))
            .flatten();
        if let Some(next) = next {
            (at, token) = (at + 1, next);
        } else if let Some((after, reached)) = star {
            star = Some((after, reached + 1));
            (at, token) = (reached + 1, after);
        } else {
            return false;
        }
    }
}

/// The place after the token at `token`, if it takes `ch`.
fn step(ch: char, pattern: &[char], token: usize) -> Option<usize> {
    match pattern[token] {
        '?' => Some(token + 1),
        '[' => match set_end(pattern, token) {
            Some(end) => is_in_set(ch, &pattern[token + 1..end]).then_some(end + 1),
            None => (ch == '[').then_some(token + 1),
        },
        plain => (ch == plain).then_some(token + 1),
    }
}

/// The bracket that ends the set. One directly after `[` or `[!` is a member.
fn set_end(pattern: &[char], start: usize) -> Option<usize> {
    let mut at = start + 1;
    if pattern.get(at) == Some(&'!') {
        at += 1;
    }
    if pattern.get(at) == Some(&']') {
        at += 1;
    }
    pattern[at.min(pattern.len())..]
        .iter()
        .position(|ch| *ch == ']')
        .map(|found| at + found)
}

fn is_in_set(ch: char, set: &[char]) -> bool {
    let (negated, set) = match set {
        ['!', rest @ ..] => (true, rest),
        _ => (false, set),
    };
    let mut rest = set;
    let mut found = false;
    while let Some(first) = rest.first() {
        if let [low, '-', high, after @ ..] = rest {
            // An empty range, such as `z-a`, takes nothing.
            found |= (*low..=*high).contains(&ch);
            rest = after;
        } else {
            found |= *first == ch;
            rest = &rest[1..];
        }
    }
    found != negated
}
