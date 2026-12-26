//! The readiness endpoint reports the exception class from the YAML reader.
//! Never include a snippet or a value from the user's configuration.
use std::{fs, io, sync::LazyLock};

use chrono::NaiveDate;
use regex::Regex;
use serde_json::{Value, json};
use serde_saphyr::{
    Error, ExternalMessageSource,
    granit_parser::{ErrorKind, Event, Parser, ScalarStyle},
};

use super::{ApiProfile, problem};

pub(super) fn check(profile: &ApiProfile) -> Value {
    if profile.config_unavailable {
        return json!({"status":"degraded","detail":"config backend unavailable"});
    }
    let invalid =
        |kind: &str| json!({"status":"degraded","detail":format!("invalid config ({kind})")});
    let text = match fs::read_to_string(profile.home.join("config.yaml")) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return json!({"status":"ok","detail":"using defaults"});
        }
        Err(e) => return invalid(problem(&e)),
    };
    match mapping_or_empty(&text) {
        Ok(true) => json!({"status":"ok"}),
        Ok(false) => json!({"status":"degraded","detail":"top level is not a mapping"}),
        Err(kind) => invalid(kind),
    }
}

fn syntax(kind: &ErrorKind) -> &'static str {
    use ErrorKind as E;
    match kind {
        E::UnknownAnchor | E::MultipleDocumentsUnsupported => "ComposerError",
        E::UnexpectedEofFlowSequence
        | E::UnexpectedEofFlowMapping
        | E::UnexpectedEofImplicitFlowMapping
        | E::UnexpectedEofBlockSequence
        | E::UnexpectedEofBlockMapping
        | E::UnexpectedEof
        | E::ExpectedStreamStart
        | E::ExpectedDocumentStart
        | E::ExpectedNodeContent
        | E::ExpectedBlockMappingKey
        | E::ExpectedFlowMappingSeparator
        | E::ExpectedFlowSequenceSeparator
        | E::ExpectedBlockSequenceEntry
        | E::UndeclaredTagHandle
        | E::MisplacedFlowCollectionEnd
        | E::MismatchedFlowCollectionEnd { .. }
        | E::UnclosedFlowCollection { .. } => "ParserError",
        _ => "ScannerError",
    }
}

fn mapping_or_empty(text: &str) -> Result<bool, &'static str> {
    if text.contains(|c:char| matches!(c,'\0'..='\x08'|'\x0b'|'\x0c'|'\x0e'..='\x1f'|'\x7f'..='\u{84}'|'\u{86}'..='\u{9f}'|'\u{fffe}'|'\u{ffff}')){
        return Err("ReaderError");
    }
    let options = serde_saphyr::options! {
        with_snippet: false,
        duplicate_keys: serde_saphyr::DuplicateKeyPolicy::Error,
        reject_unsupported_tags: true,
        non_finite_float_policy: serde_saphyr::NonFiniteFloatPolicy::AsString,
    };
    let valid = match serde_saphyr::from_str_with_options::<Option<Value>>(text, options) {
        Ok(value) => matches!(value, None | Some(Value::Object(_) | Value::Null)),
        Err(error) => match error.original_error() {
            Error::ExternalMessage { source, .. } => {
                return Err(match source.as_ref() {
                    ExternalMessageSource::Parser(e) => syntax(e.kind()),
                    _ => "ParserError",
                });
            }
            Error::DuplicateMappingKey { .. } => return Err("DuplicateKeyError"),
            Error::MultipleDocuments { .. } | Error::UnknownAnchor { .. } => {
                return Err("ComposerError");
            }
            Error::UnsupportedTag { .. } | Error::MergeValueNotMapOrSeqOfMaps { .. } => {
                return Err("ConstructorError");
            }
            Error::InvalidScalar { .. } => return Err("ValueError"),
            // Sequence keys and recursive aliases are legal YAML. JSON cannot
            // represent them. Inspect the node stream without expanding aliases.
            Error::Unexpected { .. } | Error::RecursiveReferencesRequireWeakTypes { .. } => {
                return inspect_nodes(text);
            }
            _ => return Err("ParserError"),
        },
    };
    if text.contains('-') {
        inspect_nodes(text)?;
    }
    Ok(valid)
}

fn inspect_nodes(text: &str) -> Result<bool, &'static str> {
    let mut document = false;
    let mut mapping = None;
    for parsed in Parser::new_from_str(text) {
        let (event, _) = parsed.map_err(|e| syntax(e.kind()))?;
        match event {
            Event::DocumentStart { .. } => {
                if document {
                    return Err("ComposerError");
                }
                document = true;
            }
            Event::MappingStart { .. } => {
                mapping.get_or_insert(true);
            }
            Event::SequenceStart { .. } => {
                mapping.get_or_insert(false);
            }
            Event::Scalar {
                value, style, tag, ..
            } => {
                mapping.get_or_insert(false);
                if matches!(style, ScalarStyle::Plain { .. }) && tag.is_none() {
                    validate_date(&value)?;
                }
            }
            _ => {}
        }
    }
    Ok(mapping.unwrap_or(true))
}

// The Python loader constructs dates from plain ISO calendar scalars. A
// quoted date is just a string, even when the day does not exist.
fn validate_date(value: &str) -> Result<(), &'static str> {
    static DATE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"^([0-9]{4}-[0-9]{2}-[0-9]{2})(?:(?:[Tt]|[ \t]+)([0-9]{1,2}):([0-9]{2}):([0-9]{2})(?:\.[0-9]*)?(?:[ \t]*(?:Z|[+-]([0-9]{1,2})(?::([0-9]{2}))?))?)?$"
    ).unwrap_or_else(|_|unreachable!("constant timestamp pattern"))
    });
    if let Some(parts) = DATE.captures(value) {
        let number = |i: usize| {
            parts
                .get(i)
                .and_then(|v| v.as_str().parse::<u32>().ok())
                .unwrap_or(0)
        };
        if parts[1].starts_with("0000")
            || NaiveDate::parse_from_str(&parts[1], "%Y-%m-%d").is_err()
            || number(2) > 23
            || number(3) > 59
            || number(4) > 59
            || number(5) * 60 + number(6) >= 1440
        {
            return Err("ValueError");
        }
    }
    Ok(())
}

#[test]
fn hermes_plain_yaml_timestamp_requires_a_valid_clock() {
    for clock in [
        "25:00:00Z",
        "01:60:00",
        "23:59:60",
        "12:00:00+24",
        "12:00:00-23:60",
    ] {
        let value = format!("2026-02-01T{clock}");
        assert_eq!(
            mapping_or_empty(&format!("since: {value}")),
            Err("ValueError")
        );
        assert_eq!(mapping_or_empty(&format!("since: '{value}'")), Ok(true));
    }
    assert_eq!(
        mapping_or_empty("since: 2026-02-01T23:59:59.1+05:30"),
        Ok(true)
    );
}
