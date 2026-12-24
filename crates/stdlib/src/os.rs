//! `os`, without the environment and `os.path`.

use std::{
    fs, io,
    os::unix::{ffi::OsStrExt, process::CommandExt},
    path::{Path as FilePath, PathBuf},
    process, thread,
};

use futures_util::future::BoxFuture;
use rustix::{
    fs::{
        Access, AtFlags, CWD, FileType, Gid, Mode, OFlags, SeekFrom, Stat, Timespec, Timestamps,
        Uid,
    },
    io::{Errno, FdFlags},
    process::{Pid, Signal},
};

use crate::{
    arguments::class_name,
    descriptors,
    errors::{self, InPython},
    forms::value,
    iterate::{Source, iterator, over},
    os_path,
    prelude::*,
    record::items_of,
};

/// `os.stat_result`.
pub(crate) struct Status(pub(crate) Stat);

/// `st_mtime` and the like. Python makes a float from the two parts.
#[expect(
    clippy::cast_precision_loss,
    reason = "the time of a file is a float in Python too"
)]
pub(crate) fn seconds(whole: i64, nanos: i64) -> f64 {
    let part = nanos as f64 * 1e-9;
    whole as f64 + part
}

impl Status {
    fn times(&self) -> [(i64, i64); 3] {
        let nanos = |nanos: u64| i64::try_from(nanos).unwrap_or_default();
        let stat = &self.0;
        [
            (stat.st_atime, nanos(stat.st_atime_nsec)),
            (stat.st_mtime, nanos(stat.st_mtime_nsec)),
            (stat.st_ctime, nanos(stat.st_ctime_nsec)),
        ]
    }

    /// `st_mtime`.
    pub(crate) fn changed(&self) -> f64 {
        let (whole, nanos) = self.times()[1];
        seconds(whole, nanos)
    }

    /// The ten numbers of the tuple.
    fn numbers(&self) -> [i128; 10] {
        let stat = &self.0;
        let [read, changed, made] = self.times().map(|(whole, _)| i128::from(whole));
        [
            stat.st_mode.into(),
            stat.st_ino.into(),
            stat.st_dev.into(),
            stat.st_nlink.into(),
            stat.st_uid.into(),
            stat.st_gid.into(),
            stat.st_size.into(),
            read,
            changed,
            made,
        ]
    }
}

const NUMBERS: [&str; 10] = [
    "st_mode", "st_ino", "st_dev", "st_nlink", "st_uid", "st_gid", "st_size", "st_atime",
    "st_mtime", "st_ctime",
];

impl Object for Status {
    fn class(&self) -> &'static str {
        "os:stat_result"
    }

    fn get(&self, name: &str) -> Option<Val> {
        let time = |name: &str| {
            ["st_atime", "st_mtime", "st_ctime"]
                .iter()
                .position(|known| *known == name)
        };
        if let Some(place) = time(name) {
            let (whole, nanos) = self.times()[place];
            return Some(seconds(whole, nanos).into());
        }
        if let Some(place) = name.strip_suffix("_ns").and_then(time) {
            let (whole, nanos) = self.times()[place];
            return Some((i128::from(whole) * 1_000_000_000 + i128::from(nanos)).into());
        }
        match name {
            "st_blksize" => return Some(i128::from(self.0.st_blksize).into()),
            "st_blocks" => return Some(i128::from(self.0.st_blocks).into()),
            "st_rdev" => return Some(self.0.st_rdev.into()),
            _ => {}
        }
        let place = NUMBERS.iter().position(|known| *known == name)?;
        Some(self.numbers()[place].into())
    }

    fn repr(&self) -> Option<String> {
        let parts = NUMBERS.iter().zip(self.numbers());
        let parts: Vec<_> = parts
            .map(|(name, number)| format!("{name}={number}"))
            .collect();
        Some(format!("os.stat_result({})", parts.join(", ")))
    }

    fn key(&self) -> Option<Val> {
        Some(Val::tuple(self.numbers().map(Val::from)))
    }
}

/// `os.stat` for a path or for the number of an open file.
fn stat(args: &Args) -> Result<Val> {
    let value = args.given(0, "path").unwrap_or(&Val::None);
    if let Some(number) = value.int() {
        return Ok(Val::object(Status(
            rustix::fs::fstat(file(number)?).here()?,
        )));
    }
    let path = path_of(value)?;
    let stat = if args.flag(usize::MAX, "follow_symlinks", true) {
        rustix::fs::stat(&path)
    } else {
        rustix::fs::lstat(&path)
    };
    Ok(Val::object(Status(stat.at(&path)?)))
}

pub(crate) fn lstat(args: &Args) -> Result<Val> {
    let path = args.path(0, "path")?;
    Ok(Val::object(Status(rustix::fs::lstat(&path).at(&path)?)))
}

fn file(number: i128) -> Result<descriptors::Descriptor> {
    let number = i32::try_from(number);
    descriptors::find(number.map_err(|_| os_error(Errno::BADF.raw_os_error(), &[]))?)
}

/// The open file with the number that is the first argument.
fn given_file(args: &Args) -> Result<descriptors::Descriptor> {
    let value = args.given(0, "fd").unwrap_or(&Val::None);
    match int_of(value) {
        Some(number) => file(number),
        None => Err(type_error(format!(
            "'{}' object cannot be interpreted as an integer",
            class_name(value)
        ))),
    }
}

