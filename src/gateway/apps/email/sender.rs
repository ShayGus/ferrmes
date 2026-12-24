//! Who wrote a mail, and whether that is true.
//!
//! Anyone can write any address in `From`. Only the note of the bot's own mail server says whether the address is right.

use serde_json::{Map, Value};

use super::{file, say};
use crate::gateway::{
    commands::step::Step,
    pattern::{Pattern, group},
    python::{first_letters, strip, words},
    rules::{
        Answer, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Dict, Items, Tuple, is_true},
    },
};

pub(in crate::gateway) const RULES: &[Rule] = &[
    Rule::plain(
        "plugins.platforms.email.adapter:_is_automated_sender",
        &[],
        |call| {
            let (address, headers): (String, Dict) = (call.get("address")?, call.get("headers")?);
            Answer::of(&is_program(&address, &headers.0)?)
        },
    ),
    file!("_extract_email_address", |any, raw: Value| async {
        address(any, &raw).await
    }),
    plain!(
        "plugins.platforms.email.adapter:_strip_comments",
        &[],
        |call, text: String| without_comments(text)
    ),
    plain!(
        "plugins.platforms.email.adapter:_ar_clauses",
        &[],
        |call, text: String| clauses(&text)
    ),
    plain!(
        "plugins.platforms.email.adapter:_auth_props",
        &[],
        |call, text: String| {
            let fields = fields(&text).into_iter();
            fields.map(|items| Tuple { items }).collect::<Vec<_>>()
        }
    ),
    plain!(
        "plugins.platforms.email.adapter:_domain_of",
        &[],
        |call, address: String| domain_of(&address)
    ),
    plain!(
        "plugins.platforms.email.adapter:_domains_aligned",
        &[],
        |call, a: Option<String>, b: Option<String>| {
            is_same_domain(&a.unwrap_or_default(), &b.unwrap_or_default())
        }
    ),
    flow!(
        "plugins.platforms.email.adapter:_verify_sender_authentication",
        |call, from_addr: String, authserv_id: Option<String>| async {
            let mail = Live::argument(call, "msg");
            let notes: Option<Vec<Value>> = mail.call("get_all", [NOTE]).await?;
            let note = match notes.as_ref().and_then(|notes| notes.first()) {
                Some(note) => Some(say(&mail, note).await?),
                None => None,
            };
            let server = authserv_id.unwrap_or_default();
            let items = proof(note.as_deref(), &from_addr, &server);
            Ok(Tuple { items })
        }
    ),
];

/// The header in which a mail server says who sent a mail.
pub(super) const NOTE: &str = "Authentication-Results";
pub(super) const NO_NOTE: &str = "no Authentication-Results header";
pub(super) const WRONG_SERVER: &str = "no Authentication-Results from trusted authserv-id";
pub(super) const NO_SERVER: &str =
    "authserv-id is not configured; refusing to trust Authentication-Results";

/// Parts of the addresses of programs. Nobody reads an answer there.
const PROGRAMS: &[&str] = &[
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
];

/// The most letters of `From`. Python needs very long for a hostile one, and a real one is far shorter.
const LONGEST: usize = 2048;
const MOST_COMMENTS: usize = 64;

