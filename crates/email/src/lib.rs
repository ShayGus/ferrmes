//! Mails and the servers for them, in the place of `email`, `imaplib` and `smtplib` of Python: [`NAMES`].
//!
//! The work is done by other packages: `mail-parser` reads a mail (with `oem_cp` for the charsets of DOS and
//! `uuencoding` for old files), `lettre` writes and sends one, and `async-imap` talks to a mailbox. Here are only the
//! arguments, the fields, the methods and the errors that Hermes knows.

mod address;
mod charset;
mod draft;
mod imap;
mod names;
mod received;
mod smtp;
mod wire;

pub use charset::decode;
pub use names::NAMES;
