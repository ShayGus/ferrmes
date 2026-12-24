//! The names of `email`, `imaplib` and `smtplib` for the functions of Hermes: [`NAMES`].

use ferrmes_net::trust::Trust;
use ferrmes_objects::{Error, Names, Native, Result, Val};
use ferrmes_objects::codec::Codec;
use ferrmes_web_objects::ssl::trust_of;
use futures_util::future::BoxFuture;

use crate::{
    draft::{encoded, formatted_date, mime_base, mime_multipart, mime_text},
    imap::{imap, imap_tls},
    received::{decoded_header, header_parser, parsed, parsed_address, parsed_addresses},
    smtp::{smtp, smtp_ipv4, smtp_ipv4_tls, smtp_tls},
};

pub type Made<'a> = BoxFuture<'a, ferrmes_objects::Result>;

const MIME: &[&str] = &["email.mime.base:MIMEBase"];
const REFUSED: Native = Native::Error(&["smtplib:SMTPResponseException"]);
const SMTP_ERROR: Native = Native::Error(&["smtplib:SMTPException"]);

/// A class with its constructor.
const fn class(
    bases: &'static [&'static str],
    make: for<'a> fn(ferrmes_objects::Args, &'a ferrmes_objects::World) -> Made<'a>,
) -> Native {
    Native::Class { bases, make }
}

pub static NAMES: Names = &[
    ("email:message_from_bytes", Native::Function(parsed)),
    ("email.parser:BytesHeaderParser", class(&[], header_parser)),
    ("email.mime.base:MIMEBase", class(&[], mime_base)),
    (
        "email.mime.multipart:MIMEMultipart",
        class(MIME, mime_multipart),
    ),
    ("email.mime.text:MIMEText", class(MIME, mime_text)),
    ("email.encoders:encode_base64", Native::Function(encoded)),
    (
        "email.header:decode_header",
        Native::Function(decoded_header),
    ),
    ("email.utils:formatdate", Native::Function(formatted_date)),
    (
        "email.utils:getaddresses",
        Native::Function(parsed_addresses),
    ),
    ("email.utils:parseaddr", Native::Function(parsed_address)),
    ("imaplib:IMAP4", class(&[], imap)),
    ("imaplib:IMAP4_SSL", class(&["imaplib:IMAP4"], imap_tls)),
    (
        "imaplib:IMAP4.error",
        Native::Error(&["builtins:Exception"]),
    ),
    (
        "imaplib:IMAP4.abort",
        Native::Error(&["imaplib:IMAP4.error"]),
    ),
    (
        "imaplib:IMAP4.readonly",
        Native::Error(&["imaplib:IMAP4.abort"]),
    ),
    ("smtplib:SMTP", class(&[], smtp)),
    ("smtplib:SMTP_SSL", class(&["smtplib:SMTP"], smtp_tls)),
    (
        "smtplib:SMTPException",
        Native::Error(&["builtins:OSError"]),
    ),
    ("smtplib:SMTPNotSupportedError", SMTP_ERROR),
    ("smtplib:SMTPServerDisconnected", SMTP_ERROR),
    ("smtplib:SMTPResponseException", SMTP_ERROR),
    ("smtplib:SMTPRecipientsRefused", SMTP_ERROR),
    ("smtplib:SMTPSenderRefused", REFUSED),
    ("smtplib:SMTPDataError", REFUSED),
    ("smtplib:SMTPConnectError", REFUSED),
    ("smtplib:SMTPHeloError", REFUSED),
    ("smtplib:SMTPAuthenticationError", REFUSED),
    // Two classes of Hermes that only change how these connect.
    (
        "plugins.platforms.email.adapter:_IPv4SMTP",
        class(&["smtplib:SMTP"], smtp_ipv4),
    ),
    (
        "plugins.platforms.email.adapter:_IPv4SMTP_SSL",
        class(&["smtplib:SMTP_SSL"], smtp_ipv4_tls),
    ),
];

pub fn wrong_type(text: &str) -> Error {
    Error::new("builtins:TypeError", text)
}

pub fn no_method(class: &str, name: &str) -> Error {
    let class = class.rsplit(':').next().unwrap_or_default();
    let text = format!("'{class}' object has no attribute '{name}'");
    Error::new("builtins:AttributeError", text)
}

/// `imaplib` and `smtplib` take no other letters for a login.
pub fn only_ascii(texts: &[&str]) -> Result<()> {
    for text in texts {
        Codec::Ascii.encode(text, "strict")?;
    }
    Ok(())
}

/// Work that needs no time.
pub fn now<'a>(work: impl FnOnce() -> Result + Send + 'a) -> Made<'a> {
    Box::pin(async move { work() })
}

/// Whom the connection trusts, out of the settings that `ssl` made.
pub fn trust(context: Option<&Val>) -> Result<Trust> {
    trust_of(context).ok_or_else(|| wrong_type("the connection has no settings for TLS"))
}
