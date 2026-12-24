//! The mailbox on a server (IMAP), with the steps, the answers and the errors of `imaplib.IMAP4`.
//!
//! It has the orders that Hermes uses. An order is one text without a second part.

use std::{collections::HashMap, sync::LazyLock};

use ferrmes_base::python::{quoted_bytes, words};
use ferrmes_net::trust::Trust;
use indexmap::IndexMap;
use regex::bytes::Regex;
use rustix::rand::{GetRandomFlags, getrandom};

use crate::{
    text::{NotAscii, ascii},
    wire::{Place, SystemError, Wire},
};

/// The longest line that the server may send.
const LONGEST_LINE: usize = 1_000_000;

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ImapError {
    /// `IMAP4.error`: the server refuses an order, or the order does not fit now.
    #[error("{0}")]
    Refused(String),
    /// `IMAP4.abort`: the connection is of no use any more.
    #[error("{0}")]
    Abort(String),
    /// `IMAP4.readonly`
    #[error("{0}")]
    ReadOnly(String),
    #[error(transparent)]
    NotAscii(#[from] NotAscii),
    #[error(transparent)]
    System(#[from] SystemError),
}

impl ImapError {
    /// The class in Python.
    pub fn class(&self) -> &'static str {
        match self {
            Self::Refused(_) => "imaplib:IMAP4.error",
            Self::Abort(_) => "imaplib:IMAP4.abort",
            Self::ReadOnly(_) => "imaplib:IMAP4.readonly",
            Self::NotAscii(_) => "builtins:UnicodeEncodeError",
            Self::System(error) => error.class,
        }
    }
}

type Result<T> = std::result::Result<T, ImapError>;

/// One thing that the server sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Data {
    None,
    Text(Vec<u8>),
    /// A line, and the bytes that it announces: `1 (RFC822 {120}` and the mail.
    Literal(Vec<u8>, Vec<u8>),
}

/// The word of the server (`OK` or `NO`) and what it sent.
pub type Answer = (String, Vec<Data>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Logout,
    NonAuth,
    Auth,
    Selected,
}

impl State {
    fn name(self) -> &'static str {
        match self {
            Self::Logout => "LOGOUT",
            Self::NonAuth => "NONAUTH",
            Self::Auth => "AUTH",
            Self::Selected => "SELECTED",
        }
    }
}

/// When the server takes an order. `None` for an order that `imaplib` does not know.
fn states(order: &str) -> Option<&'static [State]> {
    use State::{Auth, Logout, NonAuth, Selected};
    Some(match order {
        "CAPABILITY" | "LOGOUT" | "NOOP" => &[NonAuth, Auth, Selected, Logout],
        "AUTHENTICATE" | "LOGIN" | "STARTTLS" => &[NonAuth],
        "ENABLE" | "PROXYAUTH" => &[Auth],
        "CHECK" | "CLOSE" | "COPY" | "EXPUNGE" | "FETCH" | "MOVE" | "PARTIAL" | "SEARCH"
        | "SORT" | "STORE" | "THREAD" | "UID" | "UNSELECT" => &[Selected],
        "APPEND" | "CREATE" | "DELETE" | "DELETEACL" | "EXAMINE" | "GETACL" | "GETANNOTATION"
        | "GETQUOTA" | "GETQUOTAROOT" | "IDLE" | "LIST" | "LSUB" | "MYRIGHTS" | "NAMESPACE"
        | "RENAME" | "SELECT" | "SETACL" | "SETANNOTATION" | "SETQUOTA" | "STATUS"
        | "SUBSCRIBE" | "UNSUBSCRIBE" => &[Auth, Selected],
        _ => return None,
    })
}

#[expect(
    clippy::expect_used,
    reason = "the text is a constant, so a mistake in it breaks each test"
)]
fn pattern(text: &str) -> Regex {
    Regex::new(text).expect("a pattern of this program is right")
}

static UNTAGGED: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?-u)^\* ([A-Z-]+)(?: (.*))?"));
static STATUS: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?-u)^\* (\d+) ([A-Z-]+)(?: (.*))?"));
static LITERAL: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?-u)^.*\{(\d+)\}$"));
/// More about an answer, such as `[READ-ONLY]`.
static CODE: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?-u)^\[([A-Z-]+)(?: (.*))?\]"));
static TAGGED: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?-u)^([A-P]{4}\d+) ([A-Z]+) (.*)"));

fn text_of(bytes: &[u8]) -> String {
    ascii(bytes).into_owned()
}

