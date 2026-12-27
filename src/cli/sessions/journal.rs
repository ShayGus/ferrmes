//! `hermes sessions set-journal-mode`, as in `hermes_cli/sessions_cmd_journal_mode.py`.

use ferrmes_storage::{Journal, JournalError, StoreAdmin};

use super::Arguments;
use crate::gateway::CommandHome;

pub(super) fn run(home: &CommandHome, arguments: &Arguments) -> u8 {
    let target = if arguments.word.as_deref() == Some("delete") {
        Journal::Delete
    } else {
        Journal::WriteAheadLog
    };
    let path = match arguments.path("--db") {
        Some(path) if !path.as_os_str().is_empty() => super::python_path(&path),
        _ => home.store_path(),
    };
    if !path.exists() {
        println!("No database at {} (nothing to convert).", path.display());
        return 1;
    }
    let admin = match StoreAdmin::new(path.clone(), home.options.clone()) {
        Ok(admin) => admin,
        Err(error) => return super::fail(&error),
    };
    let path = path.display();
    match admin.set_journal(target, arguments.has("--force")) {
        Err(JournalError::Refused(reason)) => {
            println!("✗ {reason}");
            return 1;
        }
        Err(JournalError::Unexpected(error)) => {
            eprintln!("Error: {error}");
            return 1;
        }
        Ok(before) if before == target => {
            println!("✓ {path} is already journal_mode={target}.");
        }
        Ok(before) => {
            println!("✓ {path}: journal_mode {before} → {target} (header verified).");
            let configured = home.options.database.configured_journal();
            if configured != target.to_string() {
                println!(
                    "  Note: config.yaml has database.journal_mode: {configured} — the next open would switch the \
                     file back. Set `database.journal_mode: {target}` in config.yaml to keep it."
                );
            }
        }
    }
    0
}
