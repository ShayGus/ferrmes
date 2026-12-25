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
fn publish(temporary: &Path, path: &Path) -> io::Result<()> {
    match fs::hard_link(temporary, path) {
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
        .and_then(|()| publish(&temporary, &path));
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
}
