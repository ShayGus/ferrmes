use std::path::{Path, PathBuf};

use pyo3::prelude::*;

use crate::{Loader, PluginError};

/// A source location where a plugin may call for a name that ferrmes does not have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingNameFinding {
    /// Relative to the plugin folder (or the parent of a single source file).
    pub file: PathBuf,
    pub line: usize,
    /// The full name, or `None` if the module name is computed.
    pub name: Option<String>,
    /// A message for a person, including the file, line and effect when known.
    pub message: String,
}

type Finding = (PathBuf, usize, Option<String>, String);

impl Loader {
    /// Read a plugin folder or Python file without loading it. Findings do not decide whether to install or load it.
    ///
    /// # Errors
    ///
    /// Returns an error if the Python scan fails. Source files that Python cannot read or parse yield no findings.
    pub fn check_missing_names(
        &self,
        source: &Path,
    ) -> Result<Vec<MissingNameFinding>, PluginError> {
        Python::attach(|python| {
            let findings: Vec<Finding> = self
                .module
                .bind(python)
                .call_method1("missing_names", (source,))?
                .extract()?;
            Ok(findings
                .into_iter()
                .map(|(file, line, name, message)| MissingNameFinding {
                    file,
                    line,
                    name,
                    message,
                })
                .collect())
        })
    }
}