fn mode(args: &Args, place: usize, default: u32) -> Result<Mode> {
    let mode = args.whole(place, "mode")?;
    Ok(Mode::from_raw_mode(mode.map_or(default, bits)))
}

/// The bits of a number, as C takes them.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "C does the same"
)]
fn bits(number: i64) -> u32 {
    number as u32
}

fn open(args: &Args) -> Result<i32> {
    let path = args.path(0, "path")?;
    let flags = OFlags::from_bits_retain(bits(args.need_whole(1, "flags")?)) | OFlags::CLOEXEC;
    let file = rustix::fs::open(&path, flags, mode(args, 2, 0o777)?).at(&path)?;
    Ok(descriptors::keep(file))
}

fn close(args: &Args) -> Result<()> {
    let number = args.need_whole(0, "fd")?;
    let number = i32::try_from(number).map_err(|_| os_error(Errno::BADF.raw_os_error(), &[]))?;
    descriptors::take(number).map(drop)
}

fn read(args: &Args) -> Result<Vec<u8>> {
    let length = usize::try_from(args.need_whole(1, "length")?);
    let length = length.map_err(|_| os_error(Errno::INVAL.raw_os_error(), &[]))?;
    let mut bytes = vec![0; length];
    let count = rustix::io::read(given_file(args)?, &mut bytes).here()?;
    bytes.truncate(count);
    Ok(bytes)
}

fn pread(args: &Args) -> Result<Vec<u8>> {
    let refused = |_| os_error(Errno::INVAL.raw_os_error(), &[]);
    let length = usize::try_from(args.need_whole(1, "n")?).map_err(refused)?;
    let offset = u64::try_from(args.need_whole(2, "offset")?).map_err(refused)?;
    let mut bytes = vec![0; length];
    let count = rustix::io::pread(given_file(args)?, &mut bytes, offset).here()?;
    bytes.truncate(count);
    Ok(bytes)
}

fn write(args: &Args) -> Result<usize> {
    let data = args.need(1, "data")?;
    let bytes = data.bytes();
    let bytes = bytes.ok_or_else(|| {
        type_error(format!(
            "a bytes-like object is required, not '{}'",
            class_name(data)
        ))
    })?;
    rustix::io::write(given_file(args)?, bytes).here()
}

/// `os.rename` and `os.replace`.
fn rename(args: &Args) -> Result<()> {
    let (from, to) = (args.path(0, "src")?, args.path(1, "dst")?);
    fs::rename(&from, &to).map_err(|error| io_error(&error, &[&from, &to]))
}

fn unlink(args: &Args) -> Result<()> {
    let path = args.path(0, "path")?;
    rustix::fs::unlink(&path).at(&path)
}

fn mkdir(args: &Args) -> Result<()> {
    let path = args.path(0, "path")?;
    rustix::fs::mkdir(&path, mode(args, 1, 0o777)?).at(&path)
}

/// `os.makedirs`: the folders above get the usual rights, and only the last one gets `mode`.
fn makedirs(args: &Args) -> Result<()> {
    let path = args.path(0, "name")?;
    make_folders(
        &path,
        mode(args, 1, 0o777)?,
        args.flag(2, "exist_ok", false),
    )
}

/// `os.makedirs(path, exist_ok=...)`.
pub(crate) fn make_all(path: &FilePath, may_exist: bool) -> Result<()> {
    make_folders(path, Mode::from_raw_mode(0o777), may_exist)
}

fn make_folders(path: &FilePath, mode: Mode, may_exist: bool) -> Result<()> {
    let text = path.as_os_str().as_bytes();
    let (mut head, mut tail) = os_path::split_bytes(text);
    if tail.is_empty() {
        (head, tail) = os_path::split_bytes(head);
    }
    let above = os_path::from_bytes(head);
    if !head.is_empty() && !tail.is_empty() && !above.exists() {
        match make_folders(&above, Mode::from_raw_mode(0o777), may_exist) {
            Err(error) if error.class() != "builtins:FileExistsError" => return Err(error),
            _ => {}
        }
        if tail == b"." {
            return Ok(());
        }
    }
    match rustix::fs::mkdir(path, mode) {
        Err(_) if may_exist && path.is_dir() => Ok(()),
        done => done.at(path),
    }
}

fn listdir(args: &Args) -> Result<Val> {
    let path = args.maybe_path(0, "path")?.unwrap_or_else(|| ".".into());
    let mut names = Vec::new();
    for entry in fs::read_dir(&path).at(&path)? {
        let name = entry.at(&path)?.file_name();
        names.push(name.to_string_lossy().into_owned());
    }
    Ok(names.into_iter().collect())
}

/// `os.DirEntry`.
pub(crate) struct Entry {
    pub(crate) path: PathBuf,
    name: String,
    kind: fs::FileType,
    number: u64,
}

impl Object for Entry {
    fn class(&self) -> &'static str {
        "os:DirEntry"
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "name" => Some(self.name.as_str().into()),
            "path" => Some(self.path.to_string_lossy().into_owned().into()),
            _ => None,
        }
    }

    fn repr(&self) -> Option<String> {
        Some(format!(
            "<DirEntry {}>",
            Val::from(self.name.as_str()).repr()
        ))
    }
}

impl Entry {
    fn is(args: &Args, is_kind: fn(&fs::FileType) -> bool) -> Result<bool> {
        let own = args.me::<Self>()?;
        if !own.kind.is_symlink() {
            return Ok(is_kind(&own.kind));
        }
        let follows = args.flag(usize::MAX, "follow_symlinks", true);
        Ok(follows && fs::metadata(&own.path).is_ok_and(|file| is_kind(&file.file_type())))
    }

