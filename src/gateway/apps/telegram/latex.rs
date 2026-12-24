//! Signs of LaTeX in a text become the letters that they name. It is all of `telegram_latex.py` of Hermes.
//!
//! Some models write `A \rightarrow B` or `$x \leq y$` in a normal answer, and Telegram shows the words as they are.
//! Code, folders such as `C:\in`, addresses and words that nobody knows stay.

use std::{ops::Range, sync::LazyLock};

use crate::gateway::{
    pattern::{Pattern, group, place},
    python::strip,
    rules::{Rule, macros::plain},
};

pub(super) const RULES: &[Rule] = &[plain!(
    "plugins.platforms.telegram.telegram_latex:normalize_latex_macros",
    &[],
    |call, prose: String| with_signs(&prose)
)];

const SIGNS: &[(&str, &str)] = &[
    // Arrows.
    ("to", "→"),
    ("rightarrow", "→"),
    ("leftarrow", "←"),
    ("gets", "←"),
    ("leftrightarrow", "↔"),
    ("Rightarrow", "⇒"),
    ("Leftarrow", "⇐"),
    ("Leftrightarrow", "⇔"),
    ("longrightarrow", "⟶"),
    ("longleftarrow", "⟵"),
    ("Longrightarrow", "⟹"),
    ("Longleftarrow", "⟸"),
    ("implies", "⟹"),
    ("iff", "⟺"),
    ("mapsto", "↦"),
    ("uparrow", "↑"),
    ("downarrow", "↓"),
    ("nearrow", "↗"),
    ("searrow", "↘"),
    // Relations.
    ("leq", "≤"),
    ("le", "≤"),
    ("geq", "≥"),
    ("ge", "≥"),
    ("neq", "≠"),
    ("ne", "≠"),
    ("approx", "≈"),
    ("equiv", "≡"),
    ("sim", "∼"),
    ("simeq", "≃"),
    ("cong", "≅"),
    ("propto", "∝"),
    ("ll", "≪"),
    ("gg", "≫"),
    ("perp", "⊥"),
    ("parallel", "∥"),
    // Operators.
    ("times", "×"),
    ("div", "÷"),
    ("pm", "±"),
    ("mp", "∓"),
    ("cdot", "·"),
    ("circ", "∘"),
    ("bullet", "•"),
    ("star", "⋆"),
    ("oplus", "⊕"),
    ("otimes", "⊗"),
    // Sets and logic.
    ("in", "∈"),
    ("notin", "∉"),
    ("ni", "∋"),
    ("subset", "⊂"),
    ("supset", "⊃"),
    ("subseteq", "⊆"),
    ("supseteq", "⊇"),
    ("cup", "∪"),
    ("cap", "∩"),
    ("forall", "∀"),
    ("exists", "∃"),
    ("nexists", "∄"),
    ("emptyset", "∅"),
    ("varnothing", "∅"),
    ("setminus", "∖"),
    ("land", "∧"),
    ("wedge", "∧"),
    ("lor", "∨"),
    ("vee", "∨"),
    ("neg", "¬"),
    ("lnot", "¬"),
    ("top", "⊤"),
    ("bot", "⊥"),
    // Calculus.
    ("infty", "∞"),
    ("partial", "∂"),
    ("nabla", "∇"),
    ("sum", "∑"),
    ("prod", "∏"),
    ("int", "∫"),
    ("oint", "∮"),
    ("sqrt", "√"),
    // Greek letters.
    ("alpha", "α"),
    ("beta", "β"),
    ("gamma", "γ"),
    ("delta", "δ"),
    ("epsilon", "ε"),
    ("varepsilon", "ε"),
    ("zeta", "ζ"),
    ("eta", "η"),
    ("theta", "θ"),
    ("vartheta", "ϑ"),
    ("iota", "ι"),
    ("kappa", "κ"),
    ("lambda", "λ"),
    ("mu", "μ"),
    ("nu", "ν"),
    ("xi", "ξ"),
    ("pi", "π"),
    ("rho", "ρ"),
    ("sigma", "σ"),
    ("tau", "τ"),
    ("upsilon", "υ"),
    ("phi", "φ"),
    ("varphi", "φ"),
    ("chi", "χ"),
    ("psi", "ψ"),
    ("omega", "ω"),
    ("Gamma", "Γ"),
    ("Delta", "Δ"),
    ("Theta", "Θ"),
    ("Lambda", "Λ"),
    ("Xi", "Ξ"),
    ("Pi", "Π"),
    ("Sigma", "Σ"),
    ("Upsilon", "Υ"),
    ("Phi", "Φ"),
    ("Psi", "Ψ"),
    ("Omega", "Ω"),
    // Others.
    ("ldots", "…"),
    ("cdots", "⋯"),
    ("dots", "…"),
    ("langle", "⟨"),
    ("rangle", "⟩"),
    ("lceil", "⌈"),
    ("rceil", "⌉"),
    ("lfloor", "⌊"),
    ("rfloor", "⌋"),
    ("angle", "∠"),
    ("hbar", "ℏ"),
    ("ell", "ℓ"),
    ("aleph", "ℵ"),
    ("dagger", "†"),
    ("checkmark", "✓"),
    ("degree", "°"),
];

