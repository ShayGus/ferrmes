//! `hermes sessions repair`.

use ferrmes_storage::{Health, StoreAdmin};

use super::Arguments;
use crate::gateway::CommandHome;

pub(super) fn run(home: &CommandHome, arguments: &Arguments) -> u8 {
    let path = home.store_path();
    if !path.exists() {
        println!(
            "No session database at {} (nothing to repair).",
            path.display()
        );
        return 0;
    }
    let path = path.display();
    let admin = match home.admin() {
        Ok(admin) => admin,
        Err(error) => return super::fail(&error),
    };
    let damage = match admin.health() {
        Ok(Health::Damaged(reason)) => Some(reason),
        Ok(Health::Unknown(reason)) => {
            println!("✗ Could not check {path}: {reason}");
            return 1;
        }
        Ok(Health::Works | Health::Skipped) => None,
        Err(error) => return super::fail(&error),
    };
    let is_damaged = damage.is_some();
    let missing = match damage {
        Some(damage) => Some(damage),
        // The file works, but an older Hermes made it.
        None => match admin.missing_part() {
            Ok(missing) => missing,
            Err(error) => {
                println!("✗ Could not check session schema: {error}");
                return 1;
            }
        },
    };
    let Some(reason) = missing else {
        println!("✓ {path} opens cleanly — no repair needed.");
        return 0;
    };
    println!("✗ {path} does not open cleanly: {reason}");
    if arguments.has("--check-only") {
        return 1;
    }
    println!("Repairing (a backup copy is made first)…");
    let with_backup = !arguments.has("--no-backup");
    let repair = if is_damaged {
        admin.repair(with_backup)
    } else {
        admin.add_missing_parts(with_backup)
    };
    let backup = repair.backup.as_deref().map(std::path::Path::display);
    let error = match repair.outcome {
        Ok(strategy) => {
            if let Some(backup) = backup {
                println!("  backup: {backup}");
            }
            println!("  strategy: {strategy}");
            match admin.session_count() {
                Ok(count) => println!("✓ Repaired — {count} sessions recovered."),
                Err(_) => println!("✓ Repaired."),
            }
            return 0;
        }
        Err(error) => error,
    };
    println!("✗ Repair failed: {error}");
    if let Some(backup) = &backup {
        println!("  A backup is preserved at: {backup}");
    }
    if is_damaged {
        show_recovery(&admin, backup.map(|backup| backup.to_string()));
    }
    1
}

/// Without it, the person has a damaged file and no next step.
fn show_recovery(admin: &StoreAdmin, backup: Option<String>) {
    let source = backup.unwrap_or_else(|| admin.path().display().to_string());
    println!(
        "  Keep state.db and the backup; do not delete them.\n\
         \n  Next step — offline recovery (never modifies the source):\n\
         \x20   ferrmes sessions recover --source {source} \\\n\
         \x20       --inspect-only\n\
         \x20 If that reports the data is recoverable, rebuild it into\n\
         \x20 a NEW database (the active one is left untouched):\n\
         \x20   ferrmes sessions recover --source {source} \\\n\
         \x20       --output recovered-state.db"
    );
}
