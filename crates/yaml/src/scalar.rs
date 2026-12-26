//! What a scalar means: the rules of YAML 1.1 and 1.2 in `ruamel.yaml` 0.18.16 (`resolver.py` and `constructor.py`).

use std::sync::LazyLock;

use granit_parser::Tag as WrittenTag;
use regex::Regex;

use crate::{Yaml, number, timestamp};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rules {
    Yaml11,
    Yaml12,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tag {
    Null,
    Bool,
    Int,
    Float,
    Timestamp,
    /// The key `<<`, which takes over the pairs of another map.
    Merge,
    /// The key `=`, which is a text only as a key.
    Value,
    Str,
    Seq,
    Map,
    /// Hermes knows no value for it.
    Unknown,
}

impl Tag {
    pub(crate) fn from_written(tag: &WrittenTag) -> Self {
        match tag.suffix_in_namespace("tag:yaml.org,2002:").as_deref() {
            Some("null") => Self::Null,
            Some("bool") => Self::Bool,
            Some("int") => Self::Int,
            Some("float") => Self::Float,
            Some("timestamp") => Self::Timestamp,
            Some("merge") => Self::Merge,
            Some("value") => Self::Value,
            Some("str") => Self::Str,
            Some("seq") => Self::Seq,
            Some("map") => Self::Map,
            _ => Self::Unknown,
        }
    }
}

/// The tag of a scalar without a tag and without quotes.
pub(crate) fn resolve(text: &str, rules: Rules) -> Tag {
    type Numbers = LazyLock<[(Tag, Regex); 2]>;
    static NUMBERS_11: Numbers = LazyLock::new(|| {
        numbers([
            (
                Tag::Float,
                r"[-+]?[0-9][0-9_]*\.[0-9_]*(?:[eE][-+]?[0-9]+)?
                | [-+]?[0-9][0-9_]*[eE][-+]?[0-9]+
                | \.[0-9_]+(?:[eE][-+][0-9]+)?
                | [-+]?[0-9][0-9_]*(?::[0-5]?[0-9])+\.[0-9_]*
                | [-+]?\.(?:inf|Inf|INF)
                | \.(?:nan|NaN|NAN)",
            ),
            (
                Tag::Int,
                r"[-+]?0b[01_]+
                | [-+]?0?[0-7_]+
                | [-+]?(?:0|[1-9][0-9_]*)
                | [-+]?0x[0-9a-fA-F_]+
                | [-+]?[1-9][0-9_]*(?::[0-5]?[0-9])+",
            ),
        ])
    });
    static NUMBERS_12: Numbers = LazyLock::new(|| {
        numbers([
            (
                Tag::Float,
                r"[-+]?[0-9][0-9_]*\.[0-9_]*(?:[eE][-+]?[0-9]+)?
                | [-+]?[0-9][0-9_]*[eE][-+]?[0-9]+
                | [-+]?\.[0-9_]+(?:[eE][-+][0-9]+)?
                | [-+]?\.(?:inf|Inf|INF)
                | \.(?:nan|NaN|NAN)",
            ),
            (
                Tag::Int,
                r"[-+]?0b[01_]+
                | [-+]?0o?[0-7_]+
                | [-+]?[0-9_]+
                | [-+]?0x[0-9a-fA-F_]+",
            ),
        ])
    });
    let (numbers, is_newer) = match rules {
        Rules::Yaml11 => (&NUMBERS_11, false),
        Rules::Yaml12 => (&NUMBERS_12, true),
    };
    match text {
        "" | "~" | "null" | "Null" | "NULL" => return Tag::Null,
        "true" | "True" | "TRUE" | "false" | "False" | "FALSE" => return Tag::Bool,
        "y" | "Y" | "yes" | "Yes" | "YES" | "n" | "N" | "no" | "No" | "NO" | "on" | "On" | "ON"
        | "off" | "Off" | "OFF"
            if !is_newer =>
        {
            return Tag::Bool;
        }
        "<<" => return Tag::Merge,
        "=" => return Tag::Value,
        _ => {}
    }
    if !text.starts_with(|ch: char| ch.is_ascii_digit() || matches!(ch, '-' | '+' | '.')) {
        return Tag::Str;
    }
    let number = numbers.iter().find(|(_, pattern)| pattern.is_match(text));
    match number {
        Some((tag, _)) => *tag,
        None if timestamp::is_plain(text) => Tag::Timestamp,
        None => Tag::Str,
    }
}

fn numbers(patterns: [(Tag, &str); 2]) -> [(Tag, Regex); 2] {
    patterns.map(|(tag, pattern)| (tag, constant(&format!("(?x)^(?:{pattern})$"))))
}

/// A pattern of this package, so it has no mistake.
pub(crate) fn constant(pattern: &str) -> Regex {
    Regex::new(pattern).unwrap_or_else(|error| unreachable!("{error}"))
}

/// Why a scalar has no value: the class of the error in Python.
pub(crate) type Class = &'static str;

pub(crate) fn value(tag: Tag, text: &str, rules: Rules) -> Result<Yaml, Class> {
    match tag {
        Tag::Null => Ok(Yaml::Null),
        Tag::Bool => match text.to_lowercase().as_str() {
            "yes" | "y" | "true" | "on" => Ok(Yaml::Bool(true)),
            "no" | "n" | "false" | "off" => Ok(Yaml::Bool(false)),
            _ => Err("KeyError"),
        },
        Tag::Int => number::integer(text, rules).map(Yaml::Integer),
        Tag::Float => number::float(text, rules).map(Yaml::Float),
        Tag::Timestamp => timestamp::read(text),
        Tag::Str => Ok(Yaml::Text(text.to_owned())),
        Tag::Merge | Tag::Value | Tag::Seq | Tag::Map | Tag::Unknown => Err("ConstructorError"),
    }
}
