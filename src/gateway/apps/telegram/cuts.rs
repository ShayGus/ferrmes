//! Cuts a long text for Telegram so that bold and other styles go on in the next message. It is all of
//! `telegram_chunking.py` of Hermes.
//!
//! A cut can fall inside `*bold*`. Telegram refuses such a half. So the first message ends the style, and the next
//! one opens it again. All places are bytes.

use std::{collections::HashSet, iter};

use super::markdown::{is_sign, to_telegram};
use crate::gateway::{
    delivery::chunks::{COUNTS, Measure, messages},
    pattern::{Captures, Pattern, group, place},
    python::is_space,
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        macros::{flow, for_python, plain},
        values::{Object, Tuple},
    },
};

/// Room for the signs that a cut adds.
const ROOM: i64 = 20;
const CUT: &str = "gateway.platforms.base:BasePlatformAdapter.truncate_message";
const NEEDS: &[&str] = &[CUT, COUNTS[0], COUNTS[1]];

static NUMBER: Pattern = Pattern::new(r" \((\d+)/(\d+)\)$", "");
static NUMBER_ON_FENCE: Pattern =
    Pattern::new(r"^``` (?P<indicator>(?:\\)?\(\d+/\d+(?:\\)?\))$", "m");
static LINK: Pattern = Pattern::new(
    r"\[(?:\\.|`(?:\\.|[^`\\])*`|[^\]\\`])*\]\((?:\\.|[^)\\])*\)",
    "",
);
static QUOTE: Pattern = Pattern::new(r"(?:\*\*)?>+", "");
static RAW_CODE: Pattern = Pattern::new(r"```[\s\S]*?(?:```|$)|`[^`\n]*`", "");
static RAW_MARK: Pattern = Pattern::new(r"\*+|~~|\|\||\n", "");

pub(super) const RULES: &[Rule] = &[
    plain!(
        "plugins.platforms.telegram.telegram_chunking:separate_chunk_indicator_from_fence",
        &[],
        |call, text: String| with_free_number(&text)
    ),
    plain!(
        "plugins.platforms.telegram.telegram_chunking:open_mdv2_entities",
        &[],
        |call, text: String| open_marks(&text)
    ),
    Rule::plain(
        "plugins.platforms.telegram.telegram_chunking:split_formatted_mdv2",
        NEEDS,
        |call| {
            let (text, most): (String, i64) = (call.get("formatted")?, call.get("max_length")?);
            Answer::of(&formatted(&text, most, measure(call)?))
        },
    ),
    flow!(
        "plugins.platforms.telegram.telegram_chunking:split_raw_carrying_emphasis",
        NEEDS,
        |call, content: String, max_length: i64| async {
            let measure = measure(call).ok_or_else(for_python)?;
            let formatted_size = Live::optional(call, "formatted_len");
            let form = formatted_size
                .as_ref()
                .map_or(FormSize::Unknown, FormSize::Python);
            let items = raw(&content, max_length, measure, form).await?;
            Ok(Tuple { items })
        }
    ),
];

/// How the app counts, when it cuts with the function of Hermes.
fn measure(call: &Call) -> Option<Measure> {
    let is_known = call.get::<Object>("truncate")? == call.need::<Object>(CUT)?;
    is_known.then(|| Measure::of(call, "len_fn")).flatten()
}

/// The number of a message, such as `(1/3)`, gets its own line after the end of a block of code.
pub(super) fn with_free_number(text: &str) -> String {
    NUMBER_ON_FENCE.replace(text, |found| {
        let number = found.name("indicator").map_or("", |number| number.as_str());
        format!("```\n{number}")
    })
}

/// A message for Telegram without its number, and the two parts of the number.
fn split_number(message: &str) -> (&str, Option<(&str, &str)>) {
    let Some(found) = NUMBER.first_from(message, 0) else {
        return (message, None);
    };
    let number = |index| group(&found, index).unwrap_or_default();
    (
        &message[..place(&found).start],
        Some((number(1), number(2))),
    )
}

