use std::{ffi::OsStr, path::Path};

use ferrmes_plugin_library::ProgramFolder;
use pyo3::{
    exceptions::{PyKeyboardInterrupt, PySystemExit},
    prelude::*,
    types::{PyCFunction, PyDict, PyTuple},
};

use crate::{LogLine, PluginError, python};

/// Whether to ask about selecting the installed plugin.
#[derive(Clone, Copy, Debug)]
pub enum Enable {
    Ask,
    Yes,
    No,
}

/// How the operator answers a plugin's dependency question.
#[derive(Clone, Copy, Debug)]
pub enum Dependencies {
    Ask,
    Prepare,
    Skip,
}

/// The Rust parser has checked which options can occur together.
pub struct Install<'a> {
    pub source: &'a OsStr,
    pub force: bool,
    pub enable: Enable,
    pub revision: Option<&'a OsStr>,
    pub allow_removed: bool,
    pub dependencies: Dependencies,
}

/// How the command ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstallEnd {
    Code(u8),
    /// Ctrl-C, and the traceback is on stderr. The process has to end with [`end_by_interrupt`].
    Interrupted,
}

/// Ends the process by the signal of Ctrl-C, so that a shell also stops the script that called it. Python does this for
/// Hermes, with `exit_sigint` in its `Modules/main.c`.
///
/// # Errors
///
/// Returns an error when the calling thread is not the one that ran the command.
pub fn end_by_interrupt() -> Result<(), PluginError> {
    Python::attach(|py| {
        let signal = py.import("signal")?;
        let interrupt = signal.getattr("SIGINT")?;
        signal.call_method1("signal", (&interrupt, signal.getattr("SIG_DFL")?))?;
        signal.call_method1("raise_signal", (interrupt,))?;
        Ok(())
    })
}

impl Install<'_> {
    /// Runs the install command without importing code from the candidate checkout. `write` gets each line of the log from
    /// `log_level` on, a number of `logging` in Python.
    ///
    /// # Errors
    ///
    /// Returns an error when the program's Python or its library cannot serve the command.
    pub fn run(
        self,
        folder: &ProgramFolder,
        home: &Path,
        redact: impl Fn(&str) -> String + Send + Sync + 'static,
        log_level: u8,
        write: impl Fn(LogLine) + Send + Sync + 'static,
    ) -> Result<InstallEnd, PluginError> {
        python::start_library(folder)?;
        Python::attach(|py| {
            py.import("ferrmes_library")?;
            if let Err(error) = python::prepare_environment(py, folder, Some(home.as_os_str())) {
                if error.is_interrupt() {
                    error.print_to_stderr();
                    return Ok(InstallEnd::Interrupted);
                }
                return Err(error);
            }
            python::connect_log(py, log_level, write)?;
            PyModule::from_code(
                py,
                python::code(include_str!("catalog.py"))?.as_c_str(),
                c"catalog.py",
                c"ferrmes_plugin_catalog",
            )?;
            let module = PyModule::from_code(
                py,
                python::code(include_str!("install.py"))?.as_c_str(),
                c"install.py",
                c"ferrmes_plugin_install",
            )?;
            let redact = move |args: &Bound<'_, PyTuple>, _: Option<&Bound<'_, PyDict>>| {
                let (text,): (String,) = args.extract()?;
                Ok::<_, PyErr>(redact(&text))
            };
            module.setattr("redact", PyCFunction::new_closure(py, None, None, redact)?)?;
            let enable = match self.enable {
                Enable::Ask => None,
                Enable::Yes => Some(true),
                Enable::No => Some(false),
            };
            let result = module.call_method1(
                "run",
                (
                    self.source,
                    self.force,
                    enable,
                    self.revision,
                    self.allow_removed,
                    matches!(self.dependencies, Dependencies::Skip),
                    matches!(self.dependencies, Dependencies::Prepare),
                ),
            );
            let ended = match result {
                Ok(_) => Ok(InstallEnd::Code(0)),
                Err(error) if error.is_instance_of::<PySystemExit>(py) => Ok(InstallEnd::Code(
                    error.value(py).getattr("code")?.extract::<u8>()?,
                )),
                Err(error) if error.is_instance_of::<PyKeyboardInterrupt>(py) => {
                    module.call_method1("print_traceback", (error.value(py),))?;
                    Ok(InstallEnd::Interrupted)
                }
                Err(error) => Err(error.into()),
            };
            let sys = py.import("sys")?;
            sys.getattr("stdout")?.call_method0("flush")?;
            sys.getattr("stderr")?.call_method0("flush")?;
            ended
        })
    }
}
