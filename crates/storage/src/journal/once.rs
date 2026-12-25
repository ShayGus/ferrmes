//! Lines of the log that each program writes one time for each database.

use std::{
    collections::BTreeSet,
    sync::{Mutex, PoisonError},
};

use tracing::{error, warn};

use crate::hermes_format::LOG;

use super::JournalMode;

/// What the program says about the journal. The texts are from Hermes.
pub(super) enum Once<'a> {
    /// The mode that the file had before.
    Changed(&'a JournalMode),
    /// Why the disk refused the write-ahead log.
    LogRefused(&'a str),
    /// Why the disk refused the write-ahead log, and why it refused the usual journal.
    BothRefused(&'a str, &'a str),
    DeleteNotUsed,
    ModeUnknown,
    SharedDisk,
    LogOnSharedDisk,
    LogOnNetworkDisk,
    NetworkDisk,
}

/// The lines that this program wrote.
static WRITTEN: Mutex<BTreeSet<(&str, String)>> = Mutex::new(BTreeSet::new());

impl Once<'_> {
    /// `database` is the name or the path that the line is about.
    pub(super) fn log(&self, database: &str) {
        let mut written = WRITTEN.lock().unwrap_or_else(PoisonError::into_inner);
        if !written.insert((self.name(), database.to_owned())) {
            return;
        }
        drop(written);
        let text = self.text(database);
        match self {
            Self::LogRefused(_) | Self::DeleteNotUsed | Self::LogOnSharedDisk => {
                error!(target: LOG, "{text}");
            }
            _ => warn!(target: LOG, "{text}"),
        }
    }

    fn text(&self, database: &str) -> String {
        match self {
            Self::Changed(mode) => format!(
                "{database}: on-disk journal_mode was {mode} and has been switched to WAL. This rewrites the \
                 database header and persists after this process exits. If {mode} was a deliberate choice (for \
                 example the mitigation for the SQLite WAL-reset bug, or a WAL-unsafe filesystem), setting it \
                 with PRAGMA on the file will not survive -- every open re-applies the configured mode. Set \
                 `database.journal_mode: delete` in config.yaml to make it stick. This message fires once per \
                 process per database."
            ),
            Self::LogRefused(reason) => format!(
                "{database}: WAL journal_mode unsupported on this filesystem ({reason}) — falling back to \
                 journal_mode=DELETE (slower rollback-journal mode; reduces concurrency but works on \
                 NFS/SMB/FUSE/ZFS). See https://www.sqlite.org/wal.html for details. This message fires once per \
                 process per database."
            ),
            Self::BothRefused(of_log, of_delete) => format!(
                "{database}: both WAL and DELETE journal_mode failed (WAL: {of_log}; DELETE: {of_delete}) — \
                 continuing with the connection's current journal mode (reads/writes still work). Typically seen \
                 on APFS external SSDs under heavy contention. This message fires once per process per database."
            ),
            Self::DeleteNotUsed => format!(
                "{database}: database.journal_mode=delete is configured but the on-disk database is already WAL; \
                 keeping WAL (a live downgrade under open connections can corrupt the DB). To apply \
                 journal_mode=DELETE, stop every Hermes process using this database and run `hermes sessions \
                 set-journal-mode delete` (add `--db PATH` for a store other than state.db). This message fires \
                 once per process per database."
            ),
            Self::ModeUnknown => format!(
                "{database}: could not verify the on-disk journal mode (database is locked / busy); not issuing \
                 a journal-mode set-pragma while another connection may hold the file (it could unlink the \
                 -wal/-shm sidecars that connection still uses). Leaving the file untouched; this connection \
                 inherits the on-disk mode. This message fires once per process per database."
            ),
            Self::SharedDisk => format!(
                "{database}: database directory is on a cross-VM filesystem (virtiofs/9p — typical for Docker \
                 Desktop / OrbStack / Podman host bind mounts). SQLite WAL shared-memory is not coherent across \
                 the VM boundary and can silently corrupt the database, so journal_mode=DELETE is used instead. \
                 To restore WAL concurrency, move the database onto a native volume (e.g. a named Docker volume) \
                 instead of a host bind mount. This message fires once per process per database."
            ),
            Self::LogOnSharedDisk => format!(
                "{database}: existing WAL-mode database is on a cross-VM filesystem (virtiofs/9p — typical for \
                 Docker Desktop / OrbStack / Podman host bind mounts). SQLite WAL shared-memory is not coherent \
                 across the VM boundary and concurrent writers can silently corrupt the database. Hermes does \
                 not live-downgrade an on-disk WAL database. Fix one of two ways: stop every Hermes process \
                 using this database and run `hermes sessions set-journal-mode delete` (set \
                 `database.journal_mode: delete` in config.yaml to keep it), or move the database onto a native \
                 volume (e.g. a named Docker volume). This message fires once per process per database."
            ),
            Self::LogOnNetworkDisk => format!(
                "{database}: existing WAL-mode database is on a network filesystem (nfs/cifs/smb/sshfs). Every \
                 WAL shared-memory (-shm) lock is a network round trip there, so concurrent connections can \
                 stall for tens of seconds, and concurrent writers risk silent corruption. Hermes does not \
                 live-downgrade an on-disk WAL database. To switch it: stop every Hermes process using it, run \
                 `hermes sessions set-journal-mode delete` (add `--db PATH` for a store other than state.db), \
                 and set `database.journal_mode: delete` in config.yaml; or move the database onto local disk. \
                 This message fires once per process per database."
            ),
            Self::NetworkDisk => format!(
                "{database}: database is on a network filesystem (nfs/cifs/smb/sshfs); not enabling WAL because \
                 its shared-memory locks are network round trips that stall concurrent connections. Using the \
                 rollback journal (journal_mode=DELETE). Set `database.journal_mode: wal` in config.yaml to \
                 force WAL, or `database.journal_mode: delete` to make this choice explicit. This message fires \
                 once per process per database."
            ),
        }
    }

    fn name(&self) -> &'static str {
        match self {
            Self::Changed(_) => "changed",
            Self::LogRefused(_) => "log refused",
            Self::BothRefused(..) => "both refused",
            Self::DeleteNotUsed => "delete not used",
            Self::ModeUnknown => "mode unknown",
            Self::SharedDisk => "shared disk",
            Self::LogOnSharedDisk => "log on shared disk",
            Self::LogOnNetworkDisk => "log on network disk",
            Self::NetworkDisk => "network disk",
        }
    }
}
