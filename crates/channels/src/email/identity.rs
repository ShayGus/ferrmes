//! Identity and Authentication-Results follow plugins/platforms/email/adapter.py.
//! The reply recipient, allowlist identity and chat key must denote the same
//! mailbox. Only ASCII letters fold. Only the receiving MTA's first result counts.

use regex::Regex;
use std::sync::LazyLock;
use tracing::{debug, warn};

use super::{Adapter, LOG, pattern};
use crate::python::{is_whitespace, strip};

pub(super) const MISSING_PIN: &str =
    "authserv-id is not configured; refusing to trust Authentication-Results";
pub(super) const MISSING_PIN_HINT: &str = " Set EMAIL_AUTHSERV_ID (or platforms.email.authserv_id) to the receiving MTA's exact authserv-id, or set platforms.email.require_authenticated_sender: false (or EMAIL_TRUST_FROM_HEADER=true) to accept the risk.";
const MISSING: &str = "no Authentication-Results header";
const UNTRUSTED: &str = "no Authentication-Results from trusted authserv-id";

/// Split a field at semicolons outside strings and nested comments.
/// Remove each comment as a whole, including its escaped parentheses.
fn clauses(value: &str) -> Option<Vec<String>> {
    let mut chars = value.chars();
    let (mut depth, mut quoted) = (0_u32, false);
    let mut current = String::new();
    let mut fields = Vec::new();
    while let Some(ch) = chars.next() {
        match ch {
            '\\' if quoted || depth != 0 => {
                let escaped = chars.next()?;
                if quoted {
                    current.extend(['\\', escaped]);
                }
            }
            '"' if depth == 0 => {
                quoted = !quoted;
                current.push(ch);
            }
            _ if quoted => current.push(ch),
            '(' => depth += 1,
            ')' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    current.push(' ');
                }
            }
            _ if depth > 0 => {}
            ';' => fields.push(std::mem::take(&mut current)),
            _ => current.push(ch),
        }
    }
    if quoted || depth > 0 {
        return None;
    }
    fields.push(current);
    Some(fields)
}

