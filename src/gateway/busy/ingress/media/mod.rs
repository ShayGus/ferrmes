//! The files that come with a message. The queue keeps its own copy of each file, under the check sum of its bytes, so
//! that a later change of the first file cannot change a turn.

pub(in crate::gateway::busy) mod admit;
pub(in crate::gateway::busy) mod capture;
mod files;
pub(in crate::gateway::busy) mod lease;
pub(in crate::gateway::busy) mod release;
pub(in crate::gateway::busy) mod retry;

use std::{
    io,
    path::{Path, PathBuf},
};

use serde_json::{Map, Value};
use tokio::task;

use crate::gateway::{
    busy::Step,
    commands::step::refusal,
    rules::{
        HermesError,
        live::Live,
        values::{Dict, HermesPath},
    },
};

/// The place of the message text in a row of the queue.
const TEXT_PART: &str = "native_text_v1";
/// The place of the files that a client sent with a message.
const FILES_PART: &str = "attachments_v1";

/// A name of the module `gateway.session_ingress_media`. A test of Hermes can replace it.
fn own<'a>(any: &Live<'a>, name: &str) -> Live<'a> {
    any.other(&format!("gateway.session_ingress_media:{name}"))
}

/// Work with files, away from the threads that must not wait.
async fn with_files<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Step<T> {
    let failed =
        |error: task::JoinError| HermesError::new("builtins:RuntimeError", error.to_string());
    task::spawn_blocking(work).await.map_err(failed)
}

/// The error of Python for a file. A file of a wrong kind is a `ValueError`.
fn file_error(error: &io::Error) -> HermesError {
    if error.kind() == io::ErrorKind::InvalidData {
        HermesError::new("builtins:ValueError", error.to_string())
    } else {
        HermesError::os(error)
    }
}

fn invalid() -> HermesError {
    refusal("invalid_params")
}

/// The folder of the kept files, without links.
async fn root_of(any: &Live<'_>) -> Step<PathBuf> {
    let root: HermesPath = own(any, "_media_root").call("", ()).await?;
    Ok(root.path)
}

/// A path as `Path(text)` writes it: without `//` and without `.`.
fn path_of(text: &str) -> PathBuf {
    Path::new(text).components().collect()
}

/// A field that is an object. An absent one is empty.
fn object<'a>(of: &'a Map<String, Value>, name: &str) -> Option<&'a Map<String, Value>> {
    of.get(name).and_then(Value::as_object)
}

/// The files in a part of a row.
fn files_in<'a>(payload: &'a Map<String, Value>, part: &str) -> &'a [Value] {
    let list = object(payload, part).and_then(|part| part.get("media"));
    list.and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

/// `reference[name]`, as text.
fn text_of<'a>(reference: &'a Value, name: &str) -> Option<&'a str> {
    reference.get(name).and_then(Value::as_str)
}

/// The row of the queue, as a plain object.
async fn payload_of(row: &Live<'_>) -> Step<Map<String, Value>> {
    let Dict(payload) = row.field("payload").await?;
    Ok(payload)
}
