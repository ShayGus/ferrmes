//! `hermes sessions clean-markers`.

use ferrmes_storage::ClearedMarks;

use super::{Arguments, fail, with_store};
use crate::gateway::CommandHome;

pub(super) fn run(home: &CommandHome, arguments: &Arguments) -> u8 {
    with_store(home, "clean-markers", true, |store| {
        let only_looks = arguments.has("--dry-run");
        let what = if only_looks {
            "Dry run — scanning"
        } else {
            "Scanning"
        };
        println!("{what} for stale tool-call marker rows (#78148)…");
        let cleared = if only_looks {
            store.marks().map(|messages| ClearedMarks {
                messages,
                backup: None,
            })
        } else {
            store.clear_marks(!arguments.has("--no-backup"))
        };
        let ClearedMarks { messages, backup } = match cleared {
            Ok(cleared) => cleared,
            Err(error) => return fail(&error),
        };
        let count = messages.len();
        if messages.is_empty() {
            println!("✓ No affected rows found — nothing to clean.");
        } else if only_looks {
            println!("Would clear {count} row(s): ids {messages:?}");
        } else {
            if let Some(backup) = backup {
                println!("  backup: {}", backup.display());
            }
            println!("✓ Cleared {count} row(s).");
        }
        0
    })
}
