//! What the answer of the model gives for the title of a chat.

use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
};

use encoding_rs::{Encoding, WINDOWS_1250, WINDOWS_1252, WINDOWS_1253, WINDOWS_1254};
use ferrmes_redact::python::{is_space, is_word, lines};
use ferrmes_types::Json;
use regex::Regex;
use serde_json::Value;
use unicode_general_category::{GeneralCategory, get_general_category};
use unicode_normalization::UnicodeNormalization as _;

use super::question::join_words;
use crate::gateway::{auxiliary::Choice, text::strip, thoughts::without_thoughts};

/// A longer title is an answer to the message.
const MOST_WORDS: usize = 12;
/// The same for a script without spaces between the words. A sentence can have fewer letters than a name.
const MOST_CJK_LETTERS: usize = 40;
const MOST_CJK_LETTERS_OF_SENTENCE: usize = 20;
const LONGEST_TITLE: usize = 80;
const QUOTES: [char; 2] = ['"', '\''];

/// The examples in the question to the model. A model with nothing to say can repeat one of them.
pub(super) const EXAMPLES: [&str; 2] = [
    "Fix login button on mobile",
    "Postgres connection pool exhaustion",
];
pub(super) const VAGUE_EXAMPLE: &str = "Code changes";
/// The title for a chat that has no subject yet.
pub(super) const GREETING: &str = "Friendly greeting";

/// The title in the answer to `message`. `None`: the answer has no title that a person can use.
///
/// Hermes: `generate_title` after the call.
pub(super) fn title(choice: &Choice, message: &str) -> Option<String> {
    let content = choice.message["content"].as_str().unwrap_or_default();
    let found = Some(in_text(content)).filter(|title| !title.is_empty());
    let found = found.unwrap_or_else(|| in_thoughts(&choice.message));
    let title = clean(&found, message);
    if title.is_none() && choice.finish_reason == "length" {
        tracing::warn!(
            target: "agent.title_generator",
            "Title generation ended with finish_reason=length before returning a usable title"
        );
    }
    title.filter(|title| !is_answer(&join_words(&found)) && !is_example(title))
}

/// Whether the title only says that there is no subject yet.
///
/// Hermes: `_is_provisional_greeting_title`.
pub(super) fn is_greeting(title: &str) -> bool {
    let words = bare(title);
    let greeting = GREETING.to_lowercase();
    words == greeting || words == format!("{greeting} in chat")
}

/// Hermes: `_is_prompt_example_echo`.
fn is_example(title: &str) -> bool {
    let words = bare(title);
    let mut examples = EXAMPLES.iter().chain([&VAGUE_EXAMPLE]);
    examples.any(|example| example.to_lowercase() == words)
}

/// The title in small letters, without the signs around it.
fn bare(title: &str) -> String {
    let is_sign = |letter: char| letter == '_' || !is_word(letter);
    title.trim_matches(is_sign).to_lowercase()
}

/// Hermes: `_extract_title_text`.
fn in_text(content: &str) -> String {
    let content = strip(content);
    let fenced = content
        .strip_prefix("```")
        .and_then(|rest| rest.strip_suffix("```"));
    let text = fenced.map_or(content, |inner| {
        strip(inner.strip_prefix("json").unwrap_or(inner))
    });
    if let Some(title) = in_json(text) {
        return title;
    }
    // The limit cut the answer, and a piece of JSON is no title.
    let is_cut = ["{\"", "[\"", "[{"]
        .iter()
        .any(|start| text.starts_with(start))
        || text.starts_with("```") && text.matches("```").count() % 2 == 1;
    if is_cut {
        return String::new();
    }
    let text = without_thoughts(text);
    let mut lines = lines(&text).map(strip);
    let line = lines.find(|line| !line.is_empty()).unwrap_or_default();
    strip(without_name(line).trim_matches(QUOTES)).to_owned()
}

/// Some models write the whole answer into their thoughts.
///
/// Hermes: `_title_from_reasoning`.
fn in_thoughts(message: &Value) -> String {
    let texts = ["reasoning_content", "reasoning"].iter();
    let texts = texts.filter_map(|field| message[field].as_str());
    let mut titles = texts.filter_map(|text| in_json(strip(text)));
    titles.find(|title| !title.is_empty()).unwrap_or_default()
}

