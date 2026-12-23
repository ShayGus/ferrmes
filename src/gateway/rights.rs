//! Who can use a folder of Hermes.

use std::{
    env,
    fs::{self, Metadata, Permissions},
    io,
    os::unix::fs::{MetadataExt, PermissionsExt, chown},
    path::Path,
    process::Command,
};

pub(super) const ONLY_OWNER: u32 = 0o700;
const WRITABLE_BY_OTHERS: u32 = 0o002;
const WRITABLE_BY_GROUP: u32 = 0o020;

/// The rights that a home gets, as in `apply_secure_dir_policy` of Hermes.
#[derive(Clone, Debug, Default)]
pub(crate) struct Rights {
    /// The value of `HERMES_MANAGED`: the package manager that owns this installation.
    manager: Option<String>,
    /// The value of `HERMES_HOME_MODE`.
    mode: Option<String>,
    /// In a container, other users can need the folder. Only a mode that a person chose counts there.
    is_in_container: bool,
    /// The values of `HERMES_UID` and `HERMES_GID`. A container has them, so that the files belong to a
    /// user of the computer around it.
    owner: (Option<u32>, Option<u32>),
}

impl Rights {
    pub(super) fn from_env() -> Self {
        let text = |name| {
            let text = env::var(name).unwrap_or_default().trim().to_lowercase();
            Some(text).filter(|text| !text.is_empty())
        };
        let number = |name| text(name)?.parse().ok();
        let is_set = |name| env::var_os(name).is_some_and(|value| !value.is_empty());
        Self {
            manager: text("HERMES_MANAGED"),
            mode: text("HERMES_HOME_MODE"),
            is_in_container: [
                "HERMES_CONTAINER",
                "HERMES_SKIP_CHMOD",
                "KUBERNETES_SERVICE_HOST",
            ]
            .into_iter()
            .any(is_set)
                || is_container(),
            owner: (number("HERMES_UID"), number("HERMES_GID")),
        }
    }

    /// Hermes also works in a folder that it cannot change, so a problem here is no error.
    pub(super) fn give_to(&self, home: &Path) {
        let marker = home.join(".managed");
        let manager = self.manager.clone().or_else(|| {
            let is_there = marker.exists();
            is_there.then(|| fs::read_to_string(marker).unwrap_or_default())
        });
        // A manager looks after the rights itself. These names mean that there is none.
        let is_managed = manager.is_some_and(|name| {
            let name = name.trim().to_lowercase();
            !["brew", "homebrew", "false", "0", "no", "off"].contains(&name.as_str())
        });
        if is_managed {
            return;
        }
        if self.mode.is_some() || !self.is_in_container {
            let mode = self.mode.as_deref();
            let mode =
                mode.and_then(|mode| u32::from_str_radix(mode.trim_start_matches("0o"), 8).ok());
            let mode = mode.unwrap_or(ONLY_OWNER);
            if let Err(error) = fs::set_permissions(home, Permissions::from_mode(mode)) {
                tracing::debug!(%error, "cannot change the rights of the home");
            }
        }
        let (user, group) = self.owner;
        if (user.is_some() || group.is_some())
            && let Err(error) = chown(home, user, group)
        {
            tracing::debug!(%error, "cannot change the owner of the home");
        }
    }
}

fn is_container() -> bool {
    let has = |path: &str, line_counts: fn(&str) -> bool, names: &[&str]| {
        let text = fs::read(path).unwrap_or_default();
        String::from_utf8_lossy(&text)
            .lines()
            .any(|line| line_counts(line) && names.iter().any(|name| line.contains(name)))
    };
    let programs = [
        "docker",
        "podman",
        "/lxc/",
        "kubepods",
        "containerd",
        "crio",
    ];
    // A computer that runs containers has these names in other lines too.
    let is_root_mount = |line: &str| line.split_whitespace().nth(4) == Some("/");
    Path::new("/.dockerenv").exists()
        || Path::new("/run/.containerenv").exists()
        || has("/proc/1/cgroup", |_| true, &programs)
        || has("/proc/self/mountinfo", is_root_mount, &programs[3..])
}

/// Whether another user can put a file into the folder, or take one away.
pub(super) fn others_can_change(path: &Path, folder: &Metadata) -> bool {
    let is_private_group = || owner_has_private_group(folder.uid(), folder.gid()).unwrap_or(false);
    folder.mode() & WRITABLE_BY_OTHERS != 0
        || (folder.mode() & WRITABLE_BY_GROUP != 0
            && (may_have_access_acl(path) || !is_private_group()))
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
        &getent("passwd", Some(&uid.to_string()))?,
        &getent("group", Some(&gid.to_string()))?,
        &getent("passwd", None)?,
    ))
}

pub(super) fn getent(database: &str, key: Option<&str>) -> io::Result<String> {
    let mut command = Command::new("getent");
    command.arg(database);
    command.args(key);
    let output = command.output()?;
    if !output.status.success() {
        return Err(io::Error::other("cannot query the system account database"));
    }
    String::from_utf8(output.stdout)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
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
