//! The numbers of open files. `os.open` gives a number, and safe Rust needs an owner for each open file. This table is
//! the owner until `os.close` or `os.fdopen` takes the file.

use std::{
    collections::HashMap,
    os::fd::{AsFd, AsRawFd, BorrowedFd, OwnedFd},
    sync::{Arc, LazyLock, Mutex, Weak},
};

use ferrmes_objects::Result;
use rustix::{io::Errno, stdio};

use crate::{arguments::lock, errors::os_error};

struct Entry {
    /// The table is the owner of a file that has only a number.
    own: Option<Arc<OwnedFd>>,
    file: Weak<OwnedFd>,
}

static ALL: LazyLock<Mutex<HashMap<i32, Entry>>> = LazyLock::new(Mutex::default);

/// An open file that a number names.
pub(crate) enum Descriptor {
    File(Arc<OwnedFd>),
    /// 0, 1 or 2.
    Standard(BorrowedFd<'static>),
}

impl AsFd for Descriptor {
    fn as_fd(&self) -> BorrowedFd<'_> {
        match self {
            Self::File(file) => file.as_fd(),
            Self::Standard(file) => *file,
        }
    }
}

/// Gives a file a number and keeps it open.
pub(crate) fn keep(file: OwnedFd) -> i32 {
    let (number, file) = (file.as_raw_fd(), Arc::new(file));
    let entry = Entry {
        file: Arc::downgrade(&file),
        own: Some(file),
    };
    lock(&ALL).insert(number, entry);
    number
}

/// Makes the number of a file known that a file object keeps open.
pub(crate) fn publish(file: &Arc<OwnedFd>) -> i32 {
    let number = file.as_raw_fd();
    let mut all = lock(&ALL);
    all.retain(|_, entry| entry.own.is_some() || entry.file.strong_count() > 0);
    let entry = Entry {
        own: None,
        file: Arc::downgrade(file),
    };
    all.entry(number)
        .and_modify(|known| known.file = Arc::downgrade(file))
        .or_insert(entry);
    number
}

pub(crate) fn find(number: i32) -> Result<Descriptor> {
    let file = lock(&ALL)
        .get(&number)
        .and_then(|entry| entry.file.upgrade());
    if let Some(file) = file {
        return Ok(Descriptor::File(file));
    }
    match number {
        0 => Ok(Descriptor::Standard(stdio::stdin())),
        1 => Ok(Descriptor::Standard(stdio::stdout())),
        2 => Ok(Descriptor::Standard(stdio::stderr())),
        _ => Err(os_error(Errno::BADF.raw_os_error(), &[])),
    }
}

/// Takes a file from the table. It closes when the last owner drops it.
pub(crate) fn take(number: i32) -> Result<Arc<OwnedFd>> {
    let own = lock(&ALL).remove(&number).and_then(|entry| entry.own);
    own.ok_or_else(|| os_error(Errno::BADF.raw_os_error(), &[]))
}
