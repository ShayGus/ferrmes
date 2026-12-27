//! The open files of all programs on macOS, from the library `libproc` of the system.

use std::{
    collections::BTreeSet,
    ffi::OsStr,
    fs, io,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    process,
    sync::LazyLock,
};

use caseless::default_case_fold_str;
use libproc::{
    bsd_info::BSDInfo,
    file_info::{ListFDs, PIDFDInfo, PIDFDInfoFlavor, ProcFDInfo, ProcFDType, pidfdinfo},
    proc_pid::{listpidinfo, pidinfo},
    processes::{ProcFilter, pids_by_type},
};
use nix::errno::Errno as SystemError;
use rustix::{
    io::Errno,
    process::{Pid, test_kill_process},
};
use tracing::{debug, warn};

use crate::{
    files::{FileId, LOG, SHARED_MEMORY, beside, resolved},
    hermes_format::{LOG as HERMES_LOG, abspath, os_error, show_path},
};

use super::{
    Holder, WatchedFiles, deleted_path,
    scan::{OpenFile, Scan, Watched},
};

/// Hermes asks the library `psutil` here, and that one hides a file without a name. [`uses_deleted_log`] finds those.
pub(crate) fn foreign_holders(database: &Path, _hermes_home: Option<&Path>) -> Vec<Holder> {
    let WatchedFiles {
        files, mut found, ..
    } = WatchedFiles::of(database);
    if let Err(error) = search(&files, &mut found) {
        warn!(
            target: "hermes_state_holders",
            "Could not prove state.db has no foreign holders; deferring structural maintenance: {error}",
        );
        found.push(Holder {
            pid: None,
            file: format!("open-file scan failed: {error}").into(),
        });
    }
    found
}

fn search(files: &[PathBuf], found: &mut Vec<Holder>) -> Result<(), String> {
    let mut pids = pids_by_type(ProcFilter::All).map_err(|error| os_error(&error, &[]))?;
    pids.sort_unstable();
    for pid in pids {
        if pid == 0 || pid == process::id() {
            continue;
        }
        let names = match names_of(pid) {
            Ok(names) => names,
            // The program is gone, or it is one of another user.
            Err(Fault::Hidden) => continue,
            Err(Fault::Other(error)) => return Err(error),
        };
        for name in names {
            let path = resolved(&name);
            let path = abspath(deleted_path(&path).unwrap_or(&path));
            if files.contains(&path) {
                found.push(Holder {
                    pid: Some(pid),
                    file: name.into(),
                });
            }
        }
    }
    Ok(())
}

enum Fault {
    Hidden,
    Other(String),
}

/// The names of the normal files that a program has open. One error hides all of them, as in `psutil`.
fn names_of(pid: u32) -> Result<Vec<PathBuf>, Fault> {
    let mut names = Vec::new();
    for file in open_files(pid).map_err(|error| {
        // `psutil` asks twice. Only the second time tells that a program has no open file.
        let call = match error.raw_os_error() {
            None => "proc_pidinfo(PROC_PIDLISTFDS) 2/2",
            Some(_) => "proc_pidinfo(PROC_PIDLISTFDS) 1/2",
        };
        fault(pid, &error, call)
    })? {
        if !matches!(file.proc_fdtype.into(), ProcFDType::VNode) {
            continue;
        }
        let info = match file_info(pid, file.proc_fd) {
            Ok(info) => info,
            Err(error) if is_closed(&error) => continue,
            Err(error) => return Err(fault(pid, &error, "proc_pidinfo(PROC_PIDFDVNODEPATHINFO)")),
        };
        let name = PathBuf::from(OsStr::from_bytes(info.path()));
        match fs::metadata(&name) {
            Ok(metadata) if metadata.is_file() => names.push(name),
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
                return Err(Fault::Hidden);
            }
            _ => {}
        }
    }
    Ok(names)
}

fn is_closed(error: &io::Error) -> bool {
    [Errno::NOENT, Errno::BADF]
        .iter()
        .any(|closed| error.raw_os_error() == Some(closed.raw_os_error()))
}

fn fault(pid: u32, error: &io::Error, call: &str) -> Fault {
    let is_there = || {
        let pid = i32::try_from(pid).ok().and_then(Pid::from_raw);
        pid.is_some_and(|pid| test_kill_process(pid) != Err(Errno::SRCH))
    };
    match error.raw_os_error() {
        None if is_there() && !is_zombie(pid) => Fault::Other(format!("{call} syscall failed")),
        None => Fault::Hidden,
        Some(number)
            if [Errno::PERM, Errno::ACCESS, Errno::SRCH]
                .iter()
                .any(|hidden| hidden.raw_os_error() == number) =>
        {
            Fault::Hidden
        }
        Some(_) => Fault::Other(format!("{} (originated from {call})", os_error(error, &[]))),
    }
}

