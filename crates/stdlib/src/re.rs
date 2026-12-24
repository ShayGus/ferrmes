//! `re`. The crate `fancy-regex` does the search, and `ferrmes_base::pattern` writes a pattern of Python for it.

use std::{collections::HashMap, ops::Range, sync::LazyLock};

use fancy_regex::{Captures, Regex, RegexBuilder};
use ferrmes_base::pattern::in_rust;
use futures_util::future::BoxFuture;

use crate::{arguments::class_name, iterate::over, prelude::*};

const IGNORECASE: i64 = 2;
const MULTILINE: i64 = 8;
const DOTALL: i64 = 16;
const UNICODE: i64 = 32;
const VERBOSE: i64 = 64;
const ASCII: i64 = 256;

/// The most steps for one search. Python has no limit.
const MOST_STEPS: usize = 50_000_000;

/// How much of the text a pattern must take.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Fit {
    Anywhere,
    /// `match`: it begins at the place.
    Start,
    /// `fullmatch`.
    Whole,
}

/// `re.Pattern`.
pub(crate) struct Pattern {
    source: Val,
    flags: i64,
    anywhere: Regex,
    start: Regex,
    whole: Regex,
}

fn wrong(text: &str, pattern: &str, place: Option<usize>) -> Error {
    let line = |place: usize| {
        pattern
            .chars()
            .take(place)
            .filter(|letter| *letter == '\n')
            .count()
            + 1
    };
    let shown = match place {
        Some(place) if pattern.contains('\n') => {
            let before: Vec<char> = pattern.chars().take(place).collect();
            let column = before
                .iter()
                .rev()
                .take_while(|letter| **letter != '\n')
                .count()
                + 1;
            format!(
                "{text} at position {place} (line {}, column {column})",
                line(place)
            )
        }
        Some(place) => format!("{text} at position {place}"),
        None => text.to_owned(),
    };
    Error::new("re:PatternError", shown)
        .with("msg", text)
        .with("pattern", pattern)
        .with(
            "pos",
            place
                .map(|place| place as i128)
                .map_or(Val::None, Val::from),
        )
}

/// The mistakes of a pattern that a person writes into the settings, with the texts of Python. The crate finds the same
/// ones, but it gives other texts.
fn check(pattern: &str) -> Result<()> {
    let letters: Vec<char> = pattern.chars().collect();
    let wrong = |text: &str, place: usize| Err(wrong(text, pattern, Some(place)));
    let (mut open, mut groups, mut at) = (Vec::new(), Vec::<String>::new(), 0);
    // Whether a `*` can stand here, and whether the last sign was one.
    let (mut can_repeat, mut is_repeat) = (false, false);
    while let Some(letter) = letters.get(at) {
        let place = at;
        at += 1;
        match letter {
            '\\' => {
                let Some(next) = letters.get(at) else {
                    return wrong("bad escape (end of pattern)", place);
                };
                if next.is_ascii_alphabetic() && !"AbBdDsSwWZzabfnrtvxuUN".contains(*next) {
                    return wrong(&format!("bad escape \\{next}"), place);
                }
                at += 1;
                (can_repeat, is_repeat) = (true, false);
            }
            '[' => {
                at += usize::from(letters.get(at) == Some(&'^'));
                at += usize::from(letters.get(at) == Some(&']'));
                loop {
                    match letters.get(at) {
                        None => return wrong("unterminated character set", place),
                        Some(']') => break,
                        Some('\\') => at += 2,
                        Some(first) => {
                            if let (Some('-'), Some(last)) =
                                (letters.get(at + 1), letters.get(at + 2))
                                && !"]\\[".contains(*last)
                            {
                                if last < first {
                                    return wrong(
                                        &format!("bad character range {first}-{last}"),
                                        at,
                                    );
                                }
                                at += 2;
                            }
                            at += 1;
                        }
                    }
                }
                at += 1;
                (can_repeat, is_repeat) = (true, false);
            }
            '(' => {
                open.push(place);
                let rest: String = letters[at..].iter().take(64).collect();
                let name = rest
                    .strip_prefix("?P<")
                    .and_then(|rest| rest.split_once('>'));
                if let Some((name, _)) = name {
                    if let Some(old) = groups.iter().position(|known| known == name) {
                        let (new, old) = (groups.len() + 1, old + 1);
                        let text = format!(
                            "redefinition of group name '{name}' as group {new}; was group {old}"
                        );
                        return wrong(&text, at + 3);
                    }
                    groups.push(name.to_owned());
                } else if !rest.starts_with('?') {
                    groups.push(String::new());
                }
                at += usize::from(rest.starts_with('?'));
                (can_repeat, is_repeat) = (false, false);
            }
            ')' => {
                if open.pop().is_none() {
                    return wrong("unbalanced parenthesis", place);
                }
                (can_repeat, is_repeat) = (true, false);
            }
            '*' | '+' | '?' => {
                if is_repeat && *letter != '*' {
                    // `*?` and `*+` belong to the sign before.
                    (can_repeat, is_repeat) = (true, false);
                    if let Some('*' | '+' | '?') = letters.get(at) {
                        return wrong("multiple repeat", at);
                    }
                    continue;
                }
                if is_repeat {
                    return wrong("multiple repeat", place);
                }
                if !can_repeat {
                    return wrong("nothing to repeat", place);
                }
                is_repeat = true;
            }
            '|' | '^' => (can_repeat, is_repeat) = (false, false),
            _ => (can_repeat, is_repeat) = (true, false),
        }
    }
    open.pop().map_or(Ok(()), |place| {
        wrong("missing ), unterminated subpattern", place)
    })
}

