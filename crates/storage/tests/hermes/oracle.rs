//! Does random steps on Hermes and on this package at the same time, and compares the answers.
//!
//! It needs the real Hermes, so its tests run only by hand. `test-kit/README.md` says how.

use std::{
    cell::RefCell,
    io::{BufRead, BufReader, Write},
    ops::Range,
    path::Path,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
};

use assert_json_diff::{CompareMode, Config, assert_json_matches_no_panic};
use proptest::{
    prelude::*,
    test_runner::{TestError, TestRunner},
};
use serde_json::Value;

/// Hermes goes through the items of a `set` in some places, so its answer can change with this setting. An answer is right
/// if Hermes gives it with one of them.
const HASH_SEEDS: Range<u32> = 0..4;

/// Stops at the first steps that end in another way than in Hermes, and shows the shortest form of them. `hide` takes the
/// parts of open tasks out of the answer of Hermes.
pub(crate) fn assert_same_as_in_hermes(
    steps: impl Strategy<Value = Vec<Value>>,
    case_of: impl Fn(Vec<Value>) -> Value,
    answer_of_rust: impl Fn(&Value) -> Value,
    hide: impl Fn(&mut Value),
) {
    let hermes: RefCell<Vec<_>> = RefCell::new(HASH_SEEDS.map(Hermes::start).collect());
    let config = ProptestConfig {
        // The steps of an earlier difference are a case of the usual tests, so a second list of them has no use.
        failure_persistence: None,
        ..ProptestConfig::default()
    };
    let result = TestRunner::new(config).run(&steps.prop_map(case_of), |case| {
        let of_rust = answer_of_rust(&case);
        let mut first_difference = None;
        for hermes in hermes.borrow_mut().iter_mut() {
            let mut of_hermes = hermes.answer(&case);
            hide(&mut of_hermes);
            let strict = Config::new(CompareMode::Strict);
            match assert_json_matches_no_panic(&of_rust, &of_hermes, strict) {
                Ok(()) => return Ok(()),
                Err(difference) => first_difference.get_or_insert(difference),
            };
        }
        Err(TestCaseError::fail(first_difference.unwrap()))
    });
    match result {
        Ok(()) => {}
        Err(TestError::Fail(difference, case)) => {
            panic!("left: Rust, right: Hermes\n{difference}\n\n{case}")
        }
        Err(TestError::Abort(reason)) => panic!("{reason}"),
    }
}

/// A Hermes that answers one question after the other.
struct Hermes {
    program: Child,
    cases: ChildStdin,
    answers: BufReader<ChildStdout>,
    _home: tempfile::TempDir,
}

impl Hermes {
    fn start(hash_seed: u32) -> Self {
        let test_kit = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test-kit");
        let home = tempfile::tempdir().unwrap();
        let mut program = Command::new(test_kit.join("venv/bin/python"))
            .arg(test_kit.join("store_oracle.py"))
            .arg(test_kit.join("hermes"))
            .arg("serve")
            .env("HERMES_HOME", home.path())
            .env("PYTHONHASHSEED", hash_seed.to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap_or_else(|error| panic!("test-kit/venv has no Python: {error}"));
        Self {
            cases: program.stdin.take().unwrap(),
            answers: BufReader::new(program.stdout.take().unwrap()),
            program,
            _home: home,
        }
    }

    fn answer(&mut self, case: &Value) -> Value {
        writeln!(self.cases, "{case}").unwrap();
        let mut answer = String::new();
        self.answers.read_line(&mut answer).unwrap();
        serde_json::from_str(&answer).unwrap()
    }
}

impl Drop for Hermes {
    fn drop(&mut self) {
        // It ends when no more cases can come. Its file cases have a process of their own, which must end first.
        self.program.kill().unwrap();
        self.program.wait().unwrap();
    }
}
