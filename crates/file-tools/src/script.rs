//! The Python files of this package.

use std::ffi::{CStr, CString};

use pyo3::{Bound, Py, PyResult, Python, sync::PyOnceLock, types::PyModule};

/// Python code that runs once, and stays as a module.
pub(crate) struct Script {
    name: &'static CStr,
    code: &'static str,
    module: PyOnceLock<Py<PyModule>>,
}

impl Script {
    pub(crate) const fn new(name: &'static CStr, code: &'static str) -> Self {
        Self {
            name,
            code,
            module: PyOnceLock::new(),
        }
    }

    pub(crate) fn module<'py>(&self, python: Python<'py>) -> PyResult<&Bound<'py, PyModule>> {
        let module = self.module.get_or_try_init(python, || {
            let code = CString::new(self.code)?;
            PyModule::from_code(python, &code, self.name, self.name).map(Bound::unbind)
        })?;
        Ok(module.bind(python))
    }
}
