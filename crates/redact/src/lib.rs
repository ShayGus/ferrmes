//! Hides keys and passwords in the log and in texts for people.
//!
//! The rules are the ones of Hermes Agent v1.0.8 (`agent/redact.py` and the files next to it). Their patterns and
//! some texts are from there (MIT, see test-kit/HERMES-LICENSE).

mod address;
mod command_line;
mod connection;
mod fields;
mod growing;
mod headers;
mod keys;
mod known;
mod mask;
pub mod pattern;
mod prefix;
mod private_key;
pub mod python;
mod settings;
mod shown;
mod stores;
mod stream;
mod terminal;
mod tokens;

use std::sync::{Arc, LazyLock, Mutex, OnceLock, PoisonError, RwLock};

pub use growing::Growing;
pub use known::{KnownSecrets, Sureness};
pub use prefix::AddError;
pub use shown::Shown;
pub use stream::StreamRedactor;

use ferrmes_types::Wtf8;

use mask::Hide;
use pattern::{Flags, Pattern, Result, anywhere};
use prefix::{Added, Prefixes};

/// In place of a text that the search cannot read. Hermes writes the same.
const UNAVAILABLE: &str = "[redaction-unavailable]";
/// The web server of Hermes. Its lines have an address without the host, but with its query.
const WEB_SERVER: &str = "aiohttp.access";

/// Finds keys in a text and hides them.
#[derive(Debug)]
pub struct Redactor {
    /// The setting `security.redact_secrets`.
    is_on: bool,
    prefixes: RwLock<Arc<Prefixes>>,
    /// The ones at the time of the first reply that grows. Hermes looks for the start of a key only with these.
    prefixes_of_growing: OnceLock<Arc<Prefixes>>,
    added: Mutex<Added>,
}

/// How to search. The default is for a text that stays on this computer.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each one is a switch of its own, and a caller names the ones that it needs"
)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Options {
    /// Hides the keys also if the person turned the search off, and looks for more kinds of them.
    pub always: bool,
    /// Hides also the keys in the query of a web address. Such an address does not work any more.
    pub in_addresses: bool,
    /// The setting `security.redact_phone_numbers: false`.
    pub keeps_phone_numbers: bool,
    /// The text is a part of a program. Then `MAX_TOKENS=100` and `"apiKey": "test"` are no keys.
    pub code_file: bool,
    /// The text is the content of a file, which a model can write back. Each key becomes `«redacted:…»`, so that nobody
    /// takes the sign for a key. It includes `code_file`.
    pub file_read: bool,
    /// The file is one that holds keys, such as `.env` or `.netrc`. It wins over `code_file`.
    pub secret_file: bool,
}

/// Hides the keys in a text that leaves this computer, for example in a message to a chat.
#[derive(Clone, Copy, Debug)]
pub struct Outgoing<'r> {
    redactor: &'r Redactor,
    keeps_phone_numbers: bool,
}

impl Redactor {
    #[must_use]
    pub fn new(is_on: bool) -> Self {
        Self {
            is_on,
            prefixes: RwLock::new(Prefixes::known()),
            prefixes_of_growing: OnceLock::new(),
            added: Mutex::default(),
        }
    }

    #[must_use]
    pub const fn is_enabled(&self) -> bool {
        self.is_on
    }

    /// Adds the patterns of a plugin, and gives the number of the new ones. `source` names the plugin in the log. A
    /// pattern that is wrong or already there is only a line of the log. An empty text stands for an entry of a plugin
    /// that is no text, such as `None`: Hermes writes the same line for both.
    ///
    /// # Errors
    ///
    /// If a pattern does not fit to the others, for example because both have a group with the same name. Hermes keeps
    /// such a pattern, so from then on nothing can be added. The search stays as it was. It is also an error if Python
    /// has another exception than `re.error` for a pattern. Then none of `patterns` is added.
    pub fn add_patterns(
        &self,
        source: &str,
        patterns: &[&str],
    ) -> std::result::Result<usize, AddError> {
        // This writes to the log, and the log uses `prefixes`. So only `added` is locked meanwhile.
        let mut added = self.added.lock().unwrap_or_else(PoisonError::into_inner);
        added.add(&self.prefixes, source, patterns)
    }