impl Pattern {
    fn new(source: &Val, flags: i64) -> Result<Self> {
        let Some(text) = source.text() else {
            let text = "first argument must be string or compiled pattern";
            return Err(type_error(match source {
                Val::Bytes(_) => "a pattern of bytes is not in Rust",
                _ => text,
            }));
        };
        check(text)?;
        let known = [
            (IGNORECASE, 'i'),
            (MULTILINE, 'm'),
            (DOTALL, 's'),
            (VERBOSE, 'x'),
        ];
        let letters: String = known
            .iter()
            .filter(|(flag, _)| flags & flag != 0)
            .map(|(_, letter)| letter)
            .collect();
        let set = if letters.is_empty() {
            letters
        } else {
            format!("(?{letters})")
        };
        // Flags at the start of the pattern count for all of it.
        let own = text
            .strip_prefix("(?")
            .and_then(|rest| rest.split_once(')'));
        let own = own.map_or("", |(own, _)| own);
        let extra = known
            .iter()
            .chain(&[(ASCII, 'a')])
            .filter(|(_, letter)| own.chars().all(char::is_alphabetic) && own.contains(*letter))
            .fold(0, |all, (flag, _)| all | flag);
        let flags = flags | extra | if flags & ASCII == 0 { UNICODE } else { 0 };
        let body = in_rust(text, flags & MULTILINE != 0, flags & ASCII != 0);
        // A comment of a pattern with `VERBOSE` ends with its line.
        let end = if flags & VERBOSE == 0 { "" } else { "\n" };
        let make = |before: &str, after: &str| {
            RegexBuilder::new(&format!("{set}{before}(?:{body}{end}){after}"))
                .backtrack_limit(MOST_STEPS)
                .build()
                .map_err(|error| wrong(&error.to_string(), text, None))
        };
        Ok(Self {
            source: source.clone(),
            flags,
            anywhere: make("", "")?,
            start: make(r"\G", "")?,
            whole: make(r"\G", r"\z")?,
        })
    }

    fn regex(&self, fit: Fit) -> &Regex {
        match fit {
            Fit::Anywhere => &self.anywhere,
            Fit::Start => &self.start,
            Fit::Whole => &self.whole,
        }
    }
}