/// The message with the signs that its number needs in the form of Telegram.
pub(super) fn with_safe_number(message: &str) -> String {
    let (text, number) = split_number(message);
    let number = number.map_or_else(String::new, |(part, all)| format!(r" \({part}/{all}\)"));
    with_free_number(&(text.to_owned() + &number))
}

/// The message without its number.
pub(super) fn without_number(message: &str) -> &str {
    split_number(message).0
}

/// The styles that are open at the end of a text in the form of Telegram, the outer one first.
fn open_marks(text: &str) -> Vec<&'static str> {
    const MARKS: [&str; 5] = ["||", "__", "*", "_", "~"];
    let (mut at, mut open, mut can_open) = (0, Vec::new(), false);
    while at < text.len() {
        let rest = &text[at..];
        let skipped = without_style(text, at);
        if skipped != at {
            at = skipped;
            continue;
        }
        if (at == 0 || text[..at].ends_with('\n'))
            && let Some(quote) = QUOTE.fits_at(text, at)
        {
            can_open |= rest.starts_with('*');
            at = place(&quote).end;
            continue;
        }
        // A `||` at the end of a line ends a quote that a person can open.
        if can_open
            && let Some(after) = rest.strip_prefix("||")
            && (after.is_empty() || after.starts_with('\n'))
            && open.last() != Some(&"||")
        {
            can_open = false;
            at += 2;
            continue;
        }
        let Some(mark) = MARKS.into_iter().find(|mark| rest.starts_with(mark)) else {
            at += rest.chars().next().map_or(1, char::len_utf8);
            continue;
        };
        if open.last() == Some(&mark) {
            open.pop();
        } else {
            open.push(mark);
        }
        at += mark.len();
    }
    open
}

/// The place after the letter with a `\`, the code or the link that begins here, or the same place.
fn without_style(text: &str, at: usize) -> usize {
    let rest = &text[at..];
    let end = if let Some(after) = rest.strip_prefix('\\') {
        1 + after.chars().next().map_or(1, char::len_utf8)
    } else if let Some(code) = rest.strip_prefix("```") {
        code.find("```").map_or(rest.len(), |end| end + 6)
    } else if rest.starts_with('`') {
        let (mut end, bytes) = (1, rest.as_bytes());
        while end < bytes.len() && bytes[end] != b'`' {
            end += if bytes[end] == b'\\' { 2 } else { 1 };
        }
        end + 1
    } else if rest.starts_with('[') {
        LINK.fits_at(text, at).map_or(0, |link| place(&link).len())
    } else {
        0
    };
    (at + end).min(text.len())
}

/// Closes the styles that are open at the end of each message, and opens them in the next one.
fn carry(
    messages: &[String],
    marks: impl Fn(usize, &str) -> Vec<&'static str>,
    is_raw: bool,
) -> Vec<String> {
    let (mut result, mut start) = (Vec::with_capacity(messages.len()), String::new());
    let last = messages.len().saturating_sub(1);
    for (index, message) in messages.iter().enumerate() {
        let (text, number) = split_number(message);
        let mut body = std::mem::take(&mut start) + text;
        if index != last {
            let slashes = body.len() - body.trim_end_matches('\\').len();
            let has_half = !is_raw && slashes % 2 == 1; // the cut is between a `\` and its letter
            if has_half {
                body.pop();
            }
            let marks = marks(index, &body);
            start = marks.concat() + if has_half { "\\" } else { "" };
            body.extend(marks.into_iter().rev());
        }
        if let Some((part, all)) = number {
            let number = if is_raw {
                format!(" ({part}/{all})")
            } else {
                format!(r" \({part}/{all}\)")
            };
            body.push_str(&number);
        }
        result.push(body);
    }
    result
}

/// The messages for a text that already has the form of Telegram.
pub(super) fn formatted(text: &str, most: i64, measure: Measure) -> Vec<String> {
    let parts = messages(text, most, measure);
    if parts.len() <= 1 {
        return parts;
    }
    let with_marks = |parts: &[String]| carry(parts, |_, body| open_marks(body), false);
    let size = |text: &str| text.chars().count();
    let mut carried = with_marks(&parts);
    let has_marks = |(new, old): (&String, &String)| {
        let signs = if split_number(old).1.is_some() { 2 } else { 0 };
        size(new) != size(old) + signs
    };
    if carried.iter().zip(&parts).any(has_marks) {
        carried = with_marks(&messages(text, most - ROOM, measure));
    }
    carried.iter().map(|part| with_free_number(part)).collect()
}