    fn prefixes(&self) -> Arc<Prefixes> {
        let prefixes = self.prefixes.read();
        Arc::clone(&prefixes.unwrap_or_else(PoisonError::into_inner))
    }

    fn prefixes_of_growing(&self) -> &Prefixes {
        self.prefixes_of_growing.get_or_init(|| self.prefixes())
    }

    #[must_use]
    pub fn redact(&self, text: &str, options: Options) -> String {
        if text.is_empty() || !(self.is_on || options.always) {
            return text.to_owned();
        }
        self.search(text.to_owned(), options, None)
            .unwrap_or_else(|_| UNAVAILABLE.to_owned())
    }

    /// Formats a log entry using the current redaction setting. `head` includes the separator before the message.
    /// `logger` is the Hermes logger name. Access logs also get strict URL filtering when redaction is off. `details`
    /// are the lines below the message, such as a traceback. They keep their line breaks.
    #[must_use]
    pub fn log_entry(&self, logger: &str, head: &str, message: &str, details: &str) -> String {
        /// `hermes logs` takes each line with a time for a new event.
        static TIME: LazyLock<Pattern> = LazyLock::new(|| {
            anywhere(
                r"(?<=\d{4}-\d{2}-\d{2})[T ](?=\d{2}:\d{2}:\d{2})",
                Flags::NONE,
            )
        });
        // A text from outside cannot make a line that looks like another event.
        let message = self.redact(message, Options::default());
        let message = message.replace(|sign| sign == '\n' || is_unsafe_in_log(sign), " ");
        let separator = if details.is_empty() { "" } else { "\n" };
        // The name of a key can be in the head.
        let entry = [head, &message, separator, details].concat();
        let entry = self.redact(&entry, Options::default());
        let entry = if logger == WEB_SERVER || self.is_on && entry.contains("://") {
            address::redact_strictly(entry).unwrap_or_else(|_| UNAVAILABLE.to_owned())
        } else {
            entry
        };
        let Some((line, details)) = entry.split_once('\n') else {
            return entry;
        };
        let details = details.replace(is_unsafe_in_log, " ");
        let details = TIME.replace(details, |_| Ok(Some("_".to_owned())));
        format!("{line}\n{}", details.as_deref().unwrap_or(UNAVAILABLE))
    }

    /// The form of a command or a question for the person who has to answer: without keys, and with a name for each
    /// sign that has no picture. In a command, half of a surrogate pair has one too. `always` is the one of [`Options`].
    #[must_use]
    pub fn redact_shown(
        &self,
        text: &(impl AsRef<Wtf8> + ?Sized),
        shown: Shown,
        always: bool,
    ) -> String {
        let python = text.as_ref();
        if python.is_empty() {
            return String::new();
        }
        let options = Options {
            always,
            ..Options::default()
        };
        let text = python.to_string_lossy();
        let mut surrogates = fields::Surrogates::new(&text);
        let is_command = shown == Shown::Command;
        let text = match python.as_str() {
            Err(_) if is_command => surrogates.hold(python),
            _ => text.clone().into_owned(),
        };
        let redacted = if self.is_on || options.always {
            self.search(text, options, is_command.then_some(&mut surrogates))
                .unwrap_or_else(|_| {
                    surrogates.clear();
                    UNAVAILABLE.to_owned()
                })
        } else {
            text
        };
        shown::show(&redacted, shown, &surrogates).unwrap_or_else(|_| UNAVAILABLE.to_owned())
    }

