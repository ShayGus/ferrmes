//! Whether the program of a record still runs. Another program can have its number now, so the number is no proof.
//!
//! The gateway has a lock on a file as long as it runs, and the system takes the lock away when the program ends. The
//! locks themselves stay in Python, because the program of the agent has them.

use std::{
    fs::{File, OpenOptions, TryLockError},
    io,
};

use serde_json::{Value, json};

use super::{GATEWAY, meeting};
use crate::gateway::{
    profiles::http::{ask, made, part_of},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{HermesPath, Object, Truth, Tuple},
    },
};

const MATCHES: &str = meeting!("_record_incarnation_matches");
const IS_FREE: &str = meeting!("_host_lock_is_free");
const IS_HELD: &str = meeting!("host_lock_is_held");
const IS_OURS: &str = meeting!("owns_host_lock");
const PROVEN: &str = meeting!("liveness_is_proven");
const VERSION: &str = meeting!("HOST_PROTOCOL_VERSION");
const SLACK: &str = meeting!("_LEGACY_BOOT_SLACK_S");
const START_TIME: &str = "gateway.status:get_process_start_time";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(IS_FREE, &[], |call| {
        Box::pin(async move { Some(Answer::result(is_free(&call).await)) })
    }),
    Rule::flow(IS_HELD, &[], |call| {
        Box::pin(async move { Some(Answer::result(is_held(&call).await)) })
    }),
    Rule::flow(MATCHES, &[SLACK], |call| {
        Box::pin(async move { Some(Answer::result(matches(&call).await)) })
    }),
    Rule::flow(meeting!("record_is_stale"), &[VERSION], |call| {
        Box::pin(async move { Some(Answer::result(is_old(&call).await)) })
    }),
    Rule::flow(PROVEN, &[], |call| {
        Box::pin(async move { Some(Answer::result(is_proven(&call).await)) })
    }),
    Rule::flow(meeting!("record_names_live_owner"), &[], |call| {
        Box::pin(async move { Some(Answer::result(is_alive(&call).await)) })
    }),
    Rule::flow(meeting!("served_profiles"), &[], |call| {
        Box::pin(async move { Some(Answer::result(served(&call).await)) })
    }),
];

/// Whether a program has a lock on the file. If not, this one has it for a moment.
fn is_locked(file: &File) -> bool {
    match file.try_lock() {
        Ok(()) => {
            file.unlock().ok();
            false
        }
        Err(TryLockError::WouldBlock | TryLockError::Error(_)) => true,
    }
}

async fn is_ours(call: &Call, role: &Value) -> Result<bool, HermesError> {
    let Truth(is_ours) = ask(call, IS_OURS, json!([role])).await?;
    Ok(is_ours)
}

/// Opens the file of the lock. It makes no file.
async fn open_lock(call: &Call, role: &Value) -> Result<io::Result<File>, HermesError> {
    let HermesPath { path } = ask(call, meeting!("lock_path"), json!([role])).await?;
    Ok(OpenOptions::new().read(true).write(true).open(path))
}

/// Whether no program has the lock of a role. `None` if nobody can say.
async fn is_free(call: &Call) -> Result<Option<bool>, HermesError> {
    let role: Value = call.get("role").unwrap_or_default();
    if is_ours(call, &role).await? {
        return Ok(Some(false));
    }
    Ok(match open_lock(call, &role).await? {
        Ok(file) => Some(!is_locked(&file)),
        // Without a file there is no lock.
        Err(error) if error.kind() == io::ErrorKind::NotFound => Some(true),
        Err(error) => {
            tracing::debug!("host lock could not be probed: {error}");
            None
        }
    })
}

/// Whether a program has the lock of a role. `None` if nobody can say.
async fn is_held(call: &Call) -> Result<Option<bool>, HermesError> {
    let role = json!([Object::argument("role")]);
    let role: Value = ask(call, meeting!("_validated_role"), role).await?;
    if is_ours(call, &role).await? {
        return Ok(Some(true));
    }
    Ok(match open_lock(call, &role).await? {
        Ok(file) => Some(is_locked(&file)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Some(false),
        Err(_) => None,
    })
}

/// What the record says about the start of its program.
struct Start<'a> {
    record: Live<'a>,
    id: Value,
    created: Option<f64>,
    started: Value,
    boot: String,
}

/// Whether the record still belongs to the program with its number. `None` if nobody can say.
async fn matches(call: &Call) -> Result<Option<bool>, HermesError> {
    let record = Live::argument(call, "record");
    let start = Start {
        id: record.field("pid").await?,
        created: record.field("create_time").await?,
        started: record.field("start_time").await?,
        boot: record.field("boot_epoch").await?,
        record,
    };
    let boot: String = ask(call, meeting!("_current_boot_epoch"), json!([])).await?;
    if !start.boot.is_empty() {
        // The time of the start counts from the start of the computer, so it proves nothing about another one.
        if boot.is_empty() {
            return Ok(None);
        }
        if start.boot != boot {
            return Ok(Some(false));
        }
    }
    if start.started.is_null() && start.created.is_none() {
        return Ok(Some(false));
    }
    let is_same = start.is_same(call).await?;
    if is_same != Some(true) {
        return Ok(is_same);
    }
    start.is_of_this_boot(call).await
}

