//! Mails and the servers for them, in the place of `email`, `imaplib` and `smtplib` of Python: [`names`].
//!
//! `lettre` writes and sends a mail, and `async-imap` talks to a mailbox. Here are only the arguments, the fields, the
//! methods and the errors that Hermes knows. The reader of mails is the one of Python, which `test-kit/port.py` wrote in
//! Rust: `mail-parser` gives another text, sender or file for each fourth broken mail.

mod address;
mod charset;
mod draft;
mod imap;
mod names;
mod python;
mod smtp;
mod wire;

pub use charset::decode;
use ferrmes_objects::Names;

/// The names of Python for which this package has code.
pub fn names() -> impl Iterator<Item = Names> {
    python::NAMES.iter().copied().chain([names::NAMES])
}