/// A sign of a style in normal Markdown, or a place where styles end.
#[derive(Clone, Copy)]
enum Sign {
    /// `~~` or `||`.
    Pair(&'static str),
    Stars {
        count: usize,
        opens: bool,
        ends: bool,
    },
    Line {
        ends_paragraph: bool,
    },
    Cut,
}

/// The signs outside of code. A sign with a `\` is a letter.
fn signs(text: &str) -> Vec<Sign> {
    let hidden = |code: &Captures<'_>| {
        let code = place(code);
        text[code]
            .bytes()
            .map(|byte| if byte == b'\n' { '\n' } else { ' ' })
            .collect()
    };
    let text = RAW_CODE.replace(text, hidden);
    let mut signs = Vec::new();
    for found in RAW_MARK.all(&text) {
        let place = place(&found);
        let (before, after) = (&text[..place.start], &text[place.end..]);
        let slashes = before.len() - before.trim_end_matches('\\').len();
        let is_letter = slashes % 2 == 1;
        let sign = match &text[place.clone()] {
            "\n" => Sign::Line {
                ends_paragraph: after.starts_with('\n'),
            },
            "~~" if !is_letter => Sign::Pair("~~"),
            "||" if !is_letter => Sign::Pair("||"),
            stars if stars.starts_with('*') && (!is_letter || stars.len() > 1) => {
                let is_text = |letter: Option<char>| letter.is_some_and(|letter| !is_space(letter));
                let before = if is_letter {
                    Some('*')
                } else {
                    before.chars().next_back()
                };
                Sign::Stars {
                    count: stars.len() - usize::from(is_letter),
                    opens: is_text(after.chars().next()),
                    ends: is_text(before),
                }
            }
            _ => continue,
        };
        signs.push(sign);
    }
    signs
}

/// The white space between the messages, which the cuts removed. It is a line break where a message is not found.
fn gaps<'t>(text: &'t str, parts: &[&str]) -> Vec<&'t str> {
    let mut at = 0;
    let parts = parts.split_last().map_or(&[][..], |(_, parts)| parts);
    let gap = |part: &&str| {
        let head = match part.split_once('\n') {
            Some((_, rest)) if part.starts_with("```") => rest,
            _ => part,
        };
        let short = [*part, head].map(|part| part.strip_suffix("\n```"));
        let forms = [Some(*part), Some(head), short[0], short[1]];
        let Some(part) = forms
            .into_iter()
            .flatten()
            .find(|part| text[at..].starts_with(part))
        else {
            return "\n";
        };
        let rest = &text[at + part.len()..];
        let gap = &rest[..rest.len() - rest.trim_start_matches(is_space).len()];
        at += part.len() + gap.len();
        gap
    };
    parts.iter().map(gap).collect()
}