    fn stat(args: &Args) -> Result<Val> {
        let own = args.me::<Self>()?;
        let stat = if args.flag(usize::MAX, "follow_symlinks", true) {
            rustix::fs::stat(&own.path)
        } else {
            rustix::fs::lstat(&own.path)
        };
        Ok(Val::object(Status(stat.at(&own.path)?)))
    }
}

/// `os.scandir`. It reads the folder at once, so nothing stays open.
struct Scan(Mutex<std::vec::IntoIter<Val>>);

impl Object for Scan {
    fn class(&self) -> &'static str {
        "os:ScandirIterator"
    }
}

fn entries(path: &FilePath) -> Result<Vec<Entry>> {
    use fs::DirEntry;
    use std::os::unix::fs::DirEntryExt;
    let read = |entry: io::Result<DirEntry>| {
        let entry = entry?;
        Ok(Entry {
            path: if path.as_os_str() == "." {
                entry.path()
            } else {
                path.join(entry.file_name())
            },
            name: entry.file_name().to_string_lossy().into_owned(),
            kind: entry.file_type()?,
            number: entry.ino(),
        })
    };
    let all = fs::read_dir(path).at(path)?;
    all.map(read).collect::<io::Result<_>>().at(path)
}

fn scandir(args: &Args) -> Result<Val> {
    let path = args.maybe_path(0, "path")?.unwrap_or_else(|| ".".into());
    let entries: Vec<_> = entries(&path)?.into_iter().map(Val::object).collect();
    Ok(Val::object(Scan(Mutex::new(entries.into_iter()))))
}

fn next_entry(args: &Args) -> Result<Val> {
    let next = lock(&args.me::<Scan>()?.0).next();
    next.ok_or_else(|| Error::with_args("builtins:StopIteration", Vec::new()))
}

/// `os.walk`. The caller can take names out of the list of folders, and then the walk does not go there.
struct Walk {
    next: Vec<PathBuf>,
    /// The folder of the last step and its folders.
    last: Option<(PathBuf, Val)>,
    follows: bool,
    /// For `topdown=False`, all steps are known at once.
    ready: Option<std::vec::IntoIter<Val>>,
}

impl Walk {
    fn step(path: &FilePath) -> Option<(Val, Val)> {
        let all = entries(path).ok()?;
        let is_folder =
            |entry: &Entry| entry.kind.is_dir() || entry.kind.is_symlink() && entry.path.is_dir();
        let (folders, files): (Vec<_>, Vec<_>) = all.into_iter().partition(is_folder);
        let names = |all: Vec<Entry>| all.into_iter().map(|entry| entry.name).collect::<Val>();
        let folders = names(folders);
        let place = path.to_string_lossy().into_owned();
        Some((
            Val::tuple([place.into(), folders.clone(), names(files)]),
            folders,
        ))
    }

    fn below(&self, path: &FilePath, folders: &Val) -> Vec<PathBuf> {
        let Val::List(folders) = folders else {
            return Vec::new();
        };
        let folders = folders.items();
        let below = folders
            .iter()
            .filter_map(|name| Some(path.join(name.text()?)));
        below
            .filter(|path| self.follows || !path.is_symlink())
            .collect()
    }

    fn add_below(&self, path: &FilePath, steps: &mut Vec<Val>) {
        if let Some((step, folders)) = Self::step(path) {
            for path in self.below(path, &folders) {
                self.add_below(&path, steps);
            }
            steps.push(step);
        }
    }

    fn advance(&mut self) -> Option<Val> {
        if let Some(ready) = &mut self.ready {
            return ready.next();
        }
        if let Some((path, folders)) = self.last.take() {
            let below = self.below(&path, &folders);
            self.next.extend(below.into_iter().rev());
        }
        loop {
            let path = self.next.pop()?;
            if let Some((step, folders)) = Self::step(&path) {
                self.last = Some((path, folders));
                return Some(step);
            }
        }
    }
}

impl Source for Walk {
    fn next<'a>(&'a mut self, _: &'a World) -> BoxFuture<'a, Result<Option<Val>>> {
        let next = self.advance();
        Box::pin(async { Ok(next) })
    }
}

fn walk(args: &Args) -> Result<Val> {
    let path = args.path(0, "top")?;
    let mut walk = Walk {
        next: vec![path.clone()],
        last: None,
        follows: args.flag(3, "followlinks", false),
        ready: None,
    };
    if !args.flag(1, "topdown", true) {
        let mut steps = Vec::new();
        walk.add_below(&path, &mut steps);
        walk.ready = Some(steps.into_iter());
    }
    Ok(iterator("builtins:generator", walk))
}

fn access(args: &Args) -> Result<bool> {
    let path = args.path(0, "path")?;
    let rights = Access::from_bits_retain(bits(args.need_whole(1, "mode")?));
    Ok(rustix::fs::access(&path, rights).is_ok())
}

fn chmod(args: &Args) -> Result<()> {
    let mode = mode(args, 1, 0)?;
    if let Some(number) = args.given(0, "path").and_then(Val::int) {
        return rustix::fs::fchmod(file(number)?, mode).here();
    }
    let path = args.path(0, "path")?;
    rustix::fs::chmod(&path, mode).at(&path)
}