/// The byte where a letter begins. Python counts letters.
fn byte_of(text: &str, letter: i64) -> usize {
    let letter = usize::try_from(letter).unwrap_or_default();
    if text.is_ascii() {
        return letter.min(text.len());
    }
    let mut places = text.char_indices().map(|(place, _)| place);
    places.nth(letter).unwrap_or(text.len())
}

fn letter_of(text: &str, byte: usize) -> usize {
    text[..byte].chars().count()
}

/// The text of a call and the part of it that the search takes.
struct Given {
    text: Arc<str>,
    from: i64,
    until: Option<i64>,
}

impl Given {
    fn read(args: &Args, place: usize) -> Result<Self> {
        let value = args
            .given(place, "string")
            .ok_or_else(|| type_error("missing required argument 'string' (pos 1)"))?;
        let text = text_of(value).ok_or_else(|| {
            type_error(match value {
                Val::Bytes(_) => "cannot use a string pattern on a bytes-like object".to_owned(),
                _ => format!(
                    "expected string or bytes-like object, got '{}'",
                    class_name(value)
                ),
            })
        })?;
        Ok(Self {
            text: text.into(),
            from: args.whole(place + 1, "pos")?.unwrap_or_default().max(0),
            until: args.whole(place + 2, "endpos")?,
        })
    }

    /// The part up to the end of the search, and the byte where the search begins.
    fn part(&self) -> (&str, usize) {
        let end = self
            .until
            .map_or(self.text.len(), |until| byte_of(&self.text, until));
        let part = &self.text[..end];
        (part, byte_of(part, self.from))
    }
}

fn failed(error: &fancy_regex::Error) -> Error {
    Error::new("builtins:RuntimeError", error.to_string())
}

fn find(pattern: &Arc<Pattern>, given: &Given, fit: Fit) -> Result<Option<Match>> {
    let (part, from) = given.part();
    if given.from > i64::try_from(part.len()).unwrap_or(i64::MAX) {
        return Ok(None);
    }
    let found = pattern
        .regex(fit)
        .captures_from_pos(part, from)
        .map_err(|error| failed(&error))?;
    Ok(found.map(|found| Match::new(pattern, given, &found)))
}

/// All fits, one behind the other.
fn all(pattern: &Arc<Pattern>, given: &Given) -> Result<Vec<Match>> {
    let (part, from) = given.part();
    let (mut found, mut at) = (Vec::new(), Some(from));
    while let Some(from) = at {
        let next = pattern.anywhere.captures_from_pos(part, from);
        let Some(next) = next.map_err(|error| failed(&error))? else {
            break;
        };
        let next = Match::new(pattern, given, &next);
        let place = next.whole();
        found.push(next);
        at = if place.is_empty() {
            let letter = part[place.end..].chars().next();
            letter.map(|letter| place.end + letter.len_utf8())
        } else {
            Some(place.end)
        };
    }
    Ok(found)
}

/// `re.Match`.
struct Match {
    pattern: Arc<Pattern>,
    text: Arc<str>,
    from: i64,
    until: Option<i64>,
    groups: Vec<Option<Range<usize>>>,
}

impl Match {
    fn new(pattern: &Arc<Pattern>, given: &Given, found: &Captures<'_, str>) -> Self {
        let groups = found.iter().map(|group| Some(group?.range())).collect();
        Self {
            pattern: Arc::clone(pattern),
            text: Arc::clone(&given.text),
            from: given.from,
            until: given.until,
            groups,
        }
    }

    fn whole(&self) -> Range<usize> {
        self.groups.first().cloned().flatten().unwrap_or_default()
    }

    /// A group by its number or its name.
    fn number(&self, group: &Val) -> Result<usize> {
        let number = match text_of(group) {
            Some(name) => self
                .pattern
                .anywhere
                .capture_names()
                .position(|known| known == Some(&name)),
            None => int_of(group).and_then(|number| usize::try_from(number).ok()),
        };
        number
            .filter(|number| *number < self.groups.len())
            .ok_or_else(|| Error::new("builtins:IndexError", "no such group"))
    }

