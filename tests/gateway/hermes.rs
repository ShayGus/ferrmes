//! Compares the program with the answers of Hermes in `tests/gateway/hermes`, which come from
//! `test-kit/gateway_oracle.py`. The steps here are the same as there.

use std::{
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};

use futures_util::future::join_all;
use rustix::process::Signal;
use serde_json::{Map, Value, json};

use crate::kit::{Gateway, command_with_umask};

const CONFIG: &str = r#"
model: {provider: custom, base_url: "http://127.0.0.1:9/v1", default: small, api_key: secret-1, context_length: 131072}
"#;
const FILES: [&str; 3] = ["gateway.lock", "gateway.pid", "gateway_state.json"];
const NOTES: [&str; 2] = [".gateway-planned-stop.json", ".gateway-takeover.json"];
/// Hermes writes this before a gateway that a supervisor started says why it ends.
const BANNER_END: &str = "┘\n\n";

/// Does all cases with this step, and compares what happened with Hermes.
async fn compare(step: &str) {
    let mut cases: Value = serde_json::from_str(include_str!("hermes/cases.json")).unwrap();
    let answers: Vec<Value> = serde_json::from_str(include_str!("hermes/gateways.json")).unwrap();
    let cases: Vec<Value> = serde_json::from_value(cases["gateways"].take()).unwrap();
    let names = |list: &[Value]| -> Vec<_> { list.iter().map(|one| one["name"].clone()).collect() };
    assert_eq!(names(&cases), names(&answers));
    let runs = cases.iter().zip(answers).filter(|(case, _)| {
        let steps = case["do"].as_array().unwrap();
        // ferrmes ends before a second signal can come, so a test in `stopping.rs` has these cases.
        let is_stop = |step: &&Value| step["signal"] == "TERM" || step["signal"] == "INT";
        if steps.iter().filter(is_stop).count() > 1 {
            return false;
        }
        // The first kind of step that is not a signal names the subject of a case.
        let kinds = ["second", "ticket"];
        let kind = kinds
            .into_iter()
            .find(|kind| steps.iter().any(|step| step.get(kind).is_some()));
        kind.unwrap_or("signal") == step
    });
    let runs: Vec<_> = runs.collect();
    assert!(!runs.is_empty(), "no case has the step {step}");
    join_all(runs.into_iter().map(async |(case, mut expected)| {
        for step in expected["steps"].as_array_mut().unwrap() {
            if let Some((_, reason)) = step["output"]
                .as_str()
                .and_then(|text| text.split_once(BANNER_END))
            {
                step["output"] = reason.into();
            }
        }
        assert_eq!(run(case).await, expected);
    }))
    .await;
}

/// One case, and the homes that its gateways use.
struct Case<'a> {
    facts: &'a Value,
    home: PathBuf,
    /// The path that the gateways get. It can be a link to the home.
    shown: PathBuf,
}

impl<'a> Case<'a> {
    fn prepare(case: &'a Value, folder: &Path) -> Self {
        let home = folder.join("home");
        std::fs::create_dir(&home).unwrap();
        std::fs::write(home.join("config.yaml"), CONFIG).unwrap();
        if let Some(mode) = case.get("state_mode") {
            std::fs::write(home.join("gateway_state.json"), "{}").unwrap();
            set_mode(&home.join("gateway_state.json"), mode);
        }
        if let Some(text) = case.get("dotenv") {
            std::fs::write(home.join(".env"), text.as_str().unwrap()).unwrap();
        }
        if case.get("managed").is_some() {
            std::fs::write(home.join(".managed"), "").unwrap();
        }
        set_mode(&home, case.get("home_mode").unwrap_or(&json!("700")));
        let mut shown = home.clone();
        if case.get("home_link").is_some() {
            shown = folder.join("link");
            std::os::unix::fs::symlink(&home, &shown).unwrap();
        }
        Self {
            facts: case,
            home,
            shown,
        }
    }

    fn command(&self, options: Option<&Value>, env: Option<&Value>) -> Command {
        let umask = self.facts.get("umask").map_or("022", as_str);
        let mut command = command_with_umask(&self.shown, umask);
        let options = options.and_then(Value::as_array);
        command.args(options.into_iter().flatten().map(as_str));
        let env = [self.facts.get("env"), env].into_iter().flatten();
        command.envs(env.flat_map(|env| {
            let variables = env.as_object().unwrap().iter();
            variables.map(|(name, value)| (name, as_str(value)))
        }));
        command
    }

    fn mode(&self, name: &str) -> String {
        let found = std::fs::metadata(self.home.join(name)).unwrap();
        format!("{:o}", found.permissions().mode() & 0o777)
    }

