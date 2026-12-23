//! Lets the original Hermes tests call the private functions of the gateway.
//!
//! The test kit starts this test, and sends one line of JSON for each message of `rules/rules.py`. It is not in the
//! program. `test-kit/switch/hkit_bridge.py` is the other side.

use std::{
    collections::HashMap,
    env, fs,
    io::{self, BufRead, BufReader, Write},
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex, MutexGuard, PoisonError},
};

use futures_util::FutureExt;
use serde_json::{Value, json, value::RawValue};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

use super::{
    delivery, health,
    home::{HomeError, HomeSources, ProfileHome},
    life::Life,
    ownership::{Ownership, OwnershipError, ProcessRecord},
    rights::{Rights, others_can_change},
    rules::{
        Answer, Call, HermesError, PIECES, Rule, Rules,
        live::Live,
        log,
        values::{HermesPath, Object},
    },
    text::WireText,
};

/// The homes that the objects of the class `ProfileOwnership` hold.
type Homes = HashMap<Object, (PathBuf, Ownership)>;

/// The object that Hermes uses for the gateway itself.
const THE_GATEWAY: Object = Object::Of { id: 0 };

fn homes() -> MutexGuard<'static, Homes> {
    static HOMES: LazyLock<Mutex<Homes>> = LazyLock::new(Mutex::default);
    HOMES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The functions of Hermes that only Rust code calls in the running gateway.
const OWN: &[Rule] = &[
    Rule::plain("tui_gateway.ws:_sanitize_ws_text", &[], |call| {
        let text: WireText = call.get("text")?;
        Some(text.readable().into())
    }),
    Rule::plain(
        "hermes_cli.gateway_runtime_discovery:home_mode_unsafe",
        &[],
        |call| {
            let HermesPath { path } = call.get("path")?;
            let folder = fs::metadata(&path).unwrap();
            Some(others_can_change(&path, &folder).into())
        },
    ),
    Rule::flow(
        "gateway.runtime_ownership:ProfileOwnership.__init__",
        &["threading:RLock"],
        |call| async move { Some(Answer::result(new_ownership(&call).await)) }.boxed(),
    ),
    Rule::plain(
        "gateway.runtime_ownership:ProfileOwnership.reserve",
        &[],
        |call| {
            let owner = call.get("self")?;
            let None::<String> = call.get("purpose")? else {
                return None;
            };
            let Ok::<[HermesPath; 1], _>([home]) = call.get::<Vec<_>>("homes")?.try_into() else {
                return None;
            };
            if homes().contains_key(&owner) {
                return None;
            }
            let path = fs::canonicalize(&home.path).ok()?;
            Some(match claim(home) {
                Ok(ownership) => {
                    homes().insert(owner, (path, ownership));
                    Value::Null.into()
                }
                Err(error) => Answer::raises(error),
            })
        },
    ),
    Rule::plain(
        "gateway.runtime_ownership:ProfileOwnership.owns",
        &[],
        |call| {
            let HermesPath { path } = call.get("home")?;
            let homes = homes();
            let (home, _) = homes.get(&call.get("self")?)?;
            // Python has the other homes.
            (fs::canonicalize(path).ok()? == *home).then(|| true.into())
        },
    ),
    Rule::plain(
        "gateway.runtime_ownership:ProfileOwnership.close",
        &[],
        |call| {
            homes().remove(&call.get("self")?);
            Some(Value::Null.into())
        },
    ),
    Rule::plain("gateway.status:acquire_gateway_runtime_lock", &[], |call| {
        let path: PathBuf = call.get("$HERMES_HOME")?;
        if homes().contains_key(&THE_GATEWAY) {
            return None;
        }
        let ownership = claim(HermesPath { path: path.clone() }).ok();
        let answer = ownership.is_some();
        homes().extend(ownership.map(|ownership| (THE_GATEWAY, (path, ownership))));
        Some(answer.into())
    }),
    Rule::plain(
        "gateway.lifecycle_ledger:get_lifecycle_sentinel_path",
        &[],
        |call| Some(path(&life(call)?.path())),
    ),
    Rule::plain(
        "gateway.shutdown_watchdog:get_loop_heartbeat_path",
        &[],
        |call| Some(path(&health::beat_path(&home(call)?))),
    ),
    Rule::plain("gateway.lifecycle_ledger:record_startup", &[], |call| {
        Some(life(call)?.begin().into())
    }),
    Rule::plain(
        "gateway.lifecycle_ledger:detect_unclean_exit",
        &[],
        |call| Some(life(call)?.last_crash().into()),
    ),
    Rule::plain("gateway.lifecycle_ledger:mark_exited", &[], |call| {
        let reason: String = call.get("reason")?;
        let None::<String> = call.get("host_memory_pressure")? else {
            return None;
        };
        if reason != "graceful_shutdown" {
            return None;
        }
        life(call)?.end(call.get("exit_code")?);
        Some(Value::Null.into())
    }),
    Rule::plain("gateway.lifecycle_ledger:sample_memory", &[], |_| {
        Some(health::memory().into())
    }),
    Rule::plain("gateway.status:release_gateway_runtime_lock", &[], |_| {
        homes().remove(&THE_GATEWAY);
        Some(Value::Null.into())
    }),
];

/// Rust has the lock of the first home. Python still has the fields for the others.
async fn new_ownership(call: &Call) -> Result<Value, HermesError> {
    let owner = Live::argument(call, "self");
    if let Some(owner) = call.get("self") {
        homes().remove(&owner);
    }
    owner.set("_handles", json!({})).await?;
    owner.set("_writers", json!([])).await?;
    let lock = Live::name(call, "threading:RLock");
    owner
        .set("_mutex", lock.make("", json!([]), json!({})).await?)
        .await?;
    Ok(Value::Null)
}

/// The home that a function gets, or else the home of the gateway.
fn home(call: &Call) -> Option<PathBuf> {
    match call.get::<Option<HermesPath>>("home")? {
        Some(HermesPath { path }) => Some(path),
        None => call.get("$HERMES_HOME"),
    }
}

/// The notes of the test, which is the gateway here.
fn life(call: &Call) -> Option<Life> {
    let home = home(call)?;
    let id = serde_json::from_value(home.to_str()?.into()).ok()?;
    let process = ProcessRecord::of(call.get("$PID")?, id);
    Some(Life::new(&home, process))
}

fn path(path: &Path) -> Answer {
    json!({"$path": path}).into()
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
    let problem =
        |class, error: &dyn std::error::Error| HermesError::new(class, crate::with_causes(error));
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
    let answers = Mutex::new(calls.try_clone().unwrap());
    let send = move |message: &Value| {
        let mut answers = answers.lock().unwrap();
        // The test can end before the answer.
        writeln!(answers, "{message}").ok();
    };
    tracing_subscriber::registry().with(log::layer()).init();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let _inside = runtime.enter();
    runtime.spawn_blocking(delivery::prepare);
    let rules = Rules::new(&[PIECES, &[&[OWN]]].concat(), send);
    (rules.send)(&json!({"table": rules.table()}));
    for line in BufReader::new(calls).lines() {
        rules.receive(&serde_json::from_str::<Box<RawValue>>(&line.unwrap()).unwrap());
    }
}