/// `repr` of a list of answers.
fn shown(data: &[Data]) -> String {
    let one = |data: &Data| match data {
        Data::None => "None".to_owned(),
        Data::Text(text) => quoted_bytes(text),
        Data::Literal(line, bytes) => format!("({}, {})", quoted_bytes(line), quoted_bytes(bytes)),
    };
    let all: Vec<_> = data.iter().map(one).collect();
    format!("[{}]", all.join(", "))
}

/// The last thing of an answer, as a text.
fn last_text(data: &[Data]) -> String {
    match data.last() {
        Some(Data::Text(text)) => String::from_utf8_lossy(text).into_owned(),
        _ => String::new(),
    }
}

pub struct Imap {
    wire: Wire,
    state: State,
    /// Each order starts with this and its number, so that the server can name it in the answer.
    tag: String,
    count: u64,
    /// The answers to the orders, by their names.
    done: HashMap<Vec<u8>, Option<Answer>>,
    /// What the server sent beside that.
    others: IndexMap<String, Vec<Data>>,
    is_read_only: bool,
    is_safe: bool,
    capabilities: Vec<String>,
}

impl Imap {
    /// Connects to the server and asks what it can do. With `trust` the connection starts with TLS.
    pub async fn open(place: &Place, trust: Option<&Trust>) -> Result<Self> {
        let mut wire = Wire::open(place).await?;
        if let Some(trust) = trust {
            wire.start_tls(trust).await?;
        }
        let mut imap = Self {
            wire,
            state: State::Logout,
            tag: new_tag(),
            count: 0,
            done: HashMap::new(),
            others: IndexMap::new(),
            is_read_only: false,
            is_safe: false,
            capabilities: Vec::new(),
        };
        let greeted = imap.greet().await;
        if greeted.is_err() {
            imap.shutdown().await;
        }
        greeted.map(|()| imap)
    }

    async fn greet(&mut self) -> Result<()> {
        let welcome = self.read().await?;
        self.state = if self.others.contains_key("PREAUTH") {
            State::Auth
        } else if self.others.contains_key("OK") {
            State::NonAuth
        } else {
            let welcome = welcome.map_or("None".to_owned(), |line| quoted_bytes(&line));
            return Err(ImapError::Refused(welcome));
        };
        self.ask_capabilities().await?;
        let is_known = |name: &String| name == "IMAP4REV1" || name == "IMAP4";
        if self.capabilities.iter().any(is_known) {
            Ok(())
        } else {
            let text = "server not IMAP4 compliant";
            Err(ImapError::Refused(text.to_owned()))
        }
    }

    /// What the server can do, in capital letters.
    pub fn capabilities(&self) -> &[String] {
        &self.capabilities
    }

    async fn ask_capabilities(&mut self) -> Result<()> {
        let answer = self.order("CAPABILITY", &[]).await?;
        let (_, data) = self.collect(answer, "CAPABILITY");
        let Some(Data::Text(last)) = data.last() else {
            let text = "no CAPABILITY response from server";
            return Err(ImapError::Refused(text.to_owned()));
        };
        let last = text_of(last).to_uppercase();
        self.capabilities = words(&last).map(str::to_owned).collect();
        Ok(())
    }

    pub async fn starttls(&mut self, trust: &Trust) -> Result<Answer> {
        if self.is_safe {
            return Err(ImapError::Abort(
                "TLS session already established".to_owned(),
            ));
        }
        if !self.capabilities.iter().any(|name| name == "STARTTLS") {
            return Err(ImapError::Abort("TLS not supported by server".to_owned()));
        }
        let answer = self.order("STARTTLS", &[]).await?;
        if answer.0 != "OK" {
            let text = "Couldn't establish TLS session";
            return Err(ImapError::Refused(text.to_owned()));
        }
        self.wire.start_tls(trust).await?;
        self.is_safe = true;
        self.ask_capabilities().await?;
        Ok(self.collect(answer, "STARTTLS"))
    }

    pub async fn login(&mut self, user: &str, password: &str) -> Result<Answer> {
        let password = password.replace('\\', "\\\\").replace('"', "\\\"");
        let password = format!("\"{password}\"");
        let answer = self
            .order("LOGIN", &[user.as_bytes(), password.as_bytes()])
            .await?;
        if answer.0 != "OK" {
            return Err(ImapError::Refused(last_text(&answer.1)));
        }
        self.state = State::Auth;
        Ok(answer)
    }

