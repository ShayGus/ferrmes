//! YAML as Hermes reads and writes it: with the rules of YAML 1.1 for texts without quotation marks.
//!
//! `libyaml-safer` is the scanner and the writer. The rules for values are our own, because the crates for YAML follow
//! version 1.2, where `yes`, `on` and `010` have another meaning.

mod error;
mod node;
mod read;
mod scalar;

pub use error::YamlError;
pub use read::{Document, read};