    /// For a text that leaves this computer. The phone numbers are the setting `security.redact_phone_numbers`.
    #[must_use]
    pub fn outgoing(&self, keeps_phone_numbers: bool) -> Outgoing<'_> {
        Outgoing {
            redactor: self,
            keeps_phone_numbers,
        }
    }

    /// Each rule sees the text that the one before it wrote, so the order is a part of the result.
    fn search(
        &self,
        mut text: String,
        options: Options,
        mut surrogates: Option<&mut fields::Surrogates<'_>>,
    ) -> Result<String> {
        let prefixes = self.prefixes();
        let hide = if options.file_read {
            Hide::OnlyKind(prefixes.starts())
        } else {
            Hide::KeepsEnds
        };
        let is_program = (options.code_file || options.file_read) && !options.secret_file;
        text = private_key::redact(text)?;
        text = prefixes.redact(text, hide)?;
        text = tokens::redact_dotted(text, hide)?;
        let mut commands = Vec::new();
        if options.secret_file {
            text = stores::redact(text, hide)?;
            commands = stores::names_of_commands(&text)?;
        }
        if !is_program {
            text = stores::outside(text, &commands, |text| {
                let text = settings::redact_equals(text, hide)?;
                let text = fields::redact(text, hide, surrogates.as_deref_mut())?;
                settings::redact_yaml(text, hide)
            })?;
        }
        text = command_line::redact(text, hide)?;
        text = settings::redact_labelled(text, hide)?;
        if options.always {
            text = address::redact_user_setting(text)?;
        }
        text = headers::redact_authorization(text)?;
        text = headers::redact(text)?;
        text = tokens::redact_telegram(text)?;
        text = address::redact(text, hide, is_program)?;
        if options.always {
            text = address::redact_network_path(text)?;
        }
        text = connection::redact(text, is_program)?;
        text = tokens::redact_jwt(text)?;
        text = tokens::redact_sign_in_link(text)?;
        if options.in_addresses {
            text = address::redact_strictly(text)?;
        }
        text = address::redact_form(text)?;
        if !options.keeps_phone_numbers {
            text = tokens::redact_phone_numbers(text)?;
        }
        Ok(text)
    }
}

impl Outgoing<'_> {
    /// Hides the keys, also if the person turned the search off.
    #[must_use]
    pub fn redact(&self, text: &str) -> String {
        /// `Bearer …`, whatever comes after it. An English text about a bearer has no such long word.
        static BEARER: LazyLock<Pattern> = LazyLock::new(|| {
            anywhere(
                r"(?<![A-Za-z0-9_])Bearer\s+(?:\[[^\]]+\]|[A-Za-z0-9._~+/-]{20,}=*)",
                Flags::IGNORE_CASE,
            )
        });
        let options = Options {
            always: true,
            keeps_phone_numbers: self.keeps_phone_numbers,
            ..Options::default()
        };
        let text = self.redactor.redact(text, options);
        if !text.to_lowercase().contains("earer") {
            return text;
        }
        BEARER
            .replace(text, |_| Ok(Some("Bearer [redacted]".to_owned())))
            .unwrap_or_else(|_| UNAVAILABLE.to_owned())
    }
}