    pub async fn select(&mut self, mailbox: &str, is_read_only: bool) -> Result<Answer> {
        self.others.clear();
        self.is_read_only = is_read_only;
        let order = if is_read_only { "EXAMINE" } else { "SELECT" };
        let answer = self.order(order, &[mailbox.as_bytes()]).await?;
        if answer.0 != "OK" {
            self.state = State::Auth;
            return Ok(answer);
        }
        self.state = State::Selected;
        if !is_read_only && self.others.contains_key("READ-ONLY") {
            let text = format!("{mailbox} is not writable");
            return Err(ImapError::ReadOnly(text));
        }
        let count = self.others.get("EXISTS").cloned();
        Ok((answer.0, count.unwrap_or_else(|| vec![Data::None])))
    }

    /// An order for mails by their lasting numbers: `uid("fetch", b"7", "(RFC822)")`.
    pub async fn uid(&mut self, order: &str, args: &[&[u8]]) -> Result<Answer> {
        let order = order.to_uppercase();
        let Some(allowed) = states(&order) else {
            let text = format!("Unknown IMAP4 UID command: {order}");
            return Err(ImapError::Refused(text));
        };
        self.check(&order, allowed)?;
        let args: Vec<_> = [order.as_bytes()]
            .into_iter()
            .chain(args.iter().copied())
            .collect();
        let answer = self.order("UID", &args).await?;
        let name = match order.as_str() {
            "SEARCH" | "SORT" | "THREAD" => &order,
            _ => "FETCH",
        };
        Ok(self.collect(answer, name))
    }

    /// An order that not each server knows.
    pub async fn xatom(&mut self, order: &str, args: &[&[u8]]) -> Result<Answer> {
        self.order(&order.to_uppercase(), args).await
    }

    pub async fn logout(&mut self) -> Result<Answer> {
        self.state = State::Logout;
        let answer = self.order("LOGOUT", &[]).await?;
        self.shutdown().await;
        Ok(answer)
    }

    pub async fn shutdown(&mut self) {
        self.wire.close().await;
    }

    fn check(&self, order: &str, allowed: &[State]) -> Result<()> {
        if allowed.contains(&self.state) {
            return Ok(());
        }
        let names: Vec<_> = allowed.iter().map(|state| state.name()).collect();
        let (now, names) = (self.state.name(), names.join(", "));
        Err(ImapError::Refused(format!(
            "command {order} illegal in state {now}, only allowed in states {names}"
        )))
    }

    /// Sends an order and waits for its answer.
    async fn order(&mut self, name: &str, args: &[&[u8]]) -> Result<Answer> {
        if let Some(allowed) = states(name) {
            self.check(name, allowed)?;
        }
        for word in ["OK", "NO", "BAD"] {
            self.others.shift_remove(word);
        }
        if self.others.contains_key("READ-ONLY") && !self.is_read_only {
            let text = "mailbox status changed to READ-ONLY";
            return Err(ImapError::ReadOnly(text.to_owned()));
        }
        let tag = format!("{}{}", self.tag, self.count).into_bytes();
        self.count += 1;
        self.done.insert(tag.clone(), None);
        for part in args.iter().chain([&name.as_bytes()]) {
            // A text comes from a setting. Bytes come from the server.
            if let Ok(text) = str::from_utf8(part) {
                NotAscii::check(text)?;
            }
        }
        let parts = [&*tag, name.as_bytes()];
        let parts: Vec<_> = parts.into_iter().chain(args.iter().copied()).collect();
        let line = [&*parts.join(&b' '), b"\r\n"].concat();
        let sent = self.wire.write(&line).await;
        sent.map_err(|error| ImapError::Abort(format!("socket error: {error}")))?;

        let is_logout = name == "LOGOUT";
        if !is_logout {
            self.check_bye()?;
        }
        let answer = self.answer_to(&tag, is_logout).await;
        let answer = answer.map_err(|error| match error {
            ImapError::Refused(why) => ImapError::Refused(format!("command: {name} => {why}")),
            ImapError::Abort(why) | ImapError::ReadOnly(why) => {
                ImapError::Abort(format!("command: {name} => {why}"))
            }
            other => other,
        })?;
        if !is_logout {
            self.check_bye()?;
        }
        if answer.0 == "BAD" {
            let data = shown(&answer.1);
            let text = format!("{name} command error: BAD {data}");
            return Err(ImapError::Refused(text));
        }
        Ok(answer)
    }

    async fn answer_to(&mut self, tag: &[u8], is_logout: bool) -> Result<Answer> {
        loop {
            if self.done.get(tag).is_some_and(Option::is_some) {
                return Ok(self.done.remove(tag).flatten().unwrap_or_default());
            }
            if is_logout && let Some(bye) = self.others.shift_remove("BYE") {
                return Ok(("BYE".to_owned(), bye));
            }
            self.check_bye()?;
            self.read().await?;
        }
    }

