use std::{
    fs,
    io::{self, Write as _},
    os::unix::fs::{MetadataExt as _, PermissionsExt as _},
    path::Path,
};

pub(crate) fn publish(path: &Path, data: &[u8], private: bool) -> io::Result<()> {
    let mut target = path.to_owned();
    for _ in 0..40 {
        if !target.is_symlink() {
            break;
        }
        target = target.with_file_name(fs::read_link(&target)?);
    }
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
    if let Some(meta) = old {
        let current = file.as_file().metadata()?;
        if meta.uid() != current.uid() || meta.gid() != current.gid() {
            std::os::unix::fs::chown(file.path(), Some(meta.uid()), Some(meta.gid()))?;
        }
        if !private {
            file.as_file().set_permissions(meta.permissions())?;
        }
    }
    file.as_file().sync_all()?;
    file.persist(&target)?;
    fs::File::open(parent)?.sync_all()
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