    fn group(&self, number: usize) -> Option<&str> {
        Some(&self.text[self.groups.get(number)?.clone()?])
    }

    fn value(&self, number: usize, default: &Val) -> Val {
        self.group(number)
            .map_or_else(|| default.clone(), Val::from)
    }

    fn span(&self, group: Option<&Val>) -> Result<(Val, Val)> {
        let number = group.map_or(Ok(0), |group| self.number(group))?;
        let letter = |byte| Val::from(letter_of(&self.text, byte) as i128);
        Ok(match self.groups[number].clone() {
            Some(place) => (letter(place.start), letter(place.end)),
            None => (Val::from(-1), Val::from(-1)),
        })
    }

    /// The new text of `sub`, with `\1` and `\g<name>`.
    fn expand(&self, template: &str) -> Result<String> {
        let mut done = String::new();
        let mut letters = template.char_indices().peekable();
        let mut at_start = 0;
        while let Some((place, letter)) = letters.next() {
            if letter != '\\' {
                done.push(letter);
                continue;
            }
            let shown = letter_of(template, place);
            let missing = |text: &str, place| wrong(text, template, Some(place));
            let Some((_, next)) = letters.next() else {
                return Err(missing("bad escape (end of pattern)", shown));
            };
            let number = match next {
                'g' => {
                    let rest = &template[place + 2..];
                    let name = rest
                        .strip_prefix('<')
                        .ok_or_else(|| missing("missing <", shown + 2))?;
                    let (name, _) = name
                        .split_once('>')
                        .ok_or_else(|| missing("missing >, unterminated name", shown + 3))?;
                    at_start = place + 4 + name.len();
                    name.parse::<usize>().map_or_else(
                        |_| {
                            self.number(&name.into()).map_err(|_| {
                                Error::new(
                                    "builtins:IndexError",
                                    format!("unknown group name '{name}'"),
                                )
                            })
                        },
                        Ok,
                    )?
                }
                '1'..='9' => {
                    let mut number = next as usize - '0' as usize;
                    if let Some((_, digit)) = letters.next_if(|(_, letter)| letter.is_ascii_digit())
                    {
                        number = number * 10 + digit as usize - '0' as usize;
                    }
                    number
                }
                '0' => {
                    done.push('\0');
                    continue;
                }
                'n' | 't' | 'r' | 'a' | 'b' | 'f' | 'v' => {
                    done.push(match next {
                        'n' => '\n',
                        't' => '\t',
                        'r' => '\r',
                        'a' => '\x07',
                        'b' => '\x08',
                        'f' => '\x0c',
                        _ => '\x0b',
                    });
                    continue;
                }
                '\\' => {
                    done.push('\\');
                    continue;
                }
                other if other.is_ascii_alphabetic() => {
                    return Err(missing(&format!("bad escape \\{other}"), shown));
                }
                other => {
                    done.extend(['\\', other]);
                    continue;
                }
            };
            while letters.next_if(|(place, _)| *place < at_start).is_some() {}
            if number >= self.groups.len() {
                let text = format!("invalid group reference {number}");
                return Err(missing(&text, shown + 1 + usize::from(next == 'g') * 2));
            }
            done += self.group(number).unwrap_or_default();
        }
        Ok(done)
    }
}

