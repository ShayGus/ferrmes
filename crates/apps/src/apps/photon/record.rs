//! What a gateway writes about its helper program, so that another program of Hermes can send through it too, and the
//! errors of the helper program.

use std::{fs, path::Path};

use serde::de::IgnoredAny;
use serde_json::{Map, Value, json};

use super::{HERE, folder::gone};
use crate::{
    apps::kit::{fill, read_text},
    commands::step::{Step, except, is_a},
    python::{is_true, repr, str_of, whole_number},
    rules::{
        Rule,
        live::Live,
        macros::flow,
        values::{HermesPath, Plain, Tuple},
    },
};

/// A function of the module.
macro_rules! file {
    ($name:literal, |$near:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        flow!(
            concat!("plugins.platforms.photon.adapter:", $name),
            |call $(, $param: $type)*| async move {
                let $near = &Live::name(call, HERE);
                $work.await
            }
        )
    };
}

pub(super) const RULES: &[Rule] = &[
    file!("_runtime_record_path", |near| async {
        let home: HermesPath = near
            .function("hermes_constants:get_hermes_home", ())
            .await?;
        let name: String = own(near, "_RUNTIME_RECORD_NAME").field("").await?;
        Ok(HermesPath {
            path: home.path.join(name),
        })
    }),
    // Earlier versions kept the file there, and the agent can write in that folder.
    file!("_legacy_runtime_record_path", |near| async {
        let HermesPath { path } = place(near, "_runtime_record_path").await?;
        let name = path.file_name().unwrap_or_default();
        Ok(HermesPath {
            path: path.with_file_name("runtime").join(name),
        })
    }),
    file!("_current_runtime_record_path", |near| async {
        // Nobody reads the file at the old place.
        fs::remove_file(place(near, "_legacy_runtime_record_path").await?.path).ok();
        place(near, "_runtime_record_path").await
    }),
    file!(
        "_write_runtime_record",
        |near, port: Value, token: Value, pid: Value| async {
            let work = async {
                let path = place(near, "_current_runtime_record_path").await?;
                let record = json!({"port": port, "token": token, "pid": pid});
                let named = json!({"indent": null, "mode": 0o600});
                let write = own(near, "atomic_json_write");
                write
                    .call_named::<IgnoredAny>("", (path, record), named)
                    .await
            };
            if let Err(error) = except(work.await)? {
                tracing::warn!(
                    "[photon] failed to write sidecar runtime record: {}",
                    error.text()
                );
            }
            Ok(())
        }
    ),
    file!("_read_runtime_record", |near| async {
        let path = place(near, "_current_runtime_record_path").await?.path;
        Ok(read(&path).map(|record| Plain(record.into())))
    }),
    file!("_delete_runtime_record", |near| async {
        for name in ["_runtime_record_path", "_legacy_runtime_record_path"] {
            // The next start writes a new one.
            gone(fs::remove_file(place(near, name).await?.path)).ok();
        }
        Ok(())
    }),
    file!("_sidecar_pid_alive", |near, pid: Value| async {
        runs(near, &pid).await
    }),
    file!("_standalone_token_from_record", |near, port: Value| async {
        let record: Option<Plain> = own(near, "_read_runtime_record").call("", ()).await?;
        let record = record.map(|Plain(record)| record).unwrap_or_default();
        let mut hint = String::new();
        if let Some(token) = record.get("token").filter(|token| is_true(token)) {
            let pid = record.get("pid").unwrap_or(&Value::Null);
            if own(near, "_sidecar_pid_alive").call("", [pid]).await? {
                let args = (record.get("port"), &port);
                let port: Value = own(near, "_coerce_port").call("", args).await?;
                let items = (json!(str_of(token)), port, String::new());
                return Ok(Tuple { items });
            }
            hint = format!(
                " A stale sidecar runtime record was found (pid {} is not running) — the gateway appears to be down.",
                str_of(pid)
            );
        }
        let name: String = own(near, "_RUNTIME_RECORD_NAME").field("").await?;
        let why = format!(
            "Photon standalone send requires a running sidecar. Start the Hermes gateway (which spawns the sidecar and \
             records its address in <hermes-home>/{name}), or set PHOTON_SIDECAR_TOKEN in this process's \
             environment.{hint}"
        );
        let items = (Value::Null, port, why);
        Ok(Tuple { items })
    }),
    flow!(
        "plugins.platforms.photon.adapter:PhotonSidecarStartupError.__init__",
        |call, message: Value, code: Value, retryable: Value| async {
            let this = Live::argument(call, "self");
            fill(&this, json!({"code": code, "retryable": retryable})).await?;
            say(&this, &str_of(&message)).await
        }
    ),
    flow!(
        "plugins.platforms.photon.adapter:PhotonSidecarError.__init__",
        |call,
         path: Value,
         status_code: Value,
         error: Value,
         error_class: Value,
         retryable: Value| async {
            let this = Live::argument(call, "self");
            let text = format!(
                "Photon sidecar {} returned {} ({}, retryable={}): {}",
                str_of(&path),
                str_of(&status_code),
                str_of(&error_class),
                repr(&retryable),
                str_of(&error)
            );
            let fields = json!({
                "path": path, "status_code": status_code, "error": error, "error_class": error_class,
                "retryable": retryable,
            });
            fill(&this, fields).await?;
            say(&this, &text).await
        }
    ),
];

/// Gives a new error its text.
async fn say(error: &Live<'_>, text: &str) -> Step<()> {
    let base = error.other("builtins:RuntimeError.__init__");
    base.call("", (error, text)).await
}

pub(super) fn own<'a>(near: &Live<'a>, name: &str) -> Live<'a> {
    near.other(&format!("{HERE}{name}"))
}

async fn place(near: &Live<'_>, name: &str) -> Step<HermesPath> {
    own(near, name).call("", ()).await
}

fn read(path: &Path) -> Option<Map<String, Value>> {
    serde_json::from_str(&read_text(path).ok()?).ok()
}

/// Whether the program with this number runs, as good as this computer can say it.
async fn runs(near: &Live<'_>, pid: &Value) -> Step<bool> {
    let Some(pid) = whole_number(pid).filter(|pid| *pid > 0) else {
        return Ok(false);
    };
    let ask = near.function::<Value>("gateway.status:_pid_exists", [pid]);
    if let Ok(runs) = except(ask.await)? {
        return Ok(is_true(&runs));
    }
    if own(near, "os.name").field::<String>("").await? != "posix" {
        // There, this question would end the program.
        return Ok(true);
    }
    match own(near, "os.kill").call::<IgnoredAny>("", (pid, 0)).await {
        Err(error) if is_a(near, &error, &["builtins:PermissionError"]).await? => Ok(true),
        Err(error) if is_a(near, &error, &["builtins:OSError"]).await? => Ok(false),
        done => done.map(|_| true),
    }
}