/// A sign that a program can take for the end of a line. The details of an entry can have the usual line break.
fn is_unsafe_in_log(sign: char) -> bool {
    sign != '\n'
        && matches!(
            sign,
            '\0'..='\x1f' | '\x7f' | '\u{85}' | '\u{2028}' | '\u{2029}'
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_of_a_text_is_shown_after_a_failed_search() {
        // `fancy-regex` cannot build so many groups inside each other, so `add_patterns` refuses this pattern.
        let pattern = format!("one_{}a{}", "(?:".repeat(61), ")".repeat(61));
        let redactor = Redactor::new(true);
        let prefixes = Prefixes::new(&[&pattern]).expect("a pattern of Python");
        *redactor.prefixes.write().expect("no other thread") = Arc::new(prefixes);
        let hidden = "[redaction-unavailable]";
        let text = "one_a and more";
        assert_eq!(redactor.redact(text, Options::default()), hidden);
        assert_eq!(redactor.redact_shown(text, Shown::Command, false), hidden);
        assert_eq!(redactor.outgoing(false).redact(text), hidden);
        let line = redactor.log_entry("gateway.run", "INFO gateway.run: ", text, "");
        assert_eq!(line, format!("INFO gateway.run: {hidden}"));
    }

    #[test]
    fn approval_display_keeps_lone_surrogate_escapes_in_json_headers() {
        // Recorded directly from Hermes v1.0.8 `agent.redact.redact_approval_display`
        // (ferrmes-euo.5 lone-surrogate regression).
        let redactor = Redactor::new(true);
        let cases = [
            (
                r#"{"x-api-key": "\ud800abcdefghijklmnopqrst"}"#,
                r#"{"x-api-key": "\ud800abcde...qrst"}"#,
            ),
            (
                r#"{"apikey": "\ud800abcdefghijklmnopqrst"}"#,
                r#"{"apikey": "\ud800abcde...qrst"}"#,
            ),
            (
                r#"{"x-api-key": "\ud800\ud800\ud800\ud800abcdefghijklmnop"}"#,
                "{\"x-api-key\": \"⟨\\ud800 ×4⟩ab...mnop\"}",
            ),
            (
                r#"{"x-api-key": "\ud800\ud800\ud800abcdefghijklmnopq"}"#,
                r#"{"x-api-key": "\ud800\ud800\ud800abc...nopq"}"#,
            ),
            (
                r#"{"x-api-key": "\ud800\ud801abcdefghijklmnopqr"}"#,
                r#"{"x-api-key": "\ud800\ud801abcd...opqr"}"#,
            ),
            (
                r#"{"x-api-key": "abcdefghijklmnopqrs\ud800"}"#,
                r#"{"x-api-key": "abcdef...qrs\ud800"}"#,
            ),
            (
                r#"{"x-api-key": "abcdefghijklmnop\ud800\ud800\ud800\ud800"}"#,
                "{\"x-api-key\": \"abcdef...⟨\\ud800 ×4⟩\"}",
            ),
            (
                r#"{"x-api-key": "\ud800\udc00abcdefghijklmnopqrst"}"#,
                "{\"x-api-key\": \"\u{10000}abcde...qrst\"}",
            ),
            (
                r#"{"x-api-key": "\ud800\ud800\udc00abcdefghijklmnopqr"}"#,
                "{\"x-api-key\": \"\\ud800\u{10000}abcd...opqr\"}",
            ),
            (
                r#"{"x-api-key": "\udca5\ud83dabcd123456789012"}"#,
                r#"{"x-api-key": "\udca5\ud83dabcd...9012"}"#,
            ),
            (
                r#"{"x-api-token": "\ud800aBcDeFgHiJkLmNoPqRsTuV"}"#,
                r#"{"x-api-token": "***"}"#,
            ),
            (
                r#"{"Cookie": "\ud800=abcdefghijklmnopqrst"}"#,
                r#"{"Cookie": "\ud800=abcd...qrst"}"#,
            ),
            (
                r#"{"x-api-key": "\ud800abcdefghijklmnopqrst"#,
                r#"{"x-api-key": "\ud800abcde...qrst"#,
            ),
            (
                r#"{"x-api-key": "\ud800\\abcdefghijklmnopqr"}"#,
                r#"{"x-api-key": "\ud800\\abcd...opqr"}"#,
            ),
            (
                // Real private-use chars in the input must not collide with placeholders.
                "{\"x-api-key\": \"\\ud800abcdefghijklmnopqrst\"} \u{f0000}",
                "{\"x-api-key\": \"\\ud800abcde...qrst\"} \\U000f0000",
            ),
            (
                // The same for a private-use char that an escape stands for, before and after the half pair.
                r#"{"x-api-key": "\ud800abcdefghijklmnopqrst", "x-api-key": "\udb80\udc00abcdefghijklmnopqrst"}"#,
                r#"{"x-api-key": "\ud800abcde...qrst", "x-api-key": "\U000f0000abcde...qrst"}"#,
            ),
            (
                r#"{"x-api-key": "\udb80\udc00abcdefghijklmnopqrst", "x-api-key": "\ud800abcdefghijklmnopqrst"}"#,
                r#"{"x-api-key": "\U000f0000abcde...qrst", "x-api-key": "\ud800abcde...qrst"}"#,
            ),
            (
                r#"{"x-api-key": "\ud800\udb80\udc00\ud800\udb80\udc00abcdefghijklmnopqrst"}"#,
                r#"{"x-api-key": "\ud800\U000f0000\ud800\U000f0000ab...qrst"}"#,
            ),
        ];
        for (input, expected) in cases {
            assert_eq!(
                redactor.redact_shown(input, Shown::Command, false),
                expected,
                "input: {input}"
            );
        }
    }
}
