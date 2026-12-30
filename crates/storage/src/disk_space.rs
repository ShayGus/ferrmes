//! Disk-space probe and one emergency reserve per Hermes root.
//!
//! Rules from Hermes v1.0.8 `storage_space.py` (MIT, see test-kit/HERMES-LICENSE).

use std::{
    env, fs,
    io::{self, Write},
    path::{Component, Path, PathBuf},
};

use rustix::fs::statvfs;

use crate::{
    Notices,
    files::{folder::without_parent_steps, resolved},
};

/// The reserve is runtime data, not part of a backup or profile clone.
pub const RESERVE_NAME: &str = ".disk_reserve";
const MB: u64 = 1 << 20;
const MB_BLOCK: usize = 1 << 20;
const HEADROOM: u64 = 16;

/// A quota refusal is the same as a full disk to the user.
#[must_use]
pub fn no_space_error(error: &io::Error) -> bool {
    // tempfile retains ErrorKind but puts the raw errno behind a path wrapper.
    matches!(
        error.kind(),
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded
    )
}

/// Tries a data write, not just inode creation or a check of free blocks. Missing and read-only directories are
/// different failures.
#[must_use]
pub fn no_space_at(folder: &Path) -> bool {
    tempfile::Builder::new()
        .prefix(".space-probe-")
        .tempfile_in(folder)
        .and_then(|mut file| file.write_all(&[0; 4096]))
        .is_err_and(|error| no_space_error(&error))
}

fn native_home(user: &Path) -> PathBuf {
    let mut name = std::ffi::OsString::from(".hermes");
    name.push(env::var_os("HERMES_DATA_DIR_SUFFIX").unwrap_or_default());
    user.join(name)
}

/// Root that owns the reserve for an already selected profile home.
#[must_use]
pub fn root_of(home: &Path) -> PathBuf {
    let native = env::home_dir().as_deref().map(native_home);
    native
        .filter(|native| resolved(home).starts_with(resolved(native)))
        .unwrap_or_else(|| {
            let layout = collapse_parents(home);
            layout
                .parent()
                .filter(|parent| parent.ends_with("profiles"))
                .and_then(Path::parent)
                .unwrap_or(home)
                .to_owned()
        })
}

fn collapse_parents(path: &Path) -> PathBuf {
    if path.components().any(|part| part == Component::ParentDir) {
        let full = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
        return without_parent_steps(&full);
    }
    path.to_owned()
}

/// The emergency disk space reserved for one root. All profiles of the root share it.
#[derive(Debug)]
pub struct Reserve<'a>(&'a Path);

impl<'a> Reserve<'a> {
    #[must_use]
    pub fn at(root: &'a Path) -> Self {
        Self(root)
    }

    /// Delete the reserve once, whether or not anything can still write to the disk.
    #[must_use]
    pub fn release(&self) -> bool {
        fs::remove_file(self.0.join(RESERVE_NAME)).is_ok()
    }

    /// Check for a refusal only when there is a reserve to give back.
    #[must_use]
    pub fn release_if_full(&self) -> bool {
        self.release_if(no_space_at)
    }

    fn release_if(&self, probe: impl FnOnce(&Path) -> bool) -> bool {
        self.0.join(RESERVE_NAME).exists() && probe(self.0) && self.release()
    }

    /// Do not spend the last free blocks on a reserve or leave a partially written one behind.
    pub fn ensure(&self, megabytes: u64) {
        self.ensure_with(megabytes, |root| {
            statvfs(root).map_or(0, |stat| stat.f_bavail.saturating_mul(stat.f_frsize))
        });
    }

    fn ensure_with(&self, megabytes: u64, free: impl FnOnce(&Path) -> u64) {
        let path = self.0.join(RESERVE_NAME);
        let size = megabytes.saturating_mul(MB);
        if fs::metadata(&path).map_or(0, |info| info.len()) == size {
            return;
        }
        let _released = self.release();
        if size == 0 || free(self.0) < size.saturating_mul(HEADROOM) {
            return;
        }
        if let Ok(file) = fs::File::create_new(&path)
            && write_reserve(file, megabytes).is_err()
        {
            let _released = self.release();
        }
    }

    /// Probe again: deleting the file need not free its blocks if a snapshot still holds them.
    #[must_use]
    pub fn release_notice(&self, home: &Path) -> String {
        self.notice_with(home, no_space_at)
    }

