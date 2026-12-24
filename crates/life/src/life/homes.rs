//! Which home a gateway has, and where the files of its life are. It is a part of `gateway/status.py` of Hermes.

use std::path::{Component, Path, PathBuf};

use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

use crate::{
    commands::step::Step,
    files::resolve,
    python::strip,
    rules::{
        Answer, Call, Rule,
        live::Live,
        macros::{flow, plain},
        values::HermesPath,
    },
};

pub(super) use crate::rules::values::AnyPath;

/// The home that this gateway started with.
pub(super) const HOME: &str = "gateway.status:_get_process_hermes_home()";
/// The home folder of the user.
pub(super) const USER: &str = "$env:HOME";
const ROOT: &str = "hermes_constants:get_default_hermes_root()";
const USUAL: &str = "gateway.status:_get_platform_default_hermes_home()";
const LOCKS: &str = "$env:HERMES_GATEWAY_LOCK_DIR";
const STATE: &str = "$env:XDG_STATE_HOME";
/// What [`Homes`] needs.
pub(super) const HOMES: &[&str] = &[HOME, USER, ROOT, USUAL];
const LOCK_FOLDER: &[&str] = &[USER, LOCKS, STATE];

pub(super) const RULES: &[Rule] = &[
    flow!("gateway.status:_get_process_hermes_home", |call| async {
        let home = Live::name(call, "gateway.status:get_process_hermes_home");
        home.part_of("", ()).await
    }),
    flow!(
        "gateway.lifecycle_ledger:_process_hermes_home",
        |call| async { process_home(&Live::name(call, "builtins:str"), "hermes_constants").await }
    ),
    Rule::plain("gateway.status:_canonical_hermes_home", &[USER], |call| {
        let AnyPath(path) = call.get("path")?;
        Answer::of(&as_path(real(&path, user(call).as_deref())?))
    }),
    Rule::plain("gateway.status:_same_hermes_home", &[USER], |call| {
        let (AnyPath(left), AnyPath(right)) = (call.get("left")?, call.get("right")?);
        let user = user(call);
        let real = |path: &Path| real(path, user.as_deref());
        Some((real(&left)? == real(&right)?).into())
    })
    .alone(),
    Rule::plain(
        "gateway.status:recorded_gateway_home_conflicts",
        HOMES,
        |call| {
            let record: Option<Map<String, Value>> = call.get("record")?;
            let expected: Option<AnyPath> = call.get("expected_home")?;
            let homes = Homes::of(call)?;
            let expected = expected.map_or(homes.own.clone(), |AnyPath(path)| path);
            Some(
                record
                    .is_some_and(|record| homes.is_foreign(&record, &expected))
                    .into(),
            )
        },
    )
    .alone(),
    Rule::plain("gateway.status:_profile_label_for_home", HOMES, |call| {
        let AnyPath(home) = call.get("home")?;
        Some(Answer::from(Homes::of(call)?.label(&home)))
    })
    .alone(),
    Rule::plain("gateway.status:scoped_lock_owner_label", HOMES, |call| {
        let record: Option<Map<String, Value>> = call.get("record")?;
        let homes = Homes::of(call)?;
        Some(Answer::from(record.and_then(|record| homes.owner(&record))))
    })
    .alone(),
    plain!("gateway.status:_get_pid_path", &[HOME], |call| as_path(
        own(call)?.join(PID_FILE)
    )),
    Rule::plain("gateway.status:_get_gateway_lock_path", &[HOME], |call| {
        let path: Option<HermesPath> = call.get("pid_path")?;
        let path = match path {
            Some(HermesPath { path }) => path,
            None => own(call)?.join(PID_FILE),
        };
        Answer::of(&as_path(lock_beside(&path)))
    })
    .alone(),
    plain!("gateway.status:_get_runtime_status_path", &[HOME], |call| {
        as_path(own(call)?.join(STATUS_FILE))
    }),
    plain!("gateway.status:_get_lock_dir", LOCK_FOLDER, |call| as_path(
        lock_folder(call)?
    ))
    .alone(),
    plain!(
        "gateway.status:_scope_hash",
        &[],
        |call, identity: String| { hash(&identity) }
    ),
    plain!(
        "gateway.status:_get_scope_lock_path",
        LOCK_FOLDER,
        |call, scope: String, identity: String| as_path(lock_of(call, &scope, &identity)?)
    )
    .alone(),
    plain!(
        "gateway.status:_get_takeover_marker_path",
        &[HOME, USER],
        |call| {
            let given: Option<AnyPath> = call.get("hermes_home")?;
            let home = given.map_or_else(|| own(call), |AnyPath(path)| Some(path))?;
            as_path(real(&home, user(call).as_deref())?.join(TAKEOVER_FILE))
        }
    )
    .alone(),
    plain!(
        "gateway.status:_get_planned_stop_marker_path",
        &[HOME],
        |call| { as_path(own(call)?.join(STOP_FILE)) }
    ),
    Rule::plain("gateway.status:profile_name_for_home", HOMES, |call| {
        let AnyPath(home) = call.get("profile_home")?;
        let homes = Homes::of(call).filter(|_| home.is_absolute())?;
        Some(Answer::from(homes.name(&home)))
    })
    .alone(),
    plain!(
        "gateway.runtime_ownership:canonical_home",
        &[USER],
        |call, home: AnyPath| as_path(real(&home.0, user(call).as_deref())?)
    ),
];

