//! `sudo` in a command: where it stands, the password it gets, and the messages it prints.
//!
//! The rules are copied from `terminal_backends/sudo.py` of Hermes Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`).

use std::fmt;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError, Weak};

use ferrmes_redact::{KnownSecrets, Sureness};
use ferrmes_tools::json_fmt::sha256_hex;
use regex::Regex;

use crate::askpass;
use crate::capture::Watch;
use crate::host::Host;
use crate::loggers;
use crate::text::{Quotes, is_python_space, split_words};

const WRONG_PASSWORD_TEXT: &str = r"^[ \t]*(?:\[sudo[^\]\n]*\][^\n]*?:[ \t]*)?(?:sudo(?:-rs)?:[ \t]*(?:(?:maximum[ \t]+)?[\p{Nd}]+[ \t]+)?(?:incorrect (?:password|authentication) attempts?|authentication failed)|(?:sudo(?:-rs)?:[ \t]*)?(?:sorry|authentication failed), try again)";
const NEEDS_USER_TEXTS: [&str; 3] = [
    "sudo: a password is required",
    "sudo: no tty present",
    "sudo: a terminal is required",
];

/// A pattern that ignores the case as Python does it: `i` also stands for the Turkish letters `İ` and `ı`.
fn without_case(pattern: &str) -> Option<Regex> {
    Regex::new(&format!("(?im){}", pattern.replace('i', "[iİı]"))).ok()
}

static WRONG_PASSWORD: LazyLock<Option<Regex>> =
    LazyLock::new(|| without_case(WRONG_PASSWORD_TEXT));

static SUDO_MESSAGES: LazyLock<Option<Regex>> = LazyLock::new(|| {
    let texts = NEEDS_USER_TEXTS.map(regex::escape).join("|");
    without_case(&format!("{texts}|(?:{WRONG_PASSWORD_TEXT})"))
});
/// Each message has one of these words.
const SUDO_MESSAGE_CUES: [&str; 3] = ["sudo", "sorry", "authentication"];

/// The messages of `sudo` that the capture looks for before it hides secrets. A password can be a word of them.
pub(crate) fn watch() -> Option<Watch> {
    SUDO_MESSAGES.as_ref().map(|pattern| Watch {
        pattern,
        cues: &SUDO_MESSAGE_CUES,
    })
}

/// Whether `sudo` says that the password is wrong.
pub(crate) fn refuses_password(output: &str) -> bool {
    WRONG_PASSWORD
        .as_ref()
        .is_some_and(|pattern| pattern.is_match(output))
}

/// Asks the user for the password of `sudo`.
pub trait SudoPrompt: Send + Sync {
    /// Waits for the answer. An empty text means that the user gave none.
    ///
    /// # Errors
    ///
    /// The prompt could not be shown. The command then runs without a password.
    fn password(&self, command: &str) -> Result<String, Box<dyn std::error::Error + Send + Sync>>;
}

/// Who can answer a question for the password.
#[derive(Clone, Default)]
pub enum SudoUser {
    /// Nobody is attached to answer a password prompt.
    #[default]
    Unreachable,
    /// Nobody, because the run answers one question or belongs to a helper agent. The answer then has a tip.
    Absent,
    /// A person at this prompt. In a chat without `HERMES_SESSION_KEY`, a typed password counts for the same `Arc` only.
    /// So each person has their own one, and it stays the same for all their calls.
    Present(Arc<dyn SudoPrompt>),
}

impl fmt::Debug for SudoUser {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Unreachable => "Unreachable",
            Self::Absent => "Absent",
            Self::Present(_) => "Present",
        })
    }
}

/// Who typed a password. Nobody else can use it.
#[derive(Clone)]
pub(crate) enum Owner {
    /// The chat with this session key.
    Chat(String),
    /// The person at this prompt. The pointer keeps the address in use, so no later prompt can get the same one.
    Person(Weak<dyn SudoPrompt>),
}

impl PartialEq for Owner {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Chat(key), Self::Chat(other)) => key == other,
            (Self::Person(prompt), Self::Person(other)) => prompt.ptr_eq(other),
            _ => false,
        }
    }
}