/// Hermes: `_extract_json_title`.
fn in_json(text: &str) -> Option<String> {
    static FIELD: LazyLock<Option<Regex>> =
        LazyLock::new(|| Regex::new(r#""title"\s*:\s*"((?:[^"\\]|\\.)*)""#).ok());

    let text_of = |json: &Json| Some(strip(&json.to_text()?.to_string_lossy()).to_owned());
    let whole = Json::parse(text).ok().and_then(|json| json.get("title"));
    if let Some(title) = whole.as_ref().and_then(text_of) {
        return Some(title);
    }
    let field = FIELD.as_ref()?.captures(text)?;
    let words = field.get(1)?.as_str();
    let read = Json::parse(&format!("\"{words}\"")).ok();
    let read = read.as_ref().and_then(text_of);
    Some(read.unwrap_or_else(|| strip(words).to_owned()))
}

fn without_name(text: &str) -> &str {
    let name = text.get(.."title:".len());
    let has_name = name.is_some_and(|name| name.eq_ignore_ascii_case("title:"));
    if has_name {
        strip(&text["title:".len()..])
    } else {
        text
    }
}

/// Hermes: `_clean_title`.
fn clean(title: &str, message: &str) -> Option<String> {
    let typed = Typed::new(message);
    let title = typed.repair_letters(&typed.repair(title))?;
    let title = join_words(&title);
    let title = without_name(strip(title.trim_matches(QUOTES)));
    let title = title.trim_end_matches(['.', '!', ',', ';', ':']);
    if title.chars().count() > LONGEST_TITLE {
        const END: &str = "...";
        let start: String = title.chars().take(LONGEST_TITLE - END.len()).collect();
        return Some(format!("{}{END}", start.trim_end_matches(is_space)));
    }
    Some(title.to_owned()).filter(|title| !title.is_empty())
}

/// Hermes: `_is_answer_shaped`.
fn is_answer(title: &str) -> bool {
    const CJK: [(char, char); 8] = [
        ('\u{3000}', '\u{303f}'),
        ('\u{3040}', '\u{30ff}'),
        ('\u{3400}', '\u{4dbf}'),
        ('\u{4e00}', '\u{9fff}'),
        ('\u{ac00}', '\u{d7af}'),
        ('\u{fa0e}', '\u{fa29}'),
        ('\u{ff01}', '\u{ff9f}'),
        ('\u{20000}', '\u{33479}'),
    ];
    let text: String = title.nfkc().collect();
    let words = text.split(is_space).filter(|word| !word.is_empty());
    if words.count() > MOST_WORDS {
        return true;
    }
    let is_cjk = |letter: &char| {
        CJK.iter()
            .any(|(first, last)| (first..=last).contains(&letter))
    };
    let letters = title.nfc().filter(is_cjk).count();
    let mut signs = text.char_indices();
    let is_sentence = signs.any(|(place, sign)| match sign {
        '\u{3002}' | '!' | '?' | ',' => true,
        // A name such as `Node.js` ends no sentence.
        '.' => text[place + 1..].chars().next().is_none_or(is_space),
        _ => false,
    });
    letters > MOST_CJK_LETTERS || letters > MOST_CJK_LETTERS_OF_SENTENCE && is_sentence
}

/// A table of one byte for each letter. Python has no letter for a byte that no country uses, but the table of the web
/// has a control sign there.
struct CodePage([Option<char>; 128]);

impl CodePage {
    fn new(encoding: Option<&'static Encoding>) -> Self {
        let mut letters = [None; 128];
        for (byte, letter) in (0x80..=0xff_u8).zip(&mut letters) {
            *letter = match encoding {
                None => Some(char::from(byte)),
                Some(encoding) => encoding
                    .decode_without_bom_handling_and_without_replacement(&[byte])
                    .and_then(|text| text.chars().next())
                    .filter(|letter| !letter.is_control()),
            };
        }
        Self(letters)
    }

    /// Each letter with its byte.
    fn letters(&self) -> impl Iterator<Item = (char, u8)> {
        let letters = self.0.iter().zip(0x80..=0xff_u8);
        letters.filter_map(|(letter, byte)| Some(((*letter)?, byte)))
    }

    fn encode(&self, text: &str) -> Option<Vec<u8>> {
        let byte = |letter: char| match u8::try_from(letter) {
            Ok(byte) if byte.is_ascii() => Some(byte),
            _ => self
                .letters()
                .find(|(known, _)| *known == letter)
                .map(|(_, byte)| byte),
        };
        text.chars().map(byte).collect()
    }
}

/// The code pages in which the bytes of a text come back from a model, the most usual ones first. The last two are
/// only for single letters.
static CODE_PAGES: LazyLock<[CodePage; 5]> = LazyLock::new(|| {
    [
        CodePage::new(Some(WINDOWS_1252)),
        CodePage::new(Some(WINDOWS_1250)),
        CodePage::new(None),
        CodePage::new(Some(WINDOWS_1253)),
        CodePage::new(Some(WINDOWS_1254)),
    ]
});
const FOR_WHOLE_TEXT: usize = 3;

/// The bytes that show as this letter in one of the code pages.
static BYTES: LazyLock<HashMap<char, Vec<u8>>> = LazyLock::new(|| {
    let mut bytes = HashMap::<_, Vec<_>>::new();
    for (letter, byte) in CODE_PAGES.iter().flat_map(CodePage::letters) {
        let known = bytes.entry(letter).or_default();
        if !known.contains(&byte) {
            known.push(byte);
        }
    }
    bytes
});

/// The letters of the message that are not in ASCII, also as a small and as a capital letter. A repair can only give
/// letters that the person typed.
struct Typed(HashSet<char>);

impl Typed {
    fn new(message: &str) -> Self {
        let letters = message.chars().filter(|letter| !letter.is_ascii());
        let cases = letters.flat_map(|letter| {
            let cases = letter.to_uppercase().chain(letter.to_lowercase());
            cases.chain([letter])
        });
        Self(cases.collect())
    }

    /// Repairs a text whose UTF-8 bytes all came through one code page.
    ///
    /// Hermes: `_repair_mojibake`.
    fn repair(&self, text: &str) -> String {
        let mut repaired = CODE_PAGES[..FOR_WHOLE_TEXT].iter().filter_map(|page| {
            let repaired = String::from_utf8(page.encode(text)?).ok()?;
            let mut letters = repaired.chars();
            let is_typed = letters.all(|letter| letter.is_ascii() || self.0.contains(&letter));
            (repaired != text && is_typed).then_some(repaired)
        });
        repaired.next().unwrap_or_else(|| text.to_owned())
    }

    /// Repairs single letters. `None`: the text has damage that nothing can repair.
    ///
    /// Hermes: `_repair_spelled_chars`.
    fn repair_letters(&self, text: &str) -> Option<String> {
        let letters: Vec<char> = text.chars().collect();
        let mut fixed = String::with_capacity(text.len());
        let mut place = 0;
        let mut is_repaired = false;
        while let Some(&letter) = letters.get(place) {
            let rest = &letters[place..];
            let spelled = (2..=4).find_map(|count| {
                spelled(&rest[..count.min(rest.len())]).filter(|letter| self.0.contains(letter))
            });
            if let Some(letter) = spelled {
                is_repaired = true;
                fixed.push(letter);
                place += letter.len_utf8();
            } else {
                fixed.push(letter);
                place += 1;
            }
        }
        let is_damage = |letter: char| {
            !letter.is_ascii() && !self.0.contains(&letter) && is_letter_or_symbol(letter)
        };
        let is_lost = is_repaired && fixed.chars().any(is_damage);
        (!is_lost).then_some(fixed)
    }
}

/// The letter whose bytes in UTF-8 show as these letters.
///
/// Hermes: `_decode_spelled`.
fn spelled(glyphs: &[char]) -> Option<char> {
    let options = glyphs.iter().map(|glyph| BYTES.get(glyph));
    let options: Vec<_> = options.collect::<Option<_>>()?;
    let mut spellings = vec![Vec::new()];
    for option in options {
        let longer = |start: &Vec<u8>| {
            option
                .iter()
                .map(|byte| [start, &[*byte][..]].concat())
                .collect::<Vec<_>>()
        };
        spellings = spellings.iter().flat_map(longer).collect();
    }
    spellings.into_iter().find_map(|bytes| {
        let text = String::from_utf8(bytes).ok()?;
        let mut letters = text.chars();
        letters.next().filter(|_| letters.next().is_none())
    })
}

fn is_letter_or_symbol(letter: char) -> bool {
    use GeneralCategory::{
        CurrencySymbol, LowercaseLetter, MathSymbol, ModifierLetter, ModifierSymbol, OtherLetter,
        OtherSymbol, TitlecaseLetter, UppercaseLetter,
    };
    matches!(
        get_general_category(letter),
        CurrencySymbol
            | LowercaseLetter
            | MathSymbol
            | ModifierLetter
            | ModifierSymbol
            | OtherLetter
            | OtherSymbol
            | TitlecaseLetter
            | UppercaseLetter
    )
}
