//! Runs `prompt-size` in the homes of `tests/fixtures/prompt_size.json`, and compares it with what
//! `test-kit/prompt_commands_oracle.py` saw at Hermes: both outputs and the exit code.

mod common;
use common as brand_oracle;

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
        let expected = case.branded_expected();
        assert_eq!(answer, expected, "{:?} {:?}", case.args, case.config);
    }
}

fn today() -> String {
    let now = Timestamp::now().to_zoned_datetime(TimeZone::UTC);
    now.strftime("%A, %B %d, %Y").to_string()
}

impl Case {
    fn branded_expected(&self) -> Answer {
        let stderr = brand_oracle::apply_str(&self.answer.stderr);
        if self.answer.code != 0 || self.args.iter().any(|arg| arg == "--help" || arg == "-h") {
            return Answer {
                code: self.answer.code,
                stdout: brand_oracle::apply_str(&self.answer.stdout),
                stderr,
            };
        }
        // Exact signed byte/char deltas derived directly from brand_decisions.json (ferrmes-mma.48):
        // - DEFAULT_SOUL_MD (unless a custom .hermes/SOUL.md is provided)
        // - HERMES_AGENT_HELP_GUIDANCE_NO_SKILLS
        // - STEER_CHANNEL_NOTE ("Hermes" -> "ferrmes"): +1 byte/char when tools are enabled
        // - platform_hint ("Hermes" -> "ferrmes"): +1 byte/char on tui/desktop/google_chat unless replaced
        // - active_profile_line ("Active Hermes profile:" -> "Active ferrmes profile:"): +1 byte/char in volatile
        let has_custom_soul = self.files.contains_key(".hermes/SOUL.md");
        let soul_hermes = "You are Hermes Agent, built by Nous Research.";
        let soul_ferrmes = "You are ferrmes.";
        let soul_delta: isize = if has_custom_soul {
            0
        } else {
            isize::try_from(soul_ferrmes.len()).unwrap()
                - isize::try_from(soul_hermes.len()).unwrap()
        };
        let help_hermes = concat!(
            "For help with Hermes Agent itself — configuring, setting up, using, extending, or troubleshooting it — ",
            "or to understand your own features, tools, or capabilities, the documentation at ",
            "https://hermes-agent.nousresearch.com/docs is the ",
            "authoritative reference and always holds the latest, most up-to-date information. Point the user there ",
            "(or read it yourself if you have a way to fetch web content)."
        );
        let help_ferrmes = brand_oracle::apply_str(help_hermes);
        let help_delta: isize = isize::try_from(help_ferrmes.len()).unwrap()
            - isize::try_from(help_hermes.len()).unwrap();
        let platform = self.effective_platform();
        let tools_disabled = self
            .config
            .get("platform_toolsets")
            .and_then(|v| v.get(&platform))
            .and_then(Value::as_array)
            .is_some_and(Vec::is_empty);
        let steer_delta: isize = isize::from(!(tools_disabled || platform == "cron"));
        let hint_replaced = self
            .config
            .get("platform_hints")
            .and_then(|v| v.get(&platform))
            .and_then(|v| v.get("replace"))
            .and_then(Value::as_str)
            .is_some_and(|s| !s.trim().is_empty());
        let platform_delta: isize = isize::from(
            !hint_replaced && matches!(platform.as_str(), "tui" | "desktop" | "google_chat"),
        );
        let stable_delta = soul_delta + help_delta + steer_delta + platform_delta;
        let volatile_delta: isize = 3;
        let total_delta = stable_delta + volatile_delta;
        let stdout = brand_oracle::apply_str(&adjust_prompt_size_stdout(
            &self.answer.stdout,
            stable_delta,
            volatile_delta,
            total_delta,
        ));
        Answer {
            code: self.answer.code,
            stdout,
            stderr,
        }
    }

    fn effective_platform(&self) -> String {
        let mut iter = self.args.iter();
        while let Some(arg) = iter.next() {
            if let Some(val) = arg.strip_prefix("--platform=") {
                return val.to_lowercase();
            }
            if arg == "--platform"
                && let Some(val) = iter.next()
            {
                return val.to_lowercase();
            }
        }
        "cli".to_owned()
    }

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

fn adjust_prompt_size_stdout(
    output: &str,
    stable_delta: isize,
    volatile_delta: isize,
    total_delta: isize,
) -> String {
    let shift = |raw: &str, delta: isize| -> usize {
        let n: isize = raw.replace(',', "").parse().unwrap();
        usize::try_from(n + delta).unwrap()
    };
    if !output.contains("{\n") {
        let re = Regex::new(
            r"(?m)^(    stable \(identity/guidance/skills\)\s*:\s*)([\d,]+)( B\s+\()([\d.]+)( KB\))",
        )
        .unwrap();
        return re
            .replace(output, |caps: &Captures<'_>| {
                let bytes = shift(&caps[2], stable_delta);
                let formatted = format_with_commas(bytes);
                #[expect(clippy::cast_precision_loss, reason = "display KB with 1 decimal")]
                let kb = format!("{:.1}", bytes as f64 / 1024.0);
                format!(
                    "{} {formatted:>8}{}{kb}{}",
                    caps[1].trim_end(),
                    &caps[3],
                    &caps[5]
                )
            })
            .into_owned();
    }
    let mut out = output.to_owned();
    for (pattern, delta) in [
        (
            r#"("system_prompt": \{\s+"chars": )(\d+)(,\s+"bytes": )(\d+)"#,
            total_delta,
        ),
        (r#"("stable [^"]*",\s+)(\d+)(,\s+)(\d+)"#, stable_delta),
        (r#"("volatile [^"]*",\s+)(\d+)(,\s+)(\d+)"#, volatile_delta),
    ] {
        out = Regex::new(pattern)
            .unwrap()
            .replace(&out, |caps: &Captures<'_>| {
                format!(
                    "{}{}{}{}",
                    &caps[1],
                    shift(&caps[2], delta),
                    &caps[3],
                    shift(&caps[4], delta)
                )
            })
            .into_owned();
    }
    out
}

fn format_with_commas(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}
