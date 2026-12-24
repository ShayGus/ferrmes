//! Telegram text without its signs: for a message that Telegram refuses with them, and for the text that a later
//! answer quotes.

use crate::gateway::{
    pattern::{Pattern, group, place},
    python::is_space,
    rules::{Rule, macros::plain},
};

static CODE: Pattern = Pattern::new(r"```.*?(?:```|\Z)|`[^`\n]*`", "s");
static ESCAPED: Pattern = Pattern::new(r"\\([_*\[\]()~`>#\+\-=|{}.!\\])", "");
static ESCAPED_IN_CODE: Pattern = Pattern::new(r"\\([`\\])", "");
/// Bold comes before the bold of Telegram. A `_` in a name stays.
static STYLES: [Pattern; 5] = [
    Pattern::new(r"\*\*([^*]+)\*\*", ""),
    Pattern::new(r"\*([^*]+)\*", ""),
    Pattern::new(r"(?<!\w)_([^_]+)_(?!\w)", ""),
    Pattern::new("~([^~]+)~", ""),
    Pattern::new(r"\|\|([^|]+)\|\|", ""),
];

pub(super) const RULES: &[Rule] = &[
    plain!(
        "plugins.platforms.telegram.telegram_split:_strip_mdv2",
        &[],
        |call, text: String| plain(&text)
    ),
    plain!(
        "plugins.platforms.telegram.telegram_split:quotable_text",
        &[],
        |call, text: Option<String>, mdv2: bool| quotable(&text.unwrap_or_default(), mdv2)
    ),
    plain!(
        "plugins.platforms.telegram.telegram_outbound:is_visually_empty",
        &[],
        |call, text: Option<String>| text.is_none_or(|text| shows_nothing(&text))
    ),
];

fn inner(pattern: &Pattern, text: &str) -> String {
    pattern.replace(text, |found| group(found, 1).unwrap_or_default().to_owned())
}

/// The text without the signs of its styles.
pub(super) fn plain(text: &str) -> String {
    let text = inner(&ESCAPED, text);
    STYLES.iter().fold(text, |text, style| inner(style, &text))
}

/// The text of a message as a person can quote it. Code stays as it is.
pub(super) fn quotable(text: &str, has_telegram_form: bool) -> String {
    let (mut result, mut done) = (String::with_capacity(text.len()), 0);
    for code in CODE.all(text).map(|found| place(&found)) {
        result += &plain(&text[done..code.start]);
        let shown = &text[code.clone()];
        if has_telegram_form {
            result += &inner(&ESCAPED_IN_CODE, shown);
        } else {
            result += shown;
        }
        done = code.end;
    }
    result + &plain(&text[done..])
}

/// Whether a message with this text is an empty bubble. Some letters show nothing.
pub(super) fn shows_nothing(text: &str) -> bool {
    text.chars().all(|letter| {
        is_space(letter)
            || matches!(
                letter,
                '\u{200b}'..='\u{200f}'
                    | '\u{202a}'..='\u{202e}'
                    | '\u{2060}'..='\u{2064}'
                    | '\u{2066}'..='\u{2069}'
                    | '\u{feff}'
                    | '\u{ad}'
                    | '\u{180e}'
            )
    })
}
