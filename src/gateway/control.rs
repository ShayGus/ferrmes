//! The control socket: a Unix socket found through the home. It takes one JSON line and sends one back.
//!
//! The `hermes` command finds the gateway here, and gets a ticket for the WebSocket here.

use std::{
    env, fs,
    fs::{DirBuilder, Permissions},
    io::{self, Write},
    os::unix::{
        ffi::OsStrExt,
        fs::{DirBuilderExt, FileTypeExt, MetadataExt, PermissionsExt},
    },
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use rustix::io::Errno;
use sha2::{Digest, Sha256};
use tempfile::TempDir;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{UnixListener, UnixStream},
};

use super::{
    Gateway, home::ProfileHome, ownership::replace_private_file, socket_path_fits, verbs::answer,
};

const LONGEST_REQUEST: u64 = 64 * 1024;
const TIMEOUT: Duration = Duration::from_secs(2);
const ONLY_OWNER: u32 = 0o600;
const ONLY_OWNER_FOLDER: u32 = 0o700;
const FOR_OTHERS: u32 = 0o077;

#[derive(Debug, thiserror::Error)]
#[error("cannot open the control socket {path}", path = .path.display())]
pub(crate) struct ControlError {
    path: PathBuf,
    source: io::Error,
}

/// The open socket and its files. The files are removed when this value is dropped.
pub(super) struct ControlSocket {
    listener: UnixListener,
    files: Vec<PathBuf>,
    /// The folder of a socket that is not in the home.
    _folder: Option<TempDir>,
}

impl ControlSocket {
    /// Opens the socket. The caller must own the home, because an old socket is replaced.
    pub(super) async fn open(home: &ProfileHome) -> Result<Self, ControlError> {
        Self::open_with(home, &short_folders(), listen).await
    }

    /// Opens the socket in the home, or in one of the folders `short` if the home cannot hold it:
    /// its path is too long, or its file system has no private sockets.
    async fn open_with(
        home: &ProfileHome,
        short: &[PathBuf],
        listen: impl AsyncFn(&Path) -> io::Result<UnixListener>,
    ) -> Result<Self, ControlError> {
        let direct = home.path().join("gateway.sock");
        if socket_path_fits(&direct) {
            match listen(&direct).await {
                Ok(listener) => {
                    return Ok(Self {
                        listener,
                        files: vec![direct],
                        _folder: None,
                    });
                }
                Err(error) if is_not_supported(&error) => {
                    tracing::warn!(%error, "the home cannot hold the control socket, so a short folder gets it");
                }
                Err(source) => {
                    return Err(ControlError {
                        path: direct,
                        source,
                    });
                }
            }
        }
        let pointer = home.path().join("gateway.sock.path");
        Self::open_elsewhere(home, short, &pointer, listen)
            .await
            .map_err(|source| ControlError {
                path: pointer,
                source,
            })
    }

    /// Opens the socket in a folder with a short path, and writes the path in the home.
    async fn open_elsewhere(
        home: &ProfileHome,
        short: &[PathBuf],
        pointer: &Path,
        listen: impl AsyncFn(&Path) -> io::Result<UnixListener>,
    ) -> io::Result<Self> {
        // The client finds the socket only if the folder and the socket have these names.
        let digest =
            base16ct::lower::encode_string(&Sha256::digest(home.path().as_os_str().as_bytes()));
        let name = format!("hermes-gw-{}", &digest[..16]);
        let path_in = |parent: &Path| parent.join(&name).join("control.sock");
        let parent = short
            .iter()
            .find(|parent| socket_path_fits(&path_in(parent)))
            .ok_or(io::ErrorKind::InvalidFilename)?;
        make_private_folder(&parent.join(&name))?;
        // Another user can make a folder with this name first. Then a folder with a new name is used.
        let new_folder = if is_private_folder(&parent.join(&name))? {
            None
        } else {
            let folder = tempfile::Builder::new().prefix("hgw-").tempdir_in(parent)?;
            make_private_folder(&folder.path().join(&name))?;
            Some(folder)
        };
        let path = path_in(new_folder.as_ref().map_or(parent, TempDir::path));
        if !socket_path_fits(&path) {
            return Err(io::ErrorKind::InvalidFilename.into());
        }
        let mut socket = Self {
            listener: listen(&path).await?,
            files: vec![path.clone()],
            _folder: new_folder,
        };
        replace_private_file(pointer, |file| file.write_all(path.as_os_str().as_bytes()))?;
        socket.files.push(pointer.to_owned());
        Ok(socket)
    }