pub(super) const PID_FILE: &str = "gateway.pid";
pub(super) const LOCK_FILE: &str = "gateway.lock";
pub(super) const STATUS_FILE: &str = "gateway_state.json";
/// A new gateway writes it before it stops the old one, so that the old one ends as planned.
pub(super) const TAKEOVER_FILE: &str = ".gateway-takeover.json";
pub(super) const STOP_FILE: &str = ".gateway-planned-stop.json";

pub(super) fn as_path(path: PathBuf) -> HermesPath {
    HermesPath { path }
}

pub(super) fn own(call: &Call) -> Option<PathBuf> {
    let AnyPath(home) = call.need(HOME)?;
    Some(home)
}

/// The home folder of the user. Python asks the list of the users when the environment does not name it.
pub(super) fn user(call: &Call) -> Option<PathBuf> {
    call.need(USER).filter(|home: &PathBuf| home.is_absolute())
}

/// The real form of a path. `None` is one that only Python can find, for example `~someone/x`.
pub(super) fn real(path: &Path, user: Option<&Path>) -> Option<PathBuf> {
    let text = path.to_str().filter(|text| !text.contains('\0'))?;
    let path = match text.strip_prefix('~') {
        None => path.to_owned(),
        Some("") => user?.to_owned(),
        Some(rest) => user?.join(rest.strip_prefix('/')?),
    };
    path.is_absolute().then(|| resolve(&path))
}

/// The homes that this gateway knows.
pub(super) struct Homes {
    /// The one of this gateway.
    pub(super) own: PathBuf,
    user: Option<PathBuf>,
    /// The one of the default profile, and the usual one of this computer.
    root: PathBuf,
    usual: Option<PathBuf>,
}

impl Homes {
    pub(super) fn of(call: &Call) -> Option<Self> {
        let AnyPath(root) = call.need(ROOT)?;
        let usual = call.need(USUAL).map(|AnyPath(usual)| usual);
        Some(Self {
            own: own(call)?,
            user: user(call),
            root,
            usual,
        })
    }

    pub(super) fn real(&self, path: &Path) -> Option<PathBuf> {
        real(path, self.user.as_deref())
    }

    /// Whether both are the same home. A path that nobody can read is no home.
    pub(super) fn is_same(&self, left: &Path, right: &Path) -> bool {
        self.real(left)
            .is_some_and(|left| self.real(right) == Some(left))
    }

    /// Whether the file of a gateway is about another home. An old one without a home says nothing.
    pub(super) fn is_foreign(&self, record: &Map<String, Value>, expected: &Path) -> bool {
        let home = record.get("hermes_home").and_then(Value::as_str);
        let home = home.filter(|home| !strip(home).is_empty());
        home.is_some_and(|home| !self.is_same(home.as_ref(), expected))
    }

