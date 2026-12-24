//! Where the bridge to WhatsApp is, and which version of WhatsApp it shows to the servers.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::LazyLock,
};

use rustix::fs::Access;
use serde_json::{Value, json};

use crate::gateway::{
    commands::step::{Step, except, is_a},
    pattern::Pattern,
    python::{quoted, strip},
    rules::{
        Answer, HermesError, Rule,
        live::Live,
        macros::{flow, for_python},
        values::{AnyPath, HermesPath, Object, members, to_text},
    },
};

const VARIABLE: &str = "WHATSAPP_WEB_VERSION";
const BRIDGE: &str = "scripts/whatsapp-bridge";

pub(in crate::gateway) const RULES: &[Rule] = &[
    flow!(
        "gateway.platforms.whatsapp_common:locate_whatsapp_bridge_dir",
        |call, project_root: Option<AnyPath>| async {
            let near = Live::name(call, MODULE);
            let places = Places::of(&near, project_root).await?;
            let can_write = rustix::fs::access(&places.installed, Access::WRITE_OK).is_ok();
            let is_installed = can_write || !places.copy.exists();
            Ok(path(if !places.is_sealed && is_installed {
                places.installed
            } else {
                places.copy
            }))
        }
    )
    .alone(),
    Rule::plain(
        "gateway.platforms.whatsapp_common:whatsapp_web_version",
        &[],
        |call| match version(&call.get("value")?) {
            Err(error) if error.is(NOT_WRITTEN) => None,
            version => Some(Answer::result(version.map(Value::from))),
        },
    ),
    flow!(
        "gateway.platforms.whatsapp_common:apply_web_version_env",
        |call, value: Value| async {
            let env = Live::argument(call, "env");
            set_version(&env, &value).await?;
            Ok(Object::argument("env"))
        }
    ),
    flow!(
        "gateway.platforms.whatsapp_common:resolve_whatsapp_bridge_dir",
        |call| async { folder(&Live::name(call, MODULE)).await.map(path) }
    )
    .alone(),
];

const MODULE: &str = "gateway.platforms.whatsapp_common:logger";
const NOT_WRITTEN: &str = "ferrmes:for_python";

static VERSION: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"[0-9]+\.[0-9]+\.[0-9]+", ""));

fn path(path: PathBuf) -> HermesPath {
    HermesPath { path }
}

/// The version that the owner gives in the settings. An empty text means that the bridge finds it out.
///
/// It is `major.minor.revision` or a list of these three numbers. The bridge has the same rule. With a wrong version
/// WhatsApp only says 405 again and again, so the error says here what to repair.
pub(in crate::gateway) fn version(value: &Value) -> Step<String> {
    let text = if value.is_null() {
        return Ok(String::new());
    } else if let Some(parts) = members(value) {
        let numbers = parts
            .iter()
            .map(|part| part.is_i64().then(|| part.to_string()));
        match numbers.collect::<Option<Vec<_>>>() {
            Some(numbers) => numbers.join("."),
            None => return Err(for_python()),
        }
    } else {
        strip(&to_text(value).ok_or_else(for_python)?).to_owned()
    };
    let is_right = || {
        let mut parts = text.split('.');
        VERSION.fits(&text).is_some() && parts.all(|part| part.parse::<u32>().is_ok())
    };
    if text.is_empty() || is_right() {
        return Ok(text);
    }
    Err(HermesError::new(
        "builtins:ValueError",
        format!(
            "whatsapp.web_version must be three dot-separated numbers such as 2.3000.1023456789; got {}. Fix it in \
             config.yaml, or remove it to use automatic version resolution.",
            quoted(&text)
        ),
    ))
}

/// Puts the version into the variables of the bridge, or takes an old one away.
pub(in crate::gateway) async fn set_version(env: &Live<'_>, value: &Value) -> Step<()> {
    let version = version(value)?;
    if version.is_empty() {
        env.call::<Value>("pop", (VARIABLE, ())).await?;
        return Ok(());
    }
    env.put("", VARIABLE, version).await
}

/// The two folders that can have the bridge.
struct Places {
    installed: PathBuf,
    /// In the home of Hermes.
    copy: PathBuf,
    /// Whether the program is a package for the desktop that nobody may change.
    is_sealed: bool,
}

impl Places {
    async fn of(near: &Live<'_>, root: Option<AnyPath>) -> Step<Self> {
        let AnyPath(root) = match root {
            Some(root) => root,
            None => {
                near.function("hermes_cli._startup_fast:project_root_str", ())
                    .await?
            }
        };
        let home: HermesPath = near
            .function("hermes_constants:get_hermes_home", ())
            .await?;
        let given = HermesPath { path: root };
        let is_sealed = near
            .function("hermes_cli.steward:is_bundled_payload", [&given])
            .await?;
        Ok(Self {
            installed: given.path.join(BRIDGE),
            copy: home.path.join(BRIDGE),
            is_sealed,
        })
    }
}

/// The folder with the bridge. When nobody can write in the installed one, the home gets a copy of it, and `npm`
/// installs its packages there.
async fn folder(near: &Live<'_>) -> Step<PathBuf> {
    let places = Places::of(near, None).await?;
    if !places.is_sealed && can_write(&places.installed) {
        return Ok(places.installed);
    }
    let copy_all = near.other("shutil:copytree");
    let [from, to] =
        [&places.installed, &places.copy].map(|path| HermesPath { path: path.clone() });
    if places.copy.exists() {
        // An old copy would start an old bridge after an update. The packages belong to the copy itself.
        let ignored = near
            .other("shutil:ignore_patterns")
            .part_of("", ["node_modules"])
            .await?;
        let named = json!({"dirs_exist_ok": true, "ignore": ignored});
        match copy_all.call_named::<Value>("", (from, to), named).await {
            Err(error) if !is_a(near, &error, &["builtins:OSError", "shutil:Error"]).await? => {
                return Err(error);
            }
            _ => return Ok(places.copy),
        }
    }
    let copied = async {
        let parent = to
            .path
            .parent()
            .map(|path| HermesPath { path: path.into() });
        near.function::<Value>("hermes_constants:mkdir_under_hermes_home", [parent])
            .await?;
        let named = json!({"dirs_exist_ok": false});
        copy_all.call_named::<Value>("", (&from, &to), named).await
    };
    match except(copied.await)? {
        Ok(_) => Ok(places.copy),
        Err(error) if places.is_sealed => Err(HermesError::new(
            "gateway.platforms.whatsapp_common:WhatsAppBridgeUnavailable",
            format!(
                "Cannot copy the WhatsApp bridge out of the desktop app into {}: {}",
                places.copy.display(),
                error.text()
            ),
        )
        .because(&error)),
        Err(_) => Ok(places.installed),
    }
}

/// Makes an empty file for a moment. The rights alone do not say it on each disk.
fn can_write(folder: &Path) -> bool {
    let file = folder.join(".write_test");
    let made = fs::OpenOptions::new().create(true).append(true).open(&file);
    made.is_ok() && fs::remove_file(&file).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_has_three_numbers() {
        for (value, expected) in [
            (json!(null), Some("")),
            (json!(" 2.3000.1 "), Some("2.3000.1")),
            (json!([2, 3000, 1]), Some("2.3000.1")),
            (json!("2.3000"), None),
            (json!("2.3000.4294967296"), None),
            (json!(2.3), None),
        ] {
            assert_eq!(version(&value).ok().as_deref(), expected, "{value}");
        }
    }
}
