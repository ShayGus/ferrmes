//! Lets the original Hermes tests call the private functions of the gateway.
//!
//! The test kit starts this test, and sends one line of JSON for each call of a Hermes function. It is not
//! in the program. `test-kit/switch/hkit_bridge.py` is the other side.

use std::{
    collections::HashMap,
    env, fs,
    io::{self, BufRead, BufReader, Write},
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json, value::RawValue};

use super::{
    health,
    home::{HomeError, HomeSources, ProfileHome},
    life::Life,
    ownership::{Ownership, OwnershipError, ProcessRecord},
    rights::{Rights, others_can_change},
    text,
};

#[derive(Deserialize)]
struct Call {
    /// The module and the function in Hermes, such as `tui_gateway.ws:_sanitize_ws_text`.
    name: String,
    args: Arguments,
}

#[derive(Deserialize)]
struct Arguments(HashMap<String, Box<RawValue>>);

impl Arguments {
    /// Returns `None` if the gateway has no such kind of argument.
    fn get<T: DeserializeOwned>(&self, name: &str) -> Option<T> {
        serde_json::from_str(self.0.get(name)?.get()).ok()
    }
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum Answer {
    Ok(Value),
    Error(HermesError),
    NotPorted,
}

#[derive(Serialize)]
struct HermesError {
    #[serde(rename = "$")]
    class: &'static str,
    args: [String; 1],
}

/// How `hkit_wire.py` writes a path.
#[derive(Deserialize)]
struct HermesPath {
    #[serde(rename = "$path")]
    path: PathBuf,
}

/// How `hkit_wire.py` writes a Python object that stays in Python.
#[derive(Deserialize, PartialEq, Eq, Hash)]
struct Object {
    #[serde(rename = "$ref")]
    id: u64,
}

/// The homes that the objects of the class `ProfileOwnership` hold.
type Homes = HashMap<Object, Ownership>;

/// The object that Hermes uses for the gateway itself.
const THE_GATEWAY: Object = Object { id: 0 };

/// Gives the arguments of the Hermes function to the code of the gateway. `None` means that the gateway cannot
/// do what the arguments ask for.
type Ported = fn(&Arguments, &mut Homes) -> Option<Answer>;

/// The Hermes functions that the gateway has.
const PORTED: &[(&str, Ported)] = &[
    ("tui_gateway.ws:_sanitize_ws_text", |args, _| {
        let text = &mut serde_json::Deserializer::from_str(args.0.get("text")?.get());
        Some(Answer::Ok(text::readable(text).unwrap().into()))
    }),
    (
        "hermes_cli.gateway_runtime_discovery:home_mode_unsafe",
        |args, _| {
            let HermesPath { path } = args.get("path")?;
            let folder = fs::metadata(&path).unwrap();
            Some(Answer::Ok(others_can_change(&path, &folder).into()))
        },
    ),
    (
        "gateway.runtime_ownership:ProfileOwnership.__init__",
        |args, homes| {
            homes.remove(&args.get("self")?);
            Some(Answer::Ok(Value::Null))
        },
    ),
    (
        "gateway.runtime_ownership:ProfileOwnership.reserve",
        |args, homes| {
            let owner = args.get("self")?;
            let None::<String> = args.get("purpose")? else {
                return None;
            };
            let Ok::<[HermesPath; 1], _>([home]) = args.get::<Vec<_>>("homes")?.try_into() else {
                return None;
            };
            if homes.contains_key(&owner) {
                return None;
            }
            Some(match claim(home) {
                Ok(ownership) => {
                    homes.insert(owner, ownership);
                    Answer::Ok(Value::Null)
                }
                Err(error) => Answer::Error(error),
            })
        },
    ),
    (
        "gateway.runtime_ownership:ProfileOwnership.close",
        |args, homes| {
            homes.remove(&args.get("self")?);
            Some(Answer::Ok(Value::Null))
        },
    ),
    (
        "gateway.status:acquire_gateway_runtime_lock",
        |args, homes| {
            let path = args.get("$HERMES_HOME")?;
            if homes.contains_key(&THE_GATEWAY) {
                return None;
            }
            let ownership = claim(HermesPath { path }).ok();
            let answer = ownership.is_some();
            homes.extend(ownership.map(|ownership| (THE_GATEWAY, ownership)));
            Some(Answer::Ok(answer.into()))
        },
    ),
    (
        "gateway.lifecycle_ledger:get_lifecycle_sentinel_path",
        |args, _| Some(Answer::path(&life(args)?.path())),
    ),
    (
        "gateway.shutdown_watchdog:get_loop_heartbeat_path",
        |args, _| Some(Answer::path(&health::beat_path(&home(args)?))),
    ),
    ("gateway.lifecycle_ledger:record_startup", |args, _| {
        Some(Answer::Ok(life(args)?.begin().into()))
    }),
    ("gateway.lifecycle_ledger:detect_unclean_exit", |args, _| {
        Some(Answer::Ok(life(args)?.last_crash().into()))
    }),
    ("gateway.lifecycle_ledger:mark_exited", |args, _| {
        let reason: String = args.get("reason")?;
        let None::<String> = args.get("host_memory_pressure")? else {
            return None;
        };
        if reason != "graceful_shutdown" {
            return None;
        }
        life(args)?.end(args.get("exit_code")?);
        Some(Answer::Ok(Value::Null))
    }),
    ("gateway.lifecycle_ledger:sample_memory", |_, _| {
        Some(Answer::Ok(health::memory().into()))
    }),
    ("gateway.status:release_gateway_runtime_lock", |_, homes| {
        homes.remove(&THE_GATEWAY);
        Some(Answer::Ok(Value::Null))
    }),
];

/// The home that a function gets, or else the home of the gateway.
fn home(args: &Arguments) -> Option<PathBuf> {
    match args.get::<Option<HermesPath>>("home")? {
        Some(HermesPath { path }) => Some(path),
        None => args.get("$HERMES_HOME"),
    }
}

/// The notes of the test, which is the gateway here.
fn life(args: &Arguments) -> Option<Life> {
    let home = home(args)?;
    let id = serde_json::from_value(home.to_str()?.into()).ok()?;
    let process = ProcessRecord::of(args.get("$PID")?, id);
    Some(Life::new(&home, process))
}

impl Answer {
    fn path(path: &Path) -> Self {
        Self::Ok(json!({"$path": path}))
    }
}

fn open(HermesPath { path }: HermesPath) -> Result<ProfileHome, HomeError> {
    ProfileHome::open(HomeSources {
        profile: None,
        hermes_home: Some(path),
        user_home: None,
        rights: Rights::default(),
    })
}

fn claim(home: HermesPath) -> Result<Ownership, HermesError> {
    let problem = |class, error: &dyn std::error::Error| HermesError {
        class,
        args: [crate::with_causes(error)],
    };
    let home = open(home).map_err(|error| problem("builtins:OSError", &error))?;
    Ownership::claim(&home).map_err(|error| match &error {
        OwnershipError::AlreadyRunning(_) => {
            problem("gateway.runtime_ownership:OwnershipConflict", &error)
        }
        OwnershipError::Write { source, .. }
            if source.kind() != io::ErrorKind::PermissionDenied =>
        {
            problem("builtins:OSError", &error)
        }
        OwnershipError::UnsafeLock(_)
        | OwnershipError::ForeignLock(_)
        | OwnershipError::Write { .. } => problem("builtins:PermissionError", &error),
    })
}

#[test]
#[ignore = "only the test kit can use it"]
fn answer_the_calls_of_a_hermes_test() {
    let path = env::var_os("HKIT_BRIDGE").expect("the test kit names its socket in HKIT_BRIDGE");
    let calls = UnixStream::connect(path).unwrap();
    let mut answers = calls.try_clone().unwrap();
    let mut send = |line: String| answers.write_all((line + "\n").as_bytes()).unwrap();
    let ported: HashMap<_, _> = PORTED.iter().copied().collect();
    let mut homes = Homes::new();
    send(serde_json::to_string(&ported.keys().collect::<Vec<_>>()).unwrap());
    for line in BufReader::new(calls).lines() {
        let Call { name, args } = serde_json::from_str(&line.unwrap()).unwrap();
        let answer = ported
            .get(name.as_str())
            .and_then(|ported| ported(&args, &mut homes))
            .unwrap_or(Answer::NotPorted);
        send(serde_json::to_string(&answer).unwrap());
    }
}
