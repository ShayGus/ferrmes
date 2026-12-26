//! The readiness endpoint reports the exception class from the YAML reader.
//! Never include a snippet or a value from the user's configuration.
use std::{fs, io};

use ferrmes_yaml::{Yaml, safe_load};
use serde_json::{Value, json};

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

/// If the top level is a mapping or empty, or the class of the error in Hermes.
fn mapping_or_empty(text: &str) -> Result<bool, &'static str> {
    match safe_load(text) {
        Ok(value) => Ok(matches!(value, Yaml::Map(_) | Yaml::Null)),
        Err(error) => Err(error.class()),
    }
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

/// Rule YAML-001, with the answers of `test-kit/yaml_oracle.py`.
#[test]
fn hermes_reads_each_form_of_a_number_or_names_its_error() {
    let answers = include_str!("../../../hermes/config_port_answers.json");
    let answers: Vec<Value> = serde_json::from_str(answers).unwrap();
    assert_ne!(answers.len(), 0);
    for hermes in answers {
        let port = hermes["port"].as_str().unwrap();
        let kind = mapping_or_empty(&format!("port: {port}")).err();
        let detail = kind.map(|kind| format!("invalid config ({kind})"));
        assert_eq!(
            detail.as_deref(),
            hermes["check"]["detail"].as_str(),
            "{port}"
        );
    }
}
