//! Compares the reader with the saved answers of Hermes. `test-kit/README.md` says how to make them again.

use std::fmt::Write as _;

use ferrmes_yaml::{Yaml, YamlError, safe_load};
use serde_json::{Value, from_str, json};

/// The texts and answers for YAML-001 of `ferrmes-7th.14.1`, and those of `tests/test_hermes_yaml.py`.
#[test]
fn each_text_has_the_value_of_hermes() {
    let cases: Vec<String> = from_str(include_str!("cases.json")).unwrap();
    let answers: Vec<Value> = from_str(include_str!("answers.json")).unwrap();
    assert_eq!(cases.len(), answers.len());
    let mut different = Vec::new();
    for (text, answer) in cases.iter().zip(&answers) {
        let (kind, own) = match safe_load(text) {
            Ok(value) => ("value", value.to_string()),
            Err(error) => ("error", error.class().to_owned()),
        };
        if answer[kind] != own.as_str() {
            different.push(format!("{text:?}\n  Hermes:  {answer}\n  ferrmes: {own}"));
        }
    }
    assert!(
        different.is_empty(),
        "{} different:\n{}",
        different.len(),
        different.join("\n")
    );
}

/// The warning of Hermes about a mistake in `config.yaml` names its line: `format_config_parse_failure` in
/// `hermes_cli/config_read_errors.py`.
#[test]
fn each_mistake_is_at_the_line_that_hermes_names() {
    let cases: Vec<String> = from_str(include_str!("mistake_cases.json")).unwrap();
    let lines: Vec<Option<usize>> = from_str(include_str!("mistakes.json")).unwrap();
    assert_eq!(cases.len(), lines.len());
    for (text, line) in cases.iter().zip(lines) {
        assert_eq!(safe_load(text).unwrap_err().line(text), line, "{text:?}");
    }
}

/// Hermes reads these texts, or refuses them with another error. The owner accepts that ferrmes refuses them, but no
/// other value without an error: decision `ferrmes-mma.29`.
#[test]
fn a_known_difference_is_an_error_and_no_other_value() {
    for text in [
        "|\n---\na",
        "|\n---\n",
        "|\n...\n",
        "|\n\n...\n",
        "|\n# c\n",
        "|\r# c",
        "|\na\n# c\nb",
        "|\n a\n# c\n",
        "|\n a\n\t# c\n",
        "---\na: [?::x]",
        "a: [?::]",
        "---\na: [?:: ]",
        "---\na: [!!str :-]",
        "---\na: [?,:]",
        "---\nb: [x:y]\na: 'c\u{2028}--- d'",
        "---\nb: [x:y]\na: 'c\u{2028}... d'",
        "---\nb: [x:y]\na: 'c\u{2028}---\n d'",
        "---\na: |\n b\n\t\u{2028}\nz: yes",
        "---\na: |\n \n\tb\nz: yes",
        "---\nb: [x:y]\na: 'c'\u{2028}",
        "---\nb: [x:y]\na: |\n c\u{2028} d",
    ] {
        assert!(safe_load(text).is_err(), "{text:?}: {:?}", safe_load(text));
    }
}

/// What `str`, `float` and `int` of Python make of each value: `gateway/run_idle_exit.py` and the other parts of Hermes
/// that YAML-001 of `ferrmes-7th.14.1` names use them.
#[test]
fn each_value_becomes_a_text_and_a_number_as_in_hermes() {
    let answers: Vec<Value> = from_str(include_str!("conversions.json")).unwrap();
    assert_ne!(answers.len(), 0);
    for hermes in answers {
        let text = hermes["text"].as_str().unwrap();
        let value = safe_load(text).unwrap();
        assert_eq!(value.to_text(), hermes["str"], "{text}");
        let float = value.to_float().map(|number| Yaml::Float(number).to_text());
        assert_eq!(float.as_deref(), hermes["float"].as_str(), "{text}");
        // Rust cannot hold each whole number of Python. The limit takes its place.
        let whole = hermes["int"].as_str().map(|digits| {
            let limit = if digits.starts_with('-') {
                i64::MIN
            } else {
                i64::MAX
            };
            digits.parse().unwrap_or(limit)
        });
        assert_eq!(value.to_integer(), whole, "{text}");
        if let Some(key) = hermes["key"].as_str() {
            let map = safe_load(&format!("{{? {text} : 1}}")).unwrap();
            assert_eq!(map.to_json(), json!({ key: 1 }), "{text}");
        }
    }
}

/// The readers that use JSON get the text of Python for a value that JSON does not have.
#[test]
fn json_has_the_text_of_a_value_that_it_cannot_hold() {
    for (text, json) in [
        ("-1:30", json!(-90)),
        ("18446744073709551615", json!(u64::MAX)),
        ("18446744073709551616", json!("18446744073709551616")),
        ("1.5", json!(1.5)),
        (".inf", json!("inf")),
        ("2026-01-02", json!("2026-01-02")),
        ("{a: [y, ~, b]}", json!({"a": [true, null, "b"]})),
    ] {
        assert_eq!(safe_load(text).unwrap().to_json(), json, "{text}");
    }
}

/// A copy of a value takes memory at each alias in Rust, but not in Python. So the reader has a limit, which README.md
/// names as a difference from Hermes.
#[test]
fn aliases_cannot_fill_the_memory() {
    let mut text = "a0: &a0 [x, x, x, x, x, x, x, x, x, x]\n".to_owned();
    for level in 1..10 {
        let aliases = vec![format!("*a{}", level - 1); 10].join(", ");
        writeln!(text, "a{level}: &a{level} [{aliases}]").unwrap();
    }
    assert!(matches!(safe_load(&text), Err(YamlError::TooLarge)));
    let mut deep = "a0: &a0 [x]\n".to_owned();
    for level in 1..600 {
        writeln!(deep, "a{level}: &a{level} [*a{}]", level - 1).unwrap();
    }
    assert!(matches!(safe_load(&deep), Err(YamlError::TooLarge)));
}