/// The two numbers of the new owner. -1 leaves a number as it is.
fn owner(args: &Args) -> Result<(Option<Uid>, Option<Gid>)> {
    let number = |place, name| Ok::<_, Error>(u32::try_from(args.need_whole(place, name)?).ok());
    let (user, group) = (number(1, "uid")?, number(2, "gid")?);
    Ok((user.map(Uid::from_raw), group.map(Gid::from_raw)))
}

fn chown(args: &Args) -> Result<()> {
    let (user, group) = owner(args)?;
    let path = args.path(0, "path")?;
    let flags = if args.flag(usize::MAX, "follow_symlinks", true) {
        AtFlags::empty()
    } else {
        AtFlags::SYMLINK_NOFOLLOW
    };
    rustix::fs::chownat(CWD, &path, user, group, flags).at(&path)
}

fn fchown(args: &Args) -> Result<()> {
    let (user, group) = owner(args)?;
    rustix::fs::fchown(given_file(args)?, user, group).here()
}

/// `os.getgrouplist(user, group)`.
fn getgrouplist(args: &Args) -> Result<Val> {
    let user = args.text(0, "user")?;
    let group = u32::try_from(args.need_whole(1, "group")?).unwrap_or(u32::MAX);
    let groups = uzers::get_user_groups(user, group).unwrap_or_default();
    Ok(groups.iter().map(|group| Val::from(group.gid())).collect())
}

/// `os.listxattr(path)`.
fn listxattr(args: &Args) -> Result<Val> {
    let path = args.path(0, "path")?;
    let follows = args.flag(usize::MAX, "follow_symlinks", true);
    let list = |names: &mut [u8]| {
        if follows {
            rustix::fs::listxattr(&path, names)
        } else {
            rustix::fs::llistxattr(&path, names)
        }
    };
    let mut names = vec![0; list(&mut []).at(&path)?];
    let length = list(&mut names).at(&path)?;
    let names = names[..length].split(|letter| *letter == 0);
    let names = names.filter(|name| !name.is_empty());
    Ok(names
        .map(|name| Val::from(String::from_utf8_lossy(name).into_owned()))
        .collect())
}

fn mkfifo(args: &Args) -> Result<()> {
    let path = args.path(0, "path")?;
    let mode = mode(args, 1, 0o666)?;
    rustix::fs::mknodat(CWD, &path, FileType::Fifo, mode, 0).at(&path)
}

/// `os.execv`, `os.execvp` and `os.execve`: another program takes the place of this one.
fn exec(args: &Args, environment: Option<&Val>) -> Result<()> {
    let path = args.path(0, "path")?;
    let words = items_of(args.need(1, "args")?).unwrap_or_default();
    let words = words.iter().map(path_of).collect::<Result<Vec<_>>>()?;
    let mut program = process::Command::new(&path);
    if let Some((first, rest)) = words.split_first() {
        program.arg0(first).args(rest);
    }
    program.env_clear();
    match environment {
        Some(Val::Dict(variables)) => {
            for (name, value) in variables.items().iter() {
                program.env(path_of(&name.0)?, path_of(value)?);
            }
        }
        _ => {
            program.envs(crate::environ::all());
        }
    }
    Err(io_error(&program.exec(), &[&path]))
}

fn utime(args: &Args) -> Result<()> {
    let path = args.path(0, "path")?;
    let exact = |value: i128| Timespec {
        tv_sec: i64::try_from(value.div_euclid(1_000_000_000)).unwrap_or(i64::MAX),
        tv_nsec: i64::try_from(value.rem_euclid(1_000_000_000)).unwrap_or_default(),
    };
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the fraction is below one second"
    )]
    let from_float = |value: f64| {
        // Python rounds down here.
        let whole = value.floor();
        Timespec {
            tv_sec: whole as i64,
            tv_nsec: ((value - whole) * 1e9).floor() as i64,
        }
    };
    let pair = |value: &Val| match value {
        Val::Tuple(pair) if pair.len() == 2 => Ok([pair[0].clone(), pair[1].clone()]),
        _ => Err(type_error(
            "utime: 'times' must be either a tuple of two ints or None",
        )),
    };
    let [read, changed] = if let Some(times) = args.get(1, "times") {
        pair(times)?.map(|time| match int_of(&time) {
            Some(whole) => exact(whole * 1_000_000_000),
            None => from_float(time.number().unwrap_or_default()),
        })
    } else if let Some(nanos) = args.named("ns") {
        pair(nanos)?.map(|time| exact(int_of(&time).unwrap_or_default()))
    } else {
        [rustix::time::clock_gettime(rustix::time::ClockId::Realtime); 2]
    };
    let times = Timestamps {
        last_access: read,
        last_modification: changed,
    };
    let follow = args.flag(usize::MAX, "follow_symlinks", true);
    let flags = if follow {
        AtFlags::empty()
    } else {
        AtFlags::SYMLINK_NOFOLLOW
    };
    rustix::fs::utimensat(rustix::fs::CWD, &path, &times, flags).at(&path)
}

fn two_paths(
    args: &Args,
    work: impl Fn(&FilePath, &FilePath) -> rustix::io::Result<()>,
) -> Result<()> {
    let (from, to) = (args.path(0, "src")?, args.path(1, "dst")?);
    work(&from, &to).map_err(|error| io_error(&error.into(), &[&from, &to]))
}

/// `os.kill`. A number below zero names a group, as in C.
fn kill(args: &Args) -> Result<()> {
    send_signal(args.need_whole(0, "pid")?, args.need_whole(1, "signal")?)
}