/// A program that ended, and whose parent did not ask for its result yet.
fn is_zombie(pid: u32) -> bool {
    /// `SZOMB` in `sys/proc.h`.
    const ZOMBIE: u32 = 5;
    /// With this argument the system also shows such a program.
    const ALSO_ZOMBIES: u64 = 1;

    i32::try_from(pid)
        .ok()
        .and_then(|pid| pidinfo::<BSDInfo>(pid, ALSO_ZOMBIES).ok())
        .is_some_and(|info| info.pbi_status == ZOMBIE)
}

/// The number of the file counts here, because the system shows the name as the program wrote it.
pub(crate) fn count(database: &Path) -> Option<usize> {
    let id = FileId::read(&resolved(database)).ok()?;
    let mut pids = BTreeSet::new();
    walk(&mut |file| {
        if file.id == id {
            pids.insert(file.pid);
        }
    });
    Some(pids.len())
}

pub(crate) fn uses_deleted_log(database: &Path) -> bool {
    !deleted_log_holders(database).is_empty()
}

pub(crate) fn deleted_log_holders(database: &Path) -> Vec<u32> {
    static SCAN: LazyLock<Scan> = LazyLock::new(|| {
        Scan::new(|show| {
            walk(show);
            Ok(())
        })
    });
    let base = resolved(&abspath(database));
    let watched: Watched = [LOG, SHARED_MEMORY]
        .map(|suffix| beside(&base, suffix))
        .into_iter()
        // The names that the system gives have a sign in place of an unknown byte. So Hermes never finds such a path.
        .filter_map(|path| Some((key(path.to_str()?), path)))
        .collect();
    // The number tells if the log is still the one with the name. The count of its names does not: a lost log can have a
    // second name, such as one in a backup.
    let is_lost = |id, path: &Path| FileId::read(path).ok() != Some(id);
    match SCAN.holders(database, watched, is_lost) {
        Ok(found) => {
            let mut pids: Vec<_> = found.iter().map(|file| file.pid).collect();
            let mut known = BTreeSet::new();
            pids.retain(|pid| known.insert(*pid));
            pids
        }
        Err(error) => {
            debug!(
                target: HERMES_LOG,
                "deleted-WAL holder scan failed for {}: {error}",
                show_path(database),
            );
            Vec::new()
        }
    }
}

/// The system shows a name as the program wrote it, and most disks see no difference between large and small letters.
fn key(name: &str) -> String {
    default_case_fold_str(name)
}

/// A program that nobody can look at is left out. Without a list of the programs there is nothing to see, as in Hermes.
fn walk(show: &mut dyn FnMut(OpenFile)) {
    for pid in pids_by_type(ProcFilter::All).unwrap_or_default() {
        for file in open_files(pid).unwrap_or_default() {
            let Ok(info) = file_info(pid, file.proc_fd) else {
                continue;
            };
            let name = String::from_utf8_lossy(info.path()).into_owned();
            show(OpenFile {
                pid,
                key: key(&name),
                name,
                id: FileId {
                    device: info.device.into(),
                    inode: info.inode,
                },
            });
        }
    }
}

fn open_files(pid: u32) -> io::Result<Vec<ProcFDInfo>> {
    let pid = i32::try_from(pid).map_err(io::Error::other)?;
    let mut most = 512;
    loop {
        SystemError::clear();
        let files = listpidinfo::<ListFDs>(pid, most).map_err(|text| system_error(&text))?;
        // A full list can have lost some.
        if files.len() < most {
            return Ok(files);
        }
        most *= 2;
    }
}

fn file_info(pid: u32, file: i32) -> io::Result<FileInfo> {
    let pid = i32::try_from(pid).map_err(io::Error::other)?;
    SystemError::clear();
    pidfdinfo::<FileInfo>(pid, file).map_err(|text| system_error(&text))
}

/// `libproc` gives the number of the error only in its text. The number 0 means that the system did not say why. Without
/// a clear before the call, the number can be the one of an older error.
fn system_error(text: &str) -> io::Error {
    let number = text
        .split_once("errno = ")
        .and_then(|(_, rest)| rest.split(',').next()?.parse().ok());
    match number {
        Some(number) if number != 0 => io::Error::from_raw_os_error(number),
        _ => io::Error::other(text.to_owned()),
    }
}

/// `struct vnode_fdinfowithpath`. The system fills all its 1200 bytes, and this names only the parts that count here.
#[repr(C)]
struct FileInfo {
    _before_device: [u8; 24],
    device: u32,
    _before_inode: [u8; 4],
    inode: u64,
    _before_name: [u8; 136],
    name: [u8; 1024],
}

const _: () = assert!(size_of::<FileInfo>() == 1200);

