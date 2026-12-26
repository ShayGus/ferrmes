//! SMTP replies use lettre's response parser. Keep SMTP sessions short:
//! one login per probe or message, and always release the socket afterwards.

pub(super) mod hostname;

use std::collections::HashMap;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use hmac::{Hmac, KeyInit as _, Mac as _};
use indexmap::IndexMap;
use lettre::transport::smtp::response::Response;
use mail_parser::HeaderForm;
use md5::Md5;
use tokio::io::{AsyncBufReadExt as _, AsyncReadExt as _, AsyncWriteExt as _, BufReader};
use tracing::{debug, error, info};

use super::{
    Adapter, LOG,
    settings::{Security, Server},
    transport::{Error, Stream, bytes_repr},
};
use crate::{
    ConnectError,
    python::{ascii_error, str_repr},
};

const MAX_LINE: u16 = 8192;
const MAX_AUTH_FAILURES: u8 = 5;

/// `smtplib.send_message` derives the envelope from the original headers.
/// Preserve mailbox case, order, and duplicates. Display names, comments
/// and group labels belong only to the message transmitted after DATA.
fn mailboxes(header: &str) -> Vec<String> {
    let parsed = HeaderForm::Addresses.parse(header.as_bytes());
    let mut addresses = Vec::new();
    if let Some(list) = parsed.value().as_address() {
        for mailbox in list.mailboxes() {
            let address = mailbox.address().or_else(|| {
                // A bare local recipient has no domain and is parsed as
                // a name. Do not turn a broken angle address into one.
                mailbox
                    .name()
                    .filter(|name| !header.contains(['<', '>']) && !name.contains(['<', '>']))
            });
            addresses.push(address.unwrap_or_default().to_owned());
        }
    }
    if addresses.is_empty() {
        addresses.push(String::new());
    }
    addresses
}

struct Reply {
    code: i32,
    text: Vec<u8>,
}

impl Reply {
    fn parse(bytes: &[u8]) -> Self {
        if let Ok(text) = std::str::from_utf8(bytes)
            && let Ok(parsed) = text.parse::<Response>()
        {
            return Self {
                code: i32::from(u16::from(parsed.code())),
                text: parsed
                    .message()
                    .map(str::trim)
                    .collect::<Vec<_>>()
                    .join("\n")
                    .into_bytes(),
            };
        }
        // smtplib also accepts non-UTF-8 explanations and non-standard
        // codes. A malformed code does not spend a permanent failure.
        let code = bytes
            .get(..3)
            .and_then(|code| std::str::from_utf8(code).ok())
            .and_then(|code| code.parse().ok())
            .unwrap_or(-1);
        let text = bytes
            .split_inclusive(|&c| c == b'\n')
            .map(|line| line.get(4..).unwrap_or_default().trim_ascii())
            .collect::<Vec<_>>()
            .join(&b'\n');
        Self { code, text }
    }

    fn description(&self) -> String {
        format!("({}, {})", self.code, bytes_repr(&self.text))
    }

    fn require(&self, code: i32) -> Result<(), Error> {
        if self.code == code {
            Ok(())
        } else {
            Err(Error::Protocol(self.description()))
        }
    }
}

struct Session {
    stream: BufReader<Stream>,
    local: String,
    extensions: HashMap<String, String>,
    closing: bool,
}

impl Session {
    async fn response(&mut self) -> Result<Reply, Error> {
        let mut bytes = Vec::new();
        loop {
            let start = bytes.len();
            let n = (&mut self.stream)
                .take(u64::from(MAX_LINE) + 1)
                .read_until(b'\n', &mut bytes)
                .await?;
            if n == 0 {
                return Err(Error::Protocol("Connection unexpectedly closed".to_owned()));
            }
            if n > usize::from(MAX_LINE) {
                return Err(Error::Protocol("(500, b'Line too long.')".to_owned()));
            }
            if bytes.get(start + 3) != Some(&b'-') {
                return Ok(Reply::parse(&bytes));
            }
        }
    }

    async fn command(&mut self, command: &str) -> Result<Reply, Error> {
        if command.contains(['\r', '\n']) {
            return Err(Error::Protocol(
                "command and arguments contain prohibited newline characters".to_owned(),
            ));
        }
        let stream = self.stream.get_mut();
        stream.write_all(command.as_bytes()).await?;
        stream.write_all(b"\r\n").await?;
        stream.flush().await?;
        self.response().await
    }

    async fn hello(&mut self) -> Result<(), Error> {
        let command = format!("ehlo {}", self.local);
        if let Some(error) = ascii_error(&command) {
            return Err(Error::Encoding(error));
        }
        let hello = self.command(&command).await?;
        if !(200..300).contains(&hello.code) {
            let reply = self.command(&format!("helo {}", self.local)).await?;
            if !(200..300).contains(&reply.code) {
                return Err(Error::Protocol(reply.description()));
            }
            return Ok(());
        }
        for line in String::from_utf8_lossy(&hello.text).lines().skip(1) {
            let (name, data) = line.split_once([' ', '=']).unwrap_or((line, ""));
            let key = name.to_ascii_uppercase();
            if key == "AUTH" {
                let value = self.extensions.entry(key).or_default();
                value.push(' ');
                value.push_str(data);
            } else {
                self.extensions.insert(key, data.to_owned());
            }
        }
        Ok(())
    }

