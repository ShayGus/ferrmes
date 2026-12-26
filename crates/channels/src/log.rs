//! Account identifiers in INFO logs have the same stable, salted abbreviation
//! as gateway/platforms/helpers.py in Hermes. See test-kit/HERMES-LICENSE.

use std::{
    collections::HashMap,
    fs::{self, File, OpenOptions},
    io::{self, Write as _},
    os::unix::fs::OpenOptionsExt as _,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex, PoisonError},
};

use hmac::{Hmac, KeyInit as _, Mac as _};
use sha2::Sha256;
use tokio::{sync::OnceCell, task::spawn_blocking};

type Salt = [u8; 32];
type Salts = HashMap<PathBuf, Arc<OnceCell<Salt>>>;
static CACHE: LazyLock<Mutex<Salts>> = LazyLock::new(Mutex::default);
static PROCESS: LazyLock<Salt> = LazyLock::new(rand::random);

fn read(path: &Path) -> io::Result<Salt> {
    fs::read(path)?
        .try_into()
        .map_err(|_| io::Error::other("log hash salt is invalid"))
}

/// Some filesystems lack hard links. A lock protects the check and rename
/// in the same way as `utils.files.publish_new_file`.
fn publish(
    temporary: &Path,
    path: &Path,
    link: fn(&Path, &Path) -> io::Result<()>,
) -> io::Result<()> {
    match link(temporary, path) {
        Ok(()) => return Ok(()),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => return Ok(()),
        Err(_) => {}
    }
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .mode(0o600)
        .open(path.with_extension("lock"))?;
    lock.lock()?;
    if !path.try_exists()? {
        fs::rename(temporary, path)?;
        if let Some(parent) = path.parent() {
            File::open(parent)?.sync_all()?;
        }
    }
    Ok(())
}

fn read_or_create(home: &Path) -> io::Result<Salt> {
    create_with_link(home, |from, to| fs::hard_link(from, to))
}

fn create_with_link(home: &Path, link: fn(&Path, &Path) -> io::Result<()>) -> io::Result<Salt> {
    let path = home.join("log_hash_salt");
    match read(&path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        result => return result,
    }
    let temporary = home.join(format!(
        ".log_hash_salt.{}.{:016x}",
        std::process::id(),
        rand::random::<u64>()
    ));
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&temporary)?;
    let result = file
        .write_all(&rand::random::<Salt>())
        .and_then(|()| file.sync_all())
        .and_then(|()| publish(&temporary, &path, link));
    if let Err(error) = fs::remove_file(&temporary)
        && error.kind() != io::ErrorKind::NotFound
    {
        return Err(error);
    }
    result?;
    read(&path)
}

async fn salt(home: &Path) -> Salt {
    let cell = Arc::clone(
        CACHE
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(home.to_path_buf())
            .or_default(),
    );
    *cell
        .get_or_init(|| async {
            let home = home.to_path_buf();
            // Log calls cannot fail. Hermes reuses one process salt when the file
            // is unavailable, and never replaces a malformed salt on disk.
            match spawn_blocking(move || read_or_create(&home)).await {
                Ok(Ok(key)) => key,
                Ok(Err(_)) | Err(_) => *PROCESS,
            }
        })
        .await
}

#[expect(clippy::expect_used, reason = "HMAC accepts keys of every length")]
pub(crate) async fn hash_for_log(home: &Path, value: &str) -> String {
    if value.is_empty() {
        return "<none>".to_owned();
    }
    let key = salt(home).await;
    let mut mac = Hmac::<Sha256>::new_from_slice(&key).expect("HMAC key");
    mac.update(value.as_bytes());
    format!(
        "h:{}",
        base16ct::lower::encode_string(&mac.finalize().into_bytes()[..5])
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt as _;

    #[tokio::test]
    async fn log_salt_is_private_stable_and_never_overwrites_a_broken_file() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("log_hash_salt");
        let key = salt(home.path()).await;
        assert_eq!(read_or_create(home.path()).unwrap(), key);
        assert_eq!(path.metadata().unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(fs::read_dir(home.path()).unwrap().count(), 1);
        let other = tempfile::tempdir().unwrap();
        let invalid = other.path().join("log_hash_salt");
        fs::write(&invalid, b"short").unwrap();
        assert_eq!(salt(other.path()).await, *PROCESS);
        assert_eq!(fs::read(invalid).unwrap(), b"short");
    }

    // Hermes tests/gateway/test_log_user_content.py exercises these publication
    // paths with hard links disabled and with a concurrent first writer.
    #[tokio::test]
    async fn private_fallback_survives_restart_and_respects_a_competing_writer() {
        let home = tempfile::tempdir().unwrap();
        let dir = home.path();
        let key =
            create_with_link(dir, |_, _| Err(io::ErrorKind::PermissionDenied.into())).unwrap();
        assert_eq!(read_or_create(dir).unwrap(), key);
        let file = dir.join("log_hash_salt");
        assert_eq!(file.metadata().unwrap().permissions().mode() & 0o777, 0o600);
        assert!(fs::read_dir(dir).unwrap().all(|e| {
            !e.unwrap()
                .file_name()
                .as_encoded_bytes()
                .starts_with(b".log_hash_salt.")
        }));

        let other = tempfile::tempdir().unwrap();
        let first = create_with_link(other.path(), |_, target| {
            fs::write(target, [42; 32])?;
            Err(io::ErrorKind::PermissionDenied.into())
        })
        .unwrap();
        assert_eq!(first, [42; 32]);
        assert_eq!(read_or_create(other.path()).unwrap(), first);
        let digest = hash_for_log(dir, "room:secret").await;
        assert!(digest.starts_with("h:") && digest.len() == 12 && !digest.contains("secret"));
        assert_eq!(digest, hash_for_log(dir, "room:secret").await);
        assert_ne!(digest, hash_for_log(dir, "room:other").await);
        assert_ne!(digest, hash_for_log(other.path(), "room:secret").await);
        assert_eq!(hash_for_log(dir, "").await, "<none>");
    }

    #[tokio::test]
    async fn unavailable_home_uses_one_cached_fallback_even_after_recovery() {
        let root = tempfile::tempdir().unwrap();
        // A non-directory blocks salt creation even when run as root.
        let home = root.path().join("blocked");
        fs::write(&home, []).unwrap();
        let digest = hash_for_log(&home, "room:secret").await;
        assert!(!digest.contains("secret"));
        fs::remove_file(&home).unwrap();
        fs::create_dir(&home).unwrap();
        assert_eq!(hash_for_log(&home, "room:secret").await, digest);
        assert_ne!(hash_for_log(&home, "other").await, digest);
        assert!(!home.join("log_hash_salt").exists());
    }
}
