//! Emoji-presentation bases and hidden variation-selector matcher.
//!
//! Ported from Hermes Agent v1.0.8 `approval/detection/variation_selectors.py` (MIT, see `test-kit/HERMES-LICENSE`).

use std::sync::LazyLock;

use crate::re::Re;

pub(crate) const EMOJI_RANGE: &str = r"\U0001F000-\U0001FAFF\u2600-\u27BF";

const EMOJI_PRESENTATION_BASES: &str = concat!(
    r"\u00a9\u00ae\u203c\u2049\u2122\u2139\u2194-\u2199\u21a9\u21aa\u231a\u231b\u2328\u23cf",
    r"\u23e9-\u23f3\u23f8-\u23fa\u24c2\u25aa\u25ab\u25b6\u25c0\u25fb-\u25fe\u2934\u2935",
    r"\u2b05-\u2b07\u2b1b\u2b1c\u2b50\u2b55\u3030\u303d\u3297\u3299",
    r"\U0001F000-\U0001FAFF\u2600-\u27BF",
);

static HIDDEN_VARIATION_SELECTOR_RE: LazyLock<Re> = LazyLock::new(|| {
    Re::new(&format!(
        r"(?<![{EMOJI_PRESENTATION_BASES}])(?!(?<=[0-9#*])\ufe0f\u20e3)[\ufe00-\ufe0f\U000e0100-\U000e01ef]"
    ))
});

/// True when `command` contains a variation selector not attached to an emoji presentation base
/// or a valid keycap sequence.
#[must_use]
pub(crate) fn has_hidden_variation_selector(command: &str) -> bool {
    HIDDEN_VARIATION_SELECTOR_RE.is_match(command)
}
