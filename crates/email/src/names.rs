//! The names of `email`, `imaplib` and `smtplib` for the functions of Hermes: [`NAMES`].

mod mail;
mod servers;

use ferrmes_objects::{Error, Names, Native, Val};
use futures_util::future::BoxFuture;

use mail::{
    collapsed, decoded_header, encoded, formatted_date, header_parser, in_quotes_no_more, message,
    mime_base, mime_multipart, mime_text, parsed, parsed_address, parsed_addresses,
};
use servers::{imap, imap_tls, smtp, smtp_ipv4, smtp_ipv4_tls, smtp_tls};

type Made<'a> = BoxFuture<'a, ferrmes_objects::Result>;

const MESSAGE: &[&str] = &["email.message:Message"];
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
    ("email.message:Message", class(&[], message)),
    ("email.parser:BytesHeaderParser", class(&[], header_parser)),
    ("email.mime.base:MIMEBase", class(MESSAGE, mime_base)),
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
    (
        "email.utils:collapse_rfc2231_value",
        Native::Function(collapsed),
    ),
    ("email.utils:formatdate", Native::Function(formatted_date)),
    (
        "email.utils:getaddresses",
        Native::Function(parsed_addresses),
    ),
    ("email.utils:parseaddr", Native::Function(parsed_address)),
    ("email.utils:unquote", Native::Function(in_quotes_no_more)),
    (
        "email.errors:MessageError",
        Native::Error(&["builtins:Exception"]),
    ),
    (
        "email.errors:MessageParseError",
        Native::Error(&["email.errors:MessageError"]),
    ),
    (
        "email.errors:HeaderParseError",
        Native::Error(&["email.errors:MessageParseError"]),
    ),
    (
        "email.errors:MultipartConversionError",
        Native::Error(&["email.errors:MessageError", "builtins:TypeError"]),
    ),
    (
        "email.errors:HeaderWriteError",
        Native::Error(&["email.errors:MessageError"]),
    ),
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

fn wrong_type(text: impl Into<Val>) -> Error {
    Error::new("builtins:TypeError", text)
}
