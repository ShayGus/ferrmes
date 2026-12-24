//! The secret that this installation signs its permits with. It is in a file that only the owner can read, and all
//! gateways of the installation use the same one. No setting and no answer shows it.

use std::{
    fs,
    io::{self, Write as _},
    os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _},
    path::{Path, PathBuf},
};

use rustix::rand::{GetRandomFlags, getrandom};
use serde_json::Value;

use super::grants::CHECK;
use crate::gateway::{
    access::ask::Done,
    automation::tools::fallible,
    busy::made,
    profiles::secrets::hmac_sha256,
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Bytes, HermesPath, is_true},
    },
};

const FILE: &str = ".room-link-grant-secret";
const BYTES: usize = 32;
const FOR_INSTALLATION: &[u8] = b"hermes-hosted-room-installation-grant-v1";
const FOR_KEY: &[u8] = b"hermes-hosted-room-grant-v1";
const LEAST_IN_KEY: usize = 8;

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.hosted_room_peer:_gateway_room_grant_secret_for_home",
        |call, home_value: String| async {
            let near = Live::name(call, "utils:publish_new_file");
            let secret = for_home(&near, Path::new(&home_value)).await?;
            Ok(Bytes(hmac_sha256(&secret, &[FOR_INSTALLATION]).to_vec()))
        }
    ),
    flow!(
        "gateway.hosted_room_peer:gateway_room_grant_secret",
        |call, root: Value| async {
            let near = Live::name(call, "os.path:realpath");
            let home = home_of(call, &near, root).await?;
            // Python keeps the secret, so the file is read one time.
            let find = "gateway.hosted_room_peer:_gateway_room_grant_secret_for_home";
            near.function::<Value>(find, [home]).await
        }
    ),
    flow!(
        "gateway.hosted_room_peer:gateway_room_grant_secret_available",
        |call, root: Value| async {
            let near = Live::name(call, "os.path:realpath");
            let home = PathBuf::from(home_of(call, &near, root).await?);
            match fs::read(home.join(FILE)) {
                Ok(secret) => Ok(secret.len() == BYTES),
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    let folder = home.ancestors().find(|folder| folder.exists());
                    let folder = folder.unwrap_or(&home).to_owned();
                    // The bits of `os.W_OK | os.X_OK`.
                    near.function("os:access", (HermesPath { path: folder }, 3))
                        .await
                }
                Err(_) => Ok(false),
            }
        }
    ),
    fallible!(
        "gateway.hosted_room_peer:derive_room_grant_secret",
        |_call, api_key: Value| {
            let key = api_key.as_str();
            let key = key.filter(|key| key.chars().count() >= LEAST_IN_KEY);
            let text = "room grants require a strong gateway API key";
            let secret = |key: &str| Bytes(hmac_sha256(key.as_bytes(), &[FOR_KEY]).to_vec());
            key.map(secret).ok_or_else(|| CHECK.fail(text))
        }
    ),
];

/// The home of the installation, and not the one of the profile that works now.
async fn home_of(call: &Call, near: &Live<'_>, root: Value) -> Done<String> {
    let mut root = root;
    if root.is_null() {
        root = call.get("$HERMES_HOME").unwrap_or_default();
        if !is_true(&root) {
            root = near
                .function("hermes_constants:get_hermes_home", ())
                .await?;
        }
    }
    let root = made("pathlib:Path", &[root]);
    near.call("", [made("os.path:expanduser", &[root])]).await
}

fn problem(error: &io::Error) -> HermesError {
    HermesError::os(error)
}

/// The secret of the file. The first gateway of the installation makes the file.
async fn for_home(near: &Live<'_>, home: &Path) -> Done<Vec<u8>> {
    fs::create_dir_all(home).map_err(|error| problem(&error))?;
    let path = home.join(FILE);
    if let Some(secret) = read(&path)? {
        return Ok(secret);
    }
    let (secret, new) = write(home).map_err(|error| problem(&error))?;
    let is_mine = publish(near, &new, &path).await;
    let gone = fs::remove_file(&new);
    let is_mine = is_mine?;
    if let Err(error) = gone
        && error.kind() != io::ErrorKind::NotFound
    {
        return Err(problem(&error));
    }
    if is_mine {
        return Ok(secret);
    }
    // Another gateway was faster.
    let missing = || problem(&io::ErrorKind::NotFound.into());
    read(&path)?.ok_or_else(missing)
}

fn read(path: &Path) -> Done<Option<Vec<u8>>> {
    let secret = match fs::read(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        secret => secret.map_err(|error| problem(&error))?,
    };
    if secret.len() != BYTES {
        return Err(CHECK.fail("gateway RoomLink secret is invalid"));
    }
    let close = || {
        let mode = fs::metadata(path)?.permissions().mode();
        if mode & 0o077 != 0 {
            fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
        }
        io::Result::Ok(())
    };
    close().map_err(|error| problem(&error))?;
    Ok(Some(secret))
}

/// A new secret in a file that has another name for now, so that nobody reads a half of it.
fn write(home: &Path) -> io::Result<(Vec<u8>, PathBuf)> {
    let (mut secret, mut name) = ([0; BYTES], [0; 8]);
    getrandom(&mut secret, GetRandomFlags::empty())?;
    getrandom(&mut name, GetRandomFlags::empty())?;
    let name = base16ct::lower::encode_string(&name);
    let new = home.join(format!(".{FILE}.{}.{name}", std::process::id()));
    let mut options = fs::OpenOptions::new();
    let mut file = options
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&new)?;
    let done = file.write_all(&secret).and_then(|()| file.sync_all());
    if let Err(error) = done {
        fs::remove_file(&new)?;
        return Err(error);
    }
    Ok((secret.to_vec(), new))
}

/// Gives the new file its right name, unless there is one with this name. Returns whether it did.
async fn publish(near: &Live<'_>, new: &Path, path: &Path) -> Done<bool> {
    match fs::hard_link(new, path) {
        Ok(()) => {
            let sync = |home: &Path| fs::File::open(home)?.sync_all();
            let done = path.parent().map_or(Ok(()), sync);
            done.map_err(|error| problem(&error))?;
            Ok(true)
        }
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(false),
        Err(_) => {
            // This disk has no second names for a file. Hermes has its own way for that.
            let paths = [new, path].map(|path| HermesPath {
                path: path.to_owned(),
            });
            near.call("", paths).await
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_is_only_for_the_owner() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join(FILE);
        assert!(read(&path).unwrap().is_none());
        let (secret, new) = write(home.path()).unwrap();
        assert_eq!(secret.len(), BYTES);
        fs::rename(new, &path).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(read(&path).unwrap(), Some(secret));
        let mode = fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        fs::write(&path, "short").unwrap();
        read(&path).unwrap_err();
    }
}
