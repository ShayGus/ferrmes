use std::{
    collections::BTreeMap,
    ffi::CString,
    fmt, fs,
    path::{Path, PathBuf},
    sync::{
        Mutex, PoisonError,
        mpsc::{self, RecvTimeoutError},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

use ferrmes_plugin_library::unpack;
use ferrmes_python_sys::StartError;
use ferrmes_yaml::{Yaml, safe_load};
use pyo3::{
    exceptions::{PyException, PySystemExit},
    prelude::*,
    types::{PyCFunction, PyDict, PyTuple},
};

use crate::{LOG, settings::Settings};

const DEFAULT_TIMEOUT: f64 = 10.0;
const LONGEST_TIMEOUT: f64 = 600.0;
/// Nothing can end a thread of Python, so a plugin that never returns keeps its thread. This many may be left behind.
const MOST_ABANDONED: usize = 8;
static ABANDONED: Mutex<Vec<JoinHandle<()>>> = Mutex::new(Vec::new());

/// A failure of the loader itself. A plugin that fails is no such failure.
#[derive(Debug, thiserror::Error)]
pub enum PluginError {
    #[error(transparent)]
    Start(#[from] StartError),
    #[error("cannot write the library for plugins: {0}")]
    Library(#[source] std::io::Error),
    #[error("cannot start a thread for a plugin: {0}")]
    Thread(#[source] std::io::Error),
    #[error("Python: {0}")]
    Python(#[from] PyErr),
}

/// The Python inside ferrmes, ready for plugins.
#[derive(Debug)]
pub struct Loader {
    module: Py<PyModule>,
}

/// A plugin that is not loaded yet, with its `PluginManifest` for Python.
pub(crate) struct Manifest {
    /// YAML can give a value that is no text, and then no list in the settings means it.
    pub(crate) name: Yaml,
    pub(crate) key: Yaml,
    pub(crate) kind: String,
    pub(crate) version: String,
    pub(crate) description: Yaml,
    pub(crate) object: Py<PyAny>,
}

/// What the plugins of one home registered.
pub(crate) struct Registry(Py<PyAny>);

impl fmt::Debug for Registry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Registry").finish_non_exhaustive()
    }
}

impl Registry {
    /// The home without links. Hermes names the files of plugins below it.
    pub(crate) fn real_home(&self) -> Result<PathBuf, PluginError> {
        Python::attach(|python| Ok(self.0.getattr(python, "scope_key")?.extract(python)?))
    }

    /// The name of the profile that leads to this home now. Hermes looks again before each plugin.
    pub(crate) fn owner_home(&self) -> Result<String, PluginError> {
        Python::attach(|python| Ok(self.0.call_method0(python, "owner_home")?.extract(python)?))
    }

    /// `ctx.has_plugin` finds this plugin from now on.
    pub(crate) fn turned_on(&self, manifest: &Manifest) -> Result<(), PluginError> {
        Python::attach(|python| {
            self.0
                .call_method1(python, "turned_on", (&manifest.object,))?;
            Ok(())
        })
    }

    /// The places of these manifests in the order of their keys.
    pub(crate) fn sorted_by_key(&self, objects: &[&Py<PyAny>]) -> Result<Vec<usize>, PluginError> {
        Python::attach(|python| {
            Ok(self
                .0
                .call_method1(python, "sorted_by_key", (objects,))?
                .extract(python)?)
        })
    }

    pub(crate) fn hooks(&self) -> Result<BTreeMap<String, usize>, PluginError> {
        Python::attach(|python| {
            Ok(self
                .0
                .call_method0(python, "hook_counts")?
                .extract(python)?)
        })
    }
}

/// How the time for one plugin ended.
enum Outcome {
    Returned(PyResult<bool>),
    TooLate(String),
}

impl Loader {
    /// Starts Python, which a process can do once. `python` is the program of a Python environment with the packages of
    /// [`ferrmes_plugin_library::REQUIREMENTS`]. The library for plugins goes into a folder below `folder`.
    ///
    /// # Errors
    ///
    /// Returns an error when the library cannot be written, and when Python or the library does not start.
    pub fn start(python: &Path, folder: &Path) -> Result<Self, PluginError> {
        let library = unpack(folder).map_err(PluginError::Library)?;
        ferrmes_python_sys::start(python)?;
        Python::attach(|python| {
            python
                .import("sys")?
                .getattr("path")?
                .call_method1("insert", (0, library.as_os_str()))?;
            // Before it, a name of Hermes that the library does not have gives no clear error.
            python.import("ferrmes_library")?;
            let code = CString::new(include_str!("loader.py")).map_err(StartError::from)?;
            let module =
                PyModule::from_code(python, &code, c"loader.py", c"ferrmes_plugin_loader")?;
            let write = PyCFunction::new_closure(python, None, None, write_log)?;
            module.call_method1("send_log_to", (write,))?;
            Ok(Self {
                module: module.unbind(),
            })
        })
    }

    pub(crate) fn registry(&self, home: &Path) -> Result<Registry, PluginError> {
        Python::attach(|python| {
            Ok(Registry(self.module.call_method1(
                python,
                "Registry",
                (home,),
            )?))
        })
    }

    /// Reads one `plugin.yaml` with the code of Hermes. A file that is wrong gives a warning in the log and no plugin.
    pub(crate) fn manifest(
        &self,
        home: &str,
        file: &Path,
        folder: &Path,
        category: &str,
    ) -> Result<Option<Manifest>, PluginError> {
        Python::attach(|python| {
            let object = self.module.call_method1(
                python,
                "read_manifest",
                (home, file, folder, category),
            )?;
            if object.is_none(python) {
                return Ok(None);
            }
            let text = |name: &str| -> PyResult<String> {
                let value = object.bind(python).getattr(name)?;
                Ok(value.str()?.to_string_lossy().into_owned())
            };
            let (kind, version) = (text("kind")?, text("version")?);
            let data = match fs::read_to_string(file)
                .map_err(|error| error.to_string())
                .and_then(|text| {
                    safe_load(text.strip_prefix('\u{feff}').unwrap_or(&text))
                        .map_err(|error| error.to_string())
                }) {
                Ok(data) => data,
                Err(error) => {
                    tracing::warn!(target: LOG, "Failed to parse {}: {error}", file.display());
                    return Ok(None);
                }
            };
            let folder = folder.file_name().unwrap_or_default().to_string_lossy();
            let value = |name, default: &str| {
                let value = data.get(name).cloned();
                value.unwrap_or_else(|| Yaml::Text(default.into()))
            };
            let name = value("name", &folder);
            Ok(Some(Manifest {
                key: if category.is_empty() {
                    name.clone()
                } else {
                    Yaml::Text(format!("{category}/{folder}"))
                },
                name,
                kind,
                version,
                description: value("description", ""),
                object,
            }))
        })
    }

    /// The manifests that count, in the order in which Hermes looks at them. A later one with the same key wins.
    pub(crate) fn winners(&self, manifests: Vec<Manifest>) -> Result<Vec<Manifest>, PluginError> {
        let order = Python::attach(|python| {
            let objects: Vec<_> = manifests.iter().map(|manifest| &manifest.object).collect();
            self.module
                .call_method1(python, "winners", (objects,))?
                .extract::<Vec<usize>>(python)
        })?;
        let mut manifests: Vec<_> = manifests.into_iter().map(Some).collect();
        Ok(order
            .into_iter()
            .filter_map(|index| manifests.get_mut(index)?.take())
            .collect())
    }

    /// The keys in the order in which the plugins load: first those that another one needs.
    pub(crate) fn load_order(
        &self,
        plugins: &BTreeMap<String, Manifest>,
    ) -> Result<Vec<String>, PluginError> {
        Python::attach(|python| {
            let manifests = PyDict::new(python);
            for (key, manifest) in plugins {
                manifests.set_item(key, &manifest.object)?;
            }
            let order =
                self.module
                    .call_method1(python, "resolve_plugin_load_order", (manifests,))?;
            Ok(order.extract(python)?)
        })
    }

    /// Imports a plugin and calls its `register(ctx)`. The inner result has its hooks, or why it did not load.
    pub(crate) fn load(
        &self,
        registry: &Registry,
        manifest: &Manifest,
        settings: &Settings,
    ) -> Result<Result<Vec<String>, String>, PluginError> {
        let home = registry.owner_home()?;
        let refused: Option<String> = Python::attach(|python| {
            self.module
                .call_method1(python, "requires_hermes_error", (&manifest.object,))?
                .extract(python)
        })?;
        if let Some(reason) = refused {
            tracing::warn!(target: LOG, "Plugin '{}' skipped: {reason}", manifest.key.to_text());
            return Ok(Err(reason));
        }
        let context = Python::attach(|python| {
            self.module
                .call_method1(python, "PluginContext", (&manifest.object, &registry.0))
        })?;
        let outcome = if settings.own_process {
            Outcome::TooLate(
                "ferrmes does not have plugins.isolation: host of Hermes v1.0.8 yet".into(),
            )
        } else {
            self.run(manifest, home, &context, settings)?
        };
        let error = match outcome {
            Outcome::Returned(Ok(true)) => {
                let hooks = Python::attach(|python| {
                    context.call_method0(python, "loaded")?.extract(python)
                })?;
                return Ok(Ok(hooks));
            }
            Outcome::Returned(Ok(false)) => {
                tracing::warn!(target: LOG, "Plugin '{}' has no register() function", manifest.name.to_text());
                return Ok(Err("no register() function".into()));
            }
            Outcome::Returned(Err(error)) => Python::attach(|python| {
                let is_failure = error.is_instance_of::<PyException>(python)
                    || error.is_instance_of::<PySystemExit>(python);
                if !is_failure {
                    return Err(error);
                }
                self.module
                    .call_method1(python, "load_error_text", (error.value(python),))?
                    .extract(python)
            })?,
            Outcome::TooLate(error) => error,
        };
        Python::attach(|python| context.call_method0(python, "dispose"))?;
        tracing::warn!(target: LOG, "Failed to load plugin '{}': {error}", manifest.name.to_text());
        Ok(Err(error))
    }

    /// Gives the plugin a thread of its own and waits for it, but not longer than the settings say.
    fn run(
        &self,
        manifest: &Manifest,
        home: String,
        context: &Py<PyAny>,
        settings: &Settings,
    ) -> Result<Outcome, PluginError> {
        let timeout = self.load_timeout(settings)?;
        let (function, argument) = Python::attach(|python| {
            let function = self.module.getattr(python, "import_and_register")?;
            Ok::<_, PyErr>((function, context.clone_ref(python)))
        })?;
        let work = move || {
            Python::attach(|python| {
                function
                    .call1(python, (home, argument))?
                    .extract::<bool>(python)
            })
        };
        if timeout.is_zero() {
            return Ok(Outcome::Returned(work()));
        }
        let mut abandoned = ABANDONED.lock().unwrap_or_else(PoisonError::into_inner);
        abandoned.retain(|thread| !thread.is_finished());
        if abandoned.len() >= MOST_ABANDONED {
            return Ok(Outcome::TooLate(format!(
                "not loaded: {MOST_ABANDONED} abandoned plugin loader thread(s) are still running \
                 (plugins.load_timeout_seconds); restart Hermes to retry"
            )));
        }
        drop(abandoned);

        let (sender, receiver) = mpsc::channel();
        let thread = thread::Builder::new()
            .name(format!("plugin-load:{}", manifest.key.to_text()))
            // The receiver is gone when the plugin returns too late.
            .spawn(move || drop(sender.send(work())))
            .map_err(PluginError::Thread)?;
        // A caller that holds Python would stop the plugin that it waits for.
        let answer = Python::attach(|python| python.detach(move || receiver.recv_timeout(timeout)));
        match answer {
            Ok(result) => Ok(Outcome::Returned(result)),
            Err(RecvTimeoutError::Disconnected) => Ok(Outcome::TooLate(
                "the thread of the plugin ended without a result".into(),
            )),
            Err(RecvTimeoutError::Timeout) => {
                Python::attach(|python| context.call_method0(python, "abandon"))?;
                ABANDONED
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(thread);
                Ok(Outcome::TooLate(format!(
                    "load timed out after {}s (import + register() never returned)",
                    self.short_number(timeout.as_secs_f64())?
                )))
            }
        }
    }

    /// `_resolve_plugin_load_timeout`. Zero means that the plugin has all the time that it wants.
    fn load_timeout(&self, settings: &Settings) -> Result<Duration, PluginError> {
        const NAME: &str = "plugins.load_timeout_seconds";
        let mut seconds = DEFAULT_TIMEOUT;
        if let Some(value) = &settings.load_timeout {
            match value.to_float() {
                None => {
                    tracing::warn!(target: LOG, "{NAME} is not a number; using default {DEFAULT_TIMEOUT}s");
                }
                Some(wanted) if wanted < 0.0 => {
                    let wanted = self.short_number(wanted)?;
                    tracing::warn!(target: LOG, "{NAME}={wanted} is negative; using default {DEFAULT_TIMEOUT}s");
                }
                Some(wanted) if wanted > LONGEST_TIMEOUT => {
                    let wanted = self.short_number(wanted)?;
                    tracing::warn!(target: LOG, "{NAME}={wanted} exceeds max {LONGEST_TIMEOUT}s; clamping");
                    seconds = LONGEST_TIMEOUT;
                }
                Some(wanted) => seconds = wanted,
            }
        }
        // Only `.nan` in the settings has no duration.
        Ok(
            Duration::try_from_secs_f64(seconds)
                .unwrap_or(Duration::from_secs_f64(DEFAULT_TIMEOUT)),
        )
    }

    /// The text of `%g` in Python.
    fn short_number(&self, number: f64) -> Result<String, PluginError> {
        Python::attach(|python| {
            Ok(self
                .module
                .call_method1(python, "short_number", (number,))?
                .extract(python)?)
        })
    }
}

/// Takes a line that the copied code of Hermes writes with `logging`, with the number of its level.
fn write_log(arguments: &Bound<'_, PyTuple>, _: Option<&Bound<'_, PyDict>>) -> PyResult<()> {
    let (level, line): (u8, String) = arguments.extract()?;
    match level {
        40.. => tracing::error!(target: LOG, "{line}"),
        30.. => tracing::warn!(target: LOG, "{line}"),
        _ => tracing::info!(target: LOG, "{line}"),
    }
    Ok(())
}
