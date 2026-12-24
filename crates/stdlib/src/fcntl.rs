//! `fcntl`: locks of files.

use nix::fcntl::{FcntlArg, FdFlag, OFlag, fcntl};
use rustix::fs::{FlockOperation, flock as lock_file};

use crate::{arguments::class_name, descriptors, errors::InPython as _, forms::apart, prelude::*};

const SHARED: i64 = FlockOperation::LockShared as i64;
const ALONE: i64 = FlockOperation::LockExclusive as i64;
const FREE: i64 = FlockOperation::Unlock as i64;
const NOW: i64 = FlockOperation::NonBlockingLockShared as i64 & !SHARED;

/// The number of an open file, or of an object that has one.
async fn number_of(file: &Val, world: &World) -> Result<i32> {
    let number = match int_of(file) {
        Some(number) => number,
        None if world.has(file, "fileno").await => {
            let number = world.call(file, "fileno", Args::default()).await?;
            int_of(&number).ok_or_else(|| type_error("fileno() returned a non-integer"))?
        }
        None => {
            return Err(type_error(format!(
                "argument must be an int, or have a fileno() method, not {}",
                class_name(file)
            )));
        }
    };
    Ok(i32::try_from(number).unwrap_or(-1))
}

async fn flock(args: Args, world: &World) -> Result<()> {
    let file = descriptors::find(number_of(args.need(0, "fd")?, world).await?)?;
    let how = args.need_whole(1, "operation")?;
    let operation = match how & !NOW {
        SHARED if how & NOW != 0 => FlockOperation::NonBlockingLockShared,
        SHARED => FlockOperation::LockShared,
        ALONE if how & NOW != 0 => FlockOperation::NonBlockingLockExclusive,
        ALONE => FlockOperation::LockExclusive,
        FREE => FlockOperation::Unlock,
        _ => return Err(os_error(rustix::io::Errno::INVAL.raw_os_error(), &[])),
    };
    let can_wait = how & NOW == 0 && how & FREE == 0;
    let work = move || lock_file(&file, operation).here();
    if can_wait { apart(work).await } else { work() }
}

/// `fcntl.fcntl(fd, cmd, arg=0)` for the locks of a part of a file and for the flags of an open file.
async fn control(args: Args, world: &World) -> Result {
    let file = descriptors::find(number_of(args.need(0, "fd")?, world).await?)?;
    let command = args.need_whole(1, "cmd")?;
    let command = i32::try_from(command).unwrap_or(-1);
    let answer = args.get(2, "arg").cloned().unwrap_or(Val::Int(0));
    let wrong = || os_error(rustix::io::Errno::INVAL.raw_os_error(), &[]);
    let number = || Ok::<_, Error>(i32::try_from(int_of(&answer).ok_or_else(wrong)?).unwrap_or(-1));
    let done = match command {
        libc::F_GETFL => fcntl(&file, FcntlArg::F_GETFL),
        libc::F_SETFL => fcntl(&file, FcntlArg::F_SETFL(OFlag::from_bits_retain(number()?))),
        libc::F_GETFD => fcntl(&file, FcntlArg::F_GETFD),
        libc::F_SETFD => fcntl(
            &file,
            FcntlArg::F_SETFD(FdFlag::from_bits_retain(number()?)),
        ),
        libc::F_SETLK | libc::F_OFD_SETLK => {
            let lock = part_of(answer.bytes().ok_or_else(wrong)?).ok_or_else(wrong)?;
            let argument = if command == libc::F_SETLK {
                FcntlArg::F_SETLK(&lock)
            } else {
                FcntlArg::F_OFD_SETLK(&lock)
            };
            // Python gives the bytes back.
            return match fcntl(&file, argument) {
                Ok(_) => Ok(answer),
                Err(number) => Err(os_error(number as i32, &[])),
            };
        }
        _ => return Err(wrong()),
    };
    match done {
        Ok(number) => Ok(number.into()),
        Err(number) => Err(os_error(number as i32, &[])),
    }
}

/// The `struct flock` of the system in the bytes that `struct.pack("@hhqqi", ...)` gives.
fn part_of(bytes: &[u8]) -> Option<libc::flock> {
    let two = |place: usize| {
        Some(i16::from_ne_bytes(
            bytes.get(place..place + 2)?.try_into().ok()?,
        ))
    };
    let eight = |place: usize| {
        Some(i64::from_ne_bytes(
            bytes.get(place..place + 8)?.try_into().ok()?,
        ))
    };
    Some(libc::flock {
        l_type: two(0)?,
        l_whence: two(2)?,
        l_start: eight(8)?,
        l_len: eight(16)?,
        l_pid: i32::from_ne_bytes(bytes.get(24..28)?.try_into().ok()?),
    })
}

pub(crate) static NAMES: Names = &[
    ("fcntl:flock", calls!(flock)),
    ("fcntl:fcntl", calls!(control)),
    ("fcntl:F_GETFD", value!(libc::F_GETFD)),
    ("fcntl:F_SETFD", value!(libc::F_SETFD)),
    ("fcntl:F_GETFL", value!(libc::F_GETFL)),
    ("fcntl:F_SETFL", value!(libc::F_SETFL)),
    ("fcntl:F_SETLK", value!(libc::F_SETLK)),
    ("fcntl:F_OFD_SETLK", value!(libc::F_OFD_SETLK)),
    ("fcntl:F_RDLCK", value!(libc::F_RDLCK)),
    ("fcntl:F_WRLCK", value!(libc::F_WRLCK)),
    ("fcntl:F_UNLCK", value!(libc::F_UNLCK)),
    ("fcntl:FD_CLOEXEC", value!(libc::FD_CLOEXEC)),
    ("fcntl:LOCK_SH", value!(SHARED)),
    ("fcntl:LOCK_EX", value!(ALONE)),
    ("fcntl:LOCK_UN", value!(FREE)),
    ("fcntl:LOCK_NB", value!(NOW)),
];
