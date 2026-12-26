//! The kind of the disk under a file. Only Linux says it.

use std::path::Path;

/// What a write-ahead log can expect from a disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    not(any(test, target_os = "linux")),
    expect(dead_code, reason = "Hermes asks for the kind of a disk only on Linux")
)]
pub(super) enum Disk {
    /// Also a disk that nobody knows.
    Local,
    /// A folder of the computer around a virtual machine. The memory for the log is not the same on both sides, so
    /// `SQLite` can damage the file and see no error. A Windows disk in WSL is such a folder.
    SharedWithHost,
    /// Each lock is a trip over the network.
    Network,
}

impl Disk {
    #[cfg(target_os = "linux")]
    pub(super) fn of(file: &Path) -> Self {
        let Ok(mounts) = std::fs::read("/proc/self/mountinfo") else {
            return Self::Local;
        };
        if file.as_os_str().is_empty() {
            return Self::Local;
        }
        let file = crate::files::resolved(file);
        let folder = file.parent().unwrap_or(&file);
        mounts::kind(&String::from_utf8_lossy(&mounts), &folder.to_string_lossy())
    }

    #[cfg(not(target_os = "linux"))]
    pub(super) fn of(_file: &Path) -> Self {
        Self::Local
    }
}

#[cfg(target_os = "linux")]
mod mounts {
    use super::Disk;

    /// Finds the mount with the longest name above the folder.
    ///
    /// The crate `procfs` reads this list too, but it gives up at a line that it does not know, and it leaves `\040` in
    /// the names.
    pub(super) fn kind(mounts: &str, folder: &str) -> Disk {
        let mut best = None;
        for line in mounts.lines() {
            let Some((folder_of_mount, kind)) = mount(line) else {
                continue;
            };
            let length = folder_of_mount.chars().count();
            if is_above(&folder_of_mount, folder)
                && best.is_none_or(|(best_length, _)| length > best_length)
            {
                best = Some((length, kind));
            }
        }
        match best.map(|(_, kind)| kind.to_lowercase()).as_deref() {
            Some("virtiofs" | "fuse.virtiofs" | "9p" | "9p2000" | "9p2000.l" | "9p2000.u") => {
                Disk::SharedWithHost
            }
            Some("nfs" | "nfs4" | "cifs" | "smb" | "smb2" | "smb3" | "sshfs" | "fuse.sshfs") => {
                Disk::Network
            }
            _ => Disk::Local,
        }
    }

    /// Reads `ID PARENT DEVICE ROOT FOLDER OPTIONS [MORE...] - KIND SOURCE OPTIONS`.
    fn mount(line: &str) -> Option<(String, &str)> {
        let (fields, tail) = line.split_once(" - ")?;
        let folder = fields.split_whitespace().nth(4)?;
        Some((unescaped(folder), tail.split_whitespace().next()?))
    }

    /// The system writes a space as `\040`. In a name with such a code, Hermes loses each character after U+00FF.
    fn unescaped(name: &str) -> String {
        if !name.contains('\\') {
            return name.to_owned();
        }
        let name: String = name.chars().filter(|ch| *ch <= '\u{ff}').collect();
        let mut parts = name.split('\\');
        let mut text = parts.next().unwrap_or_default().to_owned();
        for part in parts {
            let digits = part.get(..3);
            let code = digits.and_then(|digits| u8::from_str_radix(digits, 8).ok());
            if let Some(code) = code {
                text.push(code.into());
                text.push_str(&part[3..]);
            } else {
                text.push('\\');
                text.push_str(part);
            }
        }
        text
    }

    fn is_above(mount: &str, folder: &str) -> bool {
        folder == mount
            || folder
                .strip_prefix(mount.trim_end_matches('/'))
                .is_some_and(|rest| rest.starts_with('/'))
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn mount_types_choose_the_hermes_disk_class() {
            for (expected, types) in [
                (
                    Disk::SharedWithHost,
                    &["virtiofs", "9p2000", "9p2000.l", "9p2000.u"][..],
                ),
                (
                    Disk::Network,
                    &["nfs", "cifs", "smb", "smb2", "smb3", "sshfs"][..],
                ),
                (
                    Disk::Local,
                    &[
                        "xfs",
                        "btrfs",
                        "zfs",
                        "tmpfs",
                        "overlay",
                        "apfs",
                        "f2fs",
                        "fuse.rofs",
                    ][..],
                ),
            ] {
                for name in types {
                    let mount = format!("25 1 8:1 / / rw - {name} /dev/sda1 rw");
                    assert_eq!(kind(&mount, "/home/user/.hermes"), expected, "{name}");
                }
            }
        }

        /// The cases of `test_cross_vm_fs_wal_refusal.py` and `test_network_fs_journal_default.py`.
        #[test]
        fn the_longest_mount_above_the_folder_counts() {
            let mounts = "\
                22 1 8:1 / / rw,relatime shared:1 - ext4 /dev/sda1 rw\n\
                a line that nobody knows\n\
                30 22 0:26 / /mnt/data rw,relatime - fuse.virtiofs mac rw\n\
                31 22 0:27 / /mnt/data/native rw - ext4 /dev/sdb1 rw\n\
                32 22 0:28 / /mnt/with\\040space rw shared:9 master:3 - 9P drvfs rw\n\
                33 22 0:29 / /srv/nfs rw - nfs4 server:/export rw\n\
                34 22 0:30 / /srv/ssh rw - fuse.sshfs me@server: rw\n\
                35 22 0:31 / /srv/fuse rw - fuse.ntfs3g /dev/sdc1 rw\n\
                36 33 0:32 / /srv/nfs rw - ext4 /dev/sdd1 rw\n";
            for (folder, expected) in [
                ("/home/me", Disk::Local),
                ("/", Disk::Local),
                ("/mnt/data", Disk::SharedWithHost),
                ("/mnt/data/hermes", Disk::SharedWithHost),
                ("/mnt/database", Disk::Local),
                ("/mnt/data/native/hermes", Disk::Local),
                ("/mnt/with space/hermes", Disk::SharedWithHost),
                ("/srv/nfs/hermes", Disk::Network),
                ("/srv/ssh", Disk::Network),
                ("/srv/fuse", Disk::Local),
            ] {
                assert_eq!(kind(mounts, folder), expected, "{folder}");
            }
            assert_eq!(kind("", "/home/me"), Disk::Local);
        }
    }
}