impl Object for Match {
    fn class(&self) -> &'static str {
        "re:Match"
    }

    fn get(&self, name: &str) -> Option<Val> {
        let count = || Val::from(self.text.chars().count() as i128);
        let last = || {
            (1..self.groups.len())
                .filter(|number| self.groups[*number].is_some())
                .max_by_key(|number| {
                    let place = self.groups[*number].clone().unwrap_or_default();
                    (place.end, std::cmp::Reverse(*number))
                })
        };
        Some(match name {
            "string" => Val::Text(Arc::clone(&self.text)),
            "re" => Val::Object(self.pattern.clone()),
            "pos" => self.from.into(),
            "endpos" => self.until.map_or_else(count, Val::from),
            "lastindex" => last().map_or(Val::None, |number| Val::from(number as i128)),
            "lastgroup" => {
                let name = self.pattern.anywhere.capture_names().nth(last()?).flatten();
                name.map_or(Val::None, Val::from)
            }
            _ => return None,
        })
    }

    fn has(&self, name: &str) -> bool {
        [
            "__getitem__",
            "end",
            "expand",
            "group",
            "groupdict",
            "groups",
            "span",
            "start",
        ]
        .contains(&name)
    }

    fn repr(&self) -> Option<String> {
        let (start, end) = self.span(None).ok()?;
        let text = Val::from(self.group(0)?).repr();
        Some(format!(
            "<re.Match object; span=({}, {}), match={text}>",
            start.repr(),
            end.repr()
        ))
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, args: Args, _: &'a World) -> BoxFuture<'a, Result> {
        let work = || {
            let default = || args.given(0, "default").cloned().unwrap_or_default();
            let first = args.items.first();
            Ok(match name {
                "group" => match args.items.as_slice() {
                    [] => self.value(0, &Val::None),
                    [group] => self.value(self.number(group)?, &Val::None),
                    all => {
                        let all: Result<Vec<_>> = all
                            .iter()
                            .map(|group| Ok(self.value(self.number(group)?, &Val::None)))
                            .collect();
                        Val::tuple(all?)
                    }
                },
                "__getitem__" => self.value(self.number(args.need(0, "group")?)?, &Val::None),
                "groups" => {
                    let default = default();
                    Val::tuple((1..self.groups.len()).map(|number| self.value(number, &default)))
                }
                "groupdict" => {
                    let default = default();
                    let names = self.pattern.anywhere.capture_names().enumerate();
                    names
                        .filter_map(|(number, name)| {
                            Some((name?.to_owned(), self.value(number, &default)))
                        })
                        .collect()
                }
                "span" => {
                    let (start, end) = self.span(first)?;
                    Val::tuple([start, end])
                }
                "start" => self.span(first)?.0,
                "end" => self.span(first)?.1,
                "expand" => self.expand(args.text(0, "template")?)?.into(),
                _ => return Err(Error::no_field(self.class(), name)),
            })
        };
        Box::pin(std::future::ready(work()))
    }
}

/// `pattern.sub(new, text, count)`, where `new` is a text or a function. The number tells how often it did it.
async fn replace(pattern: &Arc<Pattern>, args: &Args, world: &World) -> Result<(String, usize)> {
    let new = args.need(0, "repl")?;
    let given = Given {
        from: 0,
        until: None,
        ..Given::read(args, 1)?
    };
    let count = usize::try_from(args.whole(2, "count")?.unwrap_or_default()).unwrap_or_default();
    let (mut done, mut at, mut times) = (String::new(), 0, 0);
    if let Some(template) = new.text() {
        // Python finds a mistake in the new text also when nothing fits.
        let empty = Match {
            pattern: Arc::clone(pattern),
            text: "".into(),
            from: 0,
            until: None,
            groups: vec![Some(0..0); pattern.anywhere.captures_len()],
        };
        empty.expand(template)?;
    }
    for found in all(pattern, &given)? {
        if count > 0 && times == count {
            break;
        }
        times += 1;
        let place = found.whole();
        done += &given.text[at..place.start];
        done += &if let Some(template) = text_of(new) {
            found.expand(&template)?
        } else {
            let value = world
                .call(new, "__call__", Args::new([Val::object(found)]))
                .await?;
            match text_of(&value) {
                Some(text) => text,
                None if value.is_none() => String::new(),
                None => {
                    return Err(type_error(format!(
                        "sequence item 1: expected str instance, {} found",
                        class_name(&value)
                    )));
                }
            }
        };
        at = place.end;
    }
    Ok((done + &given.text[at..], times))
}