impl Owner {
    /// Nothing for a chat without a key where nobody can answer. Such a chat never has a typed password.
    fn of(host: &Host) -> Option<Self> {
        let key = host.session_value("HERMES_SESSION_KEY");
        match (key.filter(|key| !key.is_empty()), &host.sudo_user) {
            (Some(key), _) => Some(Self::Chat(key)),
            (None, SudoUser::Present(prompt)) => Some(Self::Person(Arc::downgrade(prompt))),
            (None, _) => None,
        }
    }

    fn is_gone(&self) -> bool {
        matches!(self, Self::Person(prompt) if prompt.strong_count() == 0)
    }
}

/// The passwords that the users typed.
#[derive(Default)]
pub(crate) struct TypedPasswords(Mutex<Vec<(Owner, String)>>);

impl fmt::Debug for TypedPasswords {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("TypedPasswords(..)")
    }
}

impl TypedPasswords {
    fn lock(&self) -> MutexGuard<'_, Vec<(Owner, String)>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn get(&self, owner: &Owner) -> Option<String> {
        let passwords = self.lock();
        let (_, password) = passwords.iter().find(|(known, _)| known == owner)?;
        Some(password.clone())
    }

    fn keep(&self, owner: &Owner, password: &str) {
        let mut passwords = self.lock();
        passwords.retain(|(known, _)| known != owner && !known.is_gone());
        passwords.push((owner.clone(), password.to_owned()));
    }

    fn forget(&self, owner: &Owner) -> bool {
        let mut passwords = self.lock();
        let before = passwords.len();
        passwords.retain(|(known, _)| known != owner);
        passwords.len() < before
    }
}

/// The password of `sudo` for one call.
#[derive(Clone)]
pub(crate) struct Access {
    /// `SUDO_PASSWORD` of the settings. An empty one counts too, and then nobody is asked.
    pub(crate) configured: Option<String>,
    pub(crate) typed: Arc<TypedPasswords>,
    pub(crate) owner: Option<Owner>,
    pub(crate) user: SudoUser,
    pub(crate) is_gateway: bool,
    pub(crate) shown_home: String,
}

impl fmt::Debug for Access {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Access")
            .field("user", &self.user)
            .finish_non_exhaustive()
    }
}

impl Access {
    /// `user` is the one of the host, or a cover around it.
    pub(crate) fn new(host: &Host, typed: &Arc<TypedPasswords>, user: SudoUser) -> Self {
        Self {
            configured: host.variable("SUDO_PASSWORD"),
            typed: Arc::clone(typed),
            owner: Owner::of(host),
            user,
            is_gateway: host.is_on("HERMES_GATEWAY_SESSION"),
            shown_home: host.shown_home(),
        }
    }

    /// Changes the output of a command where `sudo` failed.
    pub(crate) fn explain(&self, command: &str, output: String, messages: &[&str]) -> Explained {
        let mut evidence = output.clone();
        for message in messages {
            evidence.push('\n');
            evidence.push_str(message);
        }
        let mut output = output;
        let home = &self.shown_home;
        let is_absent = matches!(self.user, SudoUser::Absent);
        if (self.is_gateway || is_absent)
            && NEEDS_USER_TEXTS.iter().any(|text| evidence.contains(text))
        {
            let (start, end) = if is_absent {
                (
                    "This session cannot prompt for a sudo password. Add",
                    ", or run the command without sudo.",
                )
            } else {
                ("To enable sudo over messaging, add", ".")
            };
            output = format!(
                "{output}\n\n💡 Tip: {start} SUDO_PASSWORD to {home}/.env on the agent machine{end}"
            );
        }
        let is_refused = refuses_password(&evidence);
        // A password of the settings is a choice of the owner, so only a typed one goes.
        let is_forgotten = self.configured.is_none()
            && is_refused
            && rewrite(command, Form::Input).1 > 0
            && self
                .owner
                .as_ref()
                .is_some_and(|owner| self.typed.forget(owner));
        if is_forgotten && matches!(self.user, SudoUser::Present(_)) {
            output.push_str(
                "\n\n⚠️ Sudo authentication failed — cached password cleared. \
                 You will be prompted again on the next sudo command.",
            );
        }
        Explained {
            output,
            is_refused,
            is_forgotten,
        }
    }
}