impl Start<'_> {
    async fn is_same(&self, call: &Call) -> Result<Option<bool>, HermesError> {
        let runs = meeting!("_pid_incarnation_matches");
        if self.started.is_null() {
            return ask(call, runs, json!([self.id, self.created])).await;
        }
        let runs: Option<bool> = ask(call, runs, json!([self.id, null])).await?;
        if runs != Some(true) {
            return Ok(runs);
        }
        let now: Value = ask(call, START_TIME, json!([self.id])).await?;
        if now.is_null() {
            return Ok(None);
        }
        let is_same = "gateway.status:start_time_fingerprints_match";
        ask(call, is_same, json!([self.started, now])).await
    }

    /// An old record does not name the start of the computer. When its program is older than this start, the computer
    /// started again or somebody changed the clock. Only the lock shows which one it was.
    async fn is_of_this_boot(&self, call: &Call) -> Result<Option<bool>, HermesError> {
        let Some(created) = self.created.filter(|_| self.boot.is_empty()) else {
            return Ok(Some(true));
        };
        let role: String = self.record.field("role").await?;
        if role != GATEWAY {
            return Ok(Some(true));
        }
        let boot: Option<f64> = ask(call, meeting!("_boot_time"), json!([])).await?;
        let slack: f64 = call.need(SLACK).unwrap_or_default();
        if boot.is_none_or(|boot| created >= boot - slack) {
            return Ok(Some(true));
        }
        let is_free: Option<bool> = ask(call, IS_FREE, json!([role])).await?;
        Ok(is_free.map(|is_free| !is_free))
    }
}

/// Whether nobody may use the record. A record that nobody can prove is not old: its program must prove itself.
async fn is_old(call: &Call) -> Result<bool, HermesError> {
    let Some(record) = Live::optional(call, "record") else {
        return Ok(true);
    };
    let version: Value = record.field("protocol_version").await?;
    if Some(version) != call.need::<Value>(VERSION) {
        return Ok(true);
    }
    let matches: Option<bool> = ask(call, MATCHES, json!([record])).await?;
    Ok(matches == Some(false))
}

/// Whether there is a proof that the program of the record runs.
async fn is_proven(call: &Call) -> Result<bool, HermesError> {
    let record = Live::argument(call, "record");
    let times: Tuple<(Value, Value)> = ask(
        call,
        "builtins:tuple",
        json!([[
            part_of(&record, "create_time"),
            part_of(&record, "start_time")
        ]]),
    )
    .await?;
    if times.items.0.is_null() && times.items.1.is_null() {
        return Ok(false);
    }
    let matches: Option<bool> = ask(call, MATCHES, json!([record])).await?;
    Ok(matches == Some(true))
}

/// The same with the lock of the program. When nobody has the lock, another program has the number of the old one.
async fn is_alive(call: &Call) -> Result<bool, HermesError> {
    let record = Live::argument(call, "record");
    let Truth(is_proven) = ask(call, PROVEN, json!([record])).await?;
    if !is_proven {
        return Ok(false);
    }
    let role = part_of(&record, "role");
    let is_held: Option<bool> = ask(call, IS_HELD, json!([role])).await?;
    if is_held == Some(false) {
        let (role, id): (String, Value) = (record.field("role").await?, record.field("pid").await?);
        tracing::debug!("host {role} record names pid {id} but the host lock is free");
        return Ok(false);
    }
    Ok(true)
}

/// The profiles that this program serves. There are none when Hermes cannot read them.
async fn served(call: &Call) -> Result<Value, HermesError> {
    let read = async {
        let many = match call.get::<Value>("multiplex") {
            Some(Value::Null) | None => made(meeting!("_multiplex_profiles_enabled"), json!([])),
            Some(_) => made("builtins:bool", json!([Object::argument("multiplex")])),
        };
        let list = Live::name(call, "hermes_cli.profiles:profiles_to_serve");
        let named = json!({"multiplex": many});
        let list: Vec<Tuple<(String, Value)>> = list.call_named("", (), named).await?;
        Ok::<_, HermesError>(list.into_iter().map(|profile| profile.items.0).collect())
    };
    let names: Vec<String> = match read.await {
        Err(error) if !error.is_cancel() => {
            let kind = error.class_name();
            tracing::debug!("served profile roster unavailable ({kind})");
            Vec::new()
        }
        names => names?,
    };
    Ok(json!(Tuple { items: names }))
}
