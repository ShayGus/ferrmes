//! The port of a bridge. The bridge of the first profile has the port 3000, and each other profile gets its own one and
//! writes it into its home. It is `plugins/platforms/whatsapp/bridge_ownership.py` of Hermes.

use std::{
    fs, io,
    net::Ipv4Addr,
    path::{Path, PathBuf},
};

use serde_json::Value;
use tokio::net::TcpSocket;

use crate::gateway::{
    apps::kit::read_text,
    commands::step::Step,
    python::{integer, strip},
    rules::{
        Answer, HermesError, Rule,
        live::Live,
        macros::{flow, for_python},
        values::{HermesPath, Truth, Tuple},
    },
};

/// A function of the module that can fail without a change before it.
macro_rules! port {
    ($name:literal, |$call:ident $(, $param:ident: $type:ty)*| $work:expr) => {
        Rule::plain(concat!("plugins.platforms.whatsapp.bridge_ownership:", $name), &[], |$call| {
            $(let $param: $type = $call.get(stringify!($param))?;)*
            match $work {
                Err(Problem::OnlyPython) => None,
                other => Some(Answer::result(other.map_err(HermesError::from))),
            }
        })
        .alone()
    };
}

pub(in crate::gateway) const RULES: &[Rule] = &[
    port!("port_is_free", |call, port: u16| Ok(is_free(port))),
    port!("_read_port_record", |call, record: HermesPath| noted(
        &record.path
    )),
    port!(
        "standalone_bridge_port",
        |call, home: HermesPath, explicit: Value| {
            known(&home.path, &explicit).and_then(|port| checked(port.unwrap_or(3000)))
        }
    ),
    flow!(
        "plugins.platforms.whatsapp.bridge_ownership:secondary_bridge_port",
        |call, home: HermesPath, explicit: Value| async {
            let port = match known(&home.path, &explicit) {
                Err(Problem::OnlyPython) => return Err(for_python()),
                port => port?,
            };
            if let Some(port) = port {
                return Ok(checked(port)?);
            }
            let port = choose(&home.path)?;
            let record = record(&home.path);
            // The home of a profile that the owner deleted must not come back.
            let folder = record.parent().map(|path| HermesPath { path: path.into() });
            let near = Live::name(call, "hermes_constants:mkdir_under_hermes_home");
            near.call::<Value>("", [folder]).await?;
            fs::write(&record, port.to_string()).map_err(|error| HermesError::os(&error))?;
            Ok(port)
        }
    )
    .alone(),
    flow!(
        "plugins.platforms.whatsapp.bridge_ownership:check_secondary_ownership",
        |call, session: HermesPath, port: Value| async {
            owner(&Live::argument(call, "session"), &session, &port).await
        }
    ),
];

const FIRST: i64 = 3001;
const LAST: i64 = 3999;

#[derive(Debug, thiserror::Error)]
enum Problem {
    #[error("Bridge port record {} is not a port number; delete it to allocate a new port", .0.display())]
    Record(PathBuf),
    #[error("Invalid bridge port {0}")]
    Range(i64),
    #[error("No free bridge port in {FIRST}..{LAST}")]
    NoneLeft,
    #[error(transparent)]
    File(#[from] io::Error),
    #[error("Python reads this number")]
    OnlyPython,
}

impl From<Problem> for HermesError {
    fn from(problem: Problem) -> Self {
        match problem {
            Problem::File(error) => Self::os(&error),
            other => Self::new("builtins:ValueError", other.to_string()),
        }
    }
}

/// Whether the bridge could take the port now. An old connection to it does not count, as for the bridge itself.
fn is_free(port: u16) -> bool {
    let take = || {
        let socket = TcpSocket::new_v4()?;
        socket.set_reuseaddr(true)?;
        socket.bind((Ipv4Addr::LOCALHOST, port).into())
    };
    take().is_ok()
}

fn record(home: &Path) -> PathBuf {
    home.join("platforms/whatsapp/bridge_port")
}

fn noted(record: &Path) -> Result<i64, Problem> {
    let text = match read_text(record) {
        Err(error) if error.kind() == io::ErrorKind::InvalidData => String::new(),
        text => text?,
    };
    integer(strip(&text)).ok_or_else(|| Problem::Record(record.to_owned()))
}

fn checked(port: i64) -> Result<i64, Problem> {
    if (1..=65535).contains(&port) {
        Ok(port)
    } else {
        Err(Problem::Range(port))
    }
}

/// The port from the settings, or else the one that the profile got before.
fn known(home: &Path, given: &Value) -> Result<Option<i64>, Problem> {
    if !given.is_null() {
        let port = given.as_i64().or_else(|| integer(given.as_str()?));
        return port.map(Some).ok_or(Problem::OnlyPython);
    }
    let record = record(home);
    record.exists().then(|| noted(&record)).transpose()
}

/// A free port that no other profile has. The bridge of a profile can be off, and its port is still not free for the
/// others.
fn choose(home: &Path) -> Result<i64, Problem> {
    let homes = home.parent().and_then(|all| fs::read_dir(all).ok());
    let homes = homes
        .into_iter()
        .flatten()
        .flatten()
        .map(|other| other.path());
    let others = homes.filter(|other| other != home);
    let taken: Vec<_> = others
        .filter_map(|other| noted(&record(&other)).ok())
        .collect();
    let mut all = FIRST..=LAST;
    let is_right = |port: &i64| !taken.contains(port) && u16::try_from(*port).is_ok_and(is_free);
    all.find(is_right).ok_or(Problem::NoneLeft)
}

/// Whether the port is `free`, or whether the bridge of this profile has it (`ours`). Each other program there is an
/// error: this profile must not talk to it and must not end it.
async fn owner(near: &Live<'_>, session: &HermesPath, port: &Value) -> Step<&'static str> {
    let ask = "plugins.platforms.whatsapp.bridge_ownership:port_is_free";
    if near.function::<Truth>(ask, [port]).await?.0 {
        return Ok("free");
    }
    let read = "plugins.platforms.whatsapp.adapter:_read_bridge_pidfile";
    let note: Tuple<(Value, Value, Value)> = near.function(read, [session]).await?;
    let (pid, start, noted) = note.items;
    if !pid.is_null() && noted == *port {
        let ask = "plugins.platforms.whatsapp.adapter:_bridge_pid_is_ours";
        if near.function::<Truth>(ask, (pid, start)).await?.0 {
            return Ok("ours");
        }
    }
    Err(HermesError::new(
        "builtins:ValueError",
        format!("Bridge port {port} is bound by a process this profile does not own"),
    ))
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;

    use serde_json::json;

    use super::*;

    #[test]
    fn a_new_profile_gets_a_port_that_no_other_one_has() {
        let folder = tempfile::tempdir().unwrap();
        let note = |name: &str, text: &str| {
            let file = record(&folder.path().join(name));
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        };
        let home = folder.path().join("new");
        let first = choose(&home).unwrap();
        note("other", &first.to_string());
        note("broken", "x");
        assert!(choose(&home).unwrap() > first);
        note("new", "\u{feff}3005\n");
        assert_eq!(known(&home, &json!(null)).unwrap(), Some(3005));
        assert_eq!(known(&home, &json!("3100")).unwrap(), Some(3100));
        assert!(known(&folder.path().join("broken"), &json!(null)).is_err());
        assert!(checked(65_536).is_err());
    }

    #[test]
    fn a_port_with_a_listener_is_not_free() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        assert!(!is_free(port));
        drop(listener);
        assert!(is_free(port));
    }
}
