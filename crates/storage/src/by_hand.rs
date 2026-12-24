//! What the script does not write.

use std::sync::{Mutex, OnceLock, PoisonError};

use ferrmes_objects::{Args, DateTime, Dict, Error, Names, Native, Result, Val};
use ferrmes_stdlib::os_error;
use rustix::fs::{CWD, RenameFlags, renameat_with};

/// `utils.atomic_rename:rename_noreplace`: Hermes calls the system with `ctypes`, and always with two paths.
fn rename_noreplace(args: &Args) -> Result<bool> {
    let place = |at: usize, name| {
        let text = args.items.get(at).and_then(Val::text);
        text.ok_or_else(|| Error::new("builtins:TypeError", format!("{name} is no text")))
    };
    let (from, to) = (place(0, "src")?, place(1, "dst")?);
    match renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE) {
        Ok(()) => Ok(true),
        Err(rustix::io::Errno::EXIST) => Ok(false),
        Err(error) => Err(os_error(
            error.raw_os_error(),
            &[from.as_ref(), to.as_ref()],
        )),
    }
}

/// `persistence.core.conventions:_instant_from_epoch`: Hermes has a class that comes from `datetime` for it.
fn stored_instant(args: &Args) -> Result<Val> {
    let seconds = args
        .need(0, "epoch")?
        .number()
        .ok_or_else(|| Error::new("builtins:TypeError", "a time must be a number"))?;
    let time = DateTime::from_seconds(seconds)
        .ok_or_else(|| Error::new("builtins:ValueError", "the year is out of range"))?;
    Ok(Val::object(DateTime {
        // Never -0.0.
        stored: OnceLock::from(if seconds == 0.0 { 0.0 } else { seconds }),
        ..time
    }))
}

/// The connections that must stay open until the process ends.
static KEPT: Mutex<Vec<Val>> = Mutex::new(Vec::new());

fn keep(args: Args) -> Val {
    KEPT.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .extend(args.items);
    Val::None
}

pub(crate) static NAMES: Names = &[
    // `persistence.sqlite._state.dbfile:_prepare_connection_retirement` of Hermes gives the function of CPython that adds an
    // owner to an object, so that a lost connection never closes.
    (
        "ctypes:pythonapi.Py_IncRef",
        Native::Function(|args, _| Box::pin(async { Ok(keep(args)) })),
    ),
    (
        "persistence.sqlite._state.dbfile:_prepare_connection_retirement",
        Native::Function(|_, world| Box::pin(async { world.name("ctypes:pythonapi.Py_IncRef") })),
    ),
    // `persistence.core.aio:_repository_protocols` of Hermes reads the annotations of a class. `store.aio` needs them only
    // to say no to a verb that gives an iterator. Without them such a verb gives its iterator.
    (
        "persistence.core.aio:_repository_protocols",
        Native::Function(|_, _| Box::pin(async { Ok(Val::Dict(Dict::default().into())) })),
    ),
    (
        "persistence.core.conventions:_instant_from_epoch",
        Native::Function(|args, _| Box::pin(async move { stored_instant(&args) })),
    ),
    (
        "utils.atomic_rename:rename_noreplace",
        Native::Function(|args, _| Box::pin(async move { rename_noreplace(&args).map(Val::from) })),
    ),
];
