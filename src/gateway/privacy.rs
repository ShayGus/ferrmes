//! Keeps other users out of the home.
//!
//! Who can write to the home can put another socket there, and then a client talks to the wrong
//! program. So the gateway closes the home at its start, and gives no ticket while another user can
//! write there.

use std::{
    fs::{self, Metadata},
    io,
    os::unix::fs::{MetadataExt, PermissionsExt, chown},
    path::Path,
};

use super::home;

const ONLY_OWNER: u32 = 0o700;
const ALL_RIGHTS: u32 = 0o7777;
const WRITABLE_BY_OTHERS: u32 = 0o002;
const WRITABLE_BY_GROUP: u32 = 0o020;

/// Closes a folder of a home for other users, or gives it the rights in `HERMES_HOME_MODE`.
///
/// A package manager and the owner of a container choose the rights themselves. As in Hermes, a
/// change that the system refuses is not an error: [`is_private`] looks at the result.
pub(super) fn close(home: &Path, folder: &Path, variable: impl Fn(&str) -> Option<String>) {
    if is_managed(home, &variable) {
        return;
    }
    let number = |name| variable(name).and_then(|value| value.parse().ok());
    let (user, group) = (number("HERMES_UID"), number("HERMES_GID"));
    let wanted = variable("HERMES_HOME_MODE").filter(|mode| !mode.trim().is_empty());
    if wanted.is_some() || !is_shared(&variable) {
        let mode = wanted
            .and_then(|mode| {
                let digits = mode.trim().trim_start_matches("0o");
                u32::from_str_radix(digits, 8).ok()
            })
            .unwrap_or(ONLY_OWNER);
        fs::set_permissions(folder, fs::Permissions::from_mode(mode & ALL_RIGHTS)).ok();
    }
    if user.is_some() || group.is_some() {
        chown(folder, user, group).ok();
    }
}

/// Whether the owner of a container chooses the rights of the files.
pub(super) fn is_shared(variable: impl Fn(&str) -> Option<String>) -> bool {
    ["HERMES_CONTAINER", "HERMES_SKIP_CHMOD"]
        .into_iter()
        .any(|name| variable(name).is_some_and(|value| !value.is_empty()))
        || is_container(&variable)
}

/// Whether a package manager such as Nix owns this home.
pub(super) fn is_managed(home: &Path, variable: impl Fn(&str) -> Option<String>) -> bool {
    let normal = |text: String| text.trim().to_lowercase();
    let set = variable("HERMES_MANAGED")
        .map(normal)
        .filter(|name| !name.is_empty());
    let marker = home.join(".managed");
    let name = set.or_else(|| {
        // A file that cannot be read is a sign too.
        marker
            .exists()
            .then(|| normal(fs::read_to_string(&marker).unwrap_or_default()))
    });
    // Hermes does not support Homebrew as an owner any more.
    name.is_some_and(|name| {
        !["brew", "homebrew", "false", "0", "no", "off"].contains(&name.as_str())
    })
}

/// Looks for the same signs of a container as Hermes.
pub(super) fn is_container(variable: impl Fn(&str) -> Option<String>) -> bool {
    const RUNTIMES: [&str; 3] = ["kubepods", "containerd", "crio"];
    let names_runtime = |text: &str| RUNTIMES.iter().any(|name| text.contains(name));
    let read = |path| fs::read_to_string(path).unwrap_or_default();
    let is_in_group = || {
        let groups = read("/proc/1/cgroup");
        names_runtime(&groups)
            || ["docker", "podman", "/lxc/"]
                .iter()
                .any(|name| groups.contains(name))
    };
    // Other lines can name the containers that run on this computer.
    let has_root_of_container = || {
        read("/proc/self/mountinfo")
            .lines()
            .any(|line| line.split_whitespace().nth(4) == Some("/") && names_runtime(line))
    };
    variable("KUBERNETES_SERVICE_HOST").is_some_and(|host| !host.is_empty())
        || Path::new("/.dockerenv").exists()
        || Path::new("/run/.containerenv").exists()
        || is_in_group()
        || has_root_of_container()
}

/// Whether the folder belongs to this user, and no other user can write to it. No part of the path may be
/// a link now, because a link can lead to another folder.
pub(super) fn is_private(folder: &Path) -> bool {
    let is_the_same = folder.canonicalize().is_ok_and(|real| real == folder);
    is_the_same
        && fs::symlink_metadata(folder).is_ok_and(|found| {
            found.is_dir()
                && found.uid() == rustix::process::getuid().as_raw()
                && !others_can_write(folder, &found)
        })
}

/// Whether a user who is not the owner can write to the folder. A group in which the owner is alone
/// is no other user.
pub(super) fn others_can_write(folder: &Path, found: &Metadata) -> bool {
    found.mode() & WRITABLE_BY_OTHERS != 0
        || (found.mode() & WRITABLE_BY_GROUP != 0
            && (may_have_access_acl(folder)
                || !owner_has_private_group(found.uid(), found.gid()).unwrap_or(false)))
}

#[cfg(target_os = "linux")]
fn may_have_access_acl(path: &Path) -> bool {
    !matches!(
        rustix::fs::getxattr(path, "system.posix_acl_access", &mut [0_u8; 0]),
        Err(rustix::io::Errno::NODATA | rustix::io::Errno::NOTSUP)
    )
}

#[cfg(not(target_os = "linux"))]
fn may_have_access_acl(_: &Path) -> bool {
    false
}

fn owner_has_private_group(uid: u32, gid: u32) -> io::Result<bool> {
    Ok(private_group_from_records(
        uid,
        gid,
        &home::getent("passwd", Some(&uid.to_string()))?,
        &home::getent("group", Some(&gid.to_string()))?,
        &home::getent("passwd", None)?,
    ))
}

fn passwd_record(record: &str) -> Option<(&str, u32, u32)> {
    let fields: Vec<_> = record.split(':').collect();
    let [name, _, uid, gid, _, _, _] = fields.as_slice() else {
        return None;
    };
    if name.is_empty() {
        return None;
    }
    Some((name, uid.parse().ok()?, gid.parse().ok()?))
}

fn private_group_from_records(
    uid: u32,
    gid: u32,
    owner: &str,
    group: &str,
    accounts: &str,
) -> bool {
    let Some((name, owner_uid, primary_gid)) = passwd_record(owner.trim_end_matches('\n')) else {
        return false;
    };
    let fields: Vec<_> = group.trim_end_matches('\n').split(':').collect();
    let [group_name, _, group_gid, members] = fields.as_slice() else {
        return false;
    };
    owner_uid == uid
        && primary_gid == gid
        && group_gid.parse::<u32>() == Ok(gid)
        && *group_name == name
        && (members.is_empty() || members.split(',').all(|member| member == name))
        && !accounts.is_empty()
        && accounts.lines().all(|record| {
            matches!(passwd_record(record), Some((_, member_uid, primary_group))
                if primary_group != gid || member_uid == uid)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Hermes looks at the whole path for each ticket, see `_posix_peer_subject`.
    #[test]
    fn a_home_behind_a_new_link_is_not_private() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path().canonicalize().unwrap();
        fs::create_dir_all(folder.join("above/home")).unwrap();
        let home = folder.join("above/home");
        close(&home, &home, |name| {
            (name == "HERMES_HOME_MODE").then(|| "700".to_owned())
        });
        assert!(is_private(&home));
        fs::rename(folder.join("above"), folder.join("moved")).unwrap();
        std::os::unix::fs::symlink(folder.join("moved"), folder.join("above")).unwrap();
        assert!(!is_private(&home));
        assert!(is_private(&folder.join("moved/home")));
    }
}
