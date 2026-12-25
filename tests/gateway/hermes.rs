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

use crate::kit::{A_MOMENT, Client, End, Gateway, Model, Reply, command_with_umask, soon};

const CONFIG: &str = r#"
model: {provider: custom, base_url: "http://127.0.0.1:9/v1", default: small, api_key: secret-1, context_length: 131072}
"#;
const FILES: [&str; 3] = ["gateway.lock", "gateway.pid", "gateway_state.json"];
const NOTES: [&str; 2] = [".gateway-planned-stop.json", ".gateway-takeover.json"];
/// Hermes writes this before a gateway that a supervisor started says why it ends.
const BANNER_END: &str = "┘\n\n";

/// The cases of one part, each with the answer of Hermes.
fn cases(part: &str, answers: &str) -> Vec<(Value, Value)> {
    let mut cases: Value = serde_json::from_str(include_str!("hermes/cases.json")).unwrap();
    let cases: Vec<Value> = serde_json::from_value(cases[part].take()).unwrap();
    let answers: Vec<Value> = serde_json::from_str(answers).unwrap();
    let names = |list: &[Value]| -> Vec<_> { list.iter().map(|one| one["name"].clone()).collect() };
    assert_eq!(names(&cases), names(&answers));
    cases.into_iter().zip(answers).collect()
}

