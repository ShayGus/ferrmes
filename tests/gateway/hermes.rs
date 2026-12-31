//! Compares the program with the answers of Hermes in `tests/gateway/hermes`, which come from
//! `test-kit/gateway_oracle.py`. The steps here are the same as there.

use std::{
    collections::{BTreeSet, HashMap},
    fs::File,
    io::{BufRead as _, Read as _, Write as _},
    os::unix::{fs::PermissionsExt, process::ExitStatusExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};

use axum::http::StatusCode;
use chrono::{NaiveDateTime, TimeDelta};
use futures_util::future::join_all;
use regex::Regex;
use rusqlite::Connection;
use rustix::process::Signal;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::kit::{
    A_MOMENT, Client, End, Gateway, LAST_LINE, Model, Reply, chat_in, command_with_umask, end_of,
    output_of, soon,
};

pub const CONFIG: &str = r#"
model: {provider: custom, base_url: "http://127.0.0.1:9/v1", default: small, api_key: secret-1, context_length: 131072}
"#;
const FILES: [&str; 3] = ["gateway.lock", "gateway.pid", "gateway_state.json"];
const STATE: [&str; 4] = [
    "gateway_state",
    "exit_reason",
    "restart_requested",
    "desired_state",
];
const NOTES: [&str; 2] = [".gateway-planned-stop.json", ".gateway-takeover.json"];

/// The cases of one part, each with the answer of Hermes.
pub fn cases(part: &str, answers: &str) -> Vec<(Value, Value)> {
    let mut cases: Value = serde_json::from_str(include_str!("hermes/cases.json")).unwrap();
    let cases: Vec<Value> = serde_json::from_value(cases[part].take()).unwrap();
    let answers: Vec<Value> = serde_json::from_str::<Vec<Value>>(answers)
        .unwrap()
        .into_iter()
        .map(super::brand_oracle::apply_json)
        .collect();
    let names = |list: &[Value]| -> Vec<_> { list.iter().map(|one| one["name"].clone()).collect() };
    assert_eq!(names(&cases), names(&answers));
    cases.into_iter().zip(answers).collect()
}

/// Does all cases with this step, and compares what happened with Hermes.
async fn compare(step: &str) {
    let cases = cases("gateways", include_str!("hermes/gateways.json"));
    let runs = cases.iter().filter(|(case, _)| {
        // Hermes gave its answers outside of a container. Inside of one, it leaves the home as it is.
        let has = |name: &&str| case.get(name).is_some();
        let has_own_rule = ["env", "dotenv", "managed", "home_link"].iter().any(has);
        if has(&"home_mode") && !has_own_rule && is_container() {
            return false;
        }
        let steps = case["do"].as_array().unwrap();
        // Root can write to each home.
        if steps.iter().any(|step| step["chmod"] == "500") && rustix::process::getuid().is_root() {
            return false;
        }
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
        assert_eq!(run(case).await, *expected);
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
pub struct Case<'a> {
    facts: &'a Value,
    pub home: PathBuf,
    /// The path that the gateways get. It can be a link to the home.
    shown: PathBuf,
}

impl<'a> Case<'a> {
    pub fn prepare(case: &'a Value, folder: &Path) -> Self {
        let home = folder.join("home");
        let home = case
            .get("profile")
            .map(as_str)
            .into_iter()
            .fold(home, |home, profile| {
                if profile.is_empty() {
                    home
                } else {
                    home.join(profile)
                }
            });
        std::fs::create_dir_all(&home).unwrap();
        if let Some(state) = case.get("service") {
            install_service(folder, &home, as_str(state));
        }
        let text = case.get("config").map_or(CONFIG, as_str);
        write_settings(&home.join("config.yaml"), text, &case["config_is"]);
        if let Some(mode) = case.get("state_mode") {
            std::fs::write(home.join("gateway_state.json"), "{}").unwrap();
            set_mode(&home.join("gateway_state.json"), mode);
        }
        if let Some(text) = case.get("dotenv") {
            write_settings(&home.join(".env"), as_str(text), &case["dotenv_is"]);
        }
        for (name, text) in case["files"].as_object().into_iter().flatten() {
            let path = home.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            let folder = format!("{}/", home.display());
            std::fs::write(path, as_str(text).replace("HOME/", &folder)).unwrap();
        }
        for name in case["read_only"].as_array().into_iter().flatten() {
            set_mode(&home.join(as_str(name)), &json!("555"));
        }
        if case.get("log_is_a_file").is_some() {
            std::fs::write(home.join("logs"), "").unwrap();
        }
        if case.get("managed").is_some() {
            std::fs::write(home.join(".managed"), "").unwrap();
        }
        set_mode(&home, case.get("home_mode").unwrap_or(&json!("700")));
        #[cfg(target_os = "linux")]
        if case.get("group_acl").is_some() {
            set_group_acl(&home);
        }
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

    pub fn command(&self, options: Option<&Value>, env: Option<&Value>) -> Command {
        let umask = self.facts.get("umask").map_or("022", as_str);
        let mut command =
            command_with_umask(&self.shown, umask, self.facts.get("profile").is_none());
        let options = options.and_then(Value::as_array);
        command.args(options.into_iter().flatten().map(as_str));
        // Only the cases of the log and of the plugins compare stderr.
        if self.facts.get("replies").is_none() && self.facts.get("quiet") != Some(&json!(false)) {
            command.arg("--quiet");
        }
        if self.facts.get("service").is_some() {
            let folder = self.home.parent().unwrap();
            command.env("XDG_CONFIG_HOME", folder.join("config"));
            let path = format!("{}:/usr/bin:/bin", folder.join("bin").display());
            command.env("PATH", path);
        }
        let env = [self.facts.get("env"), env].into_iter().flatten();
        let folder = format!("{}/", self.home.display());
        command.envs(env.flat_map(|env| {
            let variables = env.as_object().unwrap().iter();
            variables.map(|(name, value)| (name, as_str(value).replace("HOME/", &folder)))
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
                "USR1" => Signal::USR1,
                other => panic!("unknown signal: {other}"),
            });
            // Wait for the restart to be acknowledged before sending another signal.
            // An idle gateway can go straight to stopped without publishing draining.
            if name == "USR1" {
                soon(async {
                    while gateway.state()["restart_requested"] != true {
                        tokio::time::sleep(A_MOMENT).await;
                    }
                })
                .await;
            } else {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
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
        } else if let Some(question) = step.get("ask") {
            // No model answers, so ferrmes tries it again.
            let mut client = gateway.connect().await;
            let chat = client.new_chat().await;
            let question = json!({"session_id": chat, "input_id": "a", "text": question});
            client.call("prompt.submit", question).await;
            turns(gateway, &json!(1)).await;
        } else if let Some(name) = step.get("pipe") {
            let path = self.home.join(as_str(name));
            std::fs::remove_file(&path).unwrap();
            make_a_pipe(&path);
        } else if let Some(name) = step.get("folder") {
            // Nobody can put a file in its place.
            let path = self.home.join(as_str(name));
            std::fs::remove_file(&path).unwrap();
            std::fs::create_dir(&path).unwrap();
        } else if let Some(wanted) = step.get("desired_state") {
            let mut state = gateway.state();
            state["desired_state"] = wanted.clone();
            let path = self.home.join("gateway_state.json");
            std::fs::write(path, state.to_string()).unwrap();
        } else if step.get("interrupt").is_some() {
            let mut client = gateway.connect().await;
            let chat = client.new_chat().await;
            let now = client.resume(&chat).await;
            let turn = &now["execution_generation"];
            let request = json!({"session_id": chat, "execution_generation": turn});
            client.call("session.interrupt", request).await;
        } else if step.get("looks").is_some() {
            // Hermes needs its time for this.
            soon(async {
                while gateway.state()["gateway_state"] != "draining" {
                    tokio::time::sleep(A_MOMENT).await;
                }
            })
            .await;
            let (state, identity) = (gateway.state(), gateway.identity().await);
            let mut found: Map<String, Value> = STATE
                .map(|name| (name.to_owned(), state[name].clone()))
                .into_iter()
                .collect();
            let says = json!([identity["state"], identity["drain_reason"]]);
            found.insert("says".to_owned(), says);
            return Some(found.into());
        } else if let Some(env) = step.get("on_a_terminal") {
            let mut second = self.command(None, Some(env));
            if env.get("TERM").is_none() {
                second.env("TERM", "xterm");
            }
            let output = output_on_a_terminal(second).await;
            let output = output.replace(&gateway.process.id().to_string(), "PID");
            return Some(json!({"output": output}));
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
        second.wait_for_the_start().await;
        second.send_signal(Signal::INT);
        let exit_code = second.wait().await.code();
        let first_runs = first.process.try_wait().unwrap().is_none();
        json!({"exit_code": exit_code, "first_runs": first_runs})
    }

    /// The second gateway takes the place of the first one, and the next steps are for it.
    async fn replace(&self, mut second: Command, gateway: &mut Gateway) -> Value {
        let second = second.spawn().unwrap();
        let mut first = std::mem::replace(&mut gateway.process, second);
        let end = end_of(&mut first).await;
        // As in Python, the end by a signal is a negative number.
        let exit_code = end.code().or_else(|| end.signal().map(|signal| -signal));
        gateway.wait_for_the_start().await;
        json!({"first_exit_code": exit_code})
    }

    async fn decline(&self, second: Command, gateway: &Gateway) -> Value {
        let (exit_code, output) = output_of(second).await;
        let output = output
            .replace(self.shown.to_str().unwrap(), "HOME")
            .replace(self.home.to_str().unwrap(), "HOME")
            .replace(&gateway.process.id().to_string(), "PID");
        json!({"exit_code": exit_code, "output": output})
    }
}

/// Runs a program whose stdout is a terminal.
async fn output_on_a_terminal(mut command: Command) -> String {
    use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};
    let ours = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).unwrap();
    grantpt(&ours).unwrap();
    unlockpt(&ours).unwrap();
    let path = ptsname(&ours, Vec::new()).unwrap().into_string().unwrap();
    let theirs = std::fs::File::options().write(true).open(path).unwrap();
    let mut process = command.stdout(theirs).spawn().unwrap();
    // It has the other side too.
    drop(command);
    end_of(&mut process).await;
    let mut output = [0; 10_000];
    let length = rustix::io::read(&ours, &mut output).unwrap();
    let output = str::from_utf8(&output[..length]).unwrap();
    output.replace("\r\n", "\n")
}

/// Makes a service of systemd for a home, and a `systemctl` that says how it is.
fn install_service(folder: &Path, home: &Path, state: &str) {
    let real = home.canonicalize().unwrap();
    let digest = Sha256::digest(real.to_str().unwrap());
    let name = base16ct::lower::encode_string(&digest[..4]);
    let units = folder.join("config/systemd/user");
    std::fs::create_dir_all(&units).unwrap();
    std::fs::write(units.join(format!("hermes-gateway-{name}.service")), "").unwrap();
    let systemctl = folder.join("bin/systemctl");
    std::fs::create_dir(folder.join("bin")).unwrap();
    std::fs::write(&systemctl, format!("#!/bin/sh\necho {state}\n")).unwrap();
    set_mode(&systemctl, &json!("755"));
}

fn write_settings(path: &Path, text: &str, kind: &Value) {
    if kind == "a folder" {
        return std::fs::create_dir(path).unwrap();
    }
    let end: &[u8] = if kind == "not UTF-8" {
        b"# \xe9\n"
    } else {
        b""
    };
    std::fs::write(path, [text.as_bytes(), end].concat()).unwrap();
    if kind == "closed" {
        set_mode(path, &json!("0"));
    }
}

/// Asks one question with each kind of settings.
#[tokio::test]
async fn a_mistake_in_the_settings_is_treated_as_in_hermes() {
    let cases = cases("settings", include_str!("hermes/settings.json"));
    let compared = cases
        .iter()
        // Root can read each file.
        .filter(|(case, _)| {
            let is_closed = case["config_is"] == "closed" || case["dotenv_is"] == "closed";
            !(is_closed && rustix::process::getuid().is_root())
        })
        .map(async |(case, expected)| {
            assert_eq!(ask_with_settings(case).await, *expected);
        });
    join_all(compared).await;
}

async fn ask_with_settings(case: &Value) -> Value {
    let model = Model::start([Reply::Text(&["Four."])]).await;
    let with_address = |text: &Value| -> Value {
        let address = model.base_url();
        as_str(text)
            .replace("http://127.0.0.1:PORT/v1", address)
            .into()
    };
    let mut case = case.clone();
    case["config"] = with_address(&case["config"]);
    let folder = tempfile::tempdir().unwrap();
    let prepared = Case::prepare(&case, folder.path());
    let process = prepared
        .command(Some(&json!(["--idle-exit"])), None)
        .spawn();
    let mut gateway = Gateway::of(folder, prepared.home.clone(), process.unwrap());
    let mut answer = json!({"name": case["name"]});
    if !gateway.opens_its_socket().await {
        answer["exit_code"] = gateway.wait().await.code().into();
        return answer;
    }
    gateway.wait_for_the_start().await;
    if let Some(text) = case.get("later") {
        std::fs::write(prepared.home.join("config.yaml"), as_str(text)).unwrap();
    }
    let mut client = gateway.connect().await;
    let request = json!({"request_id": "1", "source": "cli", "cwd": "/"});
    let mut made = client.call("session.create", request).await;
    if !made["error"].is_null() {
        answer["refused"] = made["error"].take();
        return answer;
    }
    let chat = made["result"]["session_id"].take();
    let receipt = client.ask(as_str(&chat), "Hello?").await;
    answer["outcome"] = receipt["outcome"].clone();
    answer["requests"] = model.requests().len().into();
    answer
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
    gateway.wait_for_the_start().await;
    let modes: Map<String, Value> = [".", FILES[0], FILES[1], FILES[2]]
        .into_iter()
        .map(|name| (name.to_owned(), case.mode(name).into()))
        .collect();
    let mut steps = Vec::new();
    for step in case.facts["do"].as_array().unwrap() {
        steps.extend(case.step(step, &mut gateway).await);
    }
    let exit_code = gateway.wait().await.code();
    let path = case.home.join("gateway_state.json");
    let state = path.is_file().then(|| gateway.state());
    let left = FILES.into_iter().chain(NOTES);
    let left: Vec<_> = left.filter(|name| case.home.join(name).exists()).collect();
    // The test can remove only a home that it can write to.
    set_mode(&case.home, &json!("700"));
    json!({
        "name": case.facts["name"],
        "modes": modes,
        "steps": steps,
        "exit_code": exit_code,
        "state": STATE.map(|name| (name, state.as_ref().map(|state| &state[name]))).into_iter().collect::<HashMap<_, _>>(),
        "state_mode": case.mode("gateway_state.json"),
        "left": left,
    })
}

pub fn as_str(value: &Value) -> &str {
    value.as_str().unwrap()
}

/// Who reads or writes it waits, as with a disk that does not answer.
fn make_a_pipe(path: &Path) {
    let mut command = Command::new("mkfifo");
    let made = command.args(["-m", "600"]).arg(path).status().unwrap();
    assert!(made.success());
}

/// Gives each new file in the folder rights for the group, whatever the umask is.
#[cfg(target_os = "linux")]
fn set_group_acl(folder: &Path) {
    let mut acl = 2_u32.to_le_bytes().to_vec();
    for (tag, permissions) in [(1_u16, 7_u16), (4, 5), (32, 0)] {
        acl.extend(tag.to_le_bytes());
        acl.extend(permissions.to_le_bytes());
        acl.extend(u32::MAX.to_le_bytes());
    }
    let flags = rustix::fs::XattrFlags::empty();
    rustix::fs::setxattr(folder, "system.posix_acl_default", &acl, flags).unwrap();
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

/// The first gateway of the user: it holds the lock, leaves a record and answers questions. It is this test, or a
/// process that another gateway can end.
struct First {
    locks: PathBuf,
    /// The lock, if this test holds it.
    lock: Option<std::fs::File>,
    pid: u32,
    process: Option<(std::process::Child, u32)>,
}

impl First {
    fn new(case: &Value, folder: &Path) -> Self {
        let (home, locks) = (folder.join("home"), folder.join("locks"));
        // Without a name in the record, a second gateway looks in its own home.
        let has_name = case["record"] != "no home";
        let first_home = if has_name {
            home.join("profiles/ops")
        } else {
            home.clone()
        };
        std::fs::create_dir_all(&first_home).unwrap();
        std::fs::create_dir(&locks).unwrap();
        set_mode(&locks, &json!("700"));
        let lock = std::fs::File::create(locks.join("host-gateway.lock")).unwrap();
        lock.lock().unwrap();
        let mut first = Self {
            locks,
            lock: None,
            pid: std::process::id(),
            process: None,
        };
        if let Some(command) = case.get("process") {
            let mut shell = Command::new("/bin/sh");
            shell.args(["-c", as_str(command)]);
            let mut process = shell.stdin(lock).stdout(Stdio::piped()).spawn().unwrap();
            let mut child = String::new();
            let mut stdout = std::io::BufReader::new(process.stdout.take().unwrap());
            stdout.read_line(&mut child).unwrap();
            first.pid = process.id();
            first.process = Some((process, child.trim().parse().unwrap()));
        } else {
            first.lock = Some(lock);
        }
        let pid = first.pid;
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
        let fields = stat.rsplit_once(')').unwrap().1;
        let start_time: u64 = fields.split_whitespace().nth(19).unwrap().parse().unwrap();
        if let Some(of_home) = case.get("process_file") {
            let of_home = as_str(of_home).replace("HOME", home.to_str().unwrap());
            let record = json!({
                "pid": pid, "kind": "hermes-gateway", "argv": ["hermes", "gateway", "run"],
                "start_time": start_time, "hermes_home": of_home,
            });
            std::fs::write(home.join("gateway.pid"), record.to_string()).unwrap();
        }
        let mut record =
            json!({"role": "gateway", "pid": pid, "startTime": start_time, "protocolVersion": 1});
        if has_name {
            record["home"] = first_home.to_str().into();
        }
        if case["record"] != "nothing" {
            std::fs::write(first.locks.join("host-gateway.json"), record.to_string()).unwrap();
        }
        let mut path = first_home.join("gateway.sock");
        if let Some(text) = case["pointer"].as_str() {
            path = folder.join("short.sock");
            let pointer = first_home.join("gateway.sock.path");
            if text == "pipe" {
                make_a_pipe(&pointer);
            } else {
                std::fs::write(pointer, text.replace("PATH", path.to_str().unwrap())).unwrap();
            }
        }
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        set_mode(&path, &json!("600"));
        let says = case["says"]
            .to_string()
            .replace("HOME", home.to_str().unwrap());
        let says: Value = serde_json::from_str(&says).unwrap();
        // It has two seconds for an answer, also while the test does something else.
        std::thread::spawn(move || {
            for client in listener.incoming() {
                let mut client = std::io::BufReader::new(client.unwrap());
                let mut line = String::new();
                client.read_line(&mut line).unwrap();
                let request: Value = serde_json::from_str(&line).unwrap();
                let mut result = says[as_str(&request["verb"])].clone();
                if request["verb"] == "identify" && result.is_object() && result["pid"].is_null() {
                    result["pid"] = pid.into();
                }
                let answer = json!({"ok": result.is_object(), "protocol": 1, "result": result});
                // A client on a very busy computer can be gone.
                writeln!(client.get_mut(), "{answer}").ok();
            }
        });
        first
    }

    /// Which of its processes still run.
    fn runs(&self) -> Option<Value> {
        let (process, child) = self.process.as_ref()?;
        let runs = |pid: u32| {
            let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
            !(stat.is_empty() || stat.contains(") Z"))
        };
        Some(json!([runs(process.id()), runs(*child)]))
    }
}

impl Drop for First {
    fn drop(&mut self) {
        if let Some((process, child)) = &mut self.process {
            let child = rustix::process::Pid::from_raw((*child).try_into().unwrap()).unwrap();
            // Another gateway can have ended them.
            rustix::process::kill_process(child, Signal::KILL).ok();
            process.kill().ok();
            process.wait().unwrap();
        }
    }
}

/// Starts a gateway beside a first one, and stops it if it stays.
async fn start_beside_a_first(case: &Value) -> Value {
    let folder = tempfile::tempdir().unwrap();
    let first = First::new(case, folder.path());
    let prepared = Case::prepare(case, folder.path());
    let mut command = prepared.command(case.get("options"), None);
    command
        .env("HERMES_GATEWAY_LOCK_DIR", &first.locks)
        .stdout(Stdio::piped());
    let mut second = Gateway::of(folder, prepared.home.clone(), command.spawn().unwrap());
    if case.get("signal").is_some() {
        let log = prepared.home.join("logs/agent.log");
        soon(async {
            while !std::fs::read_to_string(&log)
                .is_ok_and(|log| log.contains("Replacing existing gateway"))
            {
                tokio::time::sleep(A_MOMENT).await;
            }
        })
        .await;
        second.send_signal(Signal::INT);
    }
    let stays = second.opens_its_socket().await;
    let first_runs = first.runs();
    if stays {
        second.send_signal(Signal::INT);
    }
    let exit_code = second.wait().await.code();
    let mut output = String::new();
    let mut stdout = second.process.stdout.take().unwrap();
    stdout.read_to_string(&mut output).unwrap();
    let output = output.replace(&first.pid.to_string(), "FIRST");
    let mut found = json!({
        "name": case["name"],
        "stays": stays,
        "exit_code": exit_code,
        "output": (!stays).then_some(output),
    });
    if let Some(runs) = first_runs {
        found["first_runs"] = runs;
    }
    if !stays && prepared.home.join("gateway_state.json").exists() {
        let state = second.state();
        found["state"] = STATE
            .map(|name| (name, state[name].clone()))
            .into_iter()
            .collect();
    }
    found
}

/// Stops gateways while a turn runs. The times are those of `stops.json`.
///
/// On a busy computer, the end of a process takes a second or more, and so does the work of a turn after the model
/// answers. Neither says how long the gateway waits. So the limits are for the time in the log of the gateway,
/// without that work. A fault in the rest makes each case slow, but a busy computer does not, so the fastest case judges
/// the rest.
#[tokio::test]
async fn a_stop_treats_a_running_turn_as_in_hermes() {
    let cases = cases("stops", include_str!("hermes/stops.json"));
    let compared = cases.iter().map(async |(case, expected)| {
        let mut expected = expected.clone();
        let seconds = expected["seconds"].take().as_f64().unwrap();
        let (mut found, rest) = stop_during_a_turn(case).await;
        let took = found["seconds"].take().as_f64().unwrap();
        // Hermes needs up to two seconds more to stop a turn.
        let good = seconds - 2.5..seconds + 1.0;
        assert!(good.contains(&took), "{took} s, not {seconds}: {expected}");
        assert_eq!(found, expected);
        rest
    });
    let rests = join_all(compared).await;
    let fastest = rests.into_iter().min().unwrap();
    assert!(
        fastest < Duration::from_secs(1),
        "{fastest:?} beside the stop"
    );
}

/// The seconds in the log of the gateway from the signal until it waited for no turn any more. The lines after it come
/// later on a busy disk, because `state.db` closes first.
fn seconds_in_the_log(home: &Path) -> f64 {
    let log = std::fs::read_to_string(home.join("logs/gateway.log")).unwrap();
    let time_of = |words: &str| {
        let line = log.lines().find(|line| line.contains(words)).unwrap();
        NaiveDateTime::parse_from_str(&line[..23], "%F %T,%3f").unwrap()
    };
    (time_of("Shutdown phase: all adapters disconnected") - time_of("SIG")).as_seconds_f64()
}

/// What a gateway does for other clients while it waits for a turn.
async fn what_it_still_does(
    gateway: &Gateway,
    other: &mut Client,
    chat: &str,
) -> Map<String, Value> {
    let (mut state, identity) = (gateway.state(), gateway.identity().await);
    let mut work = state["active_work"].take();
    for unit in work.as_array_mut().unwrap() {
        unit["session"] = as_str(&unit["session"]).replace(chat, "CHAT").into();
        unit["pid"] = (unit["pid"] == gateway.process.id()).into();
        for name in ["elapsed_s", "idle_s"] {
            unit[name] = unit[name].is_f64().into();
        }
    }
    let state = STATE.map(|name| (name, state[name].clone()));
    let says = ["state", "drain_reason"].map(|name| (name, identity[name].clone()));
    let has_capabilities = !identity["capabilities"].as_array().unwrap().is_empty();
    let ticket = gateway.control(&gateway.ticket_request().await).await;
    let mut found: Map<String, Value> = [
        ("state", state.into_iter().collect()),
        ("work", work),
        ("says", says.into_iter().collect()),
        ("capabilities", has_capabilities.into()),
        ("ticket", ticket["ok"].clone()),
    ]
    .map(|(name, value)| (name.to_owned(), value))
    .into_iter()
    .collect();
    let message = |id: &str, text: &str| json!({"session_id": chat, "input_id": id, "text": text});
    let new_chat = json!({"request_id": "2", "source": "cli", "cwd": "/"});
    for (name, method, params) in [
        ("describe", "runtime.describe", json!({})),
        ("resume", "session.resume", json!({"session_id": chat})),
        ("new_chat", "session.create", new_chat),
        ("same_message", "prompt.submit", message("a", "Hello?")),
        ("message", "prompt.submit", message("b", "And now?")),
    ] {
        let request = json!({"method": method, "params": params}).to_string();
        let answer = if other.close_code.is_none() {
            other.try_call(&request).await
        } else {
            None
        };
        let answer = match answer {
            None => format!("closed with {}", other.close_code.unwrap()).into(),
            Some(answer) if answer["error"].is_null() => "good".into(),
            Some(mut answer) => answer["error"].take(),
        };
        found.insert(name.to_owned(), answer);
    }
    found
}

/// Returns what happened, and the time from the signal to the end of the process that is not in its `seconds`.
async fn stop_during_a_turn(case: &Value) -> (Value, Duration) {
    let parts = ["bhgce", "efhaa"].map(ToOwned::to_owned).to_vec();
    let model = Model::start([Reply::Held(parts), Reply::Text(&["bhgceefhaa"])]).await;
    let mut facts = case.clone();
    let more = case.get("config").map_or("", as_str);
    facts["config"] = (CONFIG.replace("http://127.0.0.1:9/v1", model.base_url()) + more).into();
    let folder = tempfile::tempdir().unwrap();
    let prepared = Case::prepare(&facts, folder.path());
    let process = prepared
        .command(Some(&json!(["--sessions-only"])), None)
        .spawn();
    let mut gateway = Gateway::of(folder, prepared.home.clone(), process.unwrap());
    gateway.wait_for_the_start().await;
    let (mut client, mut other) = (gateway.connect().await, gateway.connect().await);
    let chat = client.new_chat().await;
    let message = |id: &str, text: &str| json!({"session_id": chat, "input_id": id, "text": text});
    client.call("prompt.submit", message("a", "Hello?")).await;
    if case.get("has_a_waiting_message").is_some() {
        client.call("prompt.submit", message("b", "And now?")).await;
    }
    while client.event_of_type("message.delta").await["text"] != "efhaa" {}

    let began = std::time::Instant::now();
    gateway.send_signal(match as_str(&case["signal"]) {
        "TERM" => Signal::TERM,
        "INT" => Signal::INT,
        _ => Signal::USR1,
    });
    let mut found = json!({"name": case["name"]});
    let look = async {
        if case.get("looks").is_none() {
            return Map::new();
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
        what_it_still_does(&gateway, &mut other, &chat).await
    };
    let answer = async {
        let seconds = case.get("answers_after")?.as_u64().unwrap();
        tokio::time::sleep(Duration::from_secs(seconds)).await;
        model.go_on();
        Some(began.elapsed())
    };
    let watch = async {
        let (mut ends, mut last_end) = (Vec::new(), Duration::ZERO);
        loop {
            let event = client.event().await;
            if event.is_null() {
                return (ends, last_end);
            }
            if event["type"] == "message.complete" {
                last_end = began.elapsed();
                let end = &event["payload"];
                ends.push(json!({"status": end["status"], "text": end["text"]}));
            }
        }
    };
    let (looked, answered, (ends, last_end)) = tokio::join!(look, answer, watch);
    found.as_object_mut().unwrap().extend(looked);
    found["ends"] = ends.into();
    found["close"] = json!([client.close_code, ""]);
    found["exit_code"] = gateway.wait().await.code().into();
    let took = began.elapsed();
    let work = answered.map_or(Duration::ZERO, |answered| last_end.saturating_sub(answered));
    let seconds = seconds_in_the_log(&prepared.home) - work.as_secs_f64();
    found["seconds"] = seconds.into();
    let state = gateway.state();
    found["last_state"] = STATE
        .map(|name| (name, state[name].clone()))
        .into_iter()
        .collect();
    (found, took.saturating_sub(Duration::from_secs_f64(seconds)))
}

#[tokio::test]
#[cfg(target_os = "linux")]
async fn a_gateway_looks_at_the_first_one_of_the_user_as_in_hermes() {
    let cases = cases("firsts", include_str!("hermes/firsts.json"));
    let compared = cases.iter().map(async |(case, expected)| {
        assert_eq!(start_beside_a_first(case).await, *expected);
    });
    join_all(compared).await;
}

/// Asks questions for `hermes -z` with clients that do not read, and compares with Hermes.
#[tokio::test]
async fn a_client_that_does_not_read_is_treated_as_in_hermes() {
    let cases = cases("readers", include_str!("hermes/readers.json"));
    let compared = cases.iter().map(async |(case, expected)| {
        assert_eq!(ask_and_do_not_read(case, expected).await, *expected);
    });
    join_all(compared).await;
}

/// `test_overflowed_subscriber_is_detached_and_told_to_resume` in `tests/gateway/test_session_events_overflow.py` of
/// Hermes, with a real WebSocket.
#[tokio::test]
async fn an_overflowed_subscriber_is_detached_and_told_to_resume() {
    // The limit of the queue is 16,384 frames. The connection of the slow client takes some more.
    let parts: Vec<String> = (0..17_500).map(|number| format!("{number} ")).collect();
    let text = parts.concat();
    let answers = [&["Yes."], &["No."]].map(|text| Reply::Text(text));
    let model = Model::start([Reply::Held(parts)].into_iter().chain(answers)).await;
    model.go_on();
    let gateway = Gateway::start(&model).await;
    let mut slow = gateway.connect_with_small_buffers().await;
    let mut healthy = gateway.connect().await;
    let chat = slow.new_chat().await;
    healthy.resume(&chat).await;
    let question = json!({"session_id": chat, "input_id": "a", "text": "Hello?"});
    healthy.call("prompt.submit", question).await;
    let mut seen = String::new();
    while seen.len() < text.len() {
        seen += as_str(&healthy.event_of_type("message.delta").await["text"]);
    }
    assert!(seen == text, "a part is missing or has another place");
    // Its connection stays open, and the last event of the chat says that it lost some.
    assert!(slow.call("runtime.describe", json!({})).await["result"].is_object());
    let mut last = Value::Null;
    while last["type"] != "session.replay_gap" {
        last = slow.event().await;
    }
    healthy.event_of_type("message.complete").await;
    let now = healthy.resume(&chat).await;
    assert_eq!(last["session_id"], *chat);
    assert_eq!(last["payload"]["replay_epoch"], now["replay_epoch"]);
    assert!(last["payload"]["latest_seq"].as_u64() <= now["last_sequence"].as_u64());

    // It gets nothing more of the chat until it resumes.
    healthy.ask(&chat, "And now?").await;
    slow.call("runtime.describe", json!({})).await;
    assert_eq!(slow.waiting_events(), 0);
    slow.resume(&chat).await;
    healthy.ask(&chat, "Really?").await;
    assert_eq!(slow.event_of_type("message.delta").await["text"], "No.");
}

async fn ask_and_do_not_read(case: &Value, expected: &Value) -> Value {
    let number = |name: &str| usize::try_from(case[name].as_u64().unwrap()).unwrap();
    let count = number("parts");
    let parts = without_a_pattern(count, number("size"));
    let text = parts.concat();
    // No client gets the second answer, because its question comes too late.
    let model = Model::start([Reply::Held(parts), Reply::Text(&["Yes."])]).await;
    let gateway = Gateway::start(&model).await;
    let mut slow = gateway.connect_with_small_buffers().await;
    let mut other = gateway.connect().await;
    let chat = slow.new_chat_of("1", "oneshot").await;
    let question = json!({"session_id": chat, "input_id": "a", "text": "Hello?", "finite": true});
    let mut accepted = slow.call("prompt.submit", question).await;
    let admission = accepted["result"]["admission_id"].take();
    // Three events come before the parts of the answer. Each part is one event.
    soon(async {
        while other.last_sequence(&chat).await < count + 3 {
            tokio::time::sleep(A_MOMENT).await;
        }
    })
    .await;

    let mut found =
        json!({"name": case["name"], "turns": [turns(&gateway, &expected["turns"][0]).await]});
    found["status_after_the_parts"] = other.receipt(&chat, &admission).await["status"].take();
    let has = |name: &str| case.get(name).is_some();
    let mut slow = Some(slow);
    let acts = ["reads_before_the_end", "goes_away", "sends"]
        .into_iter()
        .any(has);
    if has("reads_before_the_end")
        && let Some(slow) = &mut slow
    {
        read_late(slow, &chat, &text, &mut found).await;
    }
    if has("goes_away") {
        slow = None;
    }
    if has("sends")
        && let Some(slow) = &mut slow
    {
        // Some more frames find room in the network, one after the other, before the connection is full.
        tokio::time::sleep(Duration::from_secs(4)).await;
        let message =
            json!({"session_id": chat, "input_id": "b", "text": "And now?", "finite": true});
        let stop = |turn| json!({"session_id": chat, "execution_generation": turn});
        for sent in case["sends"].as_array().unwrap() {
            let request = match as_str(&sent["name"]) {
                "message" => json!({"method": "prompt.submit", "params": message}).to_string(),
                "stop" => json!({"method": "session.interrupt", "params": stop(1)}).to_string(),
                "wrong stop" => {
                    json!({"method": "session.interrupt", "params": stop(7)}).to_string()
                }
                _ => json!({"method": "runtime.describe"}).to_string(),
            };
            for _ in 0..sent["times"].as_u64().unwrap_or(1) {
                slow.send(&request).await;
            }
        }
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
    found["has_whole_answer"] = (end["result"]["final_response"] == text).into();
    let turns = turns(&gateway, &expected["turns"][1]).await;
    found["turns"].as_array_mut().unwrap().push(turns);
    if !acts && let Some(slow) = &mut slow {
        read_late(slow, &chat, &text, &mut found).await;
    }
    if has("sends") {
        let now = other.resume(&chat).await;
        let messages = now["messages"].as_array().unwrap().iter();
        let questions = messages.filter(|message| message["role"] == "user");
        found["questions"] = questions
            .map(|question| question["content"].clone())
            .collect();
    }
    found
}

/// The level, the name and the first words of each line, without the names and numbers of this run.
fn events_of(text: &str) -> BTreeSet<String> {
    // Warnings emitted on stderr before the log is open have no timestamp and no logger name.
    const BARE: &[&str] = &[
        "python-dotenv could not parse statement starting at line",
        "Config ref '${env:",
        "Config ref '${vault:",
        "config.yaml: unsupported model.",
    ];
    let event = |line: &str| {
        if let Some(&prefix) = BARE.iter().find(|&&prefix| line.starts_with(prefix)) {
            return Some(prefix.to_owned());
        }
        let (time, rest) = line.split_at_checked(24)?;
        NaiveDateTime::parse_from_str(time, "%Y-%m-%d %H:%M:%S,%3f ").ok()?;
        let (event, words) = rest.split_once(": ")?;
        let mut parts: Vec<_> = event.split(' ').collect();
        if parts.len() == 3 {
            assert!(parts[1].starts_with("[local-") && parts[1].ends_with(']'));
            parts[1] = "[chat]";
        }
        let is_id =
            |word: &&str| word.len() == 32 && word.bytes().all(|sign| sign.is_ascii_hexdigit());
        let id = words.split([' ', ':']).find(is_id);
        let words = id.map_or(words, |id| words.split(id).next().unwrap());
        let end = |sign: char| "=:#(/~".contains(sign) || sign.is_ascii_digit();
        let words = words.split(end).next()?.trim();
        Some(format!("{}: {words}", parts.join(" ")))
    };
    text.lines()
        .map(|line| event(line).unwrap_or_else(|| panic!("a line has another form: {line}")))
        .collect()
}

/// Hermes gives this warning when the last state is not in its file after two seconds.
const LATE: &str = "WARNING gateway.run: Timed out flushing terminal gateway runtime status";

/// Whether the log shows that the gateway waited two seconds before it gave the warning. The time begins with the last
/// line before the wait. A log that has only warnings does not have that line, so there it begins with the signal.
fn waited_for_the_last_state(log: &str) -> bool {
    let time_of = |words: &str| {
        let line = log.lines().find(|line| line.contains(words))?;
        NaiveDateTime::parse_from_str(&line[..23], "%F %T,%3f").ok()
    };
    let begin =
        time_of("Gateway stopped by an unexpected signal").or_else(|| time_of("Shutdown context"));
    begin
        .zip(time_of("Timed out flushing"))
        .is_some_and(|(begin, end)| end - begin >= TimeDelta::seconds(2))
}

#[test]
fn a_warning_about_the_last_state_counts_as_late_only_after_two_seconds() {
    let context = "2026-12-27 10:00:00,000 WARNING gateway.run: Shutdown context: signal=SIGTERM\n";
    let begin =
        "2026-12-27 10:00:05,000 INFO gateway.run: Gateway stopped by an unexpected signal\n";
    let warning = |time: &str| format!("2026-12-27 10:00:{time} {LATE}\n");
    for (log, is_late) in [
        ([context, begin, &warning("07,000")].concat(), true),
        ([context, begin, &warning("06,999")].concat(), false),
        ([context, &warning("02,000")].concat(), true),
        ([context, &warning("01,999")].concat(), false),
        ([context, begin].concat(), false),
        (warning("07,000"), false),
    ] {
        assert_eq!(waited_for_the_last_state(&log), is_late, "{log}");
    }
}

/// Asks a question and stops the gateway, and compares the files of the log and stderr with those of Hermes. The
/// answers of Hermes have only the lines about the parts that ferrmes has too.
///
/// On a very busy computer the last write can really take two seconds, and then Hermes gives the warning [`LATE`] too.
/// So this one line does not count when the times in the log show the two seconds.
#[tokio::test]
async fn the_log_has_the_lines_of_hermes() {
    let cases = cases("logs", include_str!("hermes/logs.json"));
    let compared = cases.iter().map(async |(case, expected)| {
        let (mut found, was_late) = write_a_log(case, expected).await;
        for (name, events) in expected["events"].as_object().into_iter().flatten() {
            if was_late && !events.as_array().unwrap().contains(&LATE.into()) {
                let found = found["events"][name].as_array_mut().unwrap();
                found.retain(|event| event != LATE);
            }
            assert_eq!(found["events"][name], *events, "{}: {name}", case["name"]);
        }
        let mut expected = expected.clone();
        if let Some(lines) = expected.get_mut("stop") {
            let lines = lines.as_array_mut().unwrap();
            lines.retain(|line| {
                !ONLY_IN_HERMES
                    .iter()
                    .any(|part| as_str(line).contains(part))
            });
        }
        assert_eq!(found, expected);
    });
    join_all(compared).await;
}

/// The lines of a stop for the parts that ferrmes does not have: the notices to the chats and the limit for turns that
/// must end (ferrmes-aqr.16), timed jobs, the marker of a good end (ferrmes-aqr.17), and the threads and clients of
/// Python.
const ONLY_IN_HERMES: [&str; 9] = [
    "Sent shutdown notification to active chat",
    "Shutdown phase: notify_active_sessions done",
    "Shutdown phase: allowing",
    "Shutdown phase: cron interrupt notices done",
    "Shutdown phase: final-cleanup tool kill done",
    "Shutdown phase: executor quiesced",
    "Skipping .clean_shutdown marker",
    "OpenAI client closed",
    "Gateway housekeeping stopped",
];

/// What the gateway and its turns write from the begin of the stop on, in this order and without the times and names of
/// this run.
fn lines_of_the_stop(log: &str) -> Vec<String> {
    let time = Regex::new(r"\d+\.\d+s").unwrap();
    // The answer of a stopped turn says how long it waited, so its length is a time too.
    let length = Regex::new(r" response=\d+").unwrap();
    let chat = Regex::new("local-[0-9a-f]+").unwrap();
    let lines = log.lines().map(|line| &line[24..]);
    let lines = lines.skip_while(|line| !line.contains(": Stopping gateway"));
    let is_of_the_stop = |line: &&str| {
        let (_, rest) = line.split_once(' ').unwrap();
        rest.starts_with("gateway.run: ") || rest.starts_with("run_agent: ")
    };
    let lines = lines.filter(is_of_the_stop);
    lines
        .map(|line| {
            let line = time.replace_all(line, "TIME");
            let line = length.replace(&line, " response=TIME");
            chat.replace_all(&line, "CHAT").into_owned()
        })
        .collect()
}

/// The model server of a case.
pub async fn model_of(case: &Value) -> Model {
    let status_of = |reply: &Value| {
        let status = u16::try_from(reply["status"].as_u64().unwrap_or(200)).unwrap();
        StatusCode::from_u16(status).unwrap()
    };
    let mut replies = Vec::new();
    for reply in case["replies"].as_array().unwrap() {
        let end = if reply["breaks"] == true {
            End::Reset
        } else if reply["holds"] == true {
            End::Stuck
        } else {
            End::Closed
        };
        let times = usize::try_from(reply["times"].as_u64().unwrap_or(1)).unwrap();
        replies.extend(vec![
            (
                status_of(reply),
                as_str(&reply["body"]).to_owned(),
                end
            );
            times
        ]);
    }
    // The server gives the last one again and again.
    let last = replies.last().unwrap().clone();
    let replies = replies.into_iter().chain(vec![last; 10]);
    let whole = case.get("whole").and_then(Value::as_array);
    let whole = whole.into_iter().flatten().map(|reply| {
        let body = as_str(&reply["body"]).to_owned();
        Reply::Raw(status_of(reply), body, End::Closed)
    });
    let replies = replies.map(|(status, body, end)| Reply::Raw(status, body, end));
    Model::start_for_streams(replies, whole).await
}

/// Returns what the log has, and whether the last write of the state took two seconds.
async fn write_a_log(case: &Value, expected: &Value) -> (Value, bool) {
    let model = model_of(case).await;
    let folder = tempfile::tempdir().unwrap();
    let address = model.base_url();
    let more = case["config"].as_str().unwrap_or_default();
    let mut settings = case.clone();
    let combined = if more.starts_with("model:") {
        more.to_owned()
    } else {
        format!("{CONFIG}{more}")
    };
    settings["config"] = combined
        .replace("http://127.0.0.1:9/v1", address)
        .replace("http://127.0.0.1:PORT/v1", address)
        .into();
    let prepared = Case::prepare(&settings, folder.path());
    let errors = folder.path().join("errors");
    let process = prepared
        .command(Some(case.get("options").unwrap_or(&json!([]))), None)
        .stderr(File::create(&errors).unwrap())
        .spawn();
    let mut gateway = Gateway::of(folder, prepared.home.clone(), process.unwrap());
    gateway.wait_for_the_start().await;
    let lines = expected["events"]["gateway.log"].as_array();
    if lines.is_some_and(|lines| lines.contains(&format!("INFO gateway.run: {LAST_LINE}").into())) {
        gateway.wait_for_the_log(LAST_LINE).await;
    }
    ask_for_the_log(case, &gateway, &model).await;
    if case.get("starts_a_second").is_some() {
        gateway.send_signal(Signal::STOP);
        output_of(prepared.command(None, None)).await;
        gateway.send_signal(Signal::CONT);
    }
    for step in case["do"].as_array().into_iter().flatten() {
        prepared.step(step, &mut gateway).await;
    }
    gateway.send_signal(Signal::TERM);
    gateway.wait().await;
    let logs = prepared.home.join("logs");
    let (mut files, mut events) = (json!({}), json!({}));
    for file in std::fs::read_dir(&logs).unwrap().map(Result::unwrap) {
        let name = file.file_name().into_string().unwrap();
        files[&name] = prepared.mode(&format!("logs/{name}")).into();
        events[&name] = json!(events_of(&std::fs::read_to_string(file.path()).unwrap()));
    }
    events["stderr"] = json!(events_of(&std::fs::read_to_string(errors).unwrap()));
    let mut found = json!({"name": case["name"], "files": files, "folder": prepared.mode("logs")});
    if case.get("only_files").is_none() {
        found["events"] = events;
    }
    if case.get("stop").is_some() {
        let log = std::fs::read_to_string(logs.join("agent.log")).unwrap();
        found["stop"] = json!(lines_of_the_stop(&log));
    }
    if case.get("sizes").is_some() {
        let log = std::fs::read_to_string(logs.join("agent.log")).unwrap();
        let is_about_a_size =
            Regex::new(r"^WARNING(?: \[[^]]+\])? agent\.(?:context_pin|model_metadata): ").unwrap();
        let lines = log.lines().filter_map(|line| line.get(24..));
        let lines = lines.filter(|line| is_about_a_size.is_match(line));
        let lines = lines.map(|line| line.replace(address, "http://127.0.0.1:PORT/v1"));
        found["sizes"] = lines.collect();
    }
    let log = std::fs::read_to_string(logs.join("gateway.log")).unwrap();
    (found, waited_for_the_last_state(&log))
}

async fn ask_for_the_log(case: &Value, gateway: &Gateway, model: &Model) {
    let mut client = gateway.connect().await;
    let source = case["source"].as_str().unwrap_or("cli");
    let request = json!({"request_id": "1", "source": source, "cwd": "/"});
    let made = client.call("session.create", request).await;
    if made["error"].is_null() {
        let chat = as_str(&made["result"]["session_id"]);
        if let Some(frame) = case.get("sends") {
            client.send_frame(as_str(frame)).await;
            assert_eq!(client.next().await["error"]["message"], "parse error");
        }
        if let Some(statements) = case.get("sql") {
            let file = Connection::open(gateway.home().join("state.db")).unwrap();
            file.busy_timeout(Duration::from_secs(20)).unwrap();
            file.execute_batch(as_str(statements)).unwrap();
        }
        let question = json!({"session_id": chat, "input_id": "a", "text": "Hello?"});
        let accepted = client.call("prompt.submit", question).await["result"].take();
        let is_asked = soon(async {
            while model.requests().is_empty() {
                tokio::time::sleep(A_MOMENT).await;
            }
        });
        if case.get("still_runs").is_some() {
            is_asked.await;
            // No other state comes before the stop.
            turns(gateway, &json!(1)).await;
            return client.close().await;
        }
        if case.get("goes_away").is_some() {
            is_asked.await;
            client.close().await;
            client = gateway.connect().await;
        }
        client
            .receipt_at_the_end(chat, &accepted["admission_id"])
            .await;
    }
    client.close().await;
}

/// Sends frames that are not all requests, and compares the answers with those of Hermes.
#[tokio::test]
async fn a_wrong_request_is_answered_as_in_hermes() {
    let cases = cases("frames", include_str!("hermes/frames.json"));
    // Three of the messages are good.
    let model = Model::start([const { Reply::Text(&["Yes."]) }; 3]).await;
    let gateway = Gateway::start(&model).await;
    let compared = cases.iter().map(async |(case, expected)| {
        let mut client = gateway.connect().await;
        let chat = if case.get("in_a_chat").is_some() {
            client.new_chat_of(as_str(&case["name"]), "cli").await
        } else {
            String::new()
        };
        for frame in case["sends"].as_array().unwrap() {
            if let Some(text) = frame.as_str() {
                client.send_frame(text.replace("CHAT", &chat)).await;
            } else {
                let bytes: Vec<u8> = serde_json::from_value(frame["bytes"].clone()).unwrap();
                client.send_frame(bytes).await;
            }
        }
        let last = json!({"id": "end", "method": "session.stats"});
        client.send_frame(last.to_string()).await;
        let mut found = json!({"name": case["name"], "answers": []});
        let (mut is_last, mut answers) = (false, Vec::new());
        // The answer to a stop can come after the last one.
        while !is_last || answers.len() < expected["answers"].as_array().unwrap().len() {
            let mut frame = client.next().await;
            if frame.is_null() {
                found["close"] = json!([client.close_code, ""]);
                break;
            }
            if frame["result"].to_string().len() > 50 {
                frame["result"] = "a long one".into();
            }
            if frame["id"] == "end" {
                is_last = true;
            } else if frame["method"] != "event" {
                answers.push(frame);
            }
        }
        found["answers"] = answers.into();
        assert_eq!(found, *expected);
    });
    join_all(compared).await;
}

/// Texts that are not the same, because Hermes stops an answer that repeats itself. The numbers are those of
/// Knuth's MMIX.
fn without_a_pattern(count: usize, size: usize) -> Vec<String> {
    let mut state = 1_u64;
    let mut letter = || {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        char::from(b"abcdefghijklmnop"[(state >> 60) as usize])
    };
    (0..count)
        .map(|_| (0..size).map(|_| letter()).collect())
        .collect()
}

/// Waits until the state file has this number of turns that run.
async fn turns(gateway: &Gateway, expected: &Value) -> Value {
    soon(async {
        while gateway.state()["active_agents"] != *expected {
            tokio::time::sleep(A_MOMENT).await;
        }
    })
    .await;
    expected.clone()
}

/// Reads what waited for the client, and writes down how it ends.
async fn read_late(slow: &mut Client, chat: &str, text: &str, found: &mut Value) {
    let (mut seen, mut last) = (String::new(), Value::Null);
    while !["message.complete", "session.replay_gap"].contains(&last["type"].as_str().unwrap_or(""))
    {
        last = slow.event().await;
        assert!(!last.is_null(), "the gateway closed the connection");
        if last["type"] == "message.delta" {
            seen += as_str(&last["payload"]["text"]);
        }
    }
    found["last_event"] = last["type"].clone();
    found["saw_whole_answer"] = (seen == text).into();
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

fn as_reply(reply: &Value) -> Reply {
    let end = match as_str(&reply["end"]) {
        "complete" => End::With(Some("stop")),
        "limit" => End::With(Some("length")),
        "no reason" => End::With(None),
        "closed" => End::Closed,
        "reset" => End::Reset,
        "held" | "silent" => End::Stuck,
        other => panic!("no such end: {other}"),
    };
    let deltas = all_parts(&reply["parts"]).map(|part| match reply["as"].as_str() {
        None => json!({"content": part}),
        Some(name @ "reasoning_details") => {
            json!({name: [{"type": "reasoning.text", "text": part}]})
        }
        Some(name) => json!({name: part}),
    });
    Reply::Deltas(deltas.collect(), end)
}

async fn ask_for_an_answer(case: &Value, expected: &Value) -> Value {
    let replies = case["replies"].as_array().unwrap();
    let model = Model::start(replies.iter().map(as_reply)).await;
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

    let count = expected["deltas"]["count"].as_u64();
    let count = count.map_or_else(
        || expected["deltas"].as_array().unwrap().len(),
        |count| usize::try_from(count).unwrap(),
    );
    let mut deltas = Vec::new();
    while deltas.len() < count {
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
            assert_ne!(kind, "message.delta", "more parts than in Hermes: {case}");
        }
    }
    let result = &end["result"];
    let pairs = |messages: &Value| -> Vec<Value> {
        let messages = messages.as_array().unwrap().iter();
        messages
            .map(|message| json!([message["role"], shorten(as_str(&message["content"]))]))
            .collect()
    };
    let mut shown = other.resume(&chat).await["messages"].take();
    let is_shown = |message: &Value| message["display_kind"] != "hidden";
    shown.as_array_mut().unwrap().retain(is_shown);
    if case["asks_again"] == true {
        other.ask(&chat, "And now?").await;
    }
    let deltas = if expected["deltas"].is_array() {
        deltas.into()
    } else {
        let texts = deltas.iter().map(|delta| as_str(delta).chars().count());
        json!({"count": deltas.len(), "characters": texts.sum::<usize>()})
    };
    let requests = model.requests();
    json!({
        "work": work,
        "name": case["name"],
        "outcome": end["outcome"],
        "deltas": deltas,
        "final_response": shorten(&without_seconds(as_str(&result["final_response"]))),
        "error": result["error"],
        "shown": pairs(&shown),
        "messages": pairs(&result["messages"]),
        "requests": requests.iter().map(|request| pairs(&chat_in(request).into())).collect::<Vec<_>>(),
    })
}

/// A part can stand for many: `times` parts with their number in place of `#`.
fn all_parts(parts: &Value) -> impl Iterator<Item = String> {
    parts.as_array().unwrap().iter().flat_map(|part| {
        let (text, times) = match part.as_str() {
            Some(text) => (text, 1),
            None => (as_str(&part["text"]), part["times"].as_u64().unwrap()),
        };
        (0..times).map(|number| text.replace('#', &number.to_string()))
    })
}

fn shorten(text: &str) -> String {
    let count = text.chars().count();
    if count < 2000 {
        return text.to_owned();
    }
    let start: String = text.chars().take(20).collect();
    format!("{start} and so on, {count} characters")
}

/// Replaces the time that a stopped turn took.
fn without_seconds(text: &str) -> String {
    match text.split_once(" (").zip(text.split_once("s elapsed")) {
        Some(((before, _), (_, after))) => format!("{before} (SECONDS elapsed{after}"),
        None => text.to_owned(),
    }
}