pub(crate) fn send_signal(pid: i64, signal: i64) -> Result<()> {
    let refused = || os_error(Errno::INVAL.raw_os_error(), &[]);
    let wrong = || {
        Error::new(
            "builtins:OverflowError",
            "signed integer is greater than maximum",
        )
    };
    let pid = i32::try_from(pid).map_err(|_| wrong())?;
    let number = i32::try_from(signal).map_err(|_| wrong())?;
    let signal = Signal::from_named_raw(number);
    let group = pid
        .checked_neg()
        .filter(|group| *group > 1)
        .and_then(Pid::from_raw);
    let one = Some(pid).filter(|pid| *pid > 0).and_then(Pid::from_raw);
    let done = match (one, group, signal) {
        (Some(pid), _, Some(signal)) => rustix::process::kill_process(pid, signal),
        (Some(pid), _, None) if number == 0 => rustix::process::test_kill_process(pid),
        (_, Some(group), Some(signal)) => rustix::process::kill_process_group(group, signal),
        (_, Some(group), None) if number == 0 => rustix::process::test_kill_process_group(group),
        (None, None, Some(signal)) if pid == 0 => {
            rustix::process::kill_current_process_group(signal)
        }
        (None, None, None) if pid == 0 && number == 0 => {
            rustix::process::test_kill_current_process_group()
        }
        _ => return Err(refused()),
    };
    done.here()
}

fn killpg(args: &Args) -> Result<()> {
    let group = args.need_whole(0, "pgid")?;
    send_signal(
        if group == 0 { 0 } else { -group },
        args.need_whole(1, "signal")?,
    )
}

fn pid(args: &Args) -> Result<Option<Pid>> {
    let pid = i32::try_from(args.need_whole(0, "pid")?).ok();
    let missing = || os_error(Errno::SRCH.raw_os_error(), &[]);
    // No program has a number below zero.
    let pid = pid.filter(|pid| *pid >= 0).ok_or_else(missing)?;
    Ok(Pid::from_raw(pid))
}

fn number_of(pid: Pid) -> i32 {
    pid.as_raw_nonzero().get()
}

/// `os.getppid()`. A parent in another container is 0.
fn getppid(_: &Args) -> i32 {
    rustix::process::getppid().map_or(0, number_of)
}

fn sysconf(args: &Args) -> Result<i64> {
    let name = args.given(0, "name").unwrap_or(&Val::None);
    let number = |number: usize| i64::try_from(number).unwrap_or(i64::MAX);
    let page = rustix::param::page_size();
    Ok(match name.text().unwrap_or_default() {
        "SC_PAGE_SIZE" | "SC_PAGESIZE" => number(page),
        "SC_PHYS_PAGES" => memory_line("MemTotal:")? / number(page),
        "SC_AVPHYS_PAGES" => memory_line("MemFree:")? / number(page),
        "SC_NPROCESSORS_ONLN" => number(thread::available_parallelism().map_or(1, usize::from)),
        "SC_NPROCESSORS_CONF" => number(fs::read_dir("/sys/devices/system/cpu").map_or(1, |all| {
            let is_cpu = |name: &str| {
                name.strip_prefix("cpu")
                    .is_some_and(|number| number.parse::<u32>().is_ok())
            };
            all.flatten()
                .filter(|entry| entry.file_name().to_str().is_some_and(is_cpu))
                .count()
        })),
        "SC_CLK_TCK" => i64::try_from(rustix::param::clock_ticks_per_second()).unwrap_or(100),
        "SC_OPEN_MAX" => {
            let limit = rustix::process::getrlimit(rustix::process::Resource::Nofile);
            limit
                .current
                .map_or(-1, |limit| i64::try_from(limit).unwrap_or(-1))
        }
        "SC_IOV_MAX" => 1024,
        _ if name.text().is_some() => return Err(value_error("unrecognized configuration name")),
        _ => {
            return Err(type_error(
                "configuration names must be strings or integers",
            ));
        }
    })
}

/// A line of `/proc/meminfo` in bytes.
pub(crate) fn memory_line(name: &str) -> Result<i64> {
    let file = FilePath::new("/proc/meminfo");
    let text = fs::read_to_string(file).at(file)?;
    let line = text.lines().find_map(|line| line.strip_prefix(name));
    let number = line.and_then(|line| {
        line.trim()
            .trim_end_matches(" kB")
            .trim()
            .parse::<i64>()
            .ok()
    });
    Ok(number.unwrap_or_default() * 1024)
}

/// `os.uname()`.
struct Uname([String; 5]);

const SYSTEM: [&str; 5] = ["sysname", "nodename", "release", "version", "machine"];

impl Object for Uname {
    fn class(&self) -> &'static str {
        "posix:uname_result"
    }

    fn get(&self, name: &str) -> Option<Val> {
        let place = SYSTEM.iter().position(|known| *known == name)?;
        Some(self.0[place].as_str().into())
    }

    fn repr(&self) -> Option<String> {
        let parts = SYSTEM.iter().zip(&self.0);
        let parts: Vec<_> = parts
            .map(|(name, text)| format!("{name}={}", Val::from(text.as_str()).repr()))
            .collect();
        Some(format!("posix.uname_result({})", parts.join(", ")))
    }
}

pub(crate) fn system() -> [String; 5] {
    let system = rustix::system::uname();
    [
        system.sysname(),
        system.nodename(),
        system.release(),
        system.version(),
        system.machine(),
    ]
    .map(|text| text.to_string_lossy().into_owned())
}

