//! Mails: how they are written and read (MIME), and the servers for them (IMAP and SMTP). In the place of `email`,
//! `imaplib` and `smtplib` of Python.

pub mod address;
pub mod charset;
pub mod coding;
pub mod imap;
pub mod message;
mod name;
pub mod names;
pub mod parse;
pub mod smtp;
pub mod text;
pub mod wire;
pub mod words;
pub mod write;
