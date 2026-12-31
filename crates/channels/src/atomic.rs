use std::{
    fs,
    io::{self, Write as _},
    os::unix::fs::{MetadataExt as _, PermissionsExt as _},
    path::{Path, PathBuf},
};

pub(crate) fn container() -> bool {
    if Path::new("/.dockerenv").exists() || Path::new("/run/.containerenv").exists() {
        return true;
    }
    if let Ok(cgroup) = fs::read_to_string("/proc/1/cgroup")
        && [
            "docker",
            "podman",
            "/lxc/",
            "kubepods",
            "containerd",
            "crio",
        ]
        .iter()
        .any(|word| cgroup.contains(word))
    {
        return true;
    }
    fs::read_to_string("/proc/self/mountinfo").is_ok_and(|info| {
        info.lines().any(|line| {
            line.split_whitespace().nth(4) == Some("/")
                && ["kubepods", "containerd", "crio"]
                    .iter()
                    .any(|word| line.contains(word))
        })
    })
}

pub(crate) fn managed(home: &Path, setting: Option<String>) -> Option<String> {
    let marker = home.join(".managed");
    let managed = setting.filter(|s| !s.trim().is_empty()).or_else(|| {
        marker
            .exists()
            .then(|| fs::read_to_string(marker).unwrap_or_else(|_| "managed".into()))
    });
    let name = managed?.trim().to_ascii_lowercase();
    match name.as_str() {
        "brew" | "homebrew" | "false" | "0" | "no" | "off" => None,
        "" | "true" | "yes" | "1" => Some("nixos".into()),
        _ => Some(name),
    }
}

/// Replaces the file in one step. Only its owner can read it, also while it is written.
///
/// # Errors
///
/// If the folder does not exist or the system refuses the write.
pub fn publish_private(path: &Path, data: &[u8]) -> io::Result<()> {
    publish(path, data, true)
}

pub(crate) fn publish(path: &Path, data: &[u8], private: bool) -> io::Result<()> {
    publish_if(path, data, private, || Ok(true)).map(|_| ())
}

/// Follow a linked file before choosing the lock and staging directory.
/// The final file may still need to be created on the first publication.
pub(crate) fn publication_target(path: &Path) -> io::Result<PathBuf> {
    let mut target = path.to_owned();
    for _ in 0..40 {
        if !target.is_symlink() {
            return Ok(target);
        }
        target = target.with_file_name(fs::read_link(&target)?);
    }
    if target.is_symlink() {
        return Err(io::Error::other("too many symbolic links"));
    }
    Ok(target)
}

pub(crate) fn publish_if(
    path: &Path,
    data: &[u8],
    private: bool,
    check: impl FnOnce() -> io::Result<bool>,
) -> io::Result<bool> {
    let target = publication_target(path)?;
    let parent = target.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let old = match fs::metadata(&target) {
        Ok(meta) => Some(meta),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    let mut file = tempfile::Builder::new()
        .permissions(fs::Permissions::from_mode(if private || old.is_some() {
            0o600
        } else {
            0o666
        }))
        .tempfile_in(parent)?;
    file.write_all(data)?;
    file.as_file().sync_all()?;
    if !check()? {
        return Ok(false);
    }
    replace(file, &target)?;
    if let Some(meta) = old {
        drop(std::os::unix::fs::chown(
            &target,
            Some(meta.uid()),
            Some(meta.gid()),
        ));
        if !private {
            drop(fs::set_permissions(&target, meta.permissions()));
        }
    }
    Ok(true)
}

pub(crate) fn replace(file: tempfile::NamedTempFile, target: &Path) -> io::Result<()> {
    match file.persist(target) {
        Ok(_) => Ok(()),
        Err(e)
            if matches!(
                e.error.kind(),
                io::ErrorKind::ResourceBusy | io::ErrorKind::CrossesDevices
            ) =>
        {
            copy_into(e.file, target)
        }
        Err(e) => Err(e.error),
    }
}

fn copy_into(file: tempfile::NamedTempFile, target: &Path) -> io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt as _;
    let mut source = fs::File::open(file.path())?;
    let mode = source.metadata()?.permissions();
    let mut destination = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(mode.mode())
        .open(target)?;
    io::copy(&mut source, &mut destination)?;
    drop(destination.set_permissions(mode));
    drop(destination.sync_all());
    file.close()
}

#[test]
fn hermes_busy_mount_copy_preserves_inode() {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("mounted");
    fs::write(&path, b"older data").unwrap();
    let inode = path.metadata().unwrap().ino();
    let mut next = tempfile::NamedTempFile::new_in(home.path()).unwrap();
    next.write_all(b"new").unwrap();
    copy_into(next, &path).unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"new");
    assert_eq!(path.metadata().unwrap().ino(), inode);
    assert_eq!(path.metadata().unwrap().mode() & 0o777, 0o600);
}

#[test]
fn hermes_sidecar_preserves_link_and_mode() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("link");
    let target = dir.path().join("shared");
    fs::write(&target, "old").unwrap();
    fs::set_permissions(&target, fs::Permissions::from_mode(0o640)).unwrap();
    std::os::unix::fs::symlink("shared", &path).unwrap();
    publish(&path, b"new", false).unwrap();
    assert!(path.is_symlink());
    assert_eq!(fs::read(&target).unwrap(), b"new");
    assert_eq!(target.metadata().unwrap().mode() & 0o777, 0o640);
    publish(&path, b"private", true).unwrap();
    assert_eq!(target.metadata().unwrap().mode() & 0o777, 0o600);
}