static FOLD: Pattern = Pattern::new(r"\r?\n[ \t]+", "");
static NAME_AND_ADDRESS: Pattern = Pattern::new(r#"([^"<>]*)<([^<>\s]+)>\s*"#, "");
static ONE_ADDRESS: Pattern = Pattern::new("[^@,;:]+@[^@,;:]+", "");
static COMMENT: Pattern = Pattern::new(r"\([^()]*\)", "");
/// The start of a part of the note, such as `dmarc=pass`.
static METHOD: Pattern = Pattern::new(r"\s*(dmarc|dkim|spf)\s*=\s*([a-z]+)", "i");
/// A field that counts, or any other word. A word is taken whole, so a field inside of quotes does not count.
static FIELD: Pattern = Pattern::new(
    r#"(header\.from|header\.d|smtp\.mailfrom|smtp\.from|envelope-from)\s*=\s*((?:"(?:[^"\\]|\\.)*"|[^\s";])+)|(?:"(?:[^"\\]|\\.)*"|[^\s"])+"#,
    "i",
);

/// Whether a program sent the mail. `None` means that a header is not a plain text.
pub(super) fn is_program(address: &str, headers: &Map<String, Value>) -> Option<bool> {
    let address = address.to_lowercase();
    if PROGRAMS.iter().any(|part| address.contains(part)) {
        return Some(true);
    }
    let header = |name: &str| headers.get(name).filter(|value| is_true(value));
    if let Some(value) = header("Auto-Submitted")
        && value.as_str()?.to_lowercase() != "no"
    {
        return Some(true);
    }
    if let Some(value) = header("Precedence")
        && ["bulk", "list", "junk"].contains(&value.as_str()?.to_lowercase().as_str())
    {
        return Some(true);
    }
    let has_mark =
        ["X-Auto-Response-Suppress", "List-Unsubscribe"].map(|name| header(name).is_some());
    Some(has_mark.contains(&true))
}

/// The one address in `From`, or an empty text when it does not hold exactly one.
pub(super) async fn address(any: &Live<'_>, raw: &Value) -> Step<String> {
    let raw = if is_true(raw) {
        say(any, raw).await?
    } else {
        String::new()
    };
    let raw = FOLD.replace(&raw, |_| " ".to_owned());
    if raw.chars().count() > LONGEST || raw.matches('(').count() > MOST_COMMENTS {
        return Ok(String::new());
    }
    let Items(parsed): Items<String> = any.function("email.utils:parseaddr", [&raw]).await?;
    let mut address = parsed.into_iter().nth(1).unwrap_or_default();
    if address.is_empty() {
        address = in_brackets(&raw).unwrap_or_default();
    }
    let address = strip(&address).to_ascii_lowercase();
    // Python must read the address in the same way again, because the answer goes there.
    let is_one = matches!(
        address.split_once('@'),
        Some((name, domain)) if !name.is_empty() && !domain.is_empty() && !domain.contains('@')
    );
    if !is_one {
        return Ok(String::new());
    }
    let again: Vec<Items<String>> = any
        .function("email.utils:getaddresses", [[&address]])
        .await?;
    let is_same = matches!(again.as_slice(), [Items(one)] if *one == ["", &address]);
    Ok(if is_same { address } else { String::new() })
}

/// The address of `Name <address>` when the name has a sign that Python does not take there, such as a comma. The name
/// must not look like a second address.
fn in_brackets(raw: &str) -> Option<String> {
    let found = NAME_AND_ADDRESS.fits(raw)?;
    let (name, address) = (group(&found, 1)?, group(&found, 2)?);
    let name = without_comments(name.to_owned());
    let name = strip(&name);
    let is_clear = !name.contains([';', ':', '(', ')'])
        && (!name.contains('@') || name.to_lowercase() == address.to_lowercase());
    (is_clear && ONE_ADDRESS.fits(address).is_some()).then(|| address.to_owned())
}

/// The text without `(comments)`. A comment can hold others.
fn without_comments(mut text: String) -> String {
    loop {
        let next = COMMENT.replace(&text, |_| " ".to_owned());
        if next == text {
            return text;
        }
        text = next;
    }
}

/// The parts of a note between `;`, without comments. A sign inside of quotes does not count. `None` means that a quote
/// or a comment has no end.
fn clauses(text: &str) -> Option<Vec<String>> {
    let (mut all, mut now) = (Vec::new(), String::new());
    let (mut depth, mut is_quoted) = (0_usize, false);
    let mut letters = text.chars();
    while let Some(letter) = letters.next() {
        if letter == '\\' && (is_quoted || depth > 0) {
            let next = letters.next();
            if is_quoted {
                now.push(letter);
                now.extend(next);
            }
        } else if is_quoted {
            is_quoted = letter != '"';
            now.push(letter);
        } else if depth > 0 {
            match letter {
                '(' => depth += 1,
                ')' => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                now.push(' ');
            }
        } else {
            match letter {
                '(' => depth = 1,
                ')' => return None,
                ';' => all.push(std::mem::take(&mut now)),
                letter => {
                    is_quoted = letter == '"';
                    now.push(letter);
                }
            }
        }
    }
    all.push(now);
    (!is_quoted && depth == 0).then_some(all)
}

/// The fields of a part of the note, such as `header.from=example.com`.
fn fields(text: &str) -> Vec<(String, String)> {
    let field = |found: &_| {
        let (name, value) = (group(found, 1)?, group(found, 2)?);
        Some((name.to_lowercase(), value.trim_matches('"').to_owned()))
    };
    FIELD.all(text).filter_map(|found| field(&found)).collect()
}

fn domain_of(address: &str) -> String {
    let domain = address.rsplit('@').next().unwrap_or_default();
    strip(domain).to_ascii_lowercase()
}

/// Whether both are the same domain, or one is a part of the other.
fn is_same_domain(a: &str, b: &str) -> bool {
    let clear = |domain: &str| {
        let domain = strip(domain).to_ascii_lowercase();
        domain.trim_end_matches('.').to_owned()
    };
    let (a, b) = (clear(a), clear(b));
    let is_in = |a: &str, b: &str| a.strip_suffix(b).is_some_and(|start| start.ends_with('.'));
    !a.is_empty() && !b.is_empty() && (a == b || is_in(&a, &b) || is_in(&b, &a))
}

/// What the note says about one method.
struct Verdict {
    method: String,
    is_pass: bool,
    fields: Vec<(String, String)>,
}

impl Verdict {
    /// Whether the fields with these names name the domain of the sender. `None` means that there is no such field.
    fn is_about(&self, names: &[&str], domain: &str) -> Option<bool> {
        let fields = self.fields.iter();
        let mut fields = fields
            .filter(|(name, _)| names.contains(&name.as_str()))
            .peekable();
        fields.peek()?;
        Some(fields.all(|(_, value)| is_same_domain(&domain_of(value), domain)))
    }
}

/// Whether the bot's own mail server says that the mail comes from the domain in `From`, and why. Only the first note
/// counts, because a sender can write one too, and the server puts its own one on top.
pub(super) fn proof(note: Option<&str>, sender: &str, server: &str) -> (bool, String) {
    let domain = domain_of(sender);
    let no = |reason: &str| (false, reason.to_owned());
    if domain.is_empty() {
        return no("missing From domain");
    }
    let Some(note) = note else {
        return no(NO_NOTE);
    };
    let note = words(note).collect::<Vec<_>>().join(" ");
    let Some(clauses) = clauses(&note) else {
        return no("unbalanced quote or comment in Authentication-Results");
    };
    if server.is_empty() {
        return no(NO_SERVER);
    }
    let first = clauses.first().map(|name| strip(name).to_lowercase());
    if first.as_deref() != Some(server) {
        return no(WRONG_SERVER);
    }
    let verdict = |clause: &String| {
        let found = METHOD.fits_at(clause, 0)?;
        Some(Verdict {
            method: group(&found, 1)?.to_lowercase(),
            is_pass: group(&found, 2)?.to_lowercase() == "pass",
            fields: fields(clause),
        })
    };
    let verdicts: Vec<_> = clauses.iter().filter_map(verdict).collect();
    let of = |method| {
        verdicts
            .iter()
            .filter(move |verdict| verdict.method == method)
    };
    if of("dmarc").count() > 1 {
        return no("ambiguous dmarc result");
    }
    let is_right = |verdict: &Verdict| verdict.is_about(&["header.from"], &domain).unwrap_or(true);
    if of("dmarc").any(|verdict| verdict.is_pass && is_right(verdict)) {
        return (true, "dmarc=pass".to_owned());
    }
    // One mail has one path through SMTP. Two verdicts about it mean that one is false.
    let paths = ["smtp.mailfrom", "smtp.from", "envelope-from"];
    if of("spf").count() == 1
        && of("spf")
            .all(|verdict| verdict.is_pass && verdict.is_about(&paths, &domain) == Some(true))
    {
        return (true, "spf=pass aligned".to_owned());
    }
    // A mail can have the signatures of many. One of the sender is enough.
    let is_signed = |verdict: &Verdict| {
        let by_signature = verdict.is_about(&["header.d"], &domain);
        by_signature.or_else(|| verdict.is_about(&["header.from"], &domain)) == Some(true)
    };
    if of("dkim").any(|verdict| verdict.is_pass && is_signed(verdict)) {
        return (true, "dkim=pass aligned".to_owned());
    }
    let start = first_letters(&note, 120);
    no(&format!("authentication failed ({start})"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SERVER: &str = "mx.example.net";

    fn is_proof(note: &str) -> (bool, String) {
        let note = format!("{SERVER}; {note}");
        proof(Some(&note), "ann@example.com", SERVER)
    }

    #[test]
    fn the_first_note_of_the_own_server_counts() {
        assert_eq!(
            proof(None, "ann@example.com", SERVER),
            (false, NO_NOTE.into())
        );
        let note = Some("evil.example; dmarc=pass header.from=example.com");
        assert_eq!(
            proof(note, "ann@example.com", SERVER),
            (false, WRONG_SERVER.into())
        );
        assert_eq!(
            proof(note, "ann@example.com", ""),
            (false, NO_SERVER.into())
        );
        assert_eq!(
            is_proof("dmarc=pass header.from=example.com"),
            (true, "dmarc=pass".into())
        );
    }

    #[test]
    fn a_verdict_about_another_domain_is_no_proof() {
        assert!(!is_proof("dmarc=pass header.from=evil.example").0);
        assert!(!is_proof("spf=pass smtp.mailfrom=ann@evil.example").0);
        assert!(!is_proof("dkim=pass header.d=notexample.com").0);
        assert!(is_proof("dkim=fail header.d=x.org; dkim=pass header.d=mail.example.com").0);
        assert!(is_proof("spf=pass smtp.mailfrom=bounce@example.com").0);
        assert!(
            !is_proof("spf=pass smtp.mailfrom=example.com; spf=pass smtp.mailfrom=example.com").0
        );
    }

    #[test]
    fn a_verdict_inside_of_quotes_or_a_comment_does_not_count() {
        assert!(
            !is_proof(r#"spf=fail smtp.mailfrom="x; spf=pass smtp.from=example.com"@evil.example"#)
                .0
        );
        assert!(!is_proof("spf=fail (; dmarc=pass header.from=example.com)").0);
        assert_eq!(clauses("a (b"), None);
        assert_eq!(clauses("a) b"), None);
        assert_eq!(
            clauses(r#"a;"b;c"(d;e)"#),
            Some(vec!["a".into(), "\"b;c\" ".into()])
        );
    }

    #[test]
    fn the_name_before_brackets_must_not_be_a_second_address() {
        assert_eq!(
            in_brackets("Doe, Ann <ann@example.com>").as_deref(),
            Some("ann@example.com")
        );
        assert_eq!(in_brackets("a@x.org <a@x.org>").as_deref(), Some("a@x.org"));
        assert_eq!(in_brackets("eve@evil.example <ann@example.com>"), None);
        assert_eq!(in_brackets("Group: Ann <ann@example.com>"), None);
        assert_eq!(in_brackets("Ann <ann@example.com,eve@evil.example>"), None);
    }
}
