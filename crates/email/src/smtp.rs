//! Sends mails to a server (SMTP), with the steps, the answers and the errors of `smtplib.SMTP`.

use std::sync::LazyLock;

use base64::{Engine, prelude::BASE64_STANDARD};
use ferrmes_base::python::{quoted, quoted_bytes, strip};
use ferrmes_net::trust::Trust;
use hmac::{Hmac, KeyInit, Mac};
use indexmap::IndexMap;
use md5::Md5;
use regex::Regex;

use crate::{
    address::{parse_all, parse_one},
    coding::{Broken, from_base64},
    message::Message,
    name::own_name,
    text::NotAscii,
    wire::{Place, SystemError, Wire},
    write::{self, WriteError},
};

/// The longest line that the server may send.
const LONGEST_LINE: usize = 8192;
/// How often the server may ask for more during a login.
const MOST_QUESTIONS: u32 = 5;
/// The number of an answer that has none.
const NO_NUMBER: i64 = -1;

/// The number and the text of an answer.
pub type Reply = (i64, Vec<u8>);

/// Which step the server refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    Connect,
    Hello,
    Login,
    /// The address of the sender.
    Sender(String),
    Data,
    Other,
}

impl Refused {
    fn sender(&self) -> String {
        match self {
            Self::Sender(address) => format!(", {}", quoted(address)),
            _ => String::new(),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum SmtpError {
    /// The server closed the connection.
    #[error("{0}")]
    Disconnected(String),
    /// The server cannot do this.
    #[error("{0}")]
    NotSupported(&'static str),
    #[error("{0}")]
    Other(String),
    #[error("({}, {}{})", .1.0, quoted_bytes(&.1.1), .0.sender())]
    Refused(Refused, Reply),
    #[error("(500, 'Line too long.')")]
    TooLong,
    /// The server takes none of the people.
    #[error("{}", shown(.0))]
    Recipients(IndexMap<String, Reply>),
    /// A line end in an address, which would start another order.
    #[error("command and arguments contain prohibited newline characters: {0}")]
    LineEnd(String),
    /// Python has no way to write a mail to such an address either.
    #[error("'utf8' is an invalid keyword argument for Compat32")]
    International,
    /// The question of the server during the login is no Base64.
    #[error(transparent)]
    Question(#[from] Broken),
    #[error("message has more than one 'Resent-' header block")]
    Resent,
    #[error(transparent)]
    NotAscii(#[from] NotAscii),
    #[error(transparent)]
    Write(#[from] WriteError),
    #[error(transparent)]
    System(#[from] SystemError),
}

fn shown(refused: &IndexMap<String, Reply>) -> String {
    let one = |(address, (number, text)): (&String, &Reply)| {
        format!("{}: ({number}, {})", quoted(address), quoted_bytes(text))
    };
    let all: Vec<_> = refused.iter().map(one).collect();
    format!("{{{}}}", all.join(", "))
}

impl SmtpError {
    /// The class in Python.
    pub fn class(&self) -> &'static str {
        match self {
            Self::Disconnected(_) => "smtplib:SMTPServerDisconnected",
            Self::NotSupported(_) => "smtplib:SMTPNotSupportedError",
            Self::Other(_) => "smtplib:SMTPException",
            Self::Refused(step, _) => match step {
                Refused::Connect => "smtplib:SMTPConnectError",
                Refused::Hello => "smtplib:SMTPHeloError",
                Refused::Login => "smtplib:SMTPAuthenticationError",
                Refused::Sender(_) => "smtplib:SMTPSenderRefused",
                Refused::Data => "smtplib:SMTPDataError",
                Refused::Other => "smtplib:SMTPResponseException",
            },
            Self::TooLong => "smtplib:SMTPResponseException",
            Self::Recipients(_) => "smtplib:SMTPRecipientsRefused",
            Self::LineEnd(_) | Self::Resent => "builtins:ValueError",
            Self::Question(_) => "binascii:Error",
            Self::International => "builtins:TypeError",
            Self::NotAscii(_) => "builtins:UnicodeEncodeError",
            Self::Write(error) => error.class(),
            Self::System(error) => error.class,
        }
    }
}

type Result<T> = std::result::Result<T, SmtpError>;

pub struct Smtp {
    wire: Wire,
    /// The name of this computer.
    own_name: String,
    was_greeted: bool,
    /// The server knows the newer first order, `ehlo`.
    is_modern: bool,
    /// What the server can do.
    features: IndexMap<String, String>,
}

#[expect(
    clippy::expect_used,
    reason = "the text is a constant, so a mistake in it breaks each test"
)]
static FEATURE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new("^([A-Za-z0-9][A-Za-z0-9-]*) ?").expect("a pattern of this program is right")
});

impl Smtp {
    /// Connects to the server. With `trust` the connection starts with TLS.
    pub async fn open(place: &Place, trust: Option<&Trust>) -> Result<Self> {
        let mut wire = Wire::open(place).await?;
        if let Some(trust) = trust {
            wire.start_tls(trust).await?;
        }
        let mut smtp = Self {
            wire,
            own_name: String::new(),
            was_greeted: false,
            is_modern: false,
            features: IndexMap::new(),
        };
        let reply = smtp.reply().await?;
        if reply.0 != 220 {
            smtp.close().await;
            return Err(SmtpError::Refused(Refused::Connect, reply));
        }
        smtp.own_name = own_name().await;
        Ok(smtp)
    }

    pub async fn close(&mut self) {
        self.wire.close().await;
    }

    async fn send(&mut self, bytes: &[u8]) -> Result<()> {
        if !self.wire.is_open() {
            let text = "please run connect() first";
            return Err(SmtpError::Disconnected(text.to_owned()));
        }
        if self.wire.write(bytes).await.is_err() {
            self.close().await;
            return Err(SmtpError::Disconnected("Server not connected".to_owned()));
        }
        Ok(())
    }

    async fn reply(&mut self) -> Result<Reply> {
        let mut texts: Vec<Vec<u8>> = Vec::new();
        loop {
            let line = match self.wire.line(LONGEST_LINE + 1).await {
                Ok(line) if !line.is_empty() => line,
                nothing => {
                    self.close().await;
                    let why = nothing.err().map(|error| format!(": {error}"));
                    let why = why.unwrap_or_default();
                    let text = format!("Connection unexpectedly closed{why}");
                    return Err(SmtpError::Disconnected(text));
                }
            };
            if line.len() > LONGEST_LINE {
                self.close().await;
                return Err(SmtpError::TooLong);
            }
            let is_blank = |byte: &u8| b" \t\r\n".contains(byte);
            let text = line.get(4..).unwrap_or_default();
            let start = text.iter().position(|byte| !is_blank(byte));
            let end = text.iter().rposition(|byte| !is_blank(byte));
            let text = start
                .zip(end)
                .map_or(&[][..], |(start, end)| &text[start..=end]);
            texts.push(text.to_owned());
            let number = str::from_utf8(line.get(..3).unwrap_or(&line)).ok();
            let number = number.and_then(ferrmes_base::python::integer);
            if number.is_some() && line.get(3) == Some(&b'-') {
                continue;
            }
            return Ok((number.unwrap_or(NO_NUMBER), texts.join(&b'\n')));
        }
    }

    async fn order(&mut self, line: &str) -> Result<Reply> {
        if line.contains(['\r', '\n']) {
            let line = line.replace('\n', "\\n").replace('\r', "\\r");
            return Err(SmtpError::LineEnd(line));
        }
        if self.wire.is_open() {
            NotAscii::check(line)?;
        }
        self.send(format!("{line}\r\n").as_bytes()).await?;
        self.reply().await
    }

    /// Says hello, if that was not done yet.
    async fn greet(&mut self) -> Result<()> {
        if self.was_greeted {
            return Ok(());
        }
        self.features.clear();
        let hello = format!("ehlo {}", self.own_name);
        let (number, text) = self.order(&hello).await?;
        if number == NO_NUMBER && text.is_empty() {
            self.close().await;
            return Err(SmtpError::Disconnected("Server not connected".to_owned()));
        }
        self.was_greeted = true;
        if number == 250 {
            self.is_modern = true;
            self.learn(&text);
        }
        if (200..=299).contains(&number) {
            return Ok(());
        }
        let hello = format!("helo {}", self.own_name);
        let reply = self.order(&hello).await?;
        if (200..=299).contains(&reply.0) {
            Ok(())
        } else {
            Err(SmtpError::Refused(Refused::Hello, reply))
        }
    }

    /// Keeps what the server said that it can do.
    fn learn(&mut self, text: &[u8]) {
        let text: String = text.iter().map(|byte| char::from(*byte)).collect();
        for line in text.split('\n').skip(1) {
            let (name, more) = if line
                .get(..5)
                .is_some_and(|start| start.eq_ignore_ascii_case("auth="))
            {
                // An old form, for old servers.
                ("auth".to_owned(), line[5..].to_owned())
            } else if let Some(found) = FEATURE.captures(line) {
                let name = &found[1];
                (name.to_lowercase(), strip(&line[name.len()..]).to_owned())
            } else {
                continue;
            };
            let known = self.features.entry(name.clone()).or_default();
            if name == "auth" {
                known.push(' ');
                known.push_str(&more);
            } else {
                *known = more;
            }
        }
    }

    /// Starts TLS on the open connection.
    pub async fn starttls(&mut self, trust: &Trust) -> Result<Reply> {
        self.greet().await?;
        if !self.features.contains_key("starttls") {
            let text = "STARTTLS extension not supported by server.";
            return Err(SmtpError::NotSupported(text));
        }
        let reply = self.order("STARTTLS").await?;
        if reply.0 != 220 {
            return Err(SmtpError::Refused(Refused::Other, reply));
        }
        self.wire.start_tls(trust).await?;
        self.was_greeted = false;
        self.is_modern = false;
        self.features.clear();
        Ok(reply)
    }

    /// Logs in with the first way that the server takes.
    pub async fn login(&mut self, user: &str, password: &str) -> Result<Reply> {
        self.greet().await?;
        let Some(known) = self.features.get("auth") else {
            let text = "SMTP AUTH extension not supported by server.";
            return Err(SmtpError::NotSupported(text));
        };
        let known: Vec<_> = known.split_whitespace().map(str::to_owned).collect();
        let ways = [Way::CramMd5, Way::Plain, Way::Login].into_iter();
        let mut last = SmtpError::Other("No suitable authentication method found.".to_owned());
        for way in ways.filter(|way| known.iter().any(|known| known == way.name())) {
            match self.login_by(way, user, password).await {
                Err(error @ SmtpError::Refused(Refused::Login, _)) => last = error,
                done => return done,
            }
        }
        Err(last)
    }

    async fn login_by(&mut self, way: Way, user: &str, password: &str) -> Result<Reply> {
        let name = way.name();
        let first = match way {
            Way::CramMd5 => None,
            Way::Plain => Some(format!("\0{user}\0{password}")),
            Way::Login => Some(user.to_owned()),
        };
        let mut count = u32::from(first.is_some());
        let line = match &first {
            Some(first) => format!("AUTH {name} {}", coded(first)?),
            None => format!("AUTH {name}"),
        };
        let mut reply = self.order(&line).await?;
        while reply.0 == 334 {
            count += 1;
            let answer = match way {
                Way::CramMd5 => {
                    let question = from_base64(&reply.1)?;
                    NotAscii::check(password)?;
                    format!("{user} {}", signed(password, &question))
                }
                Way::Plain => format!("\0{user}\0{password}"),
                Way::Login if count < 2 => user.to_owned(),
                Way::Login => password.to_owned(),
            };
            reply = self.order(&coded(&answer)?).await?;
            if count > MOST_QUESTIONS {
                let text = format!(
                    "Server AUTH mechanism infinite loop. Last response: ({}, {})",
                    reply.0,
                    quoted_bytes(&reply.1)
                );
                return Err(SmtpError::Other(text));
            }
        }
        // 503: the login was done before.
        if matches!(reply.0, 235 | 503) {
            Ok(reply)
        } else {
            Err(SmtpError::Refused(Refused::Login, reply))
        }
    }

    /// Sends a mail to the people in its headers. The answer has the people that the server does not take, if it takes
    /// one other.
    pub async fn send_message(&mut self, message: &Message) -> Result<IndexMap<String, Reply>> {
        self.greet().await?;
        let start = match message.get_all("Resent-Date").count() {
            0 => "",
            1 => "Resent-",
            _ => return Err(SmtpError::Resent),
        };
        let value = |name: &str| {
            let name = format!("{start}{name}");
            let value = message.get(&name)?;
            Some(value.text().into_owned())
        };
        let from = value("Sender").or_else(|| value("From"));
        let from = parse_all([from.as_deref().unwrap_or("None")]);
        let from = from.into_iter().next().unwrap_or_default().1;
        let fields: Vec<_> = ["To", "Bcc", "Cc"].into_iter().filter_map(value).collect();
        let to = parse_all(fields.iter().map(String::as_str)).into_iter();
        let to: Vec<_> = to.map(|(_, address)| address).collect();
        let mut message = message.clone();
        message.remove("Bcc");
        message.remove("Resent-Bcc");
        if !from.is_ascii() || !to.iter().all(|address| address.is_ascii()) {
            return Err(if self.features.contains_key("smtputf8") {
                SmtpError::International
            } else {
                SmtpError::NotSupported(
                    "One or more source or delivery addresses require internationalized email support, but the \
                     server does not advertise the required SMTPUTF8 capability",
                )
            });
        }
        self.send_mail(&from, &to, &write::bytes(&message)?).await
    }

    async fn send_mail(
        &mut self,
        from: &str,
        to: &[String],
        mail: &[u8],
    ) -> Result<IndexMap<String, Reply>> {
        let size = if self.is_modern && self.features.contains_key("size") {
            format!(" size={}", mail.len())
        } else {
            String::new()
        };
        let line = format!("mail from:{}{size}", in_brackets(from));
        let reply = self.order(&line).await?;
        if reply.0 != 250 {
            self.give_up(reply.0).await?;
            return Err(SmtpError::Refused(Refused::Sender(from.to_owned()), reply));
        }
        let mut refused = IndexMap::new();
        for address in to {
            let line = format!("rcpt to:{}", in_brackets(address));
            let reply = self.order(&line).await?;
            let number = reply.0;
            if number != 250 && number != 251 {
                refused.insert(address.clone(), reply);
            }
            if number == 421 {
                self.close().await;
                return Err(SmtpError::Recipients(refused));
            }
        }
        if refused.len() == to.len() {
            self.give_up(0).await?;
            return Err(SmtpError::Recipients(refused));
        }
        let reply = self.order("data").await?;
        if reply.0 != 354 {
            return Err(SmtpError::Refused(Refused::Data, reply));
        }
        self.send(&with_end(mail)).await?;
        let reply = self.reply().await?;
        if reply.0 != 250 {
            self.give_up(reply.0).await?;
            return Err(SmtpError::Refused(Refused::Data, reply));
        }
        Ok(refused)
    }

    /// Ends a mail that the server refused. With 421 the server closes the connection.
    async fn give_up(&mut self, number: i64) -> Result<()> {
        if number == 421 {
            self.close().await;
            return Ok(());
        }
        match self.order("rset").await {
            Ok(_) | Err(SmtpError::Disconnected(_)) => Ok(()),
            Err(error) => Err(error),
        }
    }

    pub async fn quit(&mut self) -> Result<Reply> {
        let reply = self.order("quit").await?;
        self.was_greeted = false;
        self.is_modern = false;
        self.features.clear();
        self.close().await;
        Ok(reply)
    }
}

/// A way to log in.
#[derive(Clone, Copy)]
enum Way {
    CramMd5,
    Plain,
    Login,
}

impl Way {
    fn name(self) -> &'static str {
        match self {
            Self::CramMd5 => "CRAM-MD5",
            Self::Plain => "PLAIN",
            Self::Login => "LOGIN",
        }
    }
}

fn coded(text: &str) -> Result<String> {
    NotAscii::check(text)?;
    Ok(BASE64_STANDARD.encode(text))
}

/// The answer to the question of the server. It shows that the bot knows the password, without the password.
fn signed(password: &str, question: &[u8]) -> String {
    let Ok(mut hmac) = Hmac::<Md5>::new_from_slice(password.as_bytes()) else {
        // This signature takes a key of each length.
        return String::new();
    };
    hmac.update(question);
    base16ct::lower::encode_string(&hmac.finalize().into_bytes())
}

/// `smtplib.quoteaddr`
fn in_brackets(address: &str) -> String {
    let (name, plain) = parse_one(address);
    if !name.is_empty() || !plain.is_empty() {
        return format!("<{plain}>");
    }
    if strip(address).starts_with('<') {
        address.to_owned()
    } else {
        format!("<{address}>")
    }
}

/// The mail with a line of one `.` at its end. Each other line that starts with a `.` gets a second one.
fn with_end(mail: &[u8]) -> Vec<u8> {
    let lines = mail.split(|byte| *byte == b'\n');
    let lines: Vec<_> = lines
        .map(|line| {
            let more: &[u8] = if line.starts_with(b".") { b"." } else { b"" };
            [more, line].concat()
        })
        .collect();
    let mut mail = lines.join(&b'\n');
    if !mail.ends_with(b"\r\n") {
        mail.extend(b"\r\n");
    }
    mail.extend(b".\r\n");
    mail
}