    /// Answers requests until the future is dropped.
    pub(super) async fn serve(&self, gateway: &Arc<Gateway>) -> ! {
        loop {
            match self.listener.accept().await {
                Ok((stream, _)) => {
                    let gateway = Arc::clone(gateway);
                    // The task ends by itself after the timeout.
                    tokio::spawn(async move {
                        match tokio::time::timeout(TIMEOUT, converse(stream, &gateway)).await {
                            Ok(Ok(())) => {}
                            Ok(Err(error)) => tracing::debug!(%error, "a control request failed"),
                            Err(_) => tracing::debug!("a control request was too slow"),
                        }
                    });
                }
                Err(error) => {
                    // For example, too many files are open. That can pass.
                    tracing::warn!(%error, "the control socket cannot take a connection");
                    tokio::time::sleep(TIMEOUT).await;
                }
            }
        }
    }
}

impl Drop for ControlSocket {
    fn drop(&mut self) {
        for path in &self.files {
            if let Err(error) = fs::remove_file(path) {
                tracing::warn!(%error, path = %path.display(), "cannot remove a file");
            }
        }
    }
}

/// The folders for the socket of a home that cannot hold it, the best one first.
fn short_folders() -> Vec<PathBuf> {
    short_folders_with(
        env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from),
        env::temp_dir(),
    )
}

fn short_folders_with(of_user: Option<PathBuf>, temporary: PathBuf) -> Vec<PathBuf> {
    let of_user =
        of_user.filter(|folder| folder.is_absolute() && is_private_folder(folder).unwrap_or(false));
    of_user
        .into_iter()
        .chain([temporary, "/tmp".into()])
        .collect()
}

fn make_private_folder(path: &Path) -> io::Result<()> {
    match DirBuilder::new().mode(ONLY_OWNER_FOLDER).create(path) {
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(()),
        made => made,
    }
}

fn is_private_folder(path: &Path) -> io::Result<bool> {
    let found = fs::symlink_metadata(path)?;
    Ok(found.is_dir() && is_mine(&found) && found.mode() & FOR_OTHERS == 0)
}

/// Whether the file system cannot have the socket. Some systems have two numbers for this.
fn is_not_supported(error: &io::Error) -> bool {
    Errno::from_io_error(error)
        .is_some_and(|number| [Errno::OPNOTSUPP, Errno::NOTSUP].contains(&number))
}

fn is_mine(found: &fs::Metadata) -> bool {
    found.uid() == rustix::process::getuid().as_raw()
}

/// Opens a socket that only this user can use, in the place of an old one.
async fn listen(path: &Path) -> io::Result<UnixListener> {
    listen_with(
        path,
        |path| fs::symlink_metadata(path),
        |path| fs::set_permissions(path, Permissions::from_mode(ONLY_OWNER)),
        |path| fs::remove_file(path),
    )
    .await
}

