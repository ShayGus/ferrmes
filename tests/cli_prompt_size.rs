//! Runs `prompt-size` in the homes of `tests/fixtures/prompt_size.json`, and compares it with what
//! `test-kit/prompt_commands_oracle.py` saw at Hermes: both outputs and the exit code.

use std::{collections::BTreeMap, fs, path::Path, process::Command};

use ferrmes_prompt::{EnvironmentHintsInput, build_environment_hints};
use jiff::{Timestamp, tz::TimeZone};
use regex::{Captures, Regex};
use serde::Deserialize;
use serde_json::{Map, Value};

/// The system text names some folders, so the path of the person's folder has the size that it had at the recording.
const PATH_SIZE: usize = 100;

#[derive(Deserialize)]
struct Fixture {
    /// The usual sections of the settings.
    config: Map<String, Value>,
    cases: Vec<Case>,
}

#[derive(Deserialize)]
struct Case {
    args: Vec<String>,
    #[serde(default)]
    config: Map<String, Value>,
    #[serde(default)]
    files: BTreeMap<String, Text>,
    #[serde(default)]
    env: BTreeMap<String, String>,
    cwd: Option<String>,
    answer: Answer,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Text {
    Whole(String),
    /// A line, and how many times the file has it.
    Repeated(String, usize),
}

#[derive(Debug, Deserialize, PartialEq)]
struct Answer {
    code: i32,
    stdout: String,
    stderr: String,
}

#[test]
fn prompt_size_answers_as_hermes_does() {
    let fixture = include_str!("fixtures/prompt_size.json");
    let fixture: Fixture = serde_json::from_str(fixture).unwrap();
    assert!(fixture.cases.len() > 40);
    for case in &fixture.cases {
        let day = today();
        let mut answer = case.run(&fixture.config, &day);
        // The text names the day, and the command can run after the end of this one.
        if day != today() {
            answer = case.run(&fixture.config, &today());
        }
        assert_eq!(answer, case.answer, "{:?} {:?}", case.args, case.config);
    }
}

fn today() -> String {
    let now = Timestamp::now().to_zoned_datetime(TimeZone::UTC);
    now.strftime("%A, %B %d, %Y").to_string()
}

impl Case {
    fn run(&self, usual: &Map<String, Value>, day: &str) -> Answer {
        let folder = tempfile::tempdir().unwrap();
        let user = folder.path().canonicalize().unwrap();
        let user = user.join("u".repeat(PATH_SIZE - user.as_os_str().len() - 1));
        let (home, work) = (user.join(".hermes"), user.join("work"));
        for folder in [&home, &work] {
            fs::create_dir_all(folder).unwrap();
        }
        let mut config = usual.clone();
        config.extend(self.config.clone());
        fs::write(
            home.join("config.yaml"),
            serde_json::to_string(&config).unwrap(),
        )
        .unwrap();
        for (name, text) in &self.files {
            let path = user.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            let text = match text {
                Text::Whole(text) => text.clone(),
                Text::Repeated(line, times) => line.repeat(*times),
            };
            fs::write(path, text).unwrap();
        }
        let output = Command::new(env!("CARGO_BIN_EXE_ferrmes"))
            .arg("prompt-size")
            .args(&self.args)
            .current_dir(&work)
            .env_clear()
            .envs([("LANG", "C.UTF-8"), ("TZ", "UTC"), ("COLUMNS", "80")])
            .env("PATH", std::env::var_os("PATH").unwrap())
            .env("HOME", &user)
            .env("HERMES_HOME", &home)
            .envs(&self.env)
            .output()
            .unwrap();
        let named = user.join(self.cwd.as_deref().unwrap_or("work"));
        let own_part = environment(&user, &named, &home) + day;
        let text = |bytes| String::from_utf8(bytes).unwrap();
        Answer {
            code: output.status.code().unwrap(),
            stdout: without(&text(output.stdout), &own_part),
            stderr: text(output.stderr),
        }
    }
}

fn environment(user: &Path, cwd: &Path, home: &Path) -> String {
    build_environment_hints(&EnvironmentHintsInput::from_host(
        user.to_owned(),
        Some(cwd.to_owned()),
        home,
        "local".to_owned(),
    ))
}

/// The output for a system text without this part of it. The part names the day and the computer.
fn without(output: &str, part: &str) -> String {
    if !output.contains("{\n") {
        let sizes = Regex::new(r"(?m)^(  System prompt total :|    volatile .*:).*").unwrap();
        return sizes.replace_all(output, "$1 x").into_owned();
    }
    let sizes = [part.chars().count(), part.len()];
    let smaller = |number: &str, part: usize| (number.parse::<usize>().unwrap() - part).to_string();
    let places = [
        r#"("system_prompt": \{\s+"chars": )(\d+)(,\s+"bytes": )(\d+)"#,
        r#"("volatile [^"]*",\s+)(\d+)(,\s+)(\d+)"#,
    ];
    places.iter().fold(output.to_owned(), |output, place| {
        let change = |found: &Captures<'_>| {
            let [chars, bytes] =
                [(2, sizes[0]), (4, sizes[1])].map(|(place, part)| smaller(&found[place], part));
            format!("{}{chars}{}{bytes}", &found[1], &found[3])
        };
        Regex::new(place)
            .unwrap()
            .replace(&output, change)
            .into_owned()
    })
}