    /// The name of the profile with this home. `None` is a folder that Hermes does not know.
    pub(super) fn label(&self, home: &Path) -> Option<String> {
        let home = self.real(home)?;
        if let Some(name) = name_in_folder(&home) {
            return Some(name);
        }
        let mut usual = [Some(&self.root), self.usual.as_ref()]
            .into_iter()
            .flatten();
        let is_default = usual.any(|usual| self.real(usual).as_ref() == Some(&home));
        is_default.then(|| "default".to_owned())
    }

    /// The name of the profile whose gateway has a lock for the whole computer.
    pub(super) fn owner(&self, record: &Map<String, Value>) -> Option<String> {
        let text = |name| record.get(name).and_then(Value::as_str).map(strip);
        if let Some(name) = text("profile").filter(|name| is_profile_name(name)) {
            return Some(name.to_owned());
        }
        let home = record.get("hermes_home")?.as_str()?;
        (!strip(home).is_empty()).then(|| self.label(home.as_ref()))?
    }

    /// The name of the profile, also for a home that is not in its usual place.
    pub(super) fn name(&self, home: &Path) -> Option<String> {
        if let Some(name) = super::command_line::profile_of(home) {
            return Some(name);
        }
        (resolve(home) == resolve(&self.root)).then(|| "default".to_owned())
    }
}

/// Whether a profile can have this name.
fn is_profile_name(name: &str) -> bool {
    let is_plain = |letter: u8| letter.is_ascii_lowercase() || letter.is_ascii_digit();
    let is_first = name.bytes().next().is_some_and(is_plain);
    let is_part = |letter| is_plain(letter) || letter == b'_' || letter == b'-';
    is_first && name.len() <= 64 && name.bytes().all(is_part)
}

/// The name of a profile that has its home in the folder `profiles`.
fn name_in_folder(home: &Path) -> Option<String> {
    let mut parts = home.components().rev();
    let (Component::Normal(name), Component::Normal(folder)) = (parts.next()?, parts.next()?)
    else {
        return None;
    };
    let name = name
        .to_str()
        .filter(|name| folder == "profiles" && is_profile_name(name))?;
    Some(name.to_owned())
}

/// The lock that belongs to the file with the number of the gateway.
pub(super) fn lock_beside(pid_file: &Path) -> PathBuf {
    pid_file.with_file_name(LOCK_FILE)
}

/// The folder with the locks that all gateways of this user share, for example the one of a bot.
pub(super) fn lock_folder(call: &Call) -> Option<PathBuf> {
    let set = |name| {
        call.need(name)
            .filter(|path: &PathBuf| !path.as_os_str().is_empty())
    };
    if let Some(folder) = set(LOCKS) {
        return Some(folder);
    }
    // A relative path would be another folder for each gateway.
    let state = match set(STATE).filter(|path| path.is_absolute()) {
        Some(state) => state,
        None => user(call)?.join(".local/state"),
    };
    Some(state.join("hermes/gateway-locks"))
}

pub(super) fn hash(identity: &str) -> String {
    let hash = Sha256::digest(identity.as_bytes());
    let hex = hash.iter().take(8).map(|byte| format!("{byte:02x}"));
    hex.collect::<Vec<_>>().concat()
}

/// The lock file for one thing, for example for the token of a bot. The name does not show the token.
pub(super) fn lock_of(call: &Call, scope: &str, identity: &str) -> Option<PathBuf> {
    Some(lock_folder(call)?.join(format!("{scope}-{}.lock", hash(identity))))
}

/// The home of the whole program. A task can have another one. `module` has the two functions for them.
pub(super) async fn process_home<'a>(near: &Live<'a>, module: &str) -> Step<Live<'a>> {
    let own: Value = near.function("os:environ.get", ("HERMES_HOME", "")).await?;
    let name = if own.as_str().is_some_and(|own| !strip(own).is_empty()) {
        "get_process_hermes_home"
    } else {
        "get_hermes_home"
    };
    near.other(&format!("{module}:{name}"))
        .part_of("", ())
        .await
}