impl Default for FileInfo {
    fn default() -> Self {
        Self {
            _before_device: [0; 24],
            device: 0,
            _before_inode: [0; 4],
            inode: 0,
            _before_name: [0; 136],
            name: [0; 1024],
        }
    }
}

impl PIDFDInfo for FileInfo {
    fn flavor() -> PIDFDInfoFlavor {
        PIDFDInfoFlavor::VNodePathInfo
    }
}

impl FileInfo {
    fn path(&self) -> &[u8] {
        self.name
            .split(|byte| *byte == 0)
            .next()
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use std::{
        io::Read,
        os::{fd::AsRawFd, unix::fs::PermissionsExt},
        process::{Child, Command, Stdio},
        thread,
        time::{Duration, Instant},
    };

    use rustix::process::{Resource, getrlimit, setrlimit};

    use super::*;

    /// The first list has 512 places. Hermes asks again with more when a list is full.
    #[test]
    fn a_long_list_of_open_files_is_complete() {
        let mut limit = getrlimit(Resource::Nofile);
        limit.current = Some(4096);
        setrlimit(Resource::Nofile, limit).unwrap();
        let home = tempfile::tempdir().unwrap();
        let file = fs::File::create(home.path().join("state.db")).unwrap();
        let files: Vec<_> = (0..1100).map(|_| file.try_clone().unwrap()).collect();
        let found = open_files(process::id()).unwrap();
        let numbers: Vec<_> = found.iter().map(|file| file.proc_fd).collect();
        for file in &files {
            assert!(numbers.contains(&file.as_raw_fd()));
        }
    }

    fn shell(script: &str, arguments: &[&Path]) -> Child {
        let mut program = Command::new("sh");
        program.args(["-c", script, "sh"]).args(arguments);
        let mut child = program
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        // The program writes a line when its files are open.
        let mut line = [0];
        child
            .stdout
            .as_mut()
            .unwrap()
            .read_exact(&mut line)
            .unwrap();
        child
    }

    /// `psutil` leaves out what is no normal file or has no name. One name that it cannot look at hides the program.
    #[test]
    fn only_normal_files_with_a_name_count() {
        let home = tempfile::tempdir().unwrap();
        let home = home.path().canonicalize().unwrap();
        let folder = home.join("folder");
        let [file, removed] = ["state.db", "removed"].map(|name| folder.join(name));
        fs::create_dir(&folder).unwrap();
        for path in [&file, &removed] {
            fs::write(path, "").unwrap();
        }
        let script = r#"exec 3<"$1" 4<"$2" 5<"$3"; echo; read end"#;
        let mut child = shell(script, &[&folder, &removed, &file]);
        fs::remove_file(&removed).unwrap();
        let names = names_of(child.id()).ok().unwrap();
        assert!(names.contains(&file));
        assert!(!names.contains(&folder) && !names.contains(&removed));
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o000)).unwrap();
        assert!(matches!(names_of(child.id()), Err(Fault::Hidden)));
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o700)).unwrap();
        drop(child.stdin.take());
        child.wait().unwrap();
    }

    /// `psutil_raise_for_pid`, and what `_psosx.py` makes of its errors.
    #[test]
    fn an_error_counts_only_for_a_program_that_runs() {
        let text = |pid, number: Option<i32>| {
            let error = number.map_or_else(|| io::Error::other(""), io::Error::from_raw_os_error);
            match fault(pid, &error, "call") {
                Fault::Hidden => None,
                Fault::Other(text) => Some(text),
            }
        };
        let mut child = shell("echo; read end", &[]);
        let pid = child.id();
        assert_eq!(text(pid, None).as_deref(), Some("call syscall failed"));
        for number in [1, 3, 13] {
            assert_eq!(text(pid, Some(number)), None);
        }
        assert_eq!(
            text(pid, Some(22)).as_deref(),
            Some("[Errno 22] Invalid argument (originated from call)")
        );
        drop(child.stdin.take());
        // The end of the output comes a moment before the end of the program.
        let end = Instant::now() + Duration::from_secs(60);
        while !is_zombie(pid) {
            assert!(Instant::now() < end);
            thread::yield_now();
        }
        assert_eq!(text(pid, None), None);
        child.wait().unwrap();
        assert_eq!(text(pid, None), None);
    }

    #[test]
    fn a_file_that_was_closed_is_no_error() {
        for (number, expected) in [(2, true), (9, true), (22, false)] {
            assert_eq!(is_closed(&io::Error::from_raw_os_error(number)), expected);
        }
    }

    /// The texts are those of `libproc` 0.14.11.
    #[test]
    fn an_error_without_a_reason_has_no_number() {
        for (number, expected) in [(0, None), (3, Some(3))] {
            let text = format!("return code = 0, errno = {number}, message = 'x'");
            assert_eq!(system_error(&text).raw_os_error(), expected);
        }
    }
}
