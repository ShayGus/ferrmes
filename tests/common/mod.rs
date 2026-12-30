// Shared oracle brand comparator for Beads decision `ferrmes-mma.48`.
//
// Included by every crate's test suite so `brand_decisions.json` is parsed and applied in one
// place without modifying any saved Hermes JSON recording. Never transforms `log` or `logs`
// fields so log parity (`ferrmes-3fk`) is always strictly enforced.

use std::sync::LazyLock;

use serde_json::Value;

static REPLACEMENTS: LazyLock<Vec<(String, String)>> = LazyLock::new(|| {
    #[allow(clippy::expect_used)]
    let parsed: Value = serde_json::from_str(include_str!("../../brand_decisions.json"))
        .expect("valid brand_decisions.json");
    assert_eq!(parsed["decision"].as_str(), Some("ferrmes-mma.48"));
    #[allow(clippy::expect_used)]
    parsed["replacements"]
        .as_array()
        .expect("replacements array")
        .iter()
        .map(|pair| {
            let arr = pair.as_array().expect("replacement pair");
            assert_eq!(arr.len(), 2);
            (
                arr[0].as_str().expect("from string").to_owned(),
                arr[1].as_str().expect("to string").to_owned(),
            )
        })
        .collect()
});

/// Applies exact approved `[hermes, ferrmes]` replacements from `brand_decisions.json` to `text`.
#[allow(dead_code)]
#[must_use]
pub fn apply_str(text: &str) -> String {
    let mut out = text.to_owned();
    for (from, to) in &*REPLACEMENTS {
        if out.contains(from.as_str()) {
            out = out.replace(from.as_str(), to.as_str());
        }
    }
    out
}

/// Recursively applies [`apply_str`] to non-log string leaves of a saved Hermes JSON value.
///
/// Object keys named `"log"` or `"logs"` are left untouched to preserve `ferrmes-3fk` log parity.
#[allow(dead_code)]
#[must_use]
pub fn apply_json(value: Value) -> Value {
    match value {
        Value::String(s) => Value::String(apply_str(&s)),
        Value::Array(items) => Value::Array(items.into_iter().map(apply_json).collect()),
        Value::Object(map) => Value::Object(
            map.into_iter()
                .map(|(k, v)| {
                    if k == "log" || k == "logs" {
                        (k, v)
                    } else {
                        (k, apply_json(v))
                    }
                })
                .collect(),
        ),
        other => other,
    }
}