/// For each cut the styles that are open there and that the rest of the text ends, the outer one first.
fn open_at_cuts(parts: &[&str], gaps: &[&str]) -> Vec<Vec<&'static str>> {
    enum Step {
        Open(&'static str),
        Close,
        Cut,
    }
    struct Open {
        mark: &'static str,
        step: usize,
        line: usize,
        paragraph: usize,
    }
    let (mut steps, mut open, mut closed) = (Vec::new(), Vec::<Open>::new(), HashSet::new());
    let (mut line, mut paragraph) = (0, 0);
    let ends = gaps.iter().map(Some).chain(iter::repeat(None));
    let all = parts.iter().zip(ends).flat_map(|(part, gap)| {
        let mut signs = signs(part);
        if let Some(gap) = gap {
            if gap.contains('\n') {
                signs.push(Sign::Line {
                    ends_paragraph: gap.contains("\n\n"),
                });
            }
            signs.push(Sign::Cut);
        }
        signs
    });
    for sign in all {
        let (mark, opens, ends) = match sign {
            Sign::Line { ends_paragraph } => {
                line += 1;
                paragraph += usize::from(ends_paragraph);
                continue;
            }
            Sign::Cut => {
                steps.push(Step::Cut);
                continue;
            }
            Sign::Pair(mark) => (mark, true, true),
            Sign::Stars { opens, ends, .. } => ("*", opens, ends),
        };
        while open
            .pop_if(|open| {
                if open.mark == "**" {
                    open.paragraph != paragraph
                } else {
                    open.line != line
                }
            })
            .is_some()
        {}
        let size = if let Sign::Stars { count, .. } = sign {
            count
        } else {
            mark.len()
        };
        let mut left = size;
        while ends
            && let Some(last) =
                open.pop_if(|open| open.mark.starts_with(mark) && open.mark.len() <= left)
        {
            closed.insert(last.step);
            left -= last.mark.len();
            steps.push(Step::Close);
        }
        if left == size && opens {
            let marks = match mark {
                "*" => [vec!["**"; size / 2], vec!["*"; size % 2]].concat(),
                mark => vec![mark],
            };
            for mark in marks {
                open.push(Open {
                    mark,
                    step: steps.len(),
                    line,
                    paragraph,
                });
                steps.push(Step::Open(mark));
            }
        }
    }
    let (mut plan, mut open) = (Vec::new(), Vec::new());
    for (index, step) in steps.iter().enumerate() {
        match step {
            Step::Cut => plan.push(open.clone()),
            Step::Close => _ = open.pop(),
            Step::Open(mark) if closed.contains(&index) => open.push(*mark),
            Step::Open(_) => {}
        }
    }
    plan
}

/// How large a text is in the form of Telegram.
#[derive(Clone, Copy)]
pub(super) enum FormSize<'l, 'a> {
    /// The text goes out as it is.
    Unknown,
    /// A function of Python knows it.
    Python(&'l Live<'a>),
    Telegram(&'l Live<'a>),
}

impl FormSize<'_, '_> {
    async fn of(self, text: &str, measure: Measure) -> Result<i64, HermesError> {
        match self {
            Self::Unknown => Ok(0),
            Self::Python(size) => size.call("", [text]).await,
            Self::Telegram(near) => Ok(measure.size(&to_telegram(near, text).await?)),
        }
    }
}

/// The messages for a text in normal Markdown: as the cut makes them, and with their styles.
///
/// The form of Telegram needs more signs, so a message can become too long. Then the cut takes less text.
pub(super) async fn raw(
    text: &str,
    most: i64,
    measure: Measure,
    form: FormSize<'_, '_>,
) -> Result<(Vec<String>, Vec<String>), HermesError> {
    let with_marks = |parts: &[String]| {
        if parts.len() <= 1 {
            return parts.to_vec();
        }
        let texts: Vec<&str> = parts.iter().map(|part| split_number(part).0).collect();
        let plan = open_at_cuts(&texts, &gaps(text, &texts));
        carry(parts, |index, _| plan[index].clone(), true)
    };
    let mut parts = messages(text, most, measure);
    let mut carried = with_marks(&parts);
    let mut limit = if carried == parts { most } else { most - ROOM };
    // A cut goes back to a space, so a smaller limit can give the same messages again.
    for _ in 0..16 {
        if limit != most {
            parts = messages(text, limit, measure);
            carried = with_marks(&parts);
        }
        let mut largest = 0;
        for part in carried
            .iter()
            .filter(|_| !matches!(form, FormSize::Unknown))
        {
            let signs = part.chars().filter(|letter| is_sign(*letter)).count();
            if measure.size(part) + i64::try_from(signs).unwrap_or(i64::MAX) > most {
                largest = form.of(part, measure).await?.max(largest);
            }
        }
        if largest <= most {
            break;
        }
        limit = (limit - 1)
            .min((limit * (most - ROOM)).div_euclid(largest))
            .max(1);
    }
    Ok((parts, carried))
}
