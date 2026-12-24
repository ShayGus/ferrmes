//! Formulas (TeX) in a message, and raw HTML that a message must not have.
//!
//! A program such as Element shows `<span data-mx-maths="…">` as a formula. The filter for HTML would remove it, so a
//! formula is a word such as `HERMESTEXINLINE0HERMESTEXEND` until the filter puts it back.

use serde_json::{Value, json};

use crate::gateway::{
    apps::text::escape_html,
    pattern::{Captures, Pattern, group},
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
            let store: Vec<Tuple<(String, String)>> = call.get("store")?;
            let text: String = call.get("html")?;
            let text = with_formulas(&text, &store, |tag, tex| {
                let tex = escape_html(tex);
                format!("<{tag} data-mx-maths=\"{tex}\">{tex}</{tag}>")
            });
            Some(text.into())
        },
    ),
    Rule::plain(
        "plugins.platforms.matrix.adapter_html:_tokens_to_tex_source",
        &[],
        |call| {
            let store: Vec<Tuple<(String, String)>> = call.get("store")?;
            let text: String = call.get("text")?;
            let text = with_formulas(&text, &store, |tag, tex| {
                let sign = if tag == "div" { "$$" } else { "$" };
                format!("{sign}{tex}{sign}")
            });
            Some(text.into())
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
];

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