    /// Does one step. Returns what the oracle writes down for it.
    async fn step(&self, step: &Value, gateway: &mut Gateway) -> Option<Value> {
        if let Some(name) = step.get("signal") {
            gateway.send_signal(match as_str(name) {
                "TERM" => Signal::TERM,
                "INT" => Signal::INT,
                "STOP" => Signal::STOP,
                "CONT" => Signal::CONT,
                other => panic!("unknown signal: {other}"),
            });
            // Two signals at one moment have no order.
            tokio::time::sleep(Duration::from_millis(1)).await;
        } else if let Some(name) = step.get("note") {
            let process = std::fs::read(self.home.join("gateway.pid")).unwrap();
            let process: Value = serde_json::from_slice(&process).unwrap();
            let note = json!({
                "target_pid": process["pid"],
                "target_start_time": process["start_time"],
                "written_at": chrono::Utc::now().to_rfc3339(),
            });
            let new = self.home.join("new");
            std::fs::write(&new, note.to_string()).unwrap();
            std::fs::rename(new, self.home.join(as_str(name))).unwrap();
        } else if let Some(mode) = step.get("chmod") {
            set_mode(&self.home, mode);
        } else if step.get("ticket").is_some() {
            let answer = gateway.control(&gateway.ticket_request().await).await;
            return Some(json!({"ticket": answer["ok"], "error": answer["error"]}));
        } else {
            let second = self.command(Some(&step["second"]), step.get("env"));
            return Some(if step.get("stays").is_some() {
                self.replace(second, gateway).await
            } else {
                self.decline(second, gateway).await
            });
        }
        None
    }

    /// The second gateway takes the place of the first one, and the next steps are for it.
    async fn replace(&self, mut second: Command, gateway: &mut Gateway) -> Value {
        let second = second.spawn().unwrap();
        let mut first = std::mem::replace(&mut gateway.process, second);
        let ended = tokio::task::spawn_blocking(move || first.wait().unwrap());
        let exit_code = ended.await.unwrap().code();
        gateway.wait_for_the_socket().await;
        json!({"first_exit_code": exit_code})
    }

    async fn decline(&self, mut second: Command, gateway: &Gateway) -> Value {
        second.stdout(Stdio::piped());
        let ended = tokio::task::spawn_blocking(move || second.output().unwrap());
        let ended = ended.await.unwrap();
        let output = String::from_utf8(ended.stdout)
            .unwrap()
            .replace(self.shown.to_str().unwrap(), "HOME")
            .replace(self.home.to_str().unwrap(), "HOME")
            .replace(&gateway.process.id().to_string(), "PID");
        json!({"exit_code": ended.status.code(), "output": output})
    }
}

async fn run(case: &Value) -> Value {
    let folder = tempfile::tempdir().unwrap();
    let case = Case::prepare(case, folder.path());
    let process = case.command(case.facts.get("options"), None).spawn();
    let mut gateway = Gateway::of(folder, case.home.clone(), process.unwrap());
    gateway.wait_for_the_socket().await;
    let modes: Map<String, Value> = [".", FILES[0], FILES[1], FILES[2]]
        .into_iter()
        .map(|name| (name.to_owned(), case.mode(name).into()))
        .collect();
    let mut steps = Vec::new();
    for step in case.facts["do"].as_array().unwrap() {
        steps.extend(case.step(step, &mut gateway).await);
    }
    let exit_code = gateway.wait().await.code();
    let state = gateway.state();
    let left = FILES.into_iter().chain(NOTES);
    let left: Vec<_> = left.filter(|name| case.home.join(name).exists()).collect();
    json!({
        "name": case.facts["name"],
        "modes": modes,
        "steps": steps,
        "exit_code": exit_code,
        "state": {
            "gateway_state": state["gateway_state"],
            "exit_reason": state["exit_reason"],
            "restart_requested": state["restart_requested"],
        },
        "state_mode": case.mode("gateway_state.json"),
        "left": left,
    })
}

fn as_str(value: &Value) -> &str {
    value.as_str().unwrap()
}

fn set_mode(path: &Path, mode: &Value) {
    let mode = u32::from_str_radix(as_str(mode), 8).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

#[tokio::test]
async fn a_gateway_stops_as_in_hermes() {
    compare("signal").await;
}

#[tokio::test]
async fn a_second_gateway_ends_as_in_hermes() {
    compare("second").await;
}

#[tokio::test]
async fn a_home_is_closed_for_other_users_as_in_hermes() {
    compare("ticket").await;
}