async fn listen_with(
    path: &Path,
    metadata: impl Fn(&Path) -> io::Result<fs::Metadata>,
    chmod: impl Fn(&Path) -> io::Result<()>,
    remove: impl Fn(&Path) -> io::Result<()>,
) -> io::Result<UnixListener> {
    match metadata(path) {
        Ok(old) if old.is_symlink() || !is_mine(&old) => {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        // A gateway that was killed left it.
        Ok(old) => remove(path).map_err(|error| match Errno::from_io_error(&error) {
            Some(Errno::INVAL) if old.file_type().is_socket() => Errno::OPNOTSUPP.into(),
            _ => error,
        })?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let listener = match UnixListener::bind(path) {
        // Some shared folders do not show an old socket.
        Err(error) if error.kind() == io::ErrorKind::AddrInUse && nobody_listens(path).await => {
            remove(path)?;
            UnixListener::bind(path)?
        }
        listener => listener?,
    };
    // `converse` checks the user too, so nobody can use the moment before this line. Some file
    // systems refuse this or ignore it. `check_private` finds both.
    if let Err(error) = chmod(path) {
        tracing::debug!(%error, "cannot set the permissions of the control socket");
    }
    if let Err(problem) = check_private(path) {
        drop(listener);
        if let Err(error) = remove(path) {
            tracing::warn!(%error, path = %path.display(), "cannot remove a file");
        }
        return Err(problem);
    }
    Ok(listener)
}

async fn nobody_listens(path: &Path) -> bool {
    match UnixStream::connect(path).await {
        Ok(_) => false,
        Err(error) => matches!(
            error.kind(),
            io::ErrorKind::ConnectionRefused | io::ErrorKind::NotFound
        ),
    }
}

/// Checks that the file system keeps the socket private.
fn check_private(path: &Path) -> io::Result<()> {
    let found = fs::symlink_metadata(path)?;
    if !found.file_type().is_socket() || !is_mine(&found) {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    if found.mode() & FOR_OTHERS != 0 {
        return Err(Errno::OPNOTSUPP.into());
    }
    Ok(())
}

async fn converse(mut stream: UnixStream, gateway: &Gateway) -> io::Result<()> {
    if stream.peer_cred()?.uid() != rustix::process::getuid().as_raw() {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let mut line = Vec::new();
    // One byte more than the limit shows that the line is too long.
    let length = BufReader::new((&mut stream).take(LONGEST_REQUEST + 1))
        .read_until(b'\n', &mut line)
        .await?;
    if !(1..=LONGEST_REQUEST).contains(&(length as u64)) {
        return Ok(());
    }
    let mut reply = answer(gateway, &line).await.to_string();
    reply.push('\n');
    stream.write_all(reply.as_bytes()).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gateway::{home::HomeSources, rights::Rights};
    use std::{cell::Cell, os::unix::fs::symlink};

    fn home_in(folder: &Path) -> ProfileHome {
        ProfileHome::open(HomeSources {
            profile: None,
            hermes_home: Some(folder.join("home")),
            user_home: None,
            rights: Rights::default(),
        })
        .unwrap()
    }

    fn mode(path: &Path) -> u32 {
        fs::symlink_metadata(path).unwrap().mode() & 0o777
    }

    /// Opens sockets, but not in this home. Such a file system is hard to have in a test.
    fn except_in(home: &ProfileHome) -> impl AsyncFn(&Path) -> io::Result<UnixListener> + Copy {
        async |path| {
            if path.starts_with(home.path()) {
                Err(Errno::OPNOTSUPP.into())
            } else {
                listen(path).await
            }
        }
    }

    /// The case of `test_home_refusing_sockets_listens_on_private_fallback_both_clients_reach` in
    /// Hermes.
    #[tokio::test]
    async fn a_home_without_sockets_has_its_socket_in_a_private_folder() {
        let folder = tempfile::tempdir().unwrap();
        let home = home_in(folder.path());
        let short = [folder.path().to_owned()];
        let pointer = home.path().join("gateway.sock.path");
        for _ in 0..2 {
            let socket = ControlSocket::open_with(&home, &short, except_in(&home))
                .await
                .unwrap();
            let path = PathBuf::from(fs::read_to_string(&pointer).unwrap());
            assert!(path.ends_with("control.sock") && !path.starts_with(home.path()));
            assert_eq!(mode(&path), ONLY_OWNER);
            assert_eq!(mode(path.parent().unwrap()), ONLY_OWNER_FOLDER);
            assert_eq!(mode(&pointer), ONLY_OWNER);
            UnixStream::connect(&path).await.unwrap();
            drop(socket);
            assert!(!path.exists() && !pointer.exists());
        }

        let other = async |_: &Path| Err(io::ErrorKind::PermissionDenied.into());
        let refused = ControlSocket::open_with(&home, &short, other).await.err();
        assert!(refused.unwrap().path.ends_with("gateway.sock"));
    }

    #[tokio::test]
    async fn a_folder_that_others_can_use_does_not_get_the_socket() {
        let folder = tempfile::tempdir().unwrap();
        let home = home_in(folder.path());
        let short = [folder.path().to_owned()];
        let pointer = home.path().join("gateway.sock.path");

        drop(
            ControlSocket::open_with(&home, &short, except_in(&home))
                .await
                .unwrap(),
        );
        let known = fs::read_dir(folder.path())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .find(|path| path != home.path())
            .unwrap();
        fs::set_permissions(&known, Permissions::from_mode(0o755)).unwrap();
        let socket = ControlSocket::open_with(&home, &short, except_in(&home))
            .await
            .unwrap();
        let path = PathBuf::from(fs::read_to_string(&pointer).unwrap());
        assert!(!path.starts_with(&known), "{}", path.display());
        assert_eq!(
            path.parent().unwrap().file_name(),
            known.file_name(),
            "the client needs this name"
        );
        assert_eq!(mode(path.parent().unwrap()), ONLY_OWNER_FOLDER);
        drop(socket);
        assert!(!path.parent().unwrap().parent().unwrap().exists());
    }

    /// The case of `test_unprivate_socket_falls_back_and_recovers_on_restart` in Hermes.
    #[test]
    fn a_socket_that_others_can_use_is_a_file_system_without_sockets() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("socket");
        let _listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        fs::set_permissions(&path, Permissions::from_mode(0o755)).unwrap();
        let problem = check_private(&path).unwrap_err();
        assert!(is_not_supported(&problem));
        fs::set_permissions(&path, Permissions::from_mode(ONLY_OWNER)).unwrap();
        check_private(&path).unwrap();
        let file = folder.path().join("file");
        fs::write(&file, "").unwrap();
        assert!(check_private(&file).is_err());
    }

    /// The case of `test_unprivate_socket_falls_back_and_recovers_on_restart` in Hermes.
    #[tokio::test]
    async fn unprivate_sockets_close_and_fall_back_even_when_the_inode_stays() {
        for refuses_chmod in [false, true] {
            for retained_inode in [false, true] {
                let folder = tempfile::tempdir().unwrap();
                let home = home_in(folder.path());
                let direct = home.path().join("gateway.sock");
                let pointer = home.path().join("gateway.sock.path");
                let chmod_attempts = Cell::new(0);
                let mut retained_identity = None;
                let listen = async |path: &Path| {
                    listen_with(
                        path,
                        |path| fs::symlink_metadata(path),
                        |path| {
                            if path == direct {
                                chmod_attempts.set(chmod_attempts.get() + 1);
                                fs::set_permissions(path, Permissions::from_mode(0o755))?;
                                if refuses_chmod {
                                    return Err(Errno::INVAL.into());
                                }
                                Ok(())
                            } else {
                                fs::set_permissions(path, Permissions::from_mode(ONLY_OWNER))
                            }
                        },
                        |path| {
                            if path == direct && retained_inode && chmod_attempts.get() > 0 {
                                Err(Errno::INVAL.into())
                            } else {
                                fs::remove_file(path)
                            }
                        },
                    )
                    .await
                };
                for _ in 0..2 {
                    let socket =
                        ControlSocket::open_with(&home, &[folder.path().to_owned()], &listen)
                            .await
                            .unwrap();
                    let path = PathBuf::from(fs::read_to_string(&pointer).unwrap());
                    assert_ne!(path, direct);
                    assert_eq!(mode(&path), ONLY_OWNER);
                    assert_eq!(mode(path.parent().unwrap()), ONLY_OWNER_FOLDER);
                    assert_eq!(mode(&pointer), ONLY_OWNER);
                    let mut client = UnixStream::connect(&path).await.unwrap();
                    let (mut accepted, _) = socket.listener.accept().await.unwrap();
                    client.write_all(b"private").await.unwrap();
                    let mut message = [0; 7];
                    accepted.read_exact(&mut message).await.unwrap();
                    assert_eq!(&message, b"private");
                    tokio::time::timeout(TIMEOUT, async {
                        while !nobody_listens(&direct).await {
                            tokio::task::yield_now().await;
                        }
                    })
                    .await
                    .unwrap();
                    if retained_inode {
                        let found = fs::symlink_metadata(&direct).unwrap();
                        let identity = (found.dev(), found.ino());
                        assert_eq!(*retained_identity.get_or_insert(identity), identity);
                    }
                    drop(socket);
                    assert!(!path.exists() && !pointer.exists());
                    assert_eq!(direct.exists(), retained_inode);
                }
                assert_eq!(chmod_attempts.get(), if retained_inode { 1 } else { 2 });
            }
        }
    }

    /// The case of `test_unstatable_socket_in_home_is_replaced_only_when_stale` in Hermes.
    #[tokio::test]
    async fn a_hidden_socket_is_replaced_only_when_nobody_listens() {
        for live in [false, true] {
            let folder = tempfile::tempdir().unwrap();
            let home = home_in(folder.path());
            let direct = home.path().join("gateway.sock");
            let old = UnixListener::bind(&direct).unwrap();
            let inode = fs::symlink_metadata(&direct).unwrap().ino();
            let old = if live {
                Some(old)
            } else {
                drop(old);
                None
            };
            let hidden = Cell::new(true);
            let listen = async |path: &Path| {
                listen_with(
                    path,
                    |path| {
                        if path == direct && hidden.get() {
                            Err(io::ErrorKind::NotFound.into())
                        } else {
                            fs::symlink_metadata(path)
                        }
                    },
                    |path| fs::set_permissions(path, Permissions::from_mode(ONLY_OWNER)),
                    |path| {
                        fs::remove_file(path)?;
                        hidden.set(false);
                        Ok(())
                    },
                )
                .await
            };
            let opened = ControlSocket::open_with(&home, &[folder.path().to_owned()], listen).await;
            if live {
                let error = opened.err().unwrap();
                assert_eq!(error.path, direct);
                assert_eq!(error.source.kind(), io::ErrorKind::AddrInUse);
                assert_eq!(fs::symlink_metadata(&direct).unwrap().ino(), inode);
                UnixStream::connect(&direct).await.unwrap();
            } else {
                let socket = opened.unwrap();
                assert_eq!(mode(&direct), ONLY_OWNER);
                UnixStream::connect(&direct).await.unwrap();
                drop(socket);
                assert!(!direct.exists());
            }
            assert_eq!(hidden.get(), live);
            assert!(!home.path().join("gateway.sock.path").exists());
            drop(old);
        }
    }

    /// The case of `test_long_home_prefers_the_private_runtime_dir` in Hermes.
    #[tokio::test]
    async fn only_a_private_runtime_directory_is_preferred_for_a_long_home() {
        let folder = tempfile::tempdir().unwrap();
        let home = home_in(&folder.path().join("long".repeat(40)));
        let runtime = folder.path().join("runtime");
        let temporary = folder.path().join("temp");
        fs::create_dir(&runtime).unwrap();
        fs::create_dir(&temporary).unwrap();
        for (permissions, expected) in [(0o700, &runtime), (0o755, &temporary)] {
            fs::set_permissions(&runtime, Permissions::from_mode(permissions)).unwrap();
            let short = short_folders_with(Some(runtime.clone()), temporary.clone());
            let socket = ControlSocket::open_with(&home, &short, listen)
                .await
                .unwrap();
            let pointer = home.path().join("gateway.sock.path");
            let path = PathBuf::from(fs::read_to_string(&pointer).unwrap());
            assert_eq!(path.parent().unwrap().parent().unwrap(), expected);
            assert_eq!(mode(&path), ONLY_OWNER);
            UnixStream::connect(&path).await.unwrap();
            drop(socket);
            assert!(!path.exists() && !pointer.exists());
        }
    }

    /// The case of `test_stale_socket_file_is_replaced_on_bind` in Hermes, and the checks before it.
    #[tokio::test]
    async fn an_old_file_is_replaced_and_a_link_is_not() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("gateway.sock");
        fs::write(&path, "").unwrap();
        drop(listen(&path).await.unwrap());
        assert!(path.exists(), "a killed gateway leaves its socket");
        let listener = listen(&path).await.unwrap();
        assert_eq!(mode(&path), ONLY_OWNER);
        assert!(!nobody_listens(&path).await);
        drop(listener);
        // A program that another test starts can hold a copy of the socket for a moment.
        let closed = async {
            while !nobody_listens(&path).await {
                tokio::task::yield_now().await;
            }
        };
        tokio::time::timeout(TIMEOUT, closed).await.unwrap();

        let link = folder.path().join("link");
        symlink(folder.path().join("target"), &link).unwrap();
        assert_eq!(
            listen(&link).await.unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
        assert!(link.is_symlink());
    }
}