    async fn connect(server: &Server, ipv4_only: bool) -> Result<Self, Error> {
        let stream = server.open(ipv4_only).await?;
        let mut session = Self {
            stream: BufReader::new(stream),
            local: String::new(),
            extensions: HashMap::new(),
            closing: false,
        };
        session.response().await?.require(220)?;
        session.local = hostname::local().await;
        if server.security == Security::StartTls {
            session.hello().await?;
            if !session.extensions.contains_key("STARTTLS") {
                return Err(Error::Protocol(
                    "STARTTLS extension not supported by server.".to_owned(),
                ));
            }
            session.command("STARTTLS").await?.require(220)?;
            session.stream = BufReader::new(server.upgrade(session.stream.into_inner()).await?);
            session.extensions.clear();
        }
        Ok(session)
    }

    async fn open(server: &Server, standalone: bool) -> Result<Self, Error> {
        server.warn_if_unverified();
        match Self::connect(server, false).await {
            // smtplib's own errors also descend from OSError. Certificate
            // and local encoding failures never trigger an IPv4 retry.
            Err(Error::Io(_) | Error::Protocol(_)) if !standalone => {
                Self::connect(server, true).await
            }
            result => result,
        }
    }

    async fn authenticate(
        &mut self,
        method: &str,
        user: &str,
        password: &str,
    ) -> Result<Reply, Error> {
        let encode = |value: &str| {
            if let Some(err) = ascii_error(value) {
                Err(Error::Protocol(err))
            } else {
                Ok(STANDARD.encode(value))
            }
        };
        let plain = || encode(&format!("\0{user}\0{password}"));
        let initial = match method {
            "PLAIN" => format!("AUTH PLAIN {}", plain()?),
            "LOGIN" => format!("AUTH LOGIN {}", encode(user)?),
            _ => "AUTH CRAM-MD5".to_owned(),
        };
        let mut reply = self.command(&initial).await?;
        let mut count = usize::from(method != "CRAM-MD5");
        while reply.code == 334 {
            count += 1;
            let response = match method {
                "PLAIN" => plain()?,
                "LOGIN" => encode(password)?,
                _ => {
                    if let Some(error) = ascii_error(password) {
                        return Err(Error::Protocol(error));
                    }
                    let challenge = STANDARD
                        .decode(&reply.text)
                        .map_err(|e| Error::Protocol(e.to_string()))?;
                    let mut mac = Hmac::<Md5>::new_from_slice(password.as_bytes())
                        .map_err(|e| Error::Protocol(e.to_string()))?;
                    mac.update(&challenge);
                    let signature = base16ct::lower::encode_string(&mac.finalize().into_bytes());
                    encode(&format!("{user} {signature}"))?
                }
            };
            reply = self.command(&response).await?;
            if count > 5 {
                return Err(Error::Protocol(format!(
                    "Server AUTH mechanism infinite loop. Last response: {}",
                    reply.description()
                )));
            }
        }
        Ok(reply)
    }

    async fn login(&mut self, address: &str, password: &str) -> Result<(), Error> {
        self.hello().await?;
        let Some(methods) = self.extensions.get("AUTH").cloned() else {
            return Err(Error::Protocol(
                "SMTP AUTH extension not supported by server.".to_owned(),
            ));
        };
        let mut failure = Error::Protocol("No suitable authentication method found.".to_owned());
        for method in ["CRAM-MD5", "PLAIN", "LOGIN"] {
            if methods.split_whitespace().any(|m| m == method) {
                let reply = self.authenticate(method, address, password).await?;
                if matches!(reply.code, 235 | 503) {
                    return Ok(());
                }
                failure = Error::Login {
                    code: reply.code,
                    text: reply.description(),
                };
            }
        }
        Err(failure)
    }

    async fn reset(&mut self, reply: &Reply) {
        if reply.code == 421 {
            // The server closed the transmission channel. smtplib closes
            // its socket without issuing either RSET or QUIT in this case.
            self.closing = true;
        } else {
            drop(self.command("rset").await);
        }
    }

