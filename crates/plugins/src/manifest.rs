use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
};

use ferrmes_types::Wtf8Buf;
use pyo3::prelude::*;

use crate::{
    places::Source,
    python::{Loader, PluginError},
    value::{PythonText, Value},
};

/// A plugin that is not loaded yet, with its `PluginManifest` for Python.
pub(crate) struct Manifest {
    /// YAML can give a value that is no text, and then no list in the settings means it.
    pub(crate) name: Value,
    pub(crate) key: Value,
    pub(crate) kind: String,
    pub(crate) source: Source,
    /// The folder of the plugin. A Python package has the name of its module here.
    pub(crate) path: PathBuf,
    /// It has a `plugin.json` and no code.
    pub(crate) is_package: bool,
    pub(crate) object: Py<PyAny>,
}

/// The file that describes a plugin.
pub(crate) enum File {
    /// `plugin.yaml` or `plugin.yml`.
    Native(PathBuf),
    /// `plugin.json`.
    Package(PathBuf),
}

impl Loader {
    /// Reads the file of one plugin with the code of Hermes. A file that is wrong gives a warning in the log and no plugin.
    pub(crate) fn manifest(
        &self,
        home: &OsStr,
        file: &File,
        folder: &Path,
        source: Source,
        category: &OsStr,
    ) -> Result<Option<Manifest>, PluginError> {
        let (function, file) = match file {
            File::Native(file) => ("read_manifest", file),
            File::Package(file) => ("read_package", file),
        };
        Python::attach(|python| {
            let object = self.module.call_method1(
                python,
                function,
                (home, file, folder, source.as_str(), category),
            )?;
            if object.is_none(python) {
                return Ok(None);
            }
            self.described(python, source, object).map(Some)
        })
    }

    /// The installed Python packages with a plugin. One with the key of a plugin in `folders` does not count.
    pub(crate) fn entry_points(&self, folders: &[Manifest]) -> Result<Vec<Manifest>, PluginError> {
        Python::attach(|python| {
            let objects: Vec<_> = folders.iter().map(|manifest| &manifest.object).collect();
            let found: Vec<Py<PyAny>> = self
                .module
                .call_method1(python, "entry_points", (objects,))?
                .extract(python)?;
            found
                .into_iter()
                .map(|object| self.described(python, Source::EntryPoint, object))
                .collect()
        })
    }

    fn described(
        &self,
        python: Python<'_>,
        source: Source,
        object: Py<PyAny>,
    ) -> Result<Manifest, PluginError> {
        let (name, key, kind, path, is_package) = self
            .module
            .call_method1(python, "identity", (&object,))?
            .extract(python)?;
        Ok(Manifest {
            name,
            key,
            kind,
            source,
            path,
            is_package,
            object,
        })
    }

    /// The manifests that count, in the order in which Hermes looks at them. A later one with the same key wins.
    pub(crate) fn winners(&self, manifests: Vec<Manifest>) -> Result<Vec<Manifest>, PluginError> {
        self.choose("winners", manifests)
    }

    /// The order in which the plugins load: first those that another one needs.
    pub(crate) fn load_order(
        &self,
        manifests: Vec<Manifest>,
    ) -> Result<Vec<Manifest>, PluginError> {
        self.choose("load_order", manifests)
    }

    /// The manifests at the places that a function of `loader.py` gives.
    fn choose(
        &self,
        function: &str,
        manifests: Vec<Manifest>,
    ) -> Result<Vec<Manifest>, PluginError> {
        let places = Python::attach(|python| {
            let objects: Vec<_> = manifests.iter().map(|manifest| &manifest.object).collect();
            self.module
                .call_method1(python, function, (objects,))?
                .extract::<Vec<usize>>(python)
        })?;
        let mut manifests: Vec<_> = manifests.into_iter().map(Some).collect();
        Ok(places
            .into_iter()
            .filter_map(|place| manifests.get_mut(place)?.take())
            .collect())
    }

    /// Why the catalog of Hermes took this plugin back, if it did.
    pub(crate) fn removal_error(
        &self,
        home: &OsStr,
        manifest: &Manifest,
    ) -> Result<Option<Wtf8Buf>, PluginError> {
        self.reason("removal_error", (home, &manifest.object))
    }

    /// Why the plugin does not accept this version of Hermes, if it does not.
    pub(crate) fn fit_error(&self, manifest: &Manifest) -> Result<Option<Wtf8Buf>, PluginError> {
        self.reason("fit_error", (&manifest.object,))
    }

    fn reason<A>(&self, function: &str, arguments: A) -> Result<Option<Wtf8Buf>, PluginError>
    where
        A: for<'py> pyo3::call::PyCallArgs<'py>,
    {
        let reason: Option<PythonText> = Python::attach(|python| {
            self.module
                .call_method1(python, function, arguments)?
                .extract(python)
        })?;
        Ok(reason.map(|PythonText(reason)| reason))
    }

    /// Warns about Python packages that are missing and about settings that do not fit. `entries` is `plugins.entries` of
    /// the settings.
    pub(crate) fn check(
        &self,
        manifest: &Manifest,
        entries: &Py<PyAny>,
    ) -> Result<(), PluginError> {
        Python::attach(|python| {
            self.module
                .call_method1(python, "check", (&manifest.object, entries))?;
            Ok(())
        })
    }
}
