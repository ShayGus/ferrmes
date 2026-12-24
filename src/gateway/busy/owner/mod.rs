//! The one owner of the chats of a profile, `SessionAuthority` of Hermes. It takes each message into the queue, starts
//! the turns one after the other, and tells the clients what happens.

pub(super) mod admit;
pub(super) mod drain;
pub(super) mod end;
pub(super) mod gate;
pub(super) mod join;
pub(super) mod publish;
pub(super) mod start;
pub(super) mod state;
pub(super) mod stop;

use serde::Serialize;
use serde_json::Value;

use super::{Step, made};
use crate::gateway::rules::live::Live;

const REFUSED: &[&str] = &["persistence.core.errors:AuthorityRefusal"];

/// The name of a chat of this profile, `SessionRef`.
async fn near_of<'a>(owner: &Live<'a>, id: &Value) -> Step<Live<'a>> {
    let known = (owner.field::<Value>("profile_id").await?, id);
    let class = owner.other("gateway.session_contract:SessionRef");
    class.part_of("", known).await
}

/// The state of a chat that must be open.
async fn open_chat<'a>(owner: &Live<'a>, id: &Value) -> Step<Live<'a>> {
    owner.part_of("sessions.__getitem__", [id]).await
}

/// Brings a chat back that was put away because nothing happened in it.
async fn bring_back(owner: &Live<'_>, id: &Value) -> Step<()> {
    let restore = "gateway.session_retirement:restore_retired";
    owner
        .function::<Value>(restore, (owner, id))
        .await
        .map(drop)
}

/// A row of the queue as a dictionary, `admission_row`.
async fn row_of<'a>(record: &Live<'a>) -> Step<Live<'a>> {
    let read = record.other("gateway.session_authority:admission_row");
    read.part_of("", [record]).await
}

/// The row of a message in the database, as a dictionary.
async fn admitted_row<'a>(store: &Live<'a>, id: &Value) -> Step<Option<Live<'a>>> {
    let named = serde_json::json!({"admission_id": id});
    match store.make_named("aio.admissions.get", (), named).await? {
        Some(record) => row_of(&record).await.map(Some),
        None => Ok(None),
    }
}

/// `tracked_write` of Hermes. The result stays in Python.
async fn written<'a>(
    owner: &Live<'a>,
    write: impl Serialize,
    named: Value,
) -> Step<Option<Live<'a>>> {
    let run = owner.other("gateway.session_authority:tracked_write");
    run.make_named("", (owner, write), named).await
}

/// The rows of the queue as dictionaries.
async fn rows_of<'a>(records: &Live<'a>) -> Step<Live<'a>> {
    let read = records.other("gateway.session_authority:admission_row");
    let rows = records.other("builtins:list");
    rows.part_of("", [made("builtins:map", &(read, records))])
        .await
}

/// A field of the module `gateway.session_authority`. A test can put another value there.
async fn setting(any: &Live<'_>, name: &str) -> Step<f64> {
    let setting = any.other(&format!("gateway.session_authority:{name}"));
    setting.call("__float__", ()).await
}

/// Gives the caller that waits for this message an error, when it still waits.
async fn release(owner: &Live<'_>, id: &Value, reason: &str) -> Step<()> {
    if let Some(waiter) = owner.later("waiters.pop", (id, Value::Null)).await?
        && !waiter.call::<bool>("done", ()).await?
    {
        let error = made(REFUSED[0], &[reason]);
        waiter.call::<()>("set_exception", [error]).await?;
    }
    Ok(())
}