    async fn recipients(&mut self, addresses: &[String]) -> Result<(), Error> {
        let mut refused = IndexMap::new();
        for address in addresses {
            let reply = self.command(&format!("rcpt to:<{address}>")).await?;
            if matches!(reply.code, 250 | 251) {
                continue;
            }
            refused.insert(address.as_str(), reply.description());
            // A partial refusal still sends the message. Like smtplib,
            // count distinct failed addresses against the original list.
            if reply.code == 421 || refused.len() == addresses.len() {
                self.reset(&reply).await;
                let errors = refused
                    .into_iter()
                    .map(|(address, error)| format!("{}: {error}", str_repr(address)))
                    .collect::<Vec<_>>()
                    .join(", ");
                return Err(Error::Protocol(format!("{{{errors}}}")));
            }
        }
        Ok(())
    }

    async fn send(&mut self, from: &str, to: &str, message: &str) -> Result<(), Error> {
        let senders = mailboxes(from);
        let from = senders.first().map_or("", String::as_str);
        let addresses = mailboxes(to);
        let mut options = if self.extensions.contains_key("SIZE") {
            format!(" size={}", message.len())
        } else {
            String::new()
        };
        if !from.is_ascii() || addresses.iter().any(|address| !address.is_ascii()) {
            if !self.extensions.contains_key("SMTPUTF8") {
                return Err(Error::Protocol("One or more source or delivery addresses require internationalized email support, but the server does not advertise the required SMTPUTF8 capability".to_owned()));
            }
            options.push_str(" SMTPUTF8 BODY=8BITMIME");
        }
        let sender = self
            .command(&format!("mail from:<{from}>{options}"))
            .await?;
        if sender.code != 250 {
            self.reset(&sender).await;
            return Err(Error::Protocol(format!(
                "({}, {}, {})",
                sender.code,
                bytes_repr(&sender.text),
                str_repr(from)
            )));
        }
        self.recipients(&addresses).await?;
        self.command("data").await?.require(354)?;
        let stream = self.stream.get_mut();
        let escaped = message.replace("\n.", "\n..");
        if escaped.starts_with('.') {
            stream.write_all(b".").await?;
        }
        stream.write_all(escaped.as_bytes()).await?;
        if !message.ends_with("\r\n") {
            stream.write_all(b"\r\n").await?;
        }
        stream.write_all(b".\r\n").await?;
        stream.flush().await?;
        let result = self.response().await?;
        if result.code != 250 {
            self.reset(&result).await;
        }
        result.require(250)
    }

    async fn quit(mut self) -> Result<(), Error> {
        if self.closing {
            return Ok(());
        }
        self.command("quit").await.map(|_| ())
    }
}

pub(super) async fn deliver(
    server: &Server,
    address: &str,
    password: &str,
    to: &str,
    message: &str,
    standalone: bool,
) -> Result<(), Error> {
    let mut smtp = Session::open(server, standalone).await?;
    let result = match smtp.login(address, password).await {
        Ok(()) => smtp.send(address, to, message).await,
        Err(error) => Err(error),
    };
    if standalone {
        result?;
        smtp.quit().await
    } else {
        drop(smtp.quit().await);
        result
    }
}

impl Adapter {
    async fn test_login(&self) -> Result<(), Error> {
        let mut smtp = Session::open(&self.settings.smtp, false).await?;
        let result = smtp
            .login(&self.settings.address, &self.settings.password)
            .await;
        if result.is_ok() {
            self.account(|state| state.auth_streak = 0);
        }
        if smtp.quit().await.is_err() {
            debug!(target: LOG, "[Email] SMTP QUIT after probe failed");
        }
        result
    }

    fn auth_failure(&self, code: i32, text: &str) -> ConnectError {
        let permanent = (500..600).contains(&code);
        let streak = self.account(|state| {
            let next = state.auth_streak + u8::from(permanent);
            state.auth_streak = if next < MAX_AUTH_FAILURES { next } else { 0 };
            next
        });
        let suffix = if permanent {
            format!("(consecutive failure {streak}/{MAX_AUTH_FAILURES})")
        } else {
            "(temporary 4xx rejection; will retry)".to_owned()
        };
        error!(target: LOG, "[Email] SMTP authentication failed: {text}");
        ConnectError::Fatal {
            code: "email_auth_error",
            text: format!(
                "SMTP authentication failed for {}: {text} {suffix}. Check EMAIL_PASSWORD (for Gmail/Outlook this must be an app password, not the account password).",
                self.settings.address
            ),
            is_retryable: !permanent || streak < MAX_AUTH_FAILURES,
        }
    }

    pub(super) async fn probe_smtp(&self) -> Result<(), ConnectError> {
        match self.test_login().await {
            Ok(()) => {
                info!(target: LOG, "[Email] SMTP connection test passed.");
                Ok(())
            }
            Err(Error::Login { code, text }) => Err(self.auth_failure(code, &text)),
            Err(cause) => {
                error!(target: LOG, "[Email] SMTP connection failed: {cause}");
                Err(ConnectError::Fatal {
                    code: "email_smtp_connect_error",
                    text: format!(
                        "SMTP connection to {} failed: {cause}",
                        self.settings.smtp.host
                    ),
                    is_retryable: true,
                })
            }
        }
    }
}
