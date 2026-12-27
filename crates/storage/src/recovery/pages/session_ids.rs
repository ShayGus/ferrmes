//! The forms of all chat ids that Hermes makes, from `session_rules/session_ids.py` (MIT, see `test-kit/HERMES-LICENSE`).

use std::sync::LazyLock;

use regex::Regex;

/// Python lets `$` match before a last end of line too.
#[expect(
    clippy::unwrap_used,
    reason = "the pattern never changes, and a test uses it"
)]
static FORMS: LazyLock<Regex> = LazyLock::new(|| {
    let forms = [
        r"\d{8}_\d{6}_",
        r"cron_[A-Za-z0-9][A-Za-z0-9._-]*_\d{8}_\d{6}\n?$",
        r"bg_(?:\d{6}_)?[0-9a-f]{6}\n?$",
        r"room_[0-9a-f]{32}\n?$",
        r"api_\d{9,}_[0-9a-f]{8}\n?$",
        r"api-[0-9a-f]{16}\n?$",
        r"run_[0-9a-f]{32}\n?$",
        r"[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}\n?$",
    ];
    Regex::new(&format!("^(?:{})", forms.join("|"))).unwrap()
});

pub(super) fn is_known(text: &str) -> bool {
    FORMS.is_match(text)
}