/// An output with the notes about `sudo`.
#[derive(Debug)]
pub(crate) struct Explained {
    pub(crate) output: String,
    pub(crate) is_refused: bool,
    pub(crate) is_forgotten: bool,
}

/// A question about `sudo` that only a shell can answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Probe {
    NeedsNoPassword,
    TakesAskpass,
}

/// A command that is ready for the shell, and the lines with the password for its input.
pub(crate) struct Ready {
    pub(crate) command: String,
    pub(crate) input: Option<String>,
}

impl fmt::Debug for Ready {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Ready")
            .field("command", &self.command)
            .finish_non_exhaustive()
    }
}

/// Changes each `sudo` so it takes the password from ferrmes. Without a password the command stays as it is and fails.
pub(crate) fn prepare(
    command: &str,
    access: &Access,
    secrets: &KnownSecrets,
    answers: &dyn Fn(Probe) -> bool,
) -> Ready {
    let unchanged = || Ready {
        command: command.to_owned(),
        input: None,
    };
    let (rewritten, count) = rewrite(command, Form::Input);
    if count == 0 {
        return unchanged();
    }
    let known = access
        .configured
        .clone()
        .or_else(|| access.typed.get(access.owner.as_ref()?));
    let password = match (known, &access.user) {
        (Some(password), _) => password,
        (None, SudoUser::Present(prompt)) => {
            // An account that needs no password must not get a question. The answer can change, so each call asks again.
            if answers(Probe::NeedsNoPassword) {
                return unchanged();
            }
            match prompt.password(command) {
                Ok(password) if !password.is_empty() => {
                    if let Some(owner) = &access.owner {
                        access.typed.keep(owner, &password);
                    }
                    password
                }
                Ok(_) => return unchanged(),
                Err(error) => {
                    tracing::warn!(
                        target: loggers::TOOL,
                        "sudo password prompt failed; the command continues without a password: {error}"
                    );
                    return unchanged();
                }
            }
        }
        (None, _) => return unchanged(),
    };
    // `sudo` leaves the line in the input when it needs no password, and the next program can print it. So the password
    // must be known as a secret before the command starts.
    let origin = format!("sudo-password:{}", &sha256_hex(&password)[..16]);
    secrets.publish(&origin, &[("SUDO_PASSWORD", &password)], Sureness::Password);
    let input = Some(format!("{password}\n").repeat(count));
    if !askpass::has_own_input(command)
        && answers(Probe::TakesAskpass)
        && let Some(words) = askpass::sudo_words(command)
    {
        let prologue = askpass::prologue(count, askpass::has_background_sudo(command), &words);
        let command = rewrite(command, Form::Askpass).0;
        return Ready {
            command: prologue + &command,
            input,
        };
    }
    Ready {
        command: rewritten,
        input,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Space,
    Comment,
    Operator,
    Word,
    Escape,
    /// A letter inside a group. Nothing in it is an operator of the line.
    Skipped,
}

/// A part of a command line. All parts together are the whole line.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Part<'a> {
    pub(crate) kind: Kind,
    pub(crate) start: usize,
    pub(crate) text: &'a str,
    pub(crate) starts_command: bool,
}

impl Part<'_> {
    pub(crate) fn end(&self) -> usize {
        self.start + self.text.len()
    }

    fn is_new_line(&self) -> bool {
        self.kind == Kind::Space && self.text == "\n"
    }
}

/// How the line is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reading {
    /// Every word counts, also inside a group.
    Words,
    /// Only the operators outside each group count.
    OuterOperators,
}

