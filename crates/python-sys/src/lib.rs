//! Starts the one Python inside ferrmes.
//!
//! Python brings a SQLite of its own. With two copies in one process, a plugin that closes `state.db` makes the system
//! drop the locks that Rust holds on that file, and another process can write in the middle of an open write
//! (<https://www.sqlite.org/howtocorrupt.html>, "Multiple copies of SQLite linked into the same application"). So this
//! package builds the module `_sqlite3` of Python again, against the SQLite of rusqlite, and puts it in the place of the
//! one that Python brings.

use std::{
    ffi::{CStr, CString, OsStr, c_char, c_int},
    mem::MaybeUninit,
    os::unix::ffi::{OsStrExt, OsStringExt},
    path::Path,
    process::ExitCode,
    ptr,
    sync::atomic::{AtomicBool, Ordering},
};

// The C code of this package calls it. Without this line the linker does not get it.
use libsqlite3_sys as _;
use pyo3_ffi as ffi;

const MODULE: &CStr = c"_sqlite3";
static INITIALIZED: AtomicBool = AtomicBool::new(false);

#[expect(
    unsafe_code,
    reason = "CPython does not expose a public non-blocking interpreter lock probe"
)]
unsafe extern "C" {
    fn ferrmes_gil_is_held() -> c_int;
}

/// Observes the interpreter lock without taking it. The embedded interpreter is never finalized.
#[must_use]
#[expect(
    unsafe_code,
    reason = "read the pinned interpreter's atomic lock state"
)]
pub fn gil_is_held() -> bool {
    // SAFETY: initialization publishes the main interpreter and it stays alive until process exit.
    INITIALIZED.load(Ordering::Acquire) && unsafe { ferrmes_gil_is_held() != 0 }
}

/// Takes one turn at the embedded interpreter lock, and does `work` while this thread has it. Call this only from a
/// blocking thread outside Python.
pub fn take_turn(work: impl FnOnce()) {
    if !INITIALIZED.load(Ordering::Acquire) {
        return work();
    }
    #[expect(
        unsafe_code,
        reason = "attach a native blocking thread through the CPython API"
    )]
    // SAFETY: the main interpreter stays alive.
    let state = unsafe { ffi::PyGILState_Ensure() };
    work();
    #[expect(unsafe_code, reason = "detach the thread that was attached above")]
    // SAFETY: the same thread releases the state that it acquired.
    unsafe {
        ffi::PyGILState_Release(state);
    }
}

#[derive(Debug, thiserror::Error)]
pub enum StartError {
    #[error("this process has started Python before")]
    StartedBefore,
    #[error("the path of the Python program has a zero byte")]
    ZeroByte(#[from] std::ffi::NulError),
    #[error("Python did not start: {0}")]
    Python(String),
}

#[expect(unsafe_code, reason = "the module of Python that build.rs compiles")]
unsafe extern "C" {
    fn ferrmes_PyInit__sqlite3() -> *mut ffi::PyObject;
}

/// Starts Python. `executable` is the Python program in the folder `bin` of a complete Python: the modules in `lib`
/// beside it are the ones that `import` finds, and it becomes `sys.executable`. The variables of the environment for
/// Python, such as `PYTHONPATH`, have no effect.
///
/// The calling thread does not hold Python afterwards. `pyo3::Python::attach` works from each thread.
///
/// # Errors
///
/// Returns an error when Python runs already, also when other code started it, and when Python refuses to start.
pub fn start(executable: &Path) -> Result<(), StartError> {
    static STARTED: AtomicBool = AtomicBool::new(false);

    let home = executable.ancestors().nth(2).unwrap_or(executable);
    let home = CString::new(home.as_os_str().as_bytes())?;
    let executable = CString::new(executable.as_os_str().as_bytes())?;
    if STARTED.swap(true, Ordering::SeqCst) {
        return Err(StartError::StartedBefore);
    }
    #[expect(
        unsafe_code,
        reason = "the start of Python has no safe interface that takes settings"
    )]
    // SAFETY: the flag above lets one thread come here once, and nothing else in the process runs Python yet.
    unsafe {
        if ffi::Py_IsInitialized() != 0 {
            return Err(StartError::StartedBefore);
        }
        use_own_sqlite();
        initialize(&executable, &home)?;
        // `Py_InitializeFromConfig` leaves this thread attached. The other threads would wait for it forever.
        ffi::PyEval_SaveThread();
    }
    INITIALIZED.store(true, Ordering::Release);
    Ok(())
}

