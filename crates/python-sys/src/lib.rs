//! Starts the one Python inside ferrmes.
//!
//! Python brings a SQLite of its own. With two copies in one process, a plugin that closes `state.db` makes the system
//! drop the locks that Rust holds on that file, and another process can write in the middle of an open write
//! (<https://www.sqlite.org/howtocorrupt.html>, "Multiple copies of SQLite linked into the same application"). So this
//! package builds the module `_sqlite3` of Python again, against the SQLite of rusqlite, and puts it in the place of the
//! one that Python brings.

use std::{
    ffi::{CStr, CString, c_char},
    mem::MaybeUninit,
    os::unix::ffi::OsStrExt,
    path::Path,
    ptr,
    sync::atomic::{AtomicBool, Ordering},
};

// The C code of this package calls it. Without this line the linker does not get it.
use libsqlite3_sys as _;
use pyo3_ffi as ffi;

const MODULE: &CStr = c"_sqlite3";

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

/// Starts Python. `executable` is the Python program of an environment: its packages are the ones that `import` finds,
/// and it becomes `sys.executable`. The variables of the environment for Python, such as `PYTHONPATH`, have no effect.
///
/// The calling thread does not hold Python afterwards. `pyo3::Python::attach` works from each thread.
///
/// # Errors
///
/// Returns an error when Python runs already, also when other code started it, and when Python refuses to start.
pub fn start(executable: &Path) -> Result<(), StartError> {
    static STARTED: AtomicBool = AtomicBool::new(false);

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
        initialize(&executable)?;
        // `Py_InitializeFromConfig` leaves this thread attached. The other threads would wait for it forever.
        ffi::PyEval_SaveThread();
    }
    Ok(())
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
unsafe fn initialize(executable: &CStr) -> Result<(), StartError> {
    // SAFETY: Python fills each structure before another call reads it, and copies the text of `executable`.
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