pub(crate) fn random_bytes(count: usize) -> Result<Vec<u8>> {
    let mut bytes = vec![0; count];
    let mut filled = 0;
    while filled < count {
        let part = &mut bytes[filled..];
        filled += rustix::rand::getrandom(part, rustix::rand::GetRandomFlags::empty()).here()?;
    }
    Ok(bytes)
}

fn urandom(args: &Args) -> Result<Vec<u8>> {
    let count = usize::try_from(args.need_whole(0, "size")?);
    random_bytes(count.map_err(|_| value_error("negative argument not allowed"))?)
}

fn getloadavg(_: &Args) -> Result<Val> {
    let file = FilePath::new("/proc/loadavg");
    let text = fs::read_to_string(file).at(file)?;
    let numbers = text
        .split(' ')
        .take(3)
        .filter_map(|number| number.parse::<f64>().ok());
    Ok(Val::tuple(numbers.map(Val::from)))
}

fn fspath(args: &Args) -> Result<Val> {
    let value = args.given(0, "path").unwrap_or(&Val::None);
    Ok(match value {
        Val::Text(_) | Val::Bytes(_) => value.clone(),
        value => path_of(value)?.to_string_lossy().into_owned().into(),
    })
}

fn fsencode(args: &Args) -> Result<Vec<u8>> {
    Ok(args.path(0, "filename")?.as_os_str().as_bytes().to_vec())
}

fn exit(args: &Args) -> Result<()> {
    let status = args.need_whole(0, "status")?;
    process::exit(i32::try_from(status & 0xff).unwrap_or(1))
}

fn set_blocking(args: &Args) -> Result<()> {
    let file = given_file(args)?;
    let mut flags = rustix::fs::fcntl_getfl(&file).here()?;
    flags.set(OFlags::NONBLOCK, !args.flag(1, "blocking", true));
    rustix::fs::fcntl_setfl(&file, flags).here()
}

fn set_inheritable(args: &Args) -> Result<()> {
    let file = given_file(args)?;
    let mut flags = rustix::io::fcntl_getfd(&file).here()?;
    flags.set(FdFlags::CLOEXEC, !args.flag(1, "inheritable", true));
    rustix::io::fcntl_setfd(&file, flags).here()
}

fn dup2(args: &Args) -> Result<i64> {
    let file = given_file(args)?;
    let number = args.need_whole(1, "fd2")?;
    match number {
        0 => rustix::stdio::dup2_stdin(file).here()?,
        1 => rustix::stdio::dup2_stdout(file).here()?,
        2 => rustix::stdio::dup2_stderr(file).here()?,
        // Rust can only put a file in the place of one that it owns.
        _ => return Err(os_error(Errno::BADF.raw_os_error(), &[])),
    }
    Ok(number)
}

fn pipe(_: &Args) -> Result<Val> {
    let (read, write) = rustix::pipe::pipe_with(rustix::pipe::PipeFlags::CLOEXEC).here()?;
    Ok(Val::tuple([
        descriptors::keep(read).into(),
        descriptors::keep(write).into(),
    ]))
}

fn lseek(args: &Args) -> Result<u64> {
    let place = args.need_whole(1, "position")?;
    let from = match args.need_whole(2, "whence")? {
        0 => SeekFrom::Start(
            u64::try_from(place).map_err(|_| os_error(Errno::INVAL.raw_os_error(), &[]))?,
        ),
        1 => SeekFrom::Current(place),
        2 => SeekFrom::End(place),
        _ => return Err(os_error(Errno::INVAL.raw_os_error(), &[])),
    };
    rustix::fs::seek(given_file(args)?, from).here()
}

fn truncate(args: &Args) -> Result<()> {
    let length = u64::try_from(args.need_whole(1, "length")?);
    let length = length.map_err(|_| os_error(Errno::INVAL.raw_os_error(), &[]))?;
    if args.given(0, "path").and_then(Val::int).is_some() {
        return rustix::fs::ftruncate(given_file(args)?, length).here();
    }
    let path = args.path(0, "path")?;
    fs::File::options()
        .write(true)
        .open(&path)
        .and_then(|file| file.set_len(length))
        .at(&path)
}

pub(crate) fn getcwd() -> Result<String> {
    Ok(rustix::process::getcwd(Vec::new())
        .here()?
        .to_string_lossy()
        .into_owned())
}

fn chdir(args: &Args) -> Result<()> {
    let path = args.path(0, "path")?;
    std::env::set_current_dir(&path).at(&path)
}

fn readlink(args: &Args) -> Result<String> {
    let path = args.path(0, "path")?;
    Ok(fs::read_link(&path)
        .at(&path)?
        .to_string_lossy()
        .into_owned())
}

