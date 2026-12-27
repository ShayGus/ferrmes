//! `hermes sessions repair-routing`.

use ferrmes_storage::{Orphan, Store, StoreError};

use super::{Arguments, fail, with_store};
use crate::{
    cli::terminal::{Question, Terminal},
    gateway::CommandHome,
};

/// The longest pause in seconds between two parts of one chat.
const LONGEST_GAP: f64 = 900.0;

pub(super) fn run(home: &CommandHome, arguments: &Arguments, terminal: &Terminal) -> u8 {
    with_store(home, "repair-routing", true, |store| {
        let gap = arguments.number("--max-gap-seconds");
        let orphans = match store.orphans(gap.unwrap_or(LONGEST_GAP)) {
            Ok(orphans) => orphans,
            Err(error) => return fail(&error),
        };
        orphans.iter().for_each(show);
        if orphans.is_empty() {
            println!("✓ No gateway sessions are missing their routing identity.");
            return 0;
        }
        let count = orphans.iter().filter(|orphan| orphan.donor.is_ok()).count();
        if count == 0 {
            println!(
                "\n{} orphaned session(s) found, none unambiguously repairable. Nothing to do.",
                orphans.len()
            );
            return 0;
        }
        if !arguments.has("--apply") {
            println!(
                "\n{count} of {} orphaned session(s) can be repaired. Re-run with --apply to perform them.",
                orphans.len()
            );
            return 0;
        }
        println!(
            "\nStop the gateway before applying — a running gateway still holds the old routing mapping in memory."
        );
        let question = Question {
            text: &format!("Adopt {count} orphaned session(s)? [y/N] "),
            declined: "Aborted — nothing was changed.",
            unattended: None,
        };
        if let Err(code) = terminal.ask(question) {
            return code;
        }
        match adopt(&store, &orphans) {
            Ok(repaired) => {
                println!("\nRepaired {repaired} of {count} session(s).");
                0
            }
            Err(error) => fail(&error),
        }
    })
}

fn show(orphan: &Orphan) {
    let source = orphan.source.as_deref().unwrap_or("None");
    println!("{}  ({source}, {} messages)", orphan.id, orphan.messages);
    match &orphan.donor {
        Ok(donor) => println!(
            "  → adopt into {} (from {}, evidence: {})",
            donor.session_key, donor.id, donor.evidence
        ),
        Err(reason) => println!("  ✗ not repairable — {reason}"),
    }
}

/// Returns the number of the chats that got their place back.
fn adopt(store: &Store, orphans: &[Orphan]) -> Result<usize, StoreError> {
    let mut repaired = 0;
    for orphan in orphans {
        let Ok(donor) = &orphan.donor else { continue };
        if store.adopt_orphan(&orphan.id, &donor.id)? {
            repaired += 1;
            println!("✓ {} now owns {}", orphan.id, donor.session_key);
        } else {
            println!(
                "✗ {} was not adopted (the row changed since it was reported)",
                orphan.id
            );
        }
    }
    Ok(repaired)
}
