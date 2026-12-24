//! Which files must stay for now: a message that is not in the queue yet uses them.
//!
//! The tables are those of the Python module, because parts of Hermes that are still Python use them too.

use std::path::Path;

use serde_json::{Value, json};

use super::own;
use crate::{
    busy::Step,
    delivery::objects::in_thread,
    rules::{Rule, live::Live, macros::flow, values::Dict},
};

pub(in crate::busy) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_ingress_media:_touch",
        |call, path: String| async { touch(&Live::argument(call, "path"), &path).await }
    ),
    flow!(
        "gateway.session_ingress_media:drop_capture_lease",
        |call| async {
            let near = Live::name(call, "gateway.session_ingress_media:_lease_scope");
            let held = match Live::optional(call, "scope") {
                Some(scope) => Some(scope),
                None => near.make("get", ()).await?,
            };
            let Some(held) = held else {
                return Ok(());
            };
            let mut names: Vec<String> = held.function("builtins:list", [&held]).await?;
            if names.is_empty() {
                return Ok(());
            }
            if let Some(paths) = Live::optional(call, "paths") {
                let paths: Vec<String> = paths.function("builtins:list", [&paths]).await?;
                names.retain(|name| paths.contains(name));
            }
            let work = async {
                let leases = own(&near, "_leases");
                for name in names {
                    held.call::<()>("remove", [&name]).await?;
                    touch(&near, &name).await?;
                    let left = leases.call::<i64>("__getitem__", [&name]).await? - 1;
                    if left > 0 {
                        leases.put("", name, left).await?;
                    } else {
                        leases.call::<()>("__delitem__", [name]).await?;
                    }
                }
                Ok(())
            };
            own(&near, "_lease_lock").hold("", work).await
        }
    )
    .keeps(&["scope", "paths"]),
    flow!(
        "gateway.session_ingress_media:hold_unadmitted_media",
        |call| async {
            let near = Live::name(call, "gateway.session_ingress_media:_holds");
            // The caller can give the paths one after the other.
            let paths = [near.given("paths")];
            let paths: Vec<Value> = near.function("builtins:list", paths).await?;
            let now = now(&near, call.get("now").flatten()).await?;
            let end = now + most_age(&near).await?;
            let work = async {
                let Dict(known) = near.field("").await?;
                let until = |name: &str| known.get(name).and_then(Value::as_f64);
                for name in known
                    .keys()
                    .filter(|name| until(name).is_some_and(|end| end <= now))
                {
                    near.call::<()>("__delitem__", [name]).await?;
                }
                for path in &paths {
                    let path = name_of(path);
                    let old = until(&path).filter(|end| *end > now).unwrap_or_default();
                    near.put("", &path, old.max(end)).await?;
                    touch(&near, &path).await?;
                }
                Ok(())
            };
            own(&near, "_lease_lock").hold("", work).await
        }
    ),
    flow!(
        "gateway.session_ingress_media:_held_unadmitted",
        |call, path: String| async { is_held(&Live::argument(call, "path"), &path).await }
    ),
    flow!(
        "gateway.session_ingress_media:abandon_capture",
        |call| async {
            let Some(scope) = Live::optional(call, "scope") else {
                return Ok(());
            };
            if scope.child("authority").await?.is_none() || scope.is_on("abandoned").await? {
                return Ok(());
            }
            scope.set("abandoned", true).await?;
            own(&scope, "release_abandoned_capture")
                .call::<Value>("", [&scope])
                .await
                .map(drop)
        }
    )
    .keeps(&["scope"]),
    flow!(
        "gateway.session_ingress_media:release_abandoned_capture",
        |call| async {
            let scope = Live::argument(call, "scope");
            let Some(owner) = scope.child("authority").await? else {
                return Ok(());
            };
            let named = json!({"scope": scope});
            own(&scope, "drop_capture_lease")
                .call_named::<Value>("", (), named)
                .await?;
            let mut names: Vec<String> = scope.field("all_paths").await?;
            names.sort_unstable();
            names.dedup();
            if names.is_empty() {
                return Ok(());
            }
            let files: Vec<_> = names.iter().map(|name| reference(name)).collect();
            let store = "gateway.session_persistence:authority_persistence";
            let store = scope.made_by(store, [owner]).await?;
            let release = "gateway.session_ingress_media:release_unheld_media";
            in_thread::<Value>(call, release, json!([store, files]))
                .await
                .map(drop)
        }
    )
    .keeps(&["scope"]),
];

/// A path as the caller gave it: a text or a `Path`.
pub(super) fn name_of(path: &Value) -> String {
    let path = path.get("$path").unwrap_or(path);
    path.as_str().unwrap_or_default().to_owned()
}

/// The place and the check sum of a kept file. The name of its folder is the check sum.
pub(super) fn reference(path: &str) -> Value {
    let sum = Path::new(path)
        .parent()
        .and_then(Path::file_name)
        .unwrap_or_default();
    json!({"path": path, "sha256": sum.to_string_lossy()})
}

/// The time now, or the time that the caller gave.
pub(super) async fn now(near: &Live<'_>, given: Option<f64>) -> Step<f64> {
    match given {
        Some(now) => Ok(now),
        None => near.function("time:time", ()).await,
    }
}

/// The age, in seconds, at which a file can go.
pub(super) async fn most_age(near: &Live<'_>) -> Step<f64> {
    let hours = near.other("agent.provider_media:MEDIA_CACHE_MAX_AGE_HOURS");
    Ok(hours.field::<f64>("").await? * 3600.0)
}

/// Tells each release that runs now that a message uses this file.
pub(super) async fn touch(near: &Live<'_>, path: &str) -> Step<()> {
    let running = own(near, "_releases");
    let running: Vec<Value> = running.function("builtins:list", [&running]).await?;
    for id in running {
        let touched = own(near, "_releases").part_of("__getitem__", [id]).await?;
        touched.call::<()>("add", [path]).await?;
    }
    Ok(())
}

/// Whether a part of Hermes without a place in the queue can still read this file.
pub(super) async fn is_held(near: &Live<'_>, path: &str) -> Step<bool> {
    let end: f64 = own(near, "_holds").call("get", (path, 0)).await?;
    Ok(end > now(near, None).await?)
}

/// Whether a release must leave this file.
pub(super) async fn is_in_use(near: &Live<'_>, touched: &Live<'_>, path: &str) -> Step<bool> {
    let contains = async |table: &Live<'_>| table.call::<bool>("__contains__", [path]).await;
    Ok(contains(&own(near, "_leases")).await?
        || contains(touched).await?
        || own(near, "_held_unadmitted").call("", [path]).await?)
}

/// An empty `set()` in Python.
pub(super) async fn new_set<'a>(near: &Live<'a>) -> Step<Live<'a>> {
    near.other("builtins:set").part_of("", ()).await
}
