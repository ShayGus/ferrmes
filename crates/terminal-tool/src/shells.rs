//! The shells of all chats.

use std::mem;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use indexmap::IndexMap;

use crate::loggers;
use crate::programs::Programs;
use crate::shell::Shell;

/// One shell for each chat. A shell that no command used for a while goes, and its exports go with it.
#[derive(Debug, Clone, Default)]
pub(crate) struct Shells(Arc<Mutex<IndexMap<String, Slot>>>);

#[derive(Debug)]
struct Slot {
    /// The first call of a chat opens it, and the other calls wait for that.
    shell: Arc<OnceLock<Shell>>,
    calls: usize,
    used: Instant,
}

/// The right of a call to use a shell. While it exists, the shell stays.
#[derive(Debug)]
pub(crate) struct Lease {
    slots: Arc<Mutex<IndexMap<String, Slot>>>,
    key: String,
    shell: Arc<OnceLock<Shell>>,
}

fn lock(slots: &Mutex<IndexMap<String, Slot>>) -> MutexGuard<'_, IndexMap<String, Slot>> {
    slots.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Shells {
    pub(crate) fn lease(&self, key: &str) -> Lease {
        let mut slots = lock(&self.0);
        let slot = slots.entry(key.to_owned()).or_insert_with(|| Slot {
            shell: Arc::default(),
            calls: 0,
            used: Instant::now(),
        });
        slot.calls += 1;
        Lease {
            slots: Arc::clone(&self.0),
            key: key.to_owned(),
            shell: Arc::clone(&slot.shell),
        }
    }

    /// Closes the shells that were not used for this time. A program in the background counts as a use.
    pub(crate) fn close_idle(&self, age: Duration, programs: &Programs) {
        let mut idle = Vec::new();
        lock(&self.0).retain(|key, slot| {
            if programs.runs_in(key) {
                slot.used = Instant::now();
            }
            let stays = slot.calls > 0 || slot.used.elapsed() <= age;
            if !stays {
                idle.push((key.clone(), Arc::clone(&slot.shell)));
            }
            stays
        });
        // The files of a shell go away here, after the lock.
        for (key, shell) in idle {
            drop(shell);
            tracing::info!(target: loggers::TOOL, "Cleaned up inactive environment for task: {key}");
        }
    }

    /// Closes all shells at the end of the program.
    pub(crate) fn close_all(&self) {
        let shells = mem::take(&mut *lock(&self.0));
        let count = shells.len();
        if count == 0 {
            return;
        }
        tracing::info!(target: loggers::TOOL, "Shutting down {count} remaining sandbox(es)...");
        for (key, slot) in shells {
            drop(slot);
            tracing::info!(target: loggers::TOOL, "Manually cleaned up environment for task: {key}");
        }
        tracing::info!(target: loggers::TOOL, "Cleaned {count} environments");
    }
}

impl Lease {
    pub(crate) fn key(&self) -> &str {
        &self.key
    }

    pub(crate) fn shell(&self, open: impl FnOnce() -> Shell) -> &Shell {
        self.shell.get_or_init(open)
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        if let Some(slot) = lock(&self.slots).get_mut(&self.key) {
            slot.calls -= 1;
            slot.used = Instant::now();
        }
    }
}
