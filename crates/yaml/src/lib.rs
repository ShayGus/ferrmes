//! The values of `config.yaml`, as `hermes_yaml.safe_load` of Hermes Agent v1.0.8 gives them.
//!
//! Hermes reads the file with `ruamel.yaml` and the rules of YAML 1.1. There, `1:30` is the number 90 and
//! `2026-01-02` is a date. In a few files that start with `---`, the rules of YAML 1.2 apply, see `compose.rs`:
//!
//! ```
//! use ferrmes_yaml::safe_load;
//!
//! let config = safe_load("agent: {gateway_timeout: 1:30}")?;
//! let time = config.get("agent").and_then(|agent| agent.get("gateway_timeout"));
//! assert_eq!(time.and_then(|time| time.to_float()), Some(90.0));
//! # Ok::<(), ferrmes_yaml::YamlError>(())
//! ```

mod compose;
mod construct;
mod error;
mod number;
mod scalar;
mod source;
mod timestamp;
mod value;

pub use error::YamlError;
/// The parser below this reader, for its kinds of mistakes.
pub use granit_parser;
pub use timestamp::Timestamp;
pub use value::Yaml;

/// Reads a text with one document. An empty text is [`Yaml::Null`].
///
/// # Errors
///
/// Gives an error where Hermes does. It also gives [`YamlError::TooLarge`] when aliases make a small text very large.
pub fn safe_load(text: &str) -> Result<Yaml, YamlError> {
    let document = compose::compose(text)?;
    construct::construct(&document)
}