/// The known words, the longest one first.
fn words() -> String {
    let mut words: Vec<&str> = SIGNS.iter().map(|(word, _)| *word).collect();
    words.sort_by_key(|word| std::cmp::Reverse(word.len()));
    words.join("|")
}

/// Words that stand alone in a text. A part of a folder is none of them: it comes after a letter, a drive, `/`, `.`,
/// `~` or `%`, or a word that is no sign comes after it. The words of a row such as `\alpha\beta` belong together.
static IN_TEXT: LazyLock<Pattern> = LazyLock::new(|| {
    let words = words();
    let pattern = format!(
        r"(?<![\w:/\\.~%])((?:\\(?:{words})(?![A-Za-z]))++)(?![A-Za-z-]|\\(?!(?:{words})(?![A-Za-z]))\w)"
    );
    Pattern::built(pattern, "")
});
/// Words in a formula, where one can come after a letter, such as `$x\leq y$`.
static IN_FORMULA: LazyLock<Pattern> =
    LazyLock::new(|| Pattern::built(format!(r"(?<!\\)\\({})(?![A-Za-z])", words()), ""));
static WORD: Pattern = Pattern::new(r"\\([A-Za-z]+)", "");
static FORMULA: Pattern = Pattern::new(r"(?<![\\$\w])\$([^$\n]{1,120}?)\$(?![\w$])", "");
/// `$5 \to $ 10` are two sums of money, because a number comes after each `$`.
static SUM_AFTER: Pattern = Pattern::new(r"[ \t]?\d", "");
static ADDRESS: Pattern = Pattern::new(
    r"\]\([^()\n]*(?:\([^()\n]*\)[^()\n]*)*\)|\]\([^)\n]*\)|(?:https?|ftp)://[^\s<>]+|www\.[^\s<>]+",
    "i",
);

fn sign(word: Option<&str>) -> String {
    let found = SIGNS.iter().find(|(known, _)| Some(*known) == word);
    found.map_or_default(|(_, sign)| *sign).to_owned()
}

fn outside_addresses(text: &str, change: impl Fn(&str) -> String) -> String {
    let (mut result, mut done) = (String::with_capacity(text.len()), 0);
    for address in ADDRESS.all(text).map(|found| place(&found)) {
        result += &change(&text[done..address.start]);
        result += &text[address.clone()];
        done = address.end;
    }
    result + &change(&text[done..])
}

fn in_text(text: &str) -> String {
    IN_TEXT.replace(text, |row| {
        WORD.replace(group(row, 1).unwrap_or_default(), |word| {
            sign(group(word, 1))
        })
    })
}

/// The text with the signs for all known words. The caller took the code away.
pub(super) fn with_signs(text: &str) -> String {
    if !text.contains('\\') {
        return text.to_owned();
    }
    outside_addresses(text, |part| {
        let formulas = FORMULA.replace(part, |found| {
            let (whole, body) = (
                group(found, 0).unwrap_or_default(),
                group(found, 1).unwrap_or_default(),
            );
            let is_sum = body.starts_with(|first: char| first.is_numeric())
                && SUM_AFTER.fits_at(part, place(found).end).is_some();
            if is_sum || !IN_FORMULA.is_in(body) {
                return whole.to_owned();
            }
            let signs = IN_FORMULA.replace(body, |word| sign(group(word, 1)));
            if signs.contains(['\\', '{']) {
                format!("${signs}$")
            } else {
                strip(&signs).to_owned()
            }
        });
        in_text(&formulas)
    })
}

/// The text with the signs for all known words outside of the formulas, because the app draws these itself.
pub(super) fn with_signs_outside(text: &str, formulas: &[Range<usize>]) -> String {
    let signs = |part: &str| {
        if part.contains('\\') {
            outside_addresses(part, in_text)
        } else {
            part.to_owned()
        }
    };
    let (mut result, mut done) = (String::with_capacity(text.len()), 0);
    for formula in formulas {
        if formula.start >= done {
            result += &signs(&text[done..formula.start]);
            result += &text[formula.clone()];
            done = formula.end;
        }
    }
    result + &signs(&text[done..])
}

#[cfg(test)]
mod tests {
    use super::with_signs;

    /// The results come from Hermes.
    #[test]
    fn only_a_word_that_stands_alone_becomes_a_sign() {
        for (text, expected) in [
            (r"A \rightarrow B", "A → B"),
            (r"$x \leq y$", "x ≤ y"),
            (r"$\frac{a}{b} \to c$", r"$\frac{a}{b} → c$"),
            (r"C:\in and a/\to", r"C:\in and a/\to"),
            (r"\alpha\beta", "αβ"),
            (r"\alpha\beta\data", r"\alpha\beta\data"),
            (r"$5 \to $ 10", "$5 → $ 10"),
            (r"https://a.b/?q=\to", r"https://a.b/?q=\to"),
            (r"\unknown", r"\unknown"),
        ] {
            assert_eq!(with_signs(text), expected);
        }
    }
}