/// Splits a command line without a full parser of the shell. It knows quotes, escapes, comments and groups.
pub(crate) fn parts(command: &str, reading: Reading) -> Vec<Part<'_>> {
    let is_outer = reading == Reading::OuterOperators;
    let pairs = if is_outer {
        ["&&", "||", "&>"]
    } else {
        ["&&", "||", ";;"]
    };
    let mut found = Vec::new();
    let mut at_start = true;
    let (mut round, mut curly) = (0_usize, 0_usize);
    let mut at = 0;
    while let Some(letter) = command[at..].chars().next() {
        let rest = &command[at..];
        let in_group = round > 0 || curly > 0;
        let starts_command = at_start;
        let next = rest[letter.len_utf8()..].chars().next();
        let (kind, length) = if is_python_space(letter) {
            at_start = at_start || letter == '\n';
            let kind = if is_outer && in_group {
                Kind::Skipped
            } else {
                Kind::Space
            };
            (kind, letter.len_utf8())
        } else if letter == '#' {
            (Kind::Comment, rest.find('\n').unwrap_or(rest.len()))
        } else if is_outer && letter == '\\' && next.is_some() {
            (Kind::Escape, 1 + next.map_or(0, char::len_utf8))
        } else if is_outer && matches!(letter, '\'' | '"') {
            (Kind::Word, word_length(rest))
        } else if is_outer
            && (matches!(letter, '(' | ')')
                || (letter == '{' && next.is_some_and(is_python_space))
                || (letter == '}' && curly > 0))
        {
            match letter {
                '(' => round += 1,
                ')' => round = round.saturating_sub(1),
                '{' => curly += 1,
                _ => curly -= 1,
            }
            (Kind::Operator, 1)
        } else if is_outer && in_group {
            (Kind::Skipped, letter.len_utf8())
        } else if pairs.iter().any(|pair| rest.starts_with(pair)) {
            at_start = true;
            (Kind::Operator, 2)
        } else if matches!(letter, ';' | '|' | '&' | '(' | ')') {
            at_start = letter != ')';
            (Kind::Operator, 1)
        } else {
            let length = word_length(rest);
            at_start = at_start && is_assignment(&rest[..length]);
            (Kind::Word, length)
        };
        found.push(Part {
            kind,
            start: at,
            text: &rest[..length],
            starts_command,
        });
        at += length;
    }
    found
}

/// The length of the word at the start. An open quote goes to the end.
fn word_length(text: &str) -> usize {
    let mut quote = None;
    let mut letters = text.char_indices().peekable();
    while let Some((at, letter)) = letters.next() {
        match quote {
            Some('\'') => {
                if letter == '\'' {
                    quote = None;
                }
            }
            Some(_) => match letter {
                '\\' => {
                    letters.next();
                }
                '"' => quote = None,
                _ => {}
            },
            None => match letter {
                '\'' | '"' => quote = Some(letter),
                '\\' => {
                    letters.next();
                }
                ';' | '|' | '&' | '(' | ')' => return at,
                _ if is_python_space(letter) => return at,
                _ => {}
            },
        }
    }
    text.len()
}

/// The `$` of a pattern in Python also fits before a line end, so `A<line end>=x` counts too.
fn is_assignment(word: &str) -> bool {
    word.split_once('=').is_some_and(|(name, _)| {
        crate::script::is_shell_name(name.strip_suffix('\n').unwrap_or(name))
    })
}

/// How `sudo` gets the password.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Form {
    /// From its input.
    Input,
    /// From a helper program.
    Askpass,
}

/// Where the reader stands in the options of `env`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EnvPlace {
    Outside,
    Options,
    /// The word is the value of the option before it.
    Value,
    Assignments,
}

/// Adds the options for the password to each `sudo` that the line runs, and gives their number. Text in quotes and
/// scripts for another shell stay as they are.
pub(crate) fn rewrite(command: &str, form: Form) -> (String, usize) {
    let mut output = String::with_capacity(command.len());
    let mut count = 0;
    let mut place = EnvPlace::Outside;
    for part in parts(command, Reading::Words) {
        if part.kind == Kind::Operator || part.is_new_line() {
            place = EnvPlace::Outside;
        }
        let can_run =
            part.kind == Kind::Word && (part.starts_command || place != EnvPlace::Outside);
        let is_sudo = can_run && is_sudo_word(part.text, &mut place);
        count += usize::from(is_sudo);
        match form {
            Form::Input if is_sudo => {
                output.push_str(part.text);
                output.push_str(" -S -p ''");
            }
            Form::Askpass if is_sudo => {
                output.push_str(askpass::BEFORE_SUDO);
                output.push_str(part.text);
                output.push_str(askpass::AFTER_SUDO);
            }
            _ => output.push_str(part.text),
        }
    }
    (output, count)
}