/// Does all cases with this step, and compares what happened with Hermes.
async fn compare(step: &str) {
    let cases = cases("gateways", include_str!("hermes/gateways.json"));
    let runs = cases.iter().filter(|(case, _)| {
        // Hermes gave its answers outside of a container. Inside of one, it leaves the home as it is.
        let needs_no_container = case.get("home_mode").is_some() && case.get("env").is_none();
        if needs_no_container && is_container() {
            return false;
        }
        let steps = case["do"].as_array().unwrap();
        // ferrmes ends before a second signal can come, so a test in `stopping.rs` has these cases.
        let is_stop = |step: &&Value| step["signal"] == "TERM" || step["signal"] == "INT";
        if steps.iter().filter(is_stop).count() > 1 {
            return false;
        }
        // The first kind of step that is not a signal names the subject of a case.
        let kinds = ["second", "ticket", "says", "beside"];
        let kind = kinds
            .into_iter()
            .find(|kind| steps.iter().any(|step| step.get(kind).is_some()));
        kind.unwrap_or("signal") == step
    });
    let runs: Vec<_> = runs.collect();
    assert!(!runs.is_empty(), "no case has the step {step}");
    join_all(runs.into_iter().map(async |(case, expected)| {
        let mut expected = expected.clone();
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

/// Looks for the signs of a container that `privacy.rs` knows.
fn is_container() -> bool {
    let read = |path| std::fs::read_to_string(path).unwrap_or_default();
    let mounts = read("/proc/self/mountinfo");
    let root = mounts
        .lines()
        .find(|line| line.split_whitespace().nth(4) == Some("/"));
    let signs = read("/proc/1/cgroup") + root.unwrap_or_default();
    let names = [
        "docker",
        "podman",
        "/lxc/",
        "kubepods",
        "containerd",
        "crio",
    ];
    ["/.dockerenv", "/run/.containerenv"]
        .iter()
        .any(|path| Path::new(path).exists())
        || names.iter().any(|name| signs.contains(name))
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
        } else if step.get("says").is_some() {
            return Some(what_it_says(gateway).await);
        } else if let Some(text) = step.get("write") {
            std::fs::write(self.home.join("config.yaml"), as_str(text)).unwrap();
        } else if let Some(options) = step.get("beside") {
            return Some(self.run_beside(options, gateway).await);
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

    /// A gateway of another install of Hermes, with the same user. It ends before the next step.
    async fn run_beside(&self, options: &Value, first: &mut Gateway) -> Value {
        let folder = tempfile::tempdir().unwrap();
        let other = Case::prepare(self.facts, folder.path());
        let mut command = other.command(Some(options), None);
        // Both find the same folder with the record of the first gateway.
        command.env("HOME", self.home.parent().unwrap());
        let mut second = Gateway::of(folder, other.home.clone(), command.spawn().unwrap());
        second.wait_for_the_socket().await;
        second.send_signal(Signal::INT);
        let exit_code = second.wait().await.code();
        let first_runs = first.process.try_wait().unwrap().is_none();
        json!({"exit_code": exit_code, "first_runs": first_runs})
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

/// What a gateway says about its kind and its work.
async fn what_it_says(gateway: &Gateway) -> Value {
    let ask = async |verb: &str, params: Value| {
        let request = json!({"protocol": 1, "verb": verb, "params": params});
        gateway.control(&request).await["result"].take()
    };
    let mut kinds = Vec::new();
    for verb in ["identify", "status"] {
        kinds.push(ask(verb, json!({})).await["sessions_only"].take());
    }
    let mut work = Vec::new();
    for params in [
        json!({}),
        json!({"profile": "default"}),
        json!({"profile": "ops"}),
    ] {
        let mut found = ask("active-work", params).await;
        found["pid"] = "PID".into();
        work.push(found);
    }
    json!({"sessions_only": kinds, "work": work})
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
async fn a_gateway_of_another_install_runs_beside_the_first_as_in_hermes() {
    compare("beside").await;
}

#[tokio::test]
async fn a_gateway_says_what_it_is_as_in_hermes() {
    compare("says").await;
}

#[tokio::test]
async fn a_home_is_closed_for_other_users_as_in_hermes() {
    compare("ticket").await;
}

/// Asks questions for `hermes -z` with clients that do not read, and compares with Hermes.
async fn compare_readers(wait_30_seconds: bool) {
    let cases = cases("readers", include_str!("hermes/readers.json"));
    let compared = cases
        .iter()
        .filter(|(case, _)| case.get("waits_30_seconds").is_some() == wait_30_seconds)
        .map(async |(case, expected)| {
            assert_eq!(ask_and_do_not_read(case, expected).await, *expected);
        });
    assert_ne!(join_all(compared).await.len(), 0);
}

#[tokio::test]
async fn a_client_that_does_not_read_is_treated_as_in_hermes() {
    compare_readers(false).await;
}

#[tokio::test]
async fn a_client_that_does_not_read_for_30_seconds_is_treated_as_in_hermes() {
    compare_readers(true).await;
}

async fn ask_and_do_not_read(case: &Value, expected: &Value) -> Value {
    let number = |name: &str| usize::try_from(case[name].as_u64().unwrap()).unwrap();
    let (parts, size) = (number("parts"), number("size"));
    let model = Model::start([Reply::Held(parts, size)]).await;
    let gateway = Gateway::start(&model).await;
    let (mut slow, mut other) = (gateway.connect().await, gateway.connect().await);
    let chat = slow.new_chat_of("1", "oneshot").await;
    // The other client reads until the gateway has all parts. Then it leaves the chat.
    let subscription = other.resume(&chat).await["subscription_id"].take();
    let question = json!({"session_id": chat, "input_id": "a", "text": "Hello?", "finite": true});
    let mut accepted = slow.call("prompt.submit", question).await;
    let admission = accepted["result"]["admission_id"].take();
    let mut length = 0;
    while length < parts * size {
        length += as_str(&other.event_of_type("message.delta").await["text"]).len();
    }
    let leave = json!({"session_id": chat, "subscription_id": subscription});
    let left = other.call("session.detach", leave).await;
    assert_eq!(left["result"]["detached"], true);

    let mut found = json!({"name": case["name"]});
    found["status_after_the_parts"] = other.receipt(&chat, &admission).await["status"].take();
    let has = |name: &str| case.get(name).is_some();
    let question = r#"{"method":"runtime.describe"}"#;
    if has("asks_first") {
        slow.send(question).await;
    }
    if has("waits_30_seconds") {
        tokio::time::sleep(Duration::from_secs(31)).await;
        found["status_after_30_seconds"] = other.receipt(&chat, &admission).await["status"].take();
    }
    let mut slow = Some(slow);
    let acts = has("reads_before_the_end") || has("goes_away") || has("asks");
    if has("reads_before_the_end")
        && let Some(slow) = &mut slow
    {
        read_late(slow, &chat, parts * size, &mut found).await;
    }
    if has("goes_away") {
        slow = None;
    }
    if has("asks")
        && let Some(slow) = &mut slow
    {
        slow.send(question).await;
    }
    if acts {
        let status = &expected["status_after_the_client"];
        // The gateway needs a moment to see it.
        tokio::time::sleep(Duration::from_millis(300)).await;
        soon(async {
            while other.receipt(&chat, &admission).await["status"] != *status {
                tokio::time::sleep(A_MOMENT).await;
            }
        })
        .await;
        found["status_after_the_client"] = status.clone();
    }
    model.go_on();
    let mut end = other.receipt_at_the_end(&chat, &admission).await;
    found["outcome"] = end["outcome"].take();
    let answer = as_str(&end["result"]["final_response"]).len();
    found["has_whole_answer"] = (answer == parts * size).into();
    if !acts && let Some(slow) = &mut slow {
        read_late(slow, &chat, parts * size, &mut found).await;
    }
    found
}

/// Reads what waited for the client, and writes down how it ends.
async fn read_late(slow: &mut Client, chat: &str, whole: usize, found: &mut Value) {
    let (mut length, mut last) = (0, Value::Null);
    while !["message.complete", "session.replay_gap"].contains(&last["type"].as_str().unwrap_or(""))
    {
        last = slow.event().await;
        if last.is_null() {
            found["close_code"] = slow.close_code.into();
            return;
        }
        if last["type"] == "message.delta" {
            length += as_str(&last["payload"]["text"]).len();
        }
    }
    found["last_event"] = last["type"].clone();
    found["saw_whole_answer"] = (length >= whole).into();
    if last["type"] == "session.replay_gap" {
        let gap = last["payload"].as_object().unwrap();
        let nothing = tokio::time::timeout(Duration::from_millis(300), slow.event()).await;
        assert!(nothing.is_err(), "an event after the gap: {nothing:?}");
        let now = slow.resume(chat).await;
        let mut names: Vec<_> = gap.keys().collect();
        names.sort();
        found["gap"] = json!(names);
        found["same_epoch"] = (gap["replay_epoch"] == now["replay_epoch"]).into();
        let (gap, end) = (gap["latest_seq"].as_u64(), now["last_sequence"].as_u64());
        found["gap_is_before_the_end"] = (gap.unwrap() < end.unwrap()).into();
    }
}

/// What a turn keeps when its answer breaks off depends on who saw the parts.
#[tokio::test]
async fn an_answer_that_ends_too_early_is_treated_as_in_hermes() {
    let cases = cases("answers", include_str!("hermes/answers.json"));
    let compared = cases.iter().map(async |(case, expected)| {
        assert_eq!(ask_for_an_answer(case, expected).await, *expected);
    });
    join_all(compared).await;
}

async fn ask_for_an_answer(case: &Value, expected: &Value) -> Value {
    let replies = case["replies"].as_array().unwrap();
    let model = Model::start(replies.iter().map(|reply| {
        let end = match as_str(&reply["end"]) {
            "complete" => End::With(Some("stop")),
            "limit" => End::With(Some("length")),
            "no reason" => End::With(None),
            "closed" => End::Closed,
            "reset" => End::Reset,
            "held" => End::Stuck,
            other => panic!("no such end: {other}"),
        };
        Reply::Parts(serde_json::from_value(reply["parts"].clone()).unwrap(), end)
    }))
    .await;
    let gateway = Gateway::start(&model).await;
    let (mut viewer, mut other) = (gateway.connect().await, gateway.connect().await);
    let chat = viewer.new_chat().await;
    let subscription = viewer.resume(&chat).await["subscription_id"].take();
    let question = json!({"session_id": chat, "input_id": "a", "text": case["name"], "finite": case["finite"]});
    let admission = viewer.call("prompt.submit", question).await["result"]["admission_id"].take();
    let is_watched = case["watched"] == true;
    if !is_watched {
        let leave = json!({"session_id": chat, "subscription_id": subscription});
        viewer.call("session.detach", leave).await;
    }
    model.go_on();

    let expected = expected["deltas"].as_array().unwrap().len();
    let mut deltas = Vec::new();
    while deltas.len() < expected {
        deltas.push(viewer.event_of_type("message.delta").await["text"].take());
    }
    let mut work = Value::Null;
    if replies[0]["end"] == "held" {
        // When nobody watches, the turn has the same end before and after the parts.
        soon(async {
            while model.requests().is_empty() {
                tokio::time::sleep(A_MOMENT).await;
            }
        })
        .await;
        let request = json!({"protocol": 1, "verb": "active-work"});
        work = gateway.control(&request).await["result"]["active_work"].take();
        for unit in work.as_array_mut().unwrap() {
            unit["session"] = as_str(&unit["session"]).replace(&chat, "CHAT").into();
            unit["pid"] = "PID".into();
            for time in ["elapsed_s", "idle_s"] {
                assert!(unit[time].is_f64(), "{unit}");
                unit[time] = "float".into();
            }
        }
        let stop = json!({"session_id": chat, "execution_generation": 1});
        other.call("session.interrupt", stop).await;
    }
    let end = other.receipt_at_the_end(&chat, &admission).await;
    if is_watched {
        let mut kind = Value::Null;
        while kind != "message.complete" {
            kind = viewer.event().await["type"].take();
            assert_ne!(kind, "message.delta", "more parts than in Hermes");
        }
    }
    let result = &end["result"];
    let pairs = |messages: &Value| -> Vec<Value> {
        let messages = messages.as_array().unwrap().iter();
        messages
            .map(|message| json!([message["role"], message["content"]]))
            .collect()
    };
    let requests = model.requests();
    json!({
        "work": work,
        "name": case["name"],
        "outcome": end["outcome"],
        "deltas": deltas,
        "final_response": without_seconds(as_str(&result["final_response"])),
        "messages": pairs(&result["messages"]),
        "requests": requests.iter().map(|request| pairs(&request["messages"])).collect::<Vec<_>>(),
    })
}

/// Replaces the time that a stopped turn took.
fn without_seconds(text: &str) -> String {
    match text.split_once(" (").zip(text.split_once("s elapsed")) {
        Some(((before, _), (_, after))) => format!("{before} (SECONDS elapsed{after}"),
        None => text.to_owned(),
    }
}
