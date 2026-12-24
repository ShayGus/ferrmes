//! Formulas (TeX) in a message, and raw HTML that a message must not have.
//!
//! A program such as Element shows `<span data-mx-maths="…">` as a formula. The filter for HTML would remove it, so a
//! formula is a word such as `HERMESTEXINLINE0HERMESTEXEND` until the filter puts it back. The library `html5gum` finds
//! the tags.

use html5gum::{DefaultEmitter, StartTag, State, StringReader, Token, Tokenizer};
use serde_json::{Value, json};

use crate::{
    apps::text::escape_html,
    pattern::{Captures, Pattern, group, place},
    python::strip,
    rules::{Rule, values::Tuple},
};

pub(super) const RULES: &[Rule] = &[
    Rule::plain(
        "plugins.platforms.matrix.adapter_html:_latex_to_tokens",
        &[],
        |call| {
            let (text, store) = without_formulas(&call.get::<String>("text")?);
            Some(json!({"$tuple": [text, listed(&store)]}).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.matrix.adapter_html:_tokens_to_mx_maths",
        &[],
        |call| {
            let store: Store = call.get("store")?;
            Some(as_maths(&call.get::<String>("html")?, &store).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.matrix.adapter_html:_tokens_to_tex_source",
        &[],
        |call| {
            let store: Store = call.get("store")?;
            Some(as_source(&call.get::<String>("text")?, &store).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.matrix.adapter_html:_pre_sanitize_matrix_markdown",
        &[],
        |call| {
            let text: Option<String> = call.get("text")?;
            Some(without_scripts(&text.unwrap_or_default()).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.matrix.adapter_html:_sanitize_matrix_html",
        &[],
        |call| {
            let html: Option<String> = call.get("html")?;
            let store: Option<Store> = call.get("tex_store")?;
            Some(allowed(&html.unwrap_or_default(), &store.unwrap_or_default()).into())
        },
    ),
];

/// The formulas of a text, as Python has them.
type Store = Vec<Tuple<(String, String)>>;

/// The formulas of a text: the tag for each, and its TeX.
pub(super) type Formulas = Vec<(&'static str, String)>;

pub(super) fn listed(store: &Formulas) -> Vec<Value> {
    let pair = |(tag, tex): &(&str, String)| json!({"$tuple": [tag, tex]});
    store.iter().map(pair).collect()
}

/// The text with a word in place of each `$$…$$` and `$…$`. A dollar without a partner stays.
pub(super) fn without_formulas(text: &str) -> (String, Formulas) {
    static LARGE: Pattern = Pattern::new(r"\$\$([^\n$]+?)\$\$", "");
    static SMALL: Pattern = Pattern::new(r"(?<![\\$\w])\$([^\n$]+?)\$(?!\w)", "");
    let mut store = Formulas::new();
    if !text.contains('$') {
        return (text.to_owned(), store);
    }
    let mut keep = |found: &Captures<'_>, tag, word| {
        store.push((tag, strip(group(found, 1).unwrap_or_default()).to_owned()));
        format!("HERMESTEX{word}{}HERMESTEXEND", store.len() - 1)
    };
    let text = LARGE.replace(text, |found| keep(found, "div", "DISPLAY"));
    let text = SMALL.replace(&text, |found| keep(found, "span", "INLINE"));
    (text, store)
}

/// The text with something in place of each word for a formula. A word that is not from the store stays.
fn with_formulas(
    text: &str,
    store: &[Tuple<(String, String)>],
    write: impl Fn(&str, &str) -> String,
) -> String {
    static WORD: Pattern = Pattern::new(r"HERMESTEX(?:DISPLAY|INLINE)(\d+)HERMESTEXEND", "");
    WORD.replace(text, |found| {
        let index = group(found, 1).and_then(|index| index.parse::<usize>().ok());
        match index.and_then(|index| store.get(index)) {
            Some(Tuple { items: (tag, tex) }) => write(tag, tex),
            None => found[0].to_owned(),
        }
    })
}

/// The formulas for a program such as Element.
fn as_maths(html: &str, store: &Store) -> String {
    with_formulas(html, store, |tag, tex| {
        let tex = escape_html(tex);
        format!("<{tag} data-mx-maths=\"{tex}\">{tex}</{tag}>")
    })
}

/// The formulas as their author wrote them.
fn as_source(text: &str, store: &Store) -> String {
    with_formulas(text, store, |tag, tex| {
        let sign = if tag == "div" { "$$" } else { "$" };
        format!("{sign}{tex}{sign}")
    })
}

/// The HTML with only the tags that Matrix allows. Text in a script goes away, and all other text stays. Python reads
/// two broken texts in another way: a comment `<!-->`, and `&#1a`, after which it lets all tags pass.
fn allowed(html: &str, store: &Store) -> String {
    const TAGS: [&str; 29] = [
        "a",
        "b",
        "blockquote",
        "br",
        "code",
        "del",
        "em",
        "h1",
        "h2",
        "h3",
        "h4",
        "h5",
        "h6",
        "hr",
        "i",
        "li",
        "ol",
        "p",
        "pre",
        "s",
        "strike",
        "strong",
        "table",
        "tbody",
        "td",
        "th",
        "thead",
        "tr",
        "ul",
    ];
    // A name at the end of the text does not have the point after it.
    static LAST: Pattern = Pattern::new(r"&[a-zA-Z][-.a-zA-Z0-9]*(?=[-.][-.a-zA-Z0-9]*\z)", "");
    let is_allowed = |tag: &str| TAGS.contains(&tag);
    let is_alone = |tag: &str| ["br", "hr"].contains(&tag);
    let is_code = |tag: &str| ["script", "style"].contains(&tag);
    let html = LAST.replace(html, |found| format!("{};", &found[0]));
    // The library writes `&lt;` as `<` and the end of a line as `\n`. A sign that it does not know keeps both.
    let mut signs = ('\u{e000}'..).filter(|sign| !html.contains(*sign));
    let mut sign = || signs.next().map_or_default(String::from);
    let signs = [("&", sign()), ("\r\n", format!("\n{}", sign()))];
    let html = signs
        .iter()
        .fold(html, |html, (old, new)| html.replace(old, new));
    let mut out = String::new();
    // So many scripts are open.
    let mut hidden = 0_usize;
    // All is text in some tags. Names such as `&amp;` count only in a part of them.
    let mut has_names = true;
    let mut rest = &*html;
    let mut tokens = tokens_of(rest);
    while let Some(Ok(token)) = tokens.next() {
        match token {
            Token::StartTag(tag) => {
                let name = String::from_utf8_lossy(&tag.name);
                if !tag.self_closing {
                    let state = match &*name {
                        "textarea" | "title" => State::RcData,
                        "plaintext" => State::PlainText,
                        "script" | "style" | "xmp" | "iframe" | "noembed" | "noframes" => {
                            State::RawText
                        }
                        _ => State::Data,
                    };
                    has_names = matches!(state, State::Data | State::RcData);
                    tokens.set_state(state);
                }
                if is_code(&name) {
                    hidden += usize::from(!tag.self_closing);
                } else if hidden == 0 && is_allowed(&name) {
                    let kept = attributes(&name, &tag, &signs, store);
                    out.extend(["<", &name, &kept, ">"]);
                    if tag.self_closing && !is_alone(&name) {
                        out.extend(["</", &name, ">"]);
                    }
                }
            }
            Token::EndTag(tag) => {
                has_names = true;
                let name = String::from_utf8_lossy(&tag.name);
                if is_code(&name) && hidden > 0 {
                    hidden -= 1;
                } else if hidden == 0 && is_allowed(&name) && !is_alone(&name) {
                    out.extend(["</", &name, ">"]);
                }
            }
            Token::String(text) if hidden == 0 => {
                let text = without_signs(&text, &signs);
                out += &if has_names {
                    with_names(&text, store)
                } else {
                    as_maths(&escape_html(&text), store)
                };
            }
            // The library ends this at the first `>`.
            Token::Comment(data) if data.starts_with(b"[CDATA[") => {
                let data = rest.get(data.span.start..).unwrap_or_default();
                rest = data.split_once("]]>").map_or("", |(_, rest)| rest);
                tokens = tokens_of(rest);
            }
            _ => {}
        }
    }
    out
}

/// The tags and the texts of the HTML, with their places.
fn tokens_of(html: &str) -> Tokenizer<StringReader<'_>, DefaultEmitter<usize>> {
    Tokenizer::new_with_emitter(html, DefaultEmitter::new_with_span())
}

/// Two texts that the library would change, each with the text that it gets for them.
type Signs = [(&'static str, String); 2];

fn without_signs(text: &[u8], signs: &Signs) -> String {
    let text = String::from_utf8_lossy(text).into_owned();
    signs
        .iter()
        .fold(text, |text, (old, new)| text.replace(new, old))
}

/// The attributes that a tag can keep: the address of a link, and the language of code.
fn attributes(name: &str, tag: &StartTag<usize>, signs: &Signs, store: &Store) -> String {
    static LANGUAGE: Pattern = Pattern::new(r"language-[A-Za-z0-9_+.-]{1,64}", "");
    let wanted = match name {
        "a" => "href",
        "code" => "class",
        _ => return String::new(),
    };
    let Some(value) = tag.attributes.get(wanted.as_bytes()) else {
        return String::new();
    };
    // The names come back, and the library reads them.
    let value = without_signs(value, signs).replace('"', "&quot;");
    let value = match Tokenizer::new(&format!("<a b=\"{value}\">")).next() {
        Some(Ok(Token::StartTag(tag))) => tag.attributes.into_values().next(),
        _ => None,
    };
    let value = value.map(|value| String::from_utf8_lossy(&value).into_owned());
    let value = as_source(&value.unwrap_or_default(), store);
    let value = match name {
        "a" => safe_address(&value),
        _ if LANGUAGE.fits(&value).is_some() => value,
        _ => String::new(),
    };
    if value.is_empty() {
        return value;
    }
    format!(" {wanted}=\"{}\"", escape_html(&value))
}

/// An address that opens a page or writes a message. Another kind can run a program.
fn safe_address(address: &str) -> String {
    static KIND: Pattern = Pattern::new(r"([A-Za-z][A-Za-z0-9+.-]*):", "");
    let address = address.replace(|sign: char| sign.is_ascii_control(), "");
    let address = strip(&address);
    let is_safe = KIND.fits_at(address, 0).is_none_or(|found| {
        let kind = group(&found, 1).unwrap_or_default().to_lowercase();
        ["http", "https", "matrix", "mailto"].contains(&kind.as_str())
    });
    if is_safe {
        address.to_owned()
    } else {
        String::new()
    }
}

/// A text of the HTML. A name such as `&nbsp;` stays as it is, and it gets its `;`.
fn with_names(text: &str, store: &Store) -> String {
    static NAME: Pattern = Pattern::new(
        r"(&(?:#(?:[0-9]+(?![0-9a-fA-F])|[xX][0-9a-fA-F]+)|[a-zA-Z][-.a-zA-Z0-9]*));?",
        "",
    );
    let (mut out, mut done) = (String::new(), 0);
    for found in NAME.all(text) {
        let place = place(&found);
        out += &as_maths(&escape_html(&text[done..place.start]), store);
        out += group(&found, 1).unwrap_or_default();
        out.push(';');
        done = place.end;
    }
    out + &as_maths(&escape_html(&text[done..]), store)
}

/// The text without scripts, before Markdown makes HTML from it.
pub(super) fn without_scripts(text: &str) -> String {
    static SCRIPT: Pattern = Pattern::new(
        r"<\s*(?:script\b[^>]*>.*?<\s*/\s*script|style\b[^>]*>.*?<\s*/\s*style)\s*>",
        "is",
    );
    static EVENT: Pattern =
        Pattern::new(r#"\s+on[a-z0-9_-]+\s*=\s*("[^"]*"|'[^']*'|[^\s>]+)"#, "is");
    static ADDRESS: Pattern = Pattern::new(
        r#"\s+(href|src)\s*=\s*("[^"]*(?:javascript|data|vbscript):[^"]*"|'[^']*(?:javascript|data|vbscript):[^']*'|[^\s>]*(?:javascript|data|vbscript):[^\s>]*)"#,
        "is",
    );
    ADDRESS.remove(&EVENT.remove(&SCRIPT.remove(text)))
}

#[cfg(test)]
mod tests {
    use super::{without_formulas, without_scripts};

    #[test]
    fn a_price_is_no_formula() {
        let (text, store) = without_formulas(r"$$a^2$$ and $x$ cost $5 or $6");
        assert_eq!(
            text,
            "HERMESTEXDISPLAY0HERMESTEXEND and HERMESTEXINLINE1HERMESTEXEND cost $5 or $6"
        );
        assert_eq!(store, [("div", "a^2".to_owned()), ("span", "x".to_owned())]);
    }

    #[test]
    fn a_script_goes_away() {
        assert_eq!(
            without_scripts("a<SCRIPT x>alert(1)</ script >b <p onclick=\"x()\">c</p>"),
            "ab <p>c</p>"
        );
        assert_eq!(
            without_scripts("<a href='javascript:x()'>c</a>"),
            "<a>c</a>"
        );
    }
}
