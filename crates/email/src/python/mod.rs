//! Functions of Hermes that `test-kit/port.py` wrote. Change the script and not these files.
//!
//! From: --asked email email._parseaddr email.utils email.header email.message email.feedparser email.parser email._policybase email.base64mime email.quoprimime email.iterators email.errors email._encoded_words email.charset

#![allow(
    unused_assignments,
    unused_parens,
    unused_variables,
    reason = "a script writes these files, line by line from Python"
)]

mod base64mime;
mod charset;
mod email;
mod encoded_words;
mod errors;
mod feedparser;
mod header;
mod iterators;
mod message;
mod parseaddr;
mod parser;
mod policybase;
mod quoprimime;
mod utils;

use ferrmes_objects::Names;

/// All names of this folder.
pub static NAMES: &[Names] = &[
    base64mime::NAMES,
    charset::NAMES,
    email::NAMES,
    encoded_words::NAMES,
    errors::NAMES,
    feedparser::NAMES,
    header::NAMES,
    iterators::NAMES,
    message::NAMES,
    parseaddr::NAMES,
    parser::NAMES,
    policybase::NAMES,
    quoprimime::NAMES,
    utils::NAMES,
];