pub(crate) static NAMES: Names = &[
    ("os:name", value!("posix")),
    ("os:sep", value!("/")),
    ("os:altsep", value!(())),
    ("os:pathsep", value!(":")),
    ("os:defpath", value!("/bin:/usr/bin")),
    ("os:linesep", value!("\n")),
    ("os:devnull", value!("/dev/null")),
    ("os:curdir", value!(".")),
    ("os:pardir", value!("..")),
    ("os:extsep", value!(".")),
    ("os:F_OK", value!(0)),
    ("os:X_OK", value!(1)),
    ("os:W_OK", value!(2)),
    ("os:R_OK", value!(4)),
    ("os:SEEK_SET", value!(0)),
    ("os:SEEK_CUR", value!(1)),
    ("os:SEEK_END", value!(2)),
    ("os:O_RDONLY", value!(OFlags::RDONLY.bits())),
    ("os:O_WRONLY", value!(OFlags::WRONLY.bits())),
    ("os:O_RDWR", value!(OFlags::RDWR.bits())),
    ("os:O_CREAT", value!(OFlags::CREATE.bits())),
    ("os:O_EXCL", value!(OFlags::EXCL.bits())),
    ("os:O_TRUNC", value!(OFlags::TRUNC.bits())),
    ("os:O_APPEND", value!(OFlags::APPEND.bits())),
    ("os:O_NONBLOCK", value!(OFlags::NONBLOCK.bits())),
    ("os:O_CLOEXEC", value!(OFlags::CLOEXEC.bits())),
    ("os:O_NOFOLLOW", value!(OFlags::NOFOLLOW.bits())),
    ("os:O_DIRECTORY", value!(OFlags::DIRECTORY.bits())),
    (
        "os:makedev",
        quick!(|args: &Args| {
            let part = |place, name| {
                Ok::<_, Error>(u32::try_from(args.need_whole(place, name)?).unwrap_or(u32::MAX))
            };
            Ok::<_, Error>(rustix::fs::makedev(part(0, "major")?, part(1, "minor")?))
        }),
    ),
    ("os:O_PATH", value!(OFlags::PATH.bits())),
    ("os:EX_OK", value!(0)),
    ("os:EX_USAGE", value!(64)),
    ("os:EX_UNAVAILABLE", value!(69)),
    ("os:EX_SOFTWARE", value!(70)),
    ("os:EX_TEMPFAIL", value!(75)),
    ("os:EX_NOPERM", value!(77)),
    ("os:EX_CONFIG", value!(78)),
    ("os:WNOHANG", value!(1)),
    (
        "os:supports_follow_symlinks",
        value!(Val::from_iter::<[Val; 0]>([])),
    ),
    (
        "os:PathLike",
        class!(
            &[],
            quickly!(|_: &Args| Err::<Val, _>(type_error(
                "Can't instantiate abstract class PathLike without an implementation for abstract method '__fspath__'"
            )))
        ),
    ),
    ("os:error", Native::Error(&["builtins:OSError"])),
    (
        "os:stat_result",
        class!(
            &["builtins:tuple"],
            quickly!(|_: &Args| Err::<Val, _>(type_error("os.stat gives it")))
        ),
    ),
    (
        "os:stat_result.__iter__",
        quick!(|args: &Args| {
            let own = args.me::<Status>()?;
            Ok::<_, Error>(over(own.numbers().map(Val::from).to_vec()))
        }),
    ),
    (
        "os:stat_result.__len__",
        quick!(|_: &Args| Ok::<_, Error>(10)),
    ),
    (
        "os:stat_result.__getitem__",
        quick!(|args: &Args| {
            let own = args.me::<Status>()?;
            let place = args.need_whole(1, "index")?;
            let place = usize::try_from(if place < 0 { place + 10 } else { place });
            let number = place
                .ok()
                .and_then(|place| own.numbers().get(place).copied());
            number.ok_or_else(|| Error::new("builtins:IndexError", "tuple index out of range"))
        }),
    ),
    (
        "os:DirEntry",
        class!(
            &["os:PathLike"],
            quickly!(|_: &Args| Err::<Val, _>(type_error(
                "cannot create 'posix.DirEntry' instances"
            )))
        ),
    ),
    (
        "os:DirEntry.is_dir",
        quick!(|args: &Args| Entry::is(args, fs::FileType::is_dir)),
    ),
    (
        "os:DirEntry.is_file",
        quick!(|args: &Args| Entry::is(args, fs::FileType::is_file)),
    ),
    (
        "os:DirEntry.is_symlink",
        quick!(|args: &Args| Ok(args.me::<Entry>()?.kind.is_symlink())),
    ),
    ("os:DirEntry.is_junction", quick!(|_: &Args| Ok(false))),
    (
        "os:DirEntry.inode",
        quick!(|args: &Args| Ok(args.me::<Entry>()?.number)),
    ),
    ("os:DirEntry.stat", quick!(Entry::stat)),
    (
        "os:DirEntry.__fspath__",
        quick!(|args: &Args| Ok(args.me::<Entry>()?.path.to_string_lossy().into_owned())),
    ),
    (
        "os:ScandirIterator.__iter__",
        quick!(|args: &Args| Ok(args.items[0].clone())),
    ),
    (
        "os:ScandirIterator.__enter__",
        quick!(|args: &Args| Ok(args.items[0].clone())),
    ),
    ("os:ScandirIterator.__exit__", quick!(|_: &Args| Ok(()))),
    ("os:ScandirIterator.close", quick!(|_: &Args| Ok(()))),
    ("os:ScandirIterator.__next__", quick!(next_entry)),
    ("os:stat", quick!(stat)),
    ("os:fstat", quick!(stat)),
    ("os:lstat", quick!(lstat)),
    ("os:open", quick!(open)),
    ("os:close", quick!(close)),
    ("os:read", slow!(read)),
    ("os:pread", slow!(pread)),
    ("os:write", slow!(write)),
    ("os:lseek", quick!(lseek)),
    ("os:truncate", quick!(truncate)),
    ("os:ftruncate", quick!(truncate)),
    (
        "os:fsync",
        slow!(|args: &Args| rustix::fs::fsync(given_file(args)?).here()),
    ),
    (
        "os:fdatasync",
        slow!(|args: &Args| rustix::fs::fdatasync(given_file(args)?).here()),
    ),
    (
        "os:dup",
        quick!(|args: &Args| {
            Ok(descriptors::keep(
                rustix::io::fcntl_dupfd_cloexec(given_file(args)?, 0).here()?,
            ))
        }),
    ),
    ("os:dup2", quick!(dup2)),
    ("os:pipe", quick!(pipe)),
    (
        "os:isatty",
        quick!(|args: &Args| Ok(given_file(args).is_ok_and(rustix::termios::isatty))),
    ),
    ("os:set_blocking", quick!(set_blocking)),
    (
        "os:get_blocking",
        quick!(|args: &Args| {
            Ok(!rustix::fs::fcntl_getfl(given_file(args)?)
                .here()?
                .contains(OFlags::NONBLOCK))
        }),
    ),
    ("os:set_inheritable", quick!(set_inheritable)),
    (
        "os:get_inheritable",
        quick!(|args: &Args| {
            Ok(!rustix::io::fcntl_getfd(given_file(args)?)
                .here()?
                .contains(FdFlags::CLOEXEC))
        }),
    ),
    ("os:rename", quick!(rename)),
    ("os:replace", quick!(rename)),
    ("os:unlink", quick!(unlink)),
    ("os:remove", quick!(unlink)),
    ("os:mkdir", quick!(mkdir)),
    ("os:makedirs", quick!(makedirs)),
    (
        "os:rmdir",
        quick!(|args: &Args| {
            let path = args.path(0, "path")?;
            rustix::fs::rmdir(&path).at(&path)
        }),
    ),
    (
        "os:link",
        quick!(|args: &Args| two_paths(args, |from, to| rustix::fs::link(from, to))),
    ),
    (
        "os:symlink",
        quick!(|args: &Args| two_paths(args, |from, to| rustix::fs::symlink(from, to))),
    ),
    ("os:readlink", quick!(readlink)),
    ("os:listdir", slow!(listdir)),
    ("os:scandir", slow!(scandir)),
    ("os:walk", slow!(walk)),
    ("os:access", quick!(access)),
    ("os:chmod", quick!(chmod)),
    ("os:chown", quick!(chown)),
    ("os:fchown", quick!(fchown)),
    ("os:getgrouplist", quick!(getgrouplist)),
    ("os:listxattr", quick!(listxattr)),
    ("os:mkfifo", quick!(mkfifo)),
    ("os:execv", quick!(|args: &Args| exec(args, None))),
    ("os:execvp", quick!(|args: &Args| exec(args, None))),
    (
        "os:execve",
        quick!(|args: &Args| exec(args, args.given(2, "env"))),
    ),
    ("os:fchmod", quick!(chmod)),
    ("os:utime", quick!(utime)),
    (
        "os:umask",
        quick!(|args: &Args| { Ok(rustix::process::umask(mode(args, 0, 0)?).as_raw_mode()) }),
    ),
    ("os:getcwd", quick!(|_: &Args| getcwd())),
    ("os:chdir", quick!(chdir)),
    ("os:getpid", quick!(|_: &Args| Ok(process::id()))),
    (
        "os:getppid",
        quick!(|args: &Args| Ok::<_, Error>(getppid(args))),
    ),
    (
        "os:getuid",
        quick!(|_: &Args| Ok(rustix::process::getuid().as_raw())),
    ),
    (
        "os:geteuid",
        quick!(|_: &Args| Ok(rustix::process::geteuid().as_raw())),
    ),
    (
        "os:getgid",
        quick!(|_: &Args| Ok(rustix::process::getgid().as_raw())),
    ),
    (
        "os:getegid",
        quick!(|_: &Args| Ok(rustix::process::getegid().as_raw())),
    ),
    (
        "os:getpgrp",
        quick!(|_: &Args| Ok(number_of(rustix::process::getpgrp()))),
    ),
    (
        "os:getpgid",
        quick!(|args: &Args| Ok(number_of(rustix::process::getpgid(pid(args)?).here()?))),
    ),
    (
        "os:getsid",
        quick!(|args: &Args| Ok(number_of(rustix::process::getsid(pid(args)?).here()?))),
    ),
    ("os:kill", quick!(kill)),
    ("os:killpg", quick!(killpg)),
    ("os:waitpid", quick!(crate::subprocess::waitpid)),
    ("os:_exit", quick!(exit)),
    ("os:sysconf", quick!(sysconf)),
    (
        "os:uname",
        quick!(|_: &Args| Ok(Val::object(Uname(system())))),
    ),
    ("os:urandom", quick!(urandom)),
    ("os:getloadavg", quick!(getloadavg)),
    (
        "os:cpu_count",
        quick!(|_: &Args| Ok(thread::available_parallelism().map_or(1, usize::from))),
    ),
    (
        "os:process_cpu_count",
        quick!(|_: &Args| Ok(thread::available_parallelism().map_or(1, usize::from))),
    ),
    ("os:fspath", quick!(fspath)),
    ("os:fsencode", quick!(fsencode)),
    (
        "os:fsdecode",
        quick!(|args: &Args| Ok(args.path(0, "filename")?.to_string_lossy().into_owned())),
    ),
    (
        "os:strerror",
        quick!(|args: &Args| {
            Ok(errors::message(
                i32::try_from(args.need_whole(0, "code")?).unwrap_or(-1),
            ))
        }),
    ),
    // Rust starts programs without a copy of itself, so nothing calls these functions.
    ("os:register_at_fork", quick!(|_: &Args| Ok(()))),
];