    /// Exact Hermes log notice for `hermes_state` / `gateway.run_housekeeping_disk` log parity (`ferrmes-3fk`).
    #[must_use]
    pub fn release_log_notice(&self, home: &Path) -> String {
        let consequence = if no_space_at(self.0) {
            "Hermes deleted its emergency reserve, but the disk is still full: a filesystem snapshot (Time Machine, btrfs, ZFS) may still hold its space."
        } else {
            "Hermes deleted its emergency reserve so it can keep working for now."
        };
        let profile = home
            .parent()
            .filter(|parent| parent.ends_with("profiles"))
            .and_then(|_| home.file_name()?.to_str())
            .unwrap_or("default");
        let shown = shown_home(home);
        let option = crate::options::profile_option(profile, Some(home));
        format!(
            "The disk holding {shown} is full. {consequence} Free some disk space: `hermes {option}worktree prune --emergency` \
             reclaims what old Hermes worktrees hold."
        )
    }

    fn notice_with(&self, home: &Path, probe: impl FnOnce(&Path) -> bool) -> String {
        let consequence = if probe(self.0) {
            "ferrmes deleted its emergency reserve, but the disk is still full: a filesystem snapshot (Time Machine, btrfs, ZFS) may still hold its space."
        } else {
            "ferrmes deleted its emergency reserve so it can keep working for now."
        };
        disk_notice(home, consequence, None)
    }
}

/// The Hermes message for a CLI write refusal or a released reserve.
#[must_use]
pub fn disk_notice(home: &Path, consequence: &str, path: Option<&Path>) -> String {
    let profile = home
        .parent()
        .filter(|parent| parent.ends_with("profiles"))
        .and_then(|_| home.file_name()?.to_str())
        .unwrap_or("default");
    Notices::new(profile, home, &shown_home(home)).disk_full(consequence, path)
}

/// The path of a home in a text for the person, with `~` for the folder of the user.
#[must_use]
pub fn shown_home(home: &Path) -> String {
    env::home_dir()
        .and_then(|user| home.strip_prefix(user).ok())
        .map_or_else(
            || home.display().to_string(),
            |relative| format!("~/{}", relative.display()),
        )
}

fn write_reserve(mut file: fs::File, megabytes: u64) -> io::Result<()> {
    let mut random = fastrand::Rng::new();
    let mut block = vec![0; MB_BLOCK];
    for _ in 0..megabytes {
        random.fill(&mut block);
        file.write_all(&block)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustix::io::Errno;

    fn answers() -> serde_json::Value {
        serde_json::from_str(include_str!(
            "../../../tests/gateway/hermes/disk-watchdog.json"
        ))
        .unwrap()
    }

    // DISK-001: Hermes leaves 16 times the reserve free and removes it when the configured size becomes zero.
    #[test]
    fn disk_watchdog_resizing_respects_free_space() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join(RESERVE_NAME);
        let reserve = Reserve::at(home.path());
        reserve.ensure_with(2, |_| 10 * MB);
        assert!(!path.exists());
        reserve.ensure_with(1, |_| 16 * MB);
        assert_eq!(fs::metadata(&path).unwrap().len(), MB);
        reserve.ensure_with(2, |_| 32 * MB);
        assert_eq!(fs::metadata(&path).unwrap().len(), 2 * MB);
        reserve.ensure_with(0, |_| panic!("must not probe space for a disabled reserve"));
        assert_eq!(path.exists(), answers()["reserve"]["disabled_exists"]);
    }

    // DISK-002: even when the user quota prevents a write, deletion gives the command room before it starts.
    #[test]
    fn disk_watchdog_a_command_releases_once_and_reports_a_snapshot() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join(RESERVE_NAME);
        let reserve = Reserve::at(home.path());
        reserve.ensure_with(1, |_| 16 * MB);
        let expected = answers();
        assert!(reserve.release_if(|root| root == home.path()));
        assert_eq!(
            path.exists(),
            expected["command"]["reserve_exists_at_entry"]
        );
        assert!(!reserve.release_if(|_| panic!("no disk probe when the reserve is already gone")));
        let shown = env::home_dir()
            .and_then(|user_home| home.path().strip_prefix(user_home).ok())
            .map_or_else(
                || home.path().display().to_string(),
                |relative| format!("~/{}", relative.display()),
            );
        let notice = reserve
            .notice_with(home.path(), |_| true)
            .replace(&shown, "<home>");
        assert_eq!(
            format!("Warning: {notice}\n"),
            crate::testing::apply_brand_str(expected["command"]["stderr"].as_str().unwrap())
        );
    }

    // DISK-004: writable and missing directories are not full; a probe file never survives the check.
    #[test]
    fn disk_watchdog_probe_does_not_treat_a_missing_home_as_full() {
        let home = tempfile::tempdir().unwrap();
        assert!(!no_space_at(home.path()));
        assert_eq!(home.path().read_dir().unwrap().count(), 0);
        assert!(!no_space_at(&home.path().join("missing")));
        assert!(no_space_error(&Errno::NOSPC.into()));
        assert!(no_space_error(&Errno::DQUOT.into()));
        assert!(!no_space_error(&Errno::ACCESS.into()));
    }
}
