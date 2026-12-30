//! The cases of a file in this folder. A program in `test-kit` wrote each "expected" with the real functions of Hermes
//! Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`).

use std::error::Error;

use serde_json::Value;

pub type Outcome = Result<(), Box<dyn Error>>;

pub mod brand_oracle {
    include!("../../../../tests/common/mod.rs");
}

/// Asks `answer` for each case of `list` and compares with what Hermes answered. The texts are compared, because two
/// JSON objects are equal in any order, and a model sees the order.
pub fn matches_hermes(
    file: &str,
    list: &str,
    answer: impl Fn(&Value) -> Result<Value, Box<dyn Error>>,
) -> Outcome {
    let file: Value = serde_json::from_str(file)?;
    let cases = file[list].as_array().ok_or("the file has no such list")?;
    assert!(!cases.is_empty(), "{list} has no case");
    let mut wrong = Vec::new();
    for case in cases {
        let expected = brand_oracle::apply_json(case["expected"].clone()).to_string();
        let actual = answer(case)?.to_string();
        if actual != expected {
            let mut asked = case.clone();
            if let Some(asked) = asked.as_object_mut() {
                asked.shift_remove("expected");
            }
            wrong.push(format!(
                "{asked}\n  Hermes:  {expected}\n  ferrmes: {actual}"
            ));
        }
    }
    assert!(
        wrong.is_empty(),
        "{list}: {} of {} cases differ\n{}",
        wrong.len(),
        cases.len(),
        wrong.join("\n")
    );
    Ok(())
}

pub fn text<'a>(case: &'a Value, key: &str) -> Result<&'a str, Box<dyn Error>> {
    Ok(case[key].as_str().ok_or_else(|| format!("no text {key}"))?)
}

pub fn list<'a>(case: &'a Value, key: &str) -> &'a [Value] {
    case[key].as_array().map_or(&[], Vec::as_slice)
}
