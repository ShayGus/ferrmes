//! Loads `brand_decisions.json` (Beads decision `ferrmes-mma.48`) to map exact approved
//! `[hermes, ferrmes]` string pairs in oracle test comparators without modifying saved recordings.

#![allow(dead_code)]

use std::sync::LazyLock;

use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
struct BrandDecisions {
    decision: String,
    replacements: Vec<[String; 2]>,
}

static DECISIONS: LazyLock<BrandDecisions> = LazyLock::new(|| {
    let parsed: BrandDecisions =
        serde_json::from_str(include_str!("../../brand_decisions.json")).unwrap();
    assert_eq!(parsed.decision, "ferrmes-mma.48");
    parsed
});

pub fn apply_str(text: &str) -> String {
    let mut out = text.to_owned();
    for [from, to] in &DECISIONS.replacements {
        if out.contains(from.as_str()) {
            out = out.replace(from.as_str(), to.as_str());
        }
    }
    out
}

pub fn apply_json(value: Value) -> Value {
    match value {
        Value::String(s) => Value::String(apply_str(&s)),
        Value::Array(items) => Value::Array(items.into_iter().map(apply_json).collect()),
        Value::Object(map) => {
            Value::Object(map.into_iter().map(|(k, v)| (k, apply_json(v))).collect())
        }
        other => other,
    }
}