/// Runs the command `python` with the arguments of this process, and returns its exit code. It is the Python program of
/// an environment, so that this process too has one SQLite.
pub fn run_command() -> ExitCode {
    // An argument of a process has no zero byte.
    let arguments: Vec<_> = std::env::args_os()
        .filter_map(|argument| CString::new(argument.into_vec()).ok())
        .collect();
    let mut pointers: Vec<_> = arguments
        .iter()
        .map(|argument| argument.as_ptr().cast_mut())
        .collect();
    let count = c_int::try_from(pointers.len()).unwrap_or(c_int::MAX);
    pointers.push(ptr::null_mut());
    #[expect(unsafe_code, reason = "the command of Python is a C function")]
    // SAFETY: this is the start of the process, so nothing else runs Python. The texts and their list, which ends with
    // a null as in C, live longer than the call, and Python does not write to them.
    let code = unsafe {
        use_own_sqlite();
        ffi::Py_BytesMain(count, pointers.as_mut_ptr())
    };
    ExitCode::from(u8::try_from(code & 0xff).unwrap_or(1))
}

/// Ends the process now, as `os._exit` does. The usual end of a process first runs the last functions of each C library,
/// and a thread of Python that still works then uses what they took away.
pub fn exit_now(code: u8) -> ! {
    #[expect(unsafe_code, reason = "a C function")]
    // SAFETY: it takes each number and does not return.
    unsafe {
        libc::_exit(code.into())
    }
}

/// Changes a variable of this process, or removes it. It waits for each thread that reads one with `std::env`. Before glibc
/// 2.41, `setenv` of C can free the text that such a thread still reads, and Python calls `setenv` without this lock.
///
/// # Panics
///
/// Panics when `name` is empty or has a `=`, and when a text has a zero byte.
pub fn set_variable(name: &OsStr, value: Option<&OsStr>) {
    #[expect(unsafe_code, reason = "C code can read a variable without the lock")]
    // SAFETY: code in Rust reads variables only through `std::env`, with its lock. A library in C that calls `getenv` while
    // Python changes a variable has the same risk in Hermes, and nothing in this process can take it away.
    unsafe {
        match value {
            Some(value) => std::env::set_var(name, value),
            None => std::env::remove_var(name),
        }
    }
}

/// Puts the own `_sqlite3` into the list of the built-in modules, in the place of the one of Python. A Python that has
/// the module in a file gets a new entry: Python looks at the built-in modules before it looks for files.
#[expect(
    unsafe_code,
    reason = "the list is a C array that ends with an empty name"
)]
unsafe fn use_own_sqlite() {
    let own = ffi::_inittab {
        name: MODULE.as_ptr(),
        initfunc: Some(ferrmes_PyInit__sqlite3),
    };
    let mut table = vec![own];
    // SAFETY: Python has not started, so nothing else reads or changes the list. The list ends with an empty name.
    unsafe {
        let mut entry = ffi::PyImport_Inittab;
        while !(*entry).name.is_null() {
            if CStr::from_ptr((*entry).name) != MODULE {
                table.push(*entry);
            }
            entry = entry.add(1);
        }
        table.push(*entry);
        ffi::PyImport_Inittab = table.leak().as_mut_ptr();
    }
}

#[expect(
    unsafe_code,
    reason = "the settings are C structures that Python fills"
)]
unsafe fn initialize(executable: &CStr, home: &CStr) -> Result<(), StartError> {
    // SAFETY: Python fills each structure before another call reads it, and copies both texts.
    unsafe {
        let mut before = MaybeUninit::uninit();
        ffi::PyPreConfig_InitIsolatedConfig(before.as_mut_ptr());
        // An isolated Python does not read the locale. Without this, the names of files would be ASCII.
        (*before.as_mut_ptr()).utf8_mode = 1;
        check(ffi::Py_PreInitialize(before.as_ptr()))?;

        let mut config = MaybeUninit::uninit();
        ffi::PyConfig_InitIsolatedConfig(config.as_mut_ptr());
        let config = config.as_mut_ptr();
        let mut status = ffi::PyConfig_SetBytesString(
            config,
            &raw mut (*config).program_name,
            executable.as_ptr(),
        );
        if ffi::PyStatus_Exception(status) == 0 {
            // Without it, Python takes the modules beside the libpython that this process has. A program that is not in
            // the folder of ferrmes, such as a test, has the one of the build.
            status = ffi::PyConfig_SetBytesString(config, &raw mut (*config).home, home.as_ptr());
        }
        if ffi::PyStatus_Exception(status) == 0 {
            status = ffi::Py_InitializeFromConfig(config);
        }
        ffi::PyConfig_Clear(config);
        check(status)
    }
}

#[expect(unsafe_code, reason = "Python gives its message as a C text")]
unsafe fn check(status: ffi::PyStatus) -> Result<(), StartError> {
    // SAFETY: the message is empty or a text that lives as long as the program.
    unsafe {
        if ffi::PyStatus_Exception(status) == 0 {
            return Ok(());
        }
        let message: *const c_char = status.err_msg;
        Err(StartError::Python(if ptr::eq(message, ptr::null()) {
            format!("exit code {}", status.exitcode)
        } else {
            CStr::from_ptr(message).to_string_lossy().into_owned()
        }))
    }
}