/// Whether the word is the program `sudo`. It also moves the place in the options of `env`.
fn is_sudo_word(text: &str, place: &mut EnvPlace) -> bool {
    let words = split_words(text, Quotes::Removed).unwrap_or_default();
    let is_plain = !text.contains(['$', '`', '*', '?', '[', ']', '~', '<', '>', '{', '}']);
    let ([word], true) = (words.as_slice(), is_plain) else {
        *place = EnvPlace::Outside;
        return false;
    };
    match *place {
        EnvPlace::Outside if is_assignment(text) => return false,
        EnvPlace::Value => {
            *place = EnvPlace::Options;
            return false;
        }
        EnvPlace::Options if matches!(word.as_str(), "-" | "--") => {
            *place = EnvPlace::Assignments;
            return false;
        }
        EnvPlace::Options
            if matches!(
                word.as_str(),
                "-u" | "--unset" | "-C" | "--chdir" | "-a" | "--argv0"
            ) =>
        {
            *place = EnvPlace::Value;
            return false;
        }
        EnvPlace::Options if is_env_option(word) => return false,
        EnvPlace::Options if word.starts_with('-') => {
            *place = EnvPlace::Outside;
            return false;
        }
        EnvPlace::Options | EnvPlace::Assignments if is_assignment(word) => {
            *place = EnvPlace::Assignments;
            return false;
        }
        EnvPlace::Outside | EnvPlace::Options | EnvPlace::Assignments => {}
    }
    let program = word.rsplit('/').next().unwrap_or_default();
    *place = if program == "env" {
        EnvPlace::Options
    } else {
        EnvPlace::Outside
    };
    program == "sudo"
}

/// An option of `env` that has no value, or has it in the same word.
fn is_env_option(word: &str) -> bool {
    matches!(
        word,
        "-i" | "--ignore-environment" | "-0" | "--null" | "-v" | "--debug"
    ) || ["--unset=", "--chdir=", "--argv0="]
        .iter()
        .any(|option| word.starts_with(option))
        || (["-u", "-C", "-a"]
            .iter()
            .any(|option| word.starts_with(option))
            && word.chars().count() > 2)
}

/// Changes `a && b &` to `a && { b & }`. Bash otherwise runs `b` in a second shell that waits for it, and the output of
/// the command stays open.
pub(crate) fn rewrite_compound_background(command: &str) -> String {
    let mut chain_end = None;
    let mut found = Vec::new();
    for part in parts(command, Reading::OuterOperators) {
        let is_operator = part.kind == Kind::Operator;
        if is_operator && matches!(part.text, "&&" | "||") {
            chain_end = Some(part.end());
        } else if part.is_new_line() || (is_operator && matches!(part.text, ";" | "|" | "}")) {
            chain_end = None;
        } else if is_operator && part.text == "&" {
            // `>& file` is a redirection.
            let before = command[..part.start].trim_end_matches(is_python_space);
            if before.ends_with(['<', '>']) {
                continue;
            }
            if let Some(end) = chain_end.take() {
                found.push((end, part.start));
            }
        }
    }
    let mut result = command.to_owned();
    // From the end to the start, so the places before stay right.
    for (chain_end, sign) in found.into_iter().rev() {
        let inner = &result[chain_end..sign];
        let start = sign - inner.trim_start_matches(is_python_space).len();
        let suffix = &result[sign + 1..];
        let tail = suffix.trim_start_matches([' ', '\t']);
        // `{ b & } c` is an error in bash, so a command after the group needs a separator.
        let needs_separator = tail.starts_with("&>")
            || tail
                .chars()
                .next()
                .is_some_and(|letter| !";\n&|)}".contains(letter));
        let separator = if needs_separator { " ;" } else { "" };
        result = format!(
            "{}{{ {}& }}{separator}{suffix}",
            &result[..start],
            &result[start..sign]
        );
    }
    result
}
