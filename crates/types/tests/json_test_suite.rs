//! Each file of the public [JSONTestSuite](https://github.com/nst/JSONTestSuite) must give the same as in Python.
//!
//! `test-kit/json_oracle.py` writes the answers of Python to `json_test_suite/answers.json`.

use std::{collections::BTreeMap, fs, path::Path};

use ferrmes_types::{Json, JsonError};
use serde_json::{Value, json};

#[test]
fn each_file_gives_the_answer_of_python() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/json_test_suite");
    let answers = fs::read(folder.join("answers.json")).unwrap();
    let answers: BTreeMap<String, Value> = serde_json::from_slice(&answers).unwrap();
    // 318 files in `test_parsing` and 22 in `test_transform`.
    assert_eq!(answers.len(), 340);
    for (file, expected) in answers {
        let answer = match Json::parse_bytes(&fs::read(folder.join(&file)).unwrap()) {
            Ok(json) => json!({"text": json.as_str()}),
            Err(error @ JsonError::Syntax { .. }) => {
                json!({"error": "Syntax", "message": error.to_string()})
            }
            Err(error) => json!({"error": format!("{error:?}")}),
        };
        assert_eq!(answer, expected, "{file}");
    }
}