impl Object for Pattern {
    fn class(&self) -> &'static str {
        "re:Pattern"
    }

    fn get(&self, name: &str) -> Option<Val> {
        Some(match name {
            "pattern" => self.source.clone(),
            "flags" => self.flags.into(),
            "groups" => Val::from(self.anywhere.captures_len() as i128 - 1),
            "groupindex" => {
                let names = self.anywhere.capture_names().enumerate();
                names
                    .filter_map(|(number, name)| {
                        Some((name?.to_owned(), Val::from(number as i128)))
                    })
                    .collect()
            }
            _ => return None,
        })
    }

    fn has(&self, name: &str) -> bool {
        [
            "findall",
            "finditer",
            "fullmatch",
            "match",
            "search",
            "split",
            "sub",
            "subn",
        ]
        .contains(&name)
    }

    fn key(&self) -> Option<Val> {
        Some(Val::tuple([
            "re:Pattern".into(),
            self.source.clone(),
            self.flags.into(),
        ]))
    }

    fn repr(&self) -> Option<String> {
        let known = [
            (ASCII, "re.ASCII"),
            (IGNORECASE, "re.IGNORECASE"),
            (MULTILINE, "re.MULTILINE"),
            (DOTALL, "re.DOTALL"),
            (VERBOSE, "re.VERBOSE"),
        ];
        let names: Vec<_> = known
            .iter()
            .filter(|(flag, _)| self.flags & flag != 0)
            .map(|(_, name)| *name)
            .collect();
        let source: String = self.source.repr().chars().take(200).collect();
        Some(if names.is_empty() {
            format!("re.compile({source})")
        } else {
            format!("re.compile({source}, {})", names.join("|"))
        })
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let one = |fit| {
                let found = find(&self, &Given::read(&args, 0)?, fit)?;
                Ok(found.map_or(Val::None, Val::object))
            };
            Ok(match name {
                "search" => return one(Fit::Anywhere),
                "match" => return one(Fit::Start),
                "fullmatch" => return one(Fit::Whole),
                "finditer" => over(
                    all(&self, &Given::read(&args, 0)?)?
                        .into_iter()
                        .map(Val::object)
                        .collect(),
                ),
                "findall" => {
                    let empty = Val::from("");
                    let found = all(&self, &Given::read(&args, 0)?)?;
                    let one = |found: Match| match found.groups.len() {
                        1 => found.value(0, &empty),
                        2 => found.value(1, &empty),
                        count => Val::tuple((1..count).map(|number| found.value(number, &empty))),
                    };
                    found.into_iter().map(one).collect()
                }
                "split" => {
                    let given = Given {
                        from: 0,
                        until: None,
                        ..Given::read(&args, 0)?
                    };
                    let most = args.whole(1, "maxsplit")?.unwrap_or_default();
                    let most = usize::try_from(most).unwrap_or_default();
                    let (mut parts, mut at) = (Vec::new(), 0);
                    for (count, found) in all(&self, &given)?.into_iter().enumerate() {
                        if most > 0 && count == most {
                            break;
                        }
                        let place = found.whole();
                        parts.push(Val::from(&given.text[at..place.start]));
                        parts.extend(
                            (1..found.groups.len()).map(|number| found.value(number, &Val::None)),
                        );
                        at = place.end;
                    }
                    parts.push(Val::from(&given.text[at..]));
                    parts.into_iter().collect()
                }
                "sub" => replace(&self, &args, world).await?.0.into(),
                "subn" => {
                    let (text, count) = replace(&self, &args, world).await?;
                    Val::tuple([text.into(), Val::from(count as i128)])
                }
                _ => return Err(Error::no_field(self.class(), name)),
            })
        })
    }
}

