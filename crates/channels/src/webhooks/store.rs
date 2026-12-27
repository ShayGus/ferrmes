//! The CLI and MCP cursor updates must take the same advisory file lock.
//! Publishing by rename lets a reader use a read-only profile.

use super::{
    receipts::publish,
    routes::FILE,
    value::{equal, pretty},
};
use crate::web_client::json::parse;
use serde_json::{Map, Value};
use std::{
    fs::{self, File, OpenOptions},
    io,
    path::Path,
};

pub(super) fn object(path: &Path) -> Map<String, Value> {
    // Hermes treats a missing, unreadable or malformed snapshot as empty.
    match fs::read_to_string(path)
        .ok()
        .and_then(|s| parse(s.strip_prefix('\u{feff}').unwrap_or(&s)).ok())
    {
        Some(Value::Object(obj)) => obj,
        _ => Map::new(),
    }
}

pub(super) fn lock(home: &Path) -> io::Result<File> {
    ferrmes_storage::make_profile_dir(home, Some(home)).map_err(|error| match error {
        ferrmes_storage::StoreError::File { source, .. } => source,
        error => io::Error::other(error),
    })?;
    let file = OpenOptions::new()
        .read(true)
        .append(true)
        .create(true)
        .open(home.join(".webhook_subscriptions.lock"))?;
    file.lock()?;
    Ok(file)
}

pub(super) fn replace(
    home: &Path,
    name: &str,
    mut route: Value,
    expected: Option<&Value>,
) -> io::Result<Value> {
    let _lock = lock(home)?;
    let path = home.join(FILE);
    let mut routes = object(&path);
    let current = routes.get(name);
    // A null record and a missing record are different snapshots.
    let matches = match (current, expected) {
        (None, None) => true,
        (Some(a), Some(b)) => equal(a, b),
        _ => false,
    };
    if !matches {
        return Err(io::Error::other(format!(
            "Webhook subscription '{name}' changed concurrently; retry the operation."
        )));
    }
    if current.is_some_and(|record| record["enabled"] == false) {
        route["enabled"] = Value::Bool(false);
    }
    routes.insert(name.to_owned(), route);
    let mut snapshot = Value::Object(routes);
    publish(&path, &pretty(&snapshot, false))?;
    Ok(snapshot[name].take())
}

pub(super) fn remove(home: &Path, name: &str) -> io::Result<bool> {
    let _lock = lock(home)?;
    let path = home.join(FILE);
    let mut routes = object(&path);
    if routes.shift_remove(name).is_none() {
        return Ok(false);
    }
    publish(&path, &pretty(&Value::Object(routes), false))?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::{os::unix::fs::PermissionsExt as _, thread};
    use tempfile::tempdir;

    #[test]
    fn stale_update_cannot_recreate_or_enable_a_route() {
        let dir = tempdir().unwrap();
        let home = dir.path();
        let path = home.join(FILE);
        let old = json!({"enabled": true});
        replace(home, "daily", old.clone(), None).unwrap();
        let disabled = json!({"enabled": false});
        replace(home, "daily", disabled.clone(), Some(&old)).unwrap();
        let stale = || replace(home, "daily", json!({}), Some(&old));
        assert_eq!(
            stale().unwrap_err().to_string(),
            "Webhook subscription 'daily' changed concurrently; retry the operation."
        );
        replace(
            home,
            "daily",
            json!({"description":"edited"}),
            Some(&disabled),
        )
        .unwrap();
        assert_eq!(
            object(&path)["daily"],
            json!({"description":"edited","enabled":false})
        );
        assert!(remove(home, "daily").unwrap());
        assert!(stale().is_err());
        assert!(!remove(home, "daily").unwrap());
        assert!(object(&path).is_empty());
        assert_eq!(
            fs::metadata(path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }

    #[test]
    fn concurrent_writers_merge_distinct_route_names() {
        let dir = tempdir().unwrap();
        let home = dir.path();
        thread::scope(|s| {
            for index in 0..8 {
                s.spawn(move || {
                    replace(home, &index.to_string(), json!({"n":index}), None).unwrap();
                });
            }
        });
        let routes = object(&home.join(FILE));
        assert_eq!(routes.len(), 8);
        for (name, route) in routes {
            assert_eq!(name, route["n"].to_string());
        }
    }

    #[test]
    fn read_only_snapshot_tolerates_bom_and_distinguishes_null() {
        let dir = tempdir().unwrap();
        let home = dir.path();
        let path = home.join(FILE);
        fs::write(&path, "\u{feff}{\"r\":null}").unwrap();
        assert_eq!(object(&path).get("r"), Some(&Value::Null));
        assert!(!home.join(".webhook_subscriptions.lock").exists());
        assert!(replace(home, "r", json!({}), None).is_err());
        replace(home, "r", json!({}), Some(&Value::Null)).unwrap();
        assert_eq!(object(&path)["r"], json!({}));
    }
}