#[must_use]
pub fn address(raw: &str) -> Option<String> {
    static FOLD: LazyLock<Regex> = LazyLock::new(|| pattern(r"\r?\n[ \t]+"));
    static QUOTED: LazyLock<Regex> = LazyLock::new(|| pattern(r#""(?:[^"\\]|\\.)*""#));
    static ADDRESS: LazyLock<Regex> = LazyLock::new(|| {
        pattern(
            r#"^(?:"(?:[^"\\\r\n]|\\.)*"|[^"\\@,:;<>\s()\[\]\x00-\x1f]+)@[^"\\@,:;<>\s()\[\]\x00-\x1f]+$"#,
        )
    });
    let value = FOLD.replace_all(raw, " ");
    if value.chars().count() > 2048 || value.matches('(').count() > 64 {
        return None;
    }
    let fields = clauses(&value)?;
    let [value] = fields.as_slice() else {
        return None;
    };
    let value = strip(value);
    let addr = if let Some(inner) = value.strip_suffix('>') {
        let (display, mailbox) = inner.rsplit_once('<')?;
        let plain = QUOTED.replace_all(display, "");
        if plain.contains(['<', '>', ':', ';', '"', '\\'])
            || (plain.contains('@') && !strip(&plain).eq_ignore_ascii_case(mailbox))
            || (plain.contains(',') && display.contains('"'))
        {
            return None;
        }
        strip(mailbox)
    } else if let Some((name, mailbox)) = value.split_once('<') {
        // parseaddr accepts a truncated closing bracket if there is
        // exactly one unambiguous mailbox and no list or group syntax.
        if QUOTED
            .replace_all(name, "")
            .contains(['@', ',', ':', ';', '>', '"'])
        {
            return None;
        }
        strip(mailbox)
    } else {
        value
    };
    if !ADDRESS.is_match(addr) || addr.matches('@').count() != 1 {
        return None;
    }
    Some(addr.to_ascii_lowercase())
}

fn domain(address: &str) -> &str {
    strip(address.rsplit('@').next().unwrap_or_default()).trim_end_matches('.')
}

fn aligned(a: &str, b: &str) -> bool {
    let a = domain(a).to_ascii_lowercase();
    let b = domain(b).to_ascii_lowercase();
    let suffix = |a: &str, b: &str| {
        a.strip_suffix(b)
            .is_some_and(|prefix| prefix.ends_with('.'))
    };
    !a.is_empty() && !b.is_empty() && (a == b || suffix(&a, &b) || suffix(&b, &a))
}

/// Consume other tokens as a whole. A name inside a quoted property value
/// is never a property of its own.
fn properties(clause: &str) -> Vec<(String, &str)> {
    static PROPERTY: LazyLock<Regex> = LazyLock::new(|| {
        pattern(
            r#"(?i)(header\.from|header\.d|smtp\.mailfrom|smtp\.from|envelope-from)\s*=\s*((?:"(?:[^"\\]|\\.)*"|[^\s";])+)|(?:"(?:[^"\\]|\\.)*"|[^\s"])+"#,
        )
    });
    PROPERTY
        .captures_iter(clause)
        .filter_map(|found| {
            Some((
                found.get(1)?.as_str().to_lowercase(),
                found.get(2)?.as_str().trim_matches('"'),
            ))
        })
        .collect()
}

#[derive(Clone, Debug)]
pub(super) enum Authentication {
    Dmarc,
    Spf,
    Dkim,
    Failed(String),
}

impl Authentication {
    #[cfg(any(test, feature = "test-kit"))]
    pub(super) fn reason(&self) -> &str {
        match self {
            Self::Dmarc => "dmarc=pass",
            Self::Spf => "spf=pass aligned",
            Self::Dkim => "dkim=pass aligned",
            Self::Failed(reason) => reason,
        }
    }
}

#[derive(Default)]
struct Results {
    dmarc: usize,
    spf: usize,
    dmarc_pass: bool,
    spf_pass: bool,
    dkim_pass: bool,
}

impl Results {
    fn record(&mut self, clause: &str, sender: &str) {
        static METHOD: LazyLock<Regex> =
            LazyLock::new(|| pattern(r"(?i)^\s*(dmarc|dkim|spf)\s*=\s*([a-z]+)"));
        let Some(found) = METHOD.captures(clause) else {
            return;
        };
        let passed = found[2].eq_ignore_ascii_case("pass");
        let props = properties(clause);
        let matches = |names: &[&str], optional: bool| {
            let mut matching = props
                .iter()
                .filter(|(name, _)| names.contains(&name.as_str()))
                .peekable();
            (optional || matching.peek().is_some())
                && matching.all(|(_, value)| aligned(value, sender))
        };
        match found[1].to_ascii_lowercase().as_str() {
            "dmarc" => {
                self.dmarc += 1;
                self.dmarc_pass = passed && matches(&["header.from"], true);
            }
            "spf" => {
                self.spf += 1;
                self.spf_pass =
                    passed && matches(&["smtp.mailfrom", "smtp.from", "envelope-from"], false);
            }
            "dkim" if passed => {
                let name = if props.iter().any(|(name, _)| name == "header.d") {
                    "header.d"
                } else {
                    "header.from"
                };
                self.dkim_pass |= matches(&[name], false);
            }
            _ => {}
        }
    }
}

pub(super) fn authenticate(sender: &str, first: Option<&str>, pin: &str) -> Authentication {
    use Authentication::{Dkim, Dmarc, Failed, Spf};
    if domain(sender).is_empty() {
        return Failed("missing From domain".to_owned());
    }
    let Some(header) = first else {
        return Failed(MISSING.to_owned());
    };
    let trusted = header
        .split(is_whitespace)
        .filter(|v| !v.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let Some(parts) = clauses(&trusted) else {
        return Failed("unbalanced quote or comment in Authentication-Results".to_owned());
    };
    if pin.is_empty() {
        return Failed(MISSING_PIN.to_owned());
    }
    if strip(&parts[0]).to_lowercase() != pin {
        return Failed(UNTRUSTED.to_owned());
    }
    let mut results = Results::default();
    for clause in &parts[1..] {
        results.record(clause, sender);
    }
    if results.dmarc > 1 {
        Failed("ambiguous dmarc result".to_owned())
    } else if results.dmarc_pass {
        Dmarc
    } else if results.spf == 1 && results.spf_pass {
        Spf
    } else if results.dkim_pass {
        Dkim
    } else {
        Failed(format!(
            "authentication failed ({})",
            trusted.chars().take(120).collect::<String>()
        ))
    }
}

pub(super) fn automated(sender: &str) -> bool {
    let lower = sender.to_lowercase();
    [
        "noreply",
        "no-reply",
        "no_reply",
        "donotreply",
        "do-not-reply",
        "mailer-daemon",
        "postmaster",
        "bounce",
        "notifications@",
        "automated@",
        "auto-confirm",
        "auto-reply",
        "automailer",
    ]
    .iter()
    .any(|pattern| lower.contains(pattern))
}

impl Adapter {
    /// The same decision is made twice. The allowlist and pairing status can
    /// change while a message body is being fetched.
    pub(super) async fn accepts(&self, sender: &str, verdict: &Authentication) -> bool {
        if self.settings.address.eq_ignore_ascii_case(sender) {
            return false;
        }
        if automated(sender) {
            debug!(target: LOG, "[Email] Dropping automated sender at dispatch: {sender}");
            return false;
        }
        let allowed = self.settings.allowed();
        let listed = allowed.addresses.contains(sender);
        let granted = if listed {
            true
        } else if sender
            .split_once('@')
            .is_some_and(|(local, _)| allowed.addresses.contains(local))
        {
            debug!(target: LOG, "[Email] Dropping sender whose local part alone matches an allowlist entry: {sender}");
            return false;
        } else {
            self.gateway
                .is_sender_authorized(sender, crate::ChatKind::Direct, sender)
                .unwrap_or(allowed.open)
        };
        if !granted && !self.settings.answer_unknown {
            debug!(target: LOG, "[Email] Dropping unauthorized sender at dispatch (unknown senders are ignored): {sender}");
            return false;
        }
        if self.settings.require_auth
            && let Authentication::Failed(reason) = verdict
        {
            let hint = match reason.as_str() {
                MISSING => {
                    " If your mail server does not stamp Authentication-Results, set platforms.email.require_authenticated_sender: false (or EMAIL_TRUST_FROM_HEADER=true) to accept the risk."
                }
                UNTRUSTED => {
                    " Check that platforms.email.authserv_id (EMAIL_AUTHSERV_ID) names your mail server."
                }
                _ => "",
            };
            if listed || (granted && !hint.is_empty()) {
                let hash = self.hash_for_log(sender).await;
                warn!(target: LOG, "[Email] Dropping sender {hash} with unauthenticated From ({reason}).{hint}");
                debug!(target: LOG, "[Email] Unauthenticated From address: {sender}");
            } else {
                let who = if granted { "authorized" } else { "unknown" };
                debug!(target: LOG, "[Email] Dropping {who} sender with unauthenticated From: {sender} ({reason})");
            }
            return false;
        }
        true
    }
}
