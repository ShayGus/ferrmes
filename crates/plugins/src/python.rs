use std::{
    ffi::{CString, OsStr, OsString},
    fmt, panic,
    path::{Path, PathBuf},
    sync::{
        Mutex, PoisonError,
        mpsc::{self, RecvTimeoutError},
    },
    thread::{self, JoinHandle, ScopedJoinHandle},
    time::Duration,
};

use ferrmes_plugin_library::ProgramFolder;
use ferrmes_python_sys::StartError;
use ferrmes_types::Wtf8Buf;
use pyo3::{
    exceptions::{PyException, PyRuntimeError, PySystemExit},
    prelude::*,
    types::{PyCFunction, PyDict, PyTuple},
};

use crate::{
    LOG, Plugins, log,
    settings::Settings,
    value::{PythonText, Value},
};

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
    #[error("the library for plugins of this ferrmes is missing: {path}", path = .0.display())]
    NoLibrary(PathBuf),
    #[error("cannot start a thread for a plugin: {0}")]
    Thread(#[source] std::io::Error),
    #[error("the context of an event has no JSON form")]
    Context(#[source] serde_json::Error),
    #[error("Python: {0}")]
    Python(#[from] PyErr),
}

impl PluginError {
    /// Python can print and log only an error of its own. In Hermes, the other failures are errors of Python too.
    fn for_python(&self, python: Python<'_>) -> PyErr {
        match self {
            Self::Python(error) => error.clone_ref(python),
            other => PyRuntimeError::new_err(other.to_string()),
        }
    }

    /// Whether Hermes goes on after it: `except Exception`. `KeyboardInterrupt` ends the program.
    #[must_use]
    pub fn is_exception(&self) -> bool {
        Python::attach(|python| {
            self.for_python(python)
                .is_instance_of::<PyException>(python)
        })
    }
}

/// What the program with this Python was started with.
#[derive(Clone, Debug)]
pub struct Surroundings {
    /// `sys.argv`: the name of the program and its arguments.
    pub command: Vec<OsString>,
    /// The new value of `HERMES_HOME`, when the command line names a profile.
    pub home: Option<PathBuf>,
    /// The lowest level that some log takes, as a number of `logging`: 10 for DEBUG, 20 for INFO, 30 for WARNING.
    pub log_level: u8,
}

/// A line that code in Python writes with `logging`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogLine {
    pub level: i64,
    /// Such as `WARNING`, or `Level 25`.
    pub level_name: String,
    pub logger: String,
    pub text: String,
    /// The lines below it, such as a traceback. Empty when there are none.
    pub details: String,
}

/// The Python inside ferrmes, ready for plugins.
#[derive(Debug)]
pub struct Loader {
    module: Py<PyModule>,
    /// `hooks.py`.
    pub(crate) hooks: Py<PyModule>,
}

/// A plugin that is not loaded yet, with its `PluginManifest` for Python.
pub(crate) struct Manifest {
    /// YAML can give a value that is no text, and then no list in the settings means it.
    pub(crate) name: Value,
    pub(crate) key: Value,
    pub(crate) kind: String,
    pub(crate) version: String,
    pub(crate) description: Value,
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
    pub(crate) fn owner_home(&self) -> Result<OsString, PluginError> {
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

    pub(crate) fn hooks(&self) -> Result<Vec<(Value, usize)>, PluginError> {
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
    /// Starts Python, which a process can do once. It uses the Python and the library of the folder. The calling thread
    /// is the main thread of Python from now on, so it must not end before the program.
    ///
    /// `write` gets each line of the log, also those of plugins.
    ///
    /// # Errors
    ///
    /// Returns an error when the folder has another library than this program, and when Python or the library does not
    /// start.
    pub fn start(
        folder: &ProgramFolder,
        surroundings: Surroundings,
        write: impl Fn(LogLine) + Send + Sync + 'static,
    ) -> Result<Self, PluginError> {
        let library = folder.library();
        if !library.is_dir() {
            return Err(PluginError::NoLibrary(library));
        }
        ferrmes_python_sys::start(&folder.python())?;
        Python::attach(|python| {
            // The folder lets Python find it. Before it, a name of Hermes that the library does not have gives no clear
            // error.
            python.import("ferrmes_library")?;
            let code = CString::new(include_str!("loader.py")).map_err(StartError::from)?;
            let module =
                PyModule::from_code(python, &code, c"loader.py", c"ferrmes_plugin_loader")?;
            let write = move |arguments: &Bound<'_, PyTuple>, _: Option<&Bound<'_, PyDict>>| {
                let (level, level_name, logger, text, details) = arguments.extract()?;
                let line = LogLine {
                    level,
                    level_name,
                    logger,
                    text,
                    details,
                };
                // A log on a slow terminal must not stop the plugins that do not write.
                arguments.py().detach(|| write(line));
                Ok::<_, PyErr>(())
            };
            let write = PyCFunction::new_closure(python, None, None, write)?;
            let Surroundings {
                command,
                home,
                log_level,
            } = surroundings;
            // `os.environ` takes only text, and a `PathBuf` arrives as a `pathlib.Path`.
            let home = home.map(PathBuf::into_os_string);
            module.call_method1("connect", (command, home, log_level, write))?;
            let code = CString::new(include_str!("hooks.py")).map_err(StartError::from)?;
            let hooks = PyModule::from_code(python, &code, c"hooks.py", c"ferrmes_gateway_hooks")?;
            Ok(Self {
                module: module.unbind(),
                hooks: hooks.unbind(),
            })
        })
    }

    /// Finds the plugins as [`Self::discover`] does, in a thread that is only for this. Without a result, the caller
    /// tries again later: the log or stderr has the error already.
    ///
    /// Hermes: `start_background_plugin_discovery` in `hermes_cli/plugins.py`.
    #[must_use]
    pub fn discover_in_background(&self, home: &Path, settings: &Settings) -> Option<Plugins> {
        const NAME: &str = "plugin-discovery";
        let discover = |python: Python<'_>| {
            self.module.call_method1(python, "name_thread", (NAME,))?;
            let result = python.detach(|| self.discover(home, settings));
            if let Err(error) = &result
                && !error.is_exception()
            {
                self.print_failure(error);
            }
            result
        };
        let result = thread::scope(|scope| {
            // Python forgets the name of a thread that did not begin in Python as soon as its outermost `attach` ends.
            let thread = thread::Builder::new()
                .name(NAME.to_owned())
                .spawn_scoped(scope, || Python::attach(discover));
            match thread.map(ScopedJoinHandle::join) {
                Ok(Ok(result)) => result,
                Ok(Err(panic)) => panic::resume_unwind(panic),
                Err(error) => Err(PluginError::Thread(error)),
            }
        });
        match result {
            Ok(plugins) => Some(plugins),
            Err(error) => {
                if error.is_exception() {
                    self.log_failure(LOG, 30, "background plugin discovery failed", &error);
                }
                None
            }
        }
    }

    /// Writes a line with the traceback of the error. `logger` is the name in Hermes, and `level` is the number that
    /// Python has for it.
    pub fn log_failure(&self, logger: &str, level: u8, text: &str, error: &PluginError) {
        Python::attach(|python| {
            let arguments = (logger, level, text, error.for_python(python));
            let result = self.module.call_method1(python, "log_failure", arguments);
            report(python, result);
        });
    }

    /// Prints the traceback of an error that ends the program.
    pub fn print_error(&self, error: &PluginError) {
        Python::attach(|python| error.for_python(python).print(python));
    }

    /// Prints the error as Python does when it ends a thread.
    fn print_failure(&self, error: &PluginError) {
        Python::attach(|python| {
            let arguments = (error.for_python(python),);
            let result = self.module.call_method1(python, "print_failure", arguments);
            report(python, result);
        });
    }

    /// Deletes the plugins that an earlier gateway still used when the person removed them.
    ///
    /// # Errors
    ///
    /// Returns an error when the folder with them cannot be read.
    pub fn sweep_pending_deletes(&self, home: &Path) -> Result<(), PluginError> {
        Python::attach(|python| {
            self.module
                .call_method1(python, "sweep_pending_deletes", (home,))?;
            Ok(())
        })
    }

    /// Writes what the plugins printed. It waits for a plugin that holds stdout, so not each caller can wait for it.
    pub fn flush(&self) {
        Python::attach(|python| report(python, self.module.call_method0(python, "flush")));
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
        home: &OsStr,
        file: &Path,
        folder: &Path,
        category: &OsStr,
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
            let (name, key, description, kind, version) = self
                .module
                .call_method1(python, "description", (&object,))?
                .extract(python)?;
            Ok(Some(Manifest {
                name,
                key,
                kind,
                version,
                description,
                object,
            }))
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

    /// Imports a plugin and calls its `register(ctx)`. The inner result has its hooks, or why it did not load.
    pub(crate) fn load(
        &self,
        registry: &Registry,
        manifest: &Manifest,
        settings: &Settings,
    ) -> Result<Result<Vec<Value>, Wtf8Buf>, PluginError> {
        let home = registry.owner_home()?;
        let refused: Option<PythonText> = Python::attach(|python| {
            self.module
                .call_method1(python, "requires_hermes_error", (&manifest.object,))?
                .extract(python)
        })?;
        if let Some(PythonText(reason)) = refused {
            log::warn(&[
                "Plugin '".as_ref(),
                manifest.key.text(),
                "' skipped: ".as_ref(),
                &reason,
            ]);
            return Ok(Err(reason));
        }
        let context = Python::attach(|python| {
            let arguments = (&home, &manifest.object, &registry.0);
            self.module.call_method1(python, "new_context", arguments)
        })?;
        let outcome = if settings.own_process {
            Outcome::TooLate(
                "ferrmes does not have plugins.isolation: host of Hermes v1.0.8 yet".into(),
            )
        } else {
            self.run(manifest, home, &context, settings)?
        };
        let dispose = || Python::attach(|python| context.call_method0(python, "dispose"));
        let error = match outcome {
            Outcome::Returned(Ok(true)) => {
                let hooks = Python::attach(|python| {
                    context.call_method0(python, "loaded")?.extract(python)
                })?;
                return Ok(Ok(hooks));
            }
            Outcome::Returned(Ok(false)) => {
                log::warn(&[
                    "Plugin '".as_ref(),
                    manifest.name.text(),
                    "' has no register() function".as_ref(),
                ]);
                return Ok(Err("no register() function".into()));
            }
            Outcome::Returned(Err(error)) => {
                let is_failure = Python::attach(|python| {
                    error.is_instance_of::<PyException>(python)
                        || error.is_instance_of::<PySystemExit>(python)
                });
                if !is_failure {
                    return Err(error.into());
                }
                // Before the text of the error: it is code of the plugin, and can fail too.
                dispose()?;
                Python::attach(|python| {
                    self.module
                        .call_method1(python, "load_error_text", (error.value(python),))?
                        .extract::<PythonText>(python)
                })?
                .0
            }
            Outcome::TooLate(error) => {
                dispose()?;
                error.into()
            }
        };
        log::warn(&[
            "Failed to load plugin '".as_ref(),
            manifest.name.text(),
            "': ".as_ref(),
            &error,
        ]);
        Ok(Err(error))
    }

    /// Gives the plugin a thread of its own and waits for it, but not longer than the settings say.
    fn run(
        &self,
        manifest: &Manifest,
        home: OsString,
        context: &Py<PyAny>,
        settings: &Settings,
    ) -> Result<Outcome, PluginError> {
        let timeout = self.load_timeout(settings)?;
        let name = (!timeout.is_zero()).then(|| format!("plugin-load:{}", manifest.key));
        let (function, argument) = Python::attach(|python| {
            let function = self.module.getattr(python, "import_and_register")?;
            Ok::<_, PyErr>((function, context.clone_ref(python)))
        })?;
        let thread = thread::Builder::new().name(name.clone().unwrap_or_default());
        let work = move || {
            Python::attach(|python| {
                function
                    .call1(python, (home, argument, name))?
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
        let thread = thread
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

/// Python prints an error of the log itself, so only a failure of `loader.py` gets here.
pub(crate) fn report(python: Python<'_>, result: PyResult<Py<PyAny>>) {
    if let Err(error) = result {
        error.print(python);
    }
}
