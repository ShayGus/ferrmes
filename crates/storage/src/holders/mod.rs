//! The other programs that use the database.

#[cfg(test)]
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod cases;
#[cfg_attr(
    not(any(test, target_os = "linux")),
    expect(dead_code, reason = "Hermes looks for its own commands only on Linux")
)]
mod commands;
mod foreign;
mod locks;
mod orphans;

#[cfg(target_os = "macos")]
pub(crate) use commands::arguments;
#[cfg(test)]
pub(crate) use commands::can_be_hermes_on;
pub(crate) use commands::{command_line, describe, words};
pub(crate) use foreign::{
    Holder, count, deleted_log_holders, deleted_path, foreign_holders, holds_deleted_log,
    uses_deleted_log,
};
pub(crate) use locks::log_write_lock_holders;
pub(crate) use orphans::end_orphans;
