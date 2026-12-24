//! The check of the saved chats after a gateway was killed. It is a part of `gateway/lifecycle_ledger.py` of Hermes.
//!
//! A kill while the gateway writes can leave a broken page in `state.db`. The check reads the whole file, so it runs
//! after the start, beside the work of the gateway.

use std::path::PathBuf;

use serde_json::{Map, Value, json};

use super::ledger;
use crate::gateway::{
    commands::step::{Step, except, log_error},
    rules::{HermesError, Rule, live::Live, macros::flow, values::HermesPath},
    time::now,
};

const MODULE: &str = "gateway.lifecycle_ledger";
const CHECK: &str = "gateway.lifecycle_ledger:check_state_db_integrity";
const MODE: &str = "gateway.lifecycle_ledger:_state_db_journal_mode";
const OPEN: &str = "persistence_assembly:open_store_admin";
const NO_ADMIN: &str = "persistence.core.admin:AdminUnsupported";

pub(super) const RULES: &[Rule] = &[
    flow!(CHECK, |call,
                  home: Option<HermesPath>,
                  deadline_s: Value| async {
        let near = Live::name(call, OPEN);
        let (scope, path) = store(&near, home).await?;
        if !path.is_some_and(|HermesPath { path }| path.exists()) {
            return Ok("absent".to_owned());
        }
        let admin = match except(near.part_of("", [scope]).await)? {
            Ok(admin) => admin,
            Err(error) => return Ok(format!("check-failed: {}", error.text())),
        };
        if admin.is_one_of(&[NO_ADMIN]).await? {
            return Ok("absent".to_owned());
        }
        let limit = json!({"deadline_s": deadline_s});
        admin.call_named("integrity_check", (), limit).await
    }),
    flow!(MODE, |call, path: HermesPath| async {
        let near = Live::name(call, OPEN);
        let read = async {
            let admin = near.part_of("", [&path]).await?;
            if admin.is_one_of(&[NO_ADMIN]).await? {
                return Ok(Value::Null);
            }
            admin.call("journal_mode", ()).await
        };
        match except(read.await)? {
            Ok(mode) => Ok(mode),
            Err(error) => {
                let text = "Could not read state.db journal mode";
                log_error(&near, MODULE, "debug", text, &error).await?;
                Ok::<_, HermesError>(Value::Null)
            }
        }
    }),
    flow!(
        "gateway.lifecycle_ledger:run_deferred_integrity_check",
        |call, home: Option<HermesPath>, deadline_s: Value| async {
            let near = Live::name(call, CHECK);
            let crash = Live::optional(call, "evidence");
            match except(check(&near, crash.as_ref(), home, deadline_s).await)? {
                Ok(verdict) => Ok(verdict),
                Err(error) => {
                    let text = "Deferred state.db integrity check failed";
                    log_error(&near, MODULE, "debug", text, &error).await?;
                    Ok::<_, HermesError>("check-failed: deferred scan raised".to_owned())
                }
            }
        }
    ),
];

/// The store of this home, and its file. Not each kind of store is a file.
async fn store<'a>(
    near: &Live<'a>,
    home: Option<HermesPath>,
) -> Step<(Live<'a>, Option<HermesPath>)> {
    let home = home_of(near, home).await?;
    let scope = near
        .other("persistence_assembly:profile_scope")
        .part_of_named("", (), json!({"home": home}))
        .await?;
    let path = near
        .function("persistence_assembly:store_location", [&scope])
        .await?;
    Ok((scope, path))
}

async fn home_of(near: &Live<'_>, home: Option<HermesPath>) -> Step<HermesPath> {
    match home {
        Some(home) => Ok(home),
        None => {
            near.function("gateway.lifecycle_ledger:_process_hermes_home", ())
                .await
        }
    }
}

/// `crash` is what is known about the end of the last gateway. It gets the result too.
async fn check(
    near: &Live<'_>,
    crash: Option<&Live<'_>>,
    home: Option<HermesPath>,
    limit: Value,
) -> Step<String> {
    let home = home_of(near, home).await?;
    let (_, path) = store(near, Some(home.clone())).await?;
    let mode = match &path {
        Some(file) if file.path.exists() => near.function(MODE, [file]).await?,
        _ => Value::from("wal"),
    };
    let verdict = if mode == "wal" {
        let about = json!({"home": home, "deadline_s": limit});
        near.other(CHECK).call_named("", (), about).await?
    } else {
        // The check would keep each other write to such a file waiting.
        let mode = mode.as_str().filter(|mode| !mode.is_empty());
        let mode = mode.unwrap_or("unknown");
        let path = path.map_or_else(PathBuf::new, |file| file.path);
        let path = path.display();
        tracing::warn!(
            "Previous gateway exit was unclean, but the state.db integrity check was skipped: {path} is a \
             rollback-journal store (journal_mode={mode}) and a background scan would block live writes. To check \
             it, stop the gateway and run: sqlite3 {path} 'PRAGMA quick_check'"
        );
        format!(
            "skipped: rollback-journal store (journal_mode={mode}), scan would block live writes"
        )
    };
    if !["ok", "absent"].contains(&&*verdict) && !verdict.starts_with("skipped:") {
        tracing::error!(
            "state.db FAILED integrity check after an unclean gateway exit: {verdict} — sessions may read as missing \
             until it is repaired. Run `hermes doctor`."
        );
    }
    let mut report = Map::new();
    report.insert("ts".to_owned(), now().into());
    report.insert("tag".to_owned(), "gateway.state_db_integrity".into());
    report.insert("deferred".to_owned(), true.into());
    report.insert("state_db_integrity".to_owned(), verdict.clone().into());
    let crash = match crash {
        Some(crash) if crash.is_one_of(&["builtins:dict"]).await? => Some(crash),
        _ => None,
    };
    if let Some(crash) = crash {
        let pid: Value = crash.call("get", ["prior_pid"]).await?;
        if !pid.is_null() {
            report.insert("prior_pid".to_owned(), pid);
        }
    }
    ledger::append(&home.path, &report);
    if let Some(crash) = crash {
        crash.put("", "state_db_integrity", &verdict).await?;
    }
    Ok(verdict)
}
