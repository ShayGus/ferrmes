//! The profiles that this gateway serves. Each one has its own database, its own queue and its own turns.

pub(super) mod close;
pub(super) mod end;
pub(super) mod homes;
pub(super) mod open;
pub(super) mod recover;
pub(super) mod stop;

use serde_json::Value;

use crate::gateway::{
    access::ask::{Done, must},
    rules::live::Live,
};

const MODULE: &str = "gateway.run_runtime";
const OWNERSHIP: &str = "gateway.runtime_ownership:process_ownership";
const REFUSAL: &str = "persistence.core.errors:AuthorityRefusal";

/// A function of `gateway/run_runtime.py`. A test of Hermes can replace it.
fn own<'a>(near: &Live<'a>, name: &str) -> Live<'a> {
    near.other(&format!("{MODULE}:{name}"))
}

/// `asyncio.ensure_future(work)`.
async fn start(work: Option<Live<'_>>) -> Done<Live<'_>> {
    let work = must(work)?;
    let start = work.other("asyncio:ensure_future");
    must(start.later("", [work]).await?)
}

/// `await task`, for its result.
async fn result_of(task: &Live<'_>) -> Done<Value> {
    let wait = "asyncio:wait_for";
    task.function(wait, (task, Value::Null)).await
}

/// All profiles that this gateway serves, as their `SessionAuthority`.
async fn owners<'a>(run: &Live<'a>) -> Done<Vec<Live<'a>>> {
    let all = own(run, "_authorities").part_of("", [run]).await?;
    all.items().await
}

/// The things in a field that can be missing.
async fn known_items<'a>(of: &Live<'a>, path: &str) -> Done<Vec<Live<'a>>> {
    match of.child(path).await? {
        Some(all) => all.items().await,
        None => Ok(Vec::new()),
    }
}

/// `with owner_scope(owner):`. The database, the settings and the keys are those of this profile.
async fn in_scope<T>(owner: &Live<'_>, work: impl Future<Output = Done<T>>) -> Done<T> {
    let scope = owner.other("gateway.session_authorities:owner_scope");
    scope.within("", [owner], work).await
}
