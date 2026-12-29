use std::{ffi::OsStr, path::Path};

use ferrmes_plugin_library::ProgramFolder;
use pyo3::{
    exceptions::{PyKeyboardInterrupt, PySystemExit},
    prelude::*,
    types::{PyCFunction, PyDict, PyTuple},
};

use crate::{PluginError, python};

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

impl Install<'_> {
    /// Runs the install command without importing code from the candidate checkout.
    ///
    /// # Errors
    ///
    /// Returns an error when the program's Python or its library cannot serve the command.
    pub fn run(
        self,
        folder: &ProgramFolder,
        home: &Path,
        redact: impl Fn(&str) -> String + Send + Sync + 'static,
    ) -> Result<u8, PluginError> {
        python::start_library(folder)?;
        Python::attach(|py| {
            py.import("ferrmes_library")?;
            python::prepare_environment(py, folder, Some(home.as_os_str()))?;
            PyModule::from_code(
                py,
                python::code(include_str!("catalog.py"))?.as_c_str(),
                c"catalog.py",
                c"ferrmes_plugin_catalog",
            )?;
            PyModule::from_code(
                py,
                python::code(include_str!("install_transaction.py"))?.as_c_str(),
                c"install_transaction.py",
                c"ferrmes_plugin_install_transaction",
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
            let sys = py.import("sys")?;
            sys.getattr("stdout")?.call_method0("flush")?;
            sys.getattr("stderr")?.call_method0("flush")?;
            match result {
                Ok(_) => Ok(0),
                Err(error) if error.is_instance_of::<PySystemExit>(py) => {
                    Ok(error.value(py).getattr("code")?.extract::<u8>()?)
                }
                Err(error) if error.is_instance_of::<PyKeyboardInterrupt>(py) => Ok(130),
                Err(error) => Err(error.into()),
            }
        })
    }
}
