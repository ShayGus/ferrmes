//! Subscriptions are replaced with an atomic rename by the CLI. Keep
//! the last good snapshot if the new contents are not valid JSON.

use super::{
    LOG, WebhookRuntime, WebhookSettings,
    signature::sha256,
    value::{sorted, text},
};
use crate::{
    python::{os_error, strip},
    web_client::json::parse,
};
use serde_json::{Map, Value};
use std::{
    os::unix::fs::MetadataExt as _,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::fs;
use tracing::{debug, error, info};

pub(super) const FILE: &str = "webhook_subscriptions.json";

#[derive(PartialEq)]
struct Version {
    changed: (i64, i64),
    modified: (i64, i64),
    inode: u64,
    len: u64,
    digest: Option<String>,
}

#[derive(Default)]
pub(super) struct Routes {
    pub dynamic: Map<String, Value>,
    version: Option<Version>,
}

impl Routes {
    pub(super) async fn reload(
        &mut self,
        settings: &WebhookSettings,
        runtime: &dyn WebhookRuntime,
    ) {
        let path = settings.home.join(FILE);
        let report = |e: std::io::Error| {
            let reason = e.raw_os_error().map_or_else(
                || e.to_string(),
                |n| format!("{}: '{}'", os_error(n), path.display()),
            );
            error!(target:LOG,"[webhook] Failed to read dynamic routes: {reason}");
        };
        let stat = match fs::metadata(&path).await {
            Ok(metadata) => metadata,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                if !self.dynamic.is_empty() {
                    self.dynamic.clear();
                    debug!(target:LOG,"[webhook] Dynamic subscriptions file removed, cleared dynamic routes");
                }
                self.version = None;
                return;
            }
            Err(e) => {
                report(e);
                return;
            }
        };
        let mut version = Version {
            changed: (stat.ctime(), stat.ctime_nsec()),
            modified: (stat.mtime(), stat.mtime_nsec()),
            inode: stat.ino(),
            len: stat.len(),
            digest: None,
        };
        // File signatures can miss in-place edits on a coarse filesystem.
        // Compare the contents as well for the first two seconds. A program can set back the time of the last change of
        // the contents, but not the one of the file itself.
        let (seconds, rest) = version.modified.max(version.changed);
        let touched = Duration::new(
            seconds.try_into().unwrap_or(0),
            rest.try_into().unwrap_or(0),
        );
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        let recent = now.map_or(true, |now| now < touched + Duration::from_secs(2));
        if !recent && self.version.as_ref() == Some(&version) {
            return;
        }
        let contents = match fs::read(&path).await {
            Ok(data) => data,
            Err(e) => {
                report(e);
                return;
            }
        };
        if recent {
            version.digest = Some(sha256(&contents));
            if self.version.as_ref() == Some(&version) {
                return;
            }
        }
        self.version = Some(version);
        let parsed = std::str::from_utf8(&contents)
            .map_err(|e| crate::python::utf8_error(&contents, e))
            .and_then(|s| parse(s.strip_prefix('\u{feff}').unwrap_or(s)));
        let data = match parsed {
            Ok(Value::Object(data)) => data,
            Ok(_) => return,
            Err(e) => {
                error!(target:LOG,"[webhook] Failed to parse dynamic routes: {e}");
                return;
            }
        };
        self.dynamic = data
            .into_iter()
            .filter(|(key, route)| {
                route.is_object()
                    && !settings.routes.contains_key(key)
                    && settings.dynamic_allowed(key, route, runtime)
            })
            .collect();
        let names = self
            .dynamic
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(", ");
        info!(target:LOG,"[webhook] Reloaded {} dynamic route(s): {}",self.dynamic.len(),if names.is_empty(){"(none)"}else{&names});
    }

    pub(super) fn get<'a>(
        &'a self,
        settings: &'a WebhookSettings,
        name: &str,
    ) -> Option<&'a Value> {
        settings.routes.get(name).or_else(|| self.dynamic.get(name))
    }
}

pub(super) fn digest(route: &Value) -> String {
    sha256(sorted(route.clone(), true).as_bytes())
}

pub(super) fn toolsets(route: &Value) -> Option<Vec<String>> {
    Some(
        route["toolsets"]
            .as_array()?
            .iter()
            .map(|v| strip(&text(v)).to_owned())
            .filter(|s| !s.is_empty())
            .collect(),
    )
}

pub(super) fn allows(route: &Value, profile: Option<&str>) -> bool {
    let configured = match route.get("profile") {
        None => "default",
        Some(Value::String(name)) => strip(name),
        Some(_) => return false,
    };
    !configured.is_empty() && configured == profile.unwrap_or("default")
}