/// A pattern of a call, from the list of the known ones.
fn pattern(value: &Val, flags: i64) -> Result<Arc<Pattern>> {
    type Known = HashMap<(String, i64), Arc<Pattern>>;
    static KNOWN: LazyLock<Mutex<Known>> = LazyLock::new(Mutex::default);
    if let Some(pattern) = value.as_object::<Pattern>() {
        if flags != 0 {
            return Err(value_error(
                "cannot process flags argument with a compiled pattern",
            ));
        }
        return Ok(pattern);
    }
    let key = (value.to_text(), flags);
    if let Some(known) = lock(&KNOWN)
        .get(&key)
        .filter(|known| known.source.is_equal(value))
    {
        return Ok(Arc::clone(known));
    }
    let made = Arc::new(Pattern::new(value, flags)?);
    lock(&KNOWN).insert(key, Arc::clone(&made));
    Ok(made)
}

fn compile(args: &Args) -> Result<Val> {
    let flags = args.whole(1, "flags")?.unwrap_or_default();
    Ok(Val::Object(pattern(
        args.need(0, "pattern")?,
        flags & !UNICODE,
    )?))
}

/// `re.search(pattern, text, flags)` and the others. `flags` is the place of the flags.
async fn with(method: &str, flags: usize, args: Args, world: &World) -> Result {
    let set = args.whole(flags, "flags")?.unwrap_or_default();
    let pattern = Val::Object(pattern(args.need(0, "pattern")?, set & !UNICODE)?);
    let mut args = args;
    args.items.truncate(flags);
    if !args.items.is_empty() {
        args.items.remove(0);
    }
    args.named
        .retain(|(name, _)| name != "flags" && name != "pattern");
    world.call(&pattern, method, args).await
}

fn escape(args: &Args) -> Result<String> {
    let text = args.text(0, "pattern")?;
    let is_plain = |letter: char| {
        !r"()[]{}?*+-|^$\.&~# ".contains(letter) && !"\t\n\r\x0b\x0c".contains(letter)
    };
    let letters = text.chars().flat_map(|letter| {
        (!is_plain(letter))
            .then_some('\\')
            .into_iter()
            .chain([letter])
    });
    Ok(letters.collect())
}

pub(crate) static NAMES: Names = &[
    ("re:compile", quick!(compile)),
    (
        "re:search",
        calls!(async |args, world| with("search", 2, args, world).await),
    ),
    (
        "re:match",
        calls!(async |args, world| with("match", 2, args, world).await),
    ),
    (
        "re:fullmatch",
        calls!(async |args, world| with("fullmatch", 2, args, world).await),
    ),
    (
        "re:findall",
        calls!(async |args, world| with("findall", 2, args, world).await),
    ),
    (
        "re:finditer",
        calls!(async |args, world| with("finditer", 2, args, world).await),
    ),
    (
        "re:split",
        calls!(async |args, world| with("split", 3, args, world).await),
    ),
    (
        "re:sub",
        calls!(async |args, world| with("sub", 4, args, world).await),
    ),
    (
        "re:subn",
        calls!(async |args, world| with("subn", 4, args, world).await),
    ),
    ("re:escape", quick!(escape)),
    ("re:Pattern", class!(&[], quickly!(compile))),
    ("re:Match", class!(&[], quickly!(compile))),
    ("re:PatternError", Native::Error(&["builtins:Exception"])),
    ("re:error", Native::Same("re:PatternError")),
    ("re:IGNORECASE", value!(IGNORECASE)),
    ("re:I", value!(IGNORECASE)),
    ("re:MULTILINE", value!(MULTILINE)),
    ("re:M", value!(MULTILINE)),
    ("re:DOTALL", value!(DOTALL)),
    ("re:S", value!(DOTALL)),
    ("re:UNICODE", value!(UNICODE)),
    ("re:U", value!(UNICODE)),
    ("re:VERBOSE", value!(VERBOSE)),
    ("re:X", value!(VERBOSE)),
    ("re:ASCII", value!(ASCII)),
    ("re:A", value!(ASCII)),
];
