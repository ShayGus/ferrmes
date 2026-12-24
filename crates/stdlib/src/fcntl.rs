//! `fcntl`: locks of files.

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

pub(crate) static NAMES: Names = &[
    ("fcntl:flock", calls!(flock)),
    ("fcntl:LOCK_SH", value!(SHARED)),
    ("fcntl:LOCK_EX", value!(ALONE)),
    ("fcntl:LOCK_UN", value!(FREE)),
    ("fcntl:LOCK_NB", value!(NOW)),
];
