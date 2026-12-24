//! The small files in which the clock of the timed jobs says that it works. `hermes cron status` reads them.

use std::fs;

use ferrmes_access::access::ask::{Done, ask, except};
use ferrmes_base::{python, rules::live::Live};
use serde_json::json;

use super::{files::read_text, store::Store};

const HEARTBEAT: &str = "ticker_heartbeat";
const SUCCESS: &str = "ticker_last_success";
const ERROR: &str = "ticker_last_error";

async fn now(near: &Live<'_>) -> Done<f64> {
    ask(near, "time:time", json!([])).await
}

/// `record_ticker_heartbeat(success)`.
pub async fn beat(near: &Live<'_>, is_success: bool) -> Done<()> {
    let store = Store::open(near).await?;
    let pid: i64 = ask(near, "os:getpid", json!([])).await?;
    let text = format!("{} {pid}", python::float_text(now(near).await?));
    store.write_marker(HEARTBEAT, &text).await?;
    if is_success {
        let text = python::float_text(now(near).await?);
        store.write_marker(SUCCESS, &text).await?;
    }
    Ok(())
}

/// `_read_marker_fields(name)`.
async fn fields(near: &Live<'_>, name: &str) -> Done<Vec<String>> {
    let Ok(store) = except(Store::open(near).await)? else {
        return Ok(Vec::new());
    };
    let text = read_text(&store.paths.folder.join(name)).unwrap_or_default();
    Ok(python::words(&text).map(str::to_owned).collect())
}

/// `_epoch_file_age(name)`: how many seconds ago the clock wrote the file.
async fn age(near: &Live<'_>, name: &str) -> Done<Option<f64>> {
    let fields = fields(near, name).await?;
    let time = fields.first().and_then(|text| python::number(&json!(text)));
    match time {
        Some(time) => Ok(Some((now(near).await? - time).max(0.0))),
        None => Ok(None),
    }
}

/// `get_ticker_heartbeat_age()`.
pub async fn heartbeat_age(near: &Live<'_>) -> Done<Option<f64>> {
    age(near, HEARTBEAT).await
}

/// `get_ticker_success_age()`.
pub async fn success_age(near: &Live<'_>) -> Done<Option<f64>> {
    age(near, SUCCESS).await
}

/// `ticker_heartbeat_writer_alive()`: whether the program that wrote the file still runs.
pub async fn is_writer_alive(near: &Live<'_>) -> Done<bool> {
    let fields = fields(near, HEARTBEAT).await?;
    let Some(pid) = fields.get(1).and_then(|text| python::integer(text)) else {
        return Ok(false);
    };
    let alive = "hermes_cli._subprocess_compat:pid_exists_stdlib";
    Ok(except(ask(near, alive, json!([pid])).await)?.unwrap_or(false))
}

/// `record_ticker_error(message)`.
pub async fn record_error(near: &Live<'_>, message: &str) -> Done<()> {
    let time = python::float_text(now(near).await?);
    let text = format!("{time}\n{}\n", python::strip(message));
    Store::open(near).await?.write_marker(ERROR, &text).await
}

/// `clear_ticker_error()`.
pub async fn clear_error(near: &Live<'_>) -> Done<()> {
    let store = Store::open(near).await?;
    // No file is no error.
    fs::remove_file(store.paths.folder.join(ERROR)).ok();
    Ok(())
}

/// `get_ticker_last_error()`.
pub async fn last_error(near: &Live<'_>) -> Done<Option<String>> {
    let Ok(store) = except(Store::open(near).await)? else {
        return Ok(None);
    };
    let text = read_text(&store.paths.folder.join(ERROR)).unwrap_or_default();
    let Some((_, message)) = text.split_once('\n') else {
        return Ok(None);
    };
    let message = python::strip(message);
    Ok((!message.is_empty()).then(|| message.to_owned()))
}
