//! Mails and the servers for them, in the place of `email`, `imaplib` and `smtplib` of Python: [`NAMES`].
//!
//! The work is done by other packages: `mail-parser` reads a mail, `lettre` writes and sends one, and `async-imap`
//! talks to a mailbox. Here are only the arguments, the fields, the methods and the errors that Hermes knows.

mod address;
mod draft;
mod imap;
mod names;
mod received;
mod smtp;
mod wire;

use std::borrow::Cow;

use mail_parser::Charset;

pub use names::NAMES;

/// The text of these bytes. An unknown name of the charset means UTF-8.
pub fn decode<'a>(bytes: &'a [u8], charset: &str) -> Cow<'a, str> {
    match Charset::from_label(charset.as_bytes()) {
        Some(charset) => charset.decode(bytes),
        None => String::from_utf8_lossy(bytes),
    }
}