    fn check_bye(&self) -> Result<()> {
        match self.others.get("BYE") {
            Some(bye) => match bye.last() {
                Some(Data::Text(bye)) => Err(ImapError::Abort(text_of(bye))),
                _ => Err(ImapError::Abort(String::new())),
            },
            None => Ok(()),
        }
    }

    /// The answer with the things of this name that came beside it.
    fn collect(&mut self, answer: Answer, name: &str) -> Answer {
        if answer.0 == "NO" {
            return answer;
        }
        let data = self.others.shift_remove(name);
        (answer.0, data.unwrap_or_else(|| vec![Data::None]))
    }

    fn keep(&mut self, name: &str, data: Data) {
        self.others.entry(name.to_owned()).or_default().push(data);
    }

    /// Reads one answer. `None` when the server waits for more of the order.
    async fn read(&mut self) -> Result<Option<Vec<u8>>> {
        let line = self.line().await?;
        let part = |bytes: Option<regex::bytes::Match<'_>>| {
            bytes.map_or_else(Vec::new, |part| part.as_bytes().to_owned())
        };
        let (name, data);
        if let Some(found) = TAGGED
            .captures(&line)
            .filter(|_| line.starts_with(self.tag.as_bytes()))
        {
            let tag = part(found.get(1));
            let Some(open) = self.done.get_mut(&tag) else {
                let line = quoted_bytes(&line);
                let text = format!("unexpected tagged response: {line}");
                return Err(ImapError::Abort(text));
            };
            name = text_of(&part(found.get(2)));
            data = part(found.get(3));
            *open = Some((name.clone(), vec![Data::Text(data.clone())]));
        } else {
            let mut text;
            if let Some(found) = UNTAGGED.captures(&line) {
                name = text_of(&part(found.get(1)));
                text = part(found.get(2));
            } else if let Some(found) = STATUS.captures(&line) {
                name = text_of(&part(found.get(2)));
                text = part(found.get(1));
                if let Some(more) = found.get(3).filter(|more| !more.is_empty()) {
                    text = [&*text, more.as_bytes()].join(&b' ');
                }
            } else if line.starts_with(b"+") {
                return Ok(None);
            } else {
                let line = quoted_bytes(&line);
                return Err(ImapError::Abort(format!("unexpected response: {line}")));
            }
            while let Some(size) = literal_size(&text) {
                let bytes = self.bytes(size).await?;
                self.keep(&name, Data::Literal(text, bytes));
                text = self.line().await?;
            }
            self.keep(&name, Data::Text(text.clone()));
            data = text;
        }
        if matches!(name.as_str(), "OK" | "NO" | "BAD")
            && let Some(found) = CODE.captures(&data)
        {
            let more = found.get(2);
            let more = more.map_or(Vec::new(), |more| more.as_bytes().to_owned());
            self.keep(&text_of(&part(found.get(1))), Data::Text(more));
        }
        Ok(Some(line))
    }

    async fn bytes(&mut self, count: usize) -> Result<Vec<u8>> {
        // A lost connection gives a short mail here, and an error for the next line.
        Ok(self.wire.bytes(count).await?)
    }

    async fn line(&mut self) -> Result<Vec<u8>> {
        let mut line = match self.wire.line(LONGEST_LINE + 1).await {
            Err(error) if error.is_connection_error() => Vec::new(),
            line => line?,
        };
        if line.len() > LONGEST_LINE {
            let text = format!("got more than {LONGEST_LINE} bytes");
            return Err(ImapError::Refused(text));
        }
        if line.is_empty() {
            return Err(ImapError::Abort("socket error: EOF".to_owned()));
        }
        if !line.ends_with(b"\r\n") {
            let line = quoted_bytes(&line);
            let text = format!("socket error: unterminated line: {line}");
            return Err(ImapError::Abort(text));
        }
        line.truncate(line.len() - 2);
        Ok(line)
    }
}

/// The number at the end of a line, when bytes come after it.
fn literal_size(line: &[u8]) -> Option<usize> {
    let size = LITERAL.captures(line)?.get(1)?;
    str::from_utf8(size.as_bytes()).ok()?.parse().ok()
}

/// Four letters from `A` to `P`, another one for each connection.
fn new_tag() -> String {
    let mut random = [0; 2];
    // Any letters work, also those without a random number.
    getrandom(&mut random, GetRandomFlags::empty()).ok();
    let number = u32::from(u16::from_ne_bytes(random)).max(4096);
    let letter = |shift: u32| char::from(b'A' + (number >> shift & 15).to_le_bytes()[0]);
    [12, 8, 4, 0].map(letter).iter().collect()
}
