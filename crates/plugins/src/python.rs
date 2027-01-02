use std::{
    ffi::{CStr, CString, OsStr, OsString},
    fmt,
    os::unix::ffi::OsStrExt,
    panic,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, PoisonError,
        mpsc::{self, RecvTimeoutError},
    },
    thread::{self, JoinHandle, ScopedJoinHandle},
    time::Duration,
};

use ferrmes_plugin_library::ProgramFolder;
use ferrmes_python_sys::StartError;
use pyo3::{
    exceptions::{
        PyException, PyKeyboardInterrupt, PyNotImplementedError, PyRuntimeError, PySystemExit,
        PyValueError,
    },
    prelude::*,
    types::{PyCFunction, PyDict, PyTuple},
};

use crate::{
    discovery,
    log::{self, path_text},
    manifest::Manifest,
    places::{Places, Source},
    plugins::{Plugins, State},
    settings::{Rules, Settings},
    value::PythonText,
    yaml,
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
    /// The start of the library says what is damaged and how to go on.
    #[error("{0}")]
    Packages(String),
    #[error("the context of an event has no JSON form")]
    Context(#[source] serde_json::Error),
    #[error(transparent)]
    Python(#[from] PyErr),
}

impl PluginError {
    /// Python can print and log only an error of its own. In Hermes, the other failures are errors of Python too.
    pub(crate) fn for_python(&self, python: Python<'_>) -> PyErr {
        match self {
            Self::Python(error) => error.clone_ref(python),
            other => PyRuntimeError::new_err(other.to_string()),
        }
    }

    /// `str(error)`: the message without the kind of the error.
    #[must_use]
    pub fn message(&self) -> String {
        Python::attach(|python| {
            let error = self.for_python(python);
            let text = error.value(python).str();
            text.map_or_else(
                |_| self.to_string(),
                |text| text.to_string_lossy().into_owned(),
            )
        })
    }

    /// Whether Hermes goes on after it: `except Exception`. `KeyboardInterrupt` and `SystemExit` end the program.
    #[must_use]
    pub fn is_exception(&self) -> bool {
        Python::attach(|python| {
            self.for_python(python)
                .is_instance_of::<PyException>(python)
        })
    }

    /// Whether it is a `SystemExit` or a `KeyboardInterrupt`. [`Loader::exit_of`] says how such a program ends.
    #[must_use]
    pub fn is_exit(&self) -> bool {
        Python::attach(|python| {
            let error = self.for_python(python);
            error.is_instance_of::<PySystemExit>(python)
                || error.is_instance_of::<PyKeyboardInterrupt>(python)
        })
    }

    /// Whether it is a `KeyboardInterrupt`.
    #[must_use]
    pub fn is_interrupt(&self) -> bool {
        Python::attach(|python| {
            self.for_python(python)
                .is_instance_of::<PyKeyboardInterrupt>(python)
        })
    }

    /// Prints this Python error to stderr and flushes stderr, without requiring a finished [`Loader`].
    pub fn print_to_stderr(&self) {
        Python::attach(|python| {
            self.for_python(python).print(python);
            if let Ok(sys) = python.import("sys")
                && let Ok(stderr) = sys.getattr("stderr")
            {
                stderr.call_method0("flush").ok();
            }
        });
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
    /// The names that no plugin can give to a command, in small letters and with `-` in place of `_`: those that the
    /// program answers itself, and those that a command of it had before.
    pub taken_commands: Vec<String>,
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

type ReadRules = dyn Fn(&Path) -> Rules + Send + Sync;

/// The Python inside ferrmes, ready for plugins. A clone uses the same Python.
#[derive(Clone)]
pub struct Loader {
    pub(crate) module: Arc<Py<PyModule>>,
    /// `hooks.py`.
    pub(crate) hooks: Arc<Py<PyModule>>,
    /// `commands.py`.
    pub(crate) commands: Arc<Py<PyModule>>,
    /// `dispatch.py`.
    pub(crate) dispatch: Arc<Py<PyModule>>,
    /// `loop_watchdog.py`.
    pub(crate) loop_watchdog: Arc<Py<PyModule>>,
    read_rules: Arc<ReadRules>,
}

impl fmt::Debug for Loader {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Loader")
            .field("module", &self.module)
            .finish_non_exhaustive()
    }
}

pub(crate) fn start_library(folder: &ProgramFolder) -> Result<(), PluginError> {
    let library = folder.library();
    if !library.is_dir() {
        return Err(PluginError::NoLibrary(library));
    }
    ferrmes_python_sys::start(&folder.python())?;
    Ok(())
}

pub(crate) fn code(text: &str) -> Result<CString, StartError> {
    CString::new(text).map_err(StartError::from)
}

/// Sets the profile, takes the packages that the plugins of the home have, and reads `.env`, in the order of Hermes.
pub(crate) fn prepare_environment(
    python: Python<'_>,
    folder: &ProgramFolder,
    home: Option<&OsStr>,
) -> Result<(), PluginError> {
    let environment = PyModule::from_code(
        python,
        &code(include_str!("environment.py"))?,
        c"environment.py",
        c"ferrmes_plugin_environment",
    )?;
    let change = |arguments: &Bound<'_, PyTuple>, _: Option<&Bound<'_, PyDict>>| {
        let (name, value): (Vec<u8>, Option<Vec<u8>>) = arguments.extract()?;
        ferrmes_python_sys::set_variable(
            OsStr::from_bytes(&name),
            value.as_deref().map(OsStr::from_bytes),
        );
        Ok::<_, PyErr>(())
    };
    let change = PyCFunction::new_closure(python, None, None, change)?;
    environment.call_method1("prepare", (home, change))?;
    let packages = python.import("ferrmes_dependency_runtime")?;
    let unusable = packages.getattr("UnusablePackages")?;
    environment
        .call_method1("start_packages", (folder.root(),))
        .map_err(|error| {
            if error.is_instance(python, &unusable) {
                PluginError::Packages(error.value(python).to_string())
            } else {
                error.into()
            }
        })?;
    environment.call_method0("load_dotenv")?;
    Ok(())
}

/// Gives `write` each line that code in Python logs from now on. `level` is a number of `logging`.
pub(crate) fn connect_log(
    python: Python<'_>,
    level: u8,
    write: impl Fn(LogLine) + Send + Sync + 'static,
) -> Result<(), PluginError> {
    let log = PyModule::from_code(
        python,
        &code(include_str!("log.py"))?,
        c"log.py",
        c"ferrmes_plugin_log",
    )?;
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
    log.call_method1("connect", (level, write))?;
    Ok(())
}

impl Loader {
    /// Starts Python, which a process can do once. It uses the Python and the library of the folder. The calling thread
    /// is the main thread of Python from now on, so it must not end before the program.
    ///
    /// `read_rules` gets a home, and gives the rules for its plugins. The loader asks again for each search, because the
    /// files of the home can change. `write` gets each line of the log, also those of plugins.
    ///
    /// # Errors
    ///
    /// Returns an error when the folder has another library than this program, and when Python or the library does not
    /// start.
    pub fn start(
        folder: &ProgramFolder,
        surroundings: Surroundings,
        read_rules: impl Fn(&Path) -> Rules + Send + Sync + 'static,
        write: impl Fn(LogLine) + Send + Sync + 'static,
    ) -> Result<Self, PluginError> {
        start_library(folder)?;
        Python::attach(|python| {
            python.import("ferrmes_library")?;
            let module = |source, file: &CStr, name: &CStr| {
                Ok::<_, PluginError>(PyModule::from_code(python, &code(source)?, file, name)?)
            };
            let Surroundings {
                command,
                home,
                log_level,
                taken_commands,
            } = surroundings;
            prepare_environment(python, folder, home.as_deref().map(Path::as_os_str))?;
            connect_log(python, log_level, write)?;
            // Each one imports those before it.
            module(
                include_str!("manifests.py"),
                c"manifests.py",
                c"ferrmes_plugin_manifests",
            )?;
            module(
                include_str!("catalog.py"),
                c"catalog.py",
                c"ferrmes_plugin_catalog",
            )?;
            module(
                include_str!("activation.py"),
                c"activation.py",
                c"ferrmes_plugin_activation",
            )?;
            let manager = module(
                include_str!("manager.py"),
                c"manager.py",
                c"ferrmes_plugin_manager",
            )?;
            let loader = module(
                include_str!("loader.py"),
                c"loader.py",
                c"ferrmes_plugin_loader",
            )?;
            module(include_str!("turn.py"), c"turn.py", c"ferrmes_plugin_turn")?;
            loader.call_method1("connect", (command, taken_commands))?;
            let hooks = module(
                include_str!("hooks.py"),
                c"hooks.py",
                c"ferrmes_gateway_hooks",
            )?;
            let commands = module(
                include_str!("commands.py"),
                c"commands.py",
                c"ferrmes_plugin_commands",
            )?;
            let dispatch = module(
                include_str!("dispatch.py"),
                c"dispatch.py",
                c"ferrmes_plugin_dispatch",
            )?;
            let loop_watchdog = module(
                include_str!("loop_watchdog.py"),
                c"loop_watchdog.py",
                c"ferrmes_loop_watchdog",
            )?;
            let loader = Self {
                module: Arc::new(loader.unbind()),
                hooks: Arc::new(hooks.unbind()),
                commands: Arc::new(commands.unbind()),
                dispatch: Arc::new(dispatch.unbind()),
                loop_watchdog: Arc::new(loop_watchdog.unbind()),
                read_rules: Arc::new(read_rules),
            };
            loader.serve(&manager)?;
            Ok(loader)
        })
    }

    /// Gives `manager.py` the functions that it needs from Rust.
    fn serve(&self, manager: &Bound<'_, PyModule>) -> PyResult<()> {
        let reader = Arc::clone(&self.read_rules);
        let read_settings = move |arguments: &Bound<'_, PyTuple>, _: Option<&Bound<'_, PyDict>>| {
            let home: PathBuf = arguments.get_item(0)?.extract()?;
            let names: Vec<String> = arguments.get_slice(1, arguments.len()).extract()?;
            let rules = arguments.py().detach(|| reader(&home));
            rules.settings.value(&names).map(yaml::object).transpose()
        };
        manager.setattr(
            "read_settings",
            PyCFunction::new_closure(manager.py(), None, None, read_settings)?,
        )?;
        let searcher = self.clone();
        let search = move |arguments: &Bound<'_, PyTuple>, _: Option<&Bound<'_, PyDict>>| {
            let (manager,) = arguments.extract()?;
            let python = arguments.py();
            python
                .detach(|| searcher.search(&Plugins { manager }))
                .map_err(|error| error.for_python(python))
        };
        manager.setattr(
            "search",
            PyCFunction::new_closure(manager.py(), None, None, search)?,
        )?;
        Ok(())
    }

    /// The plugins of this home. The first call for a home finds none: [`Plugins::discover`] loads them.
    ///
    /// # Errors
    ///
    /// Returns an error when the own code in Python fails.
    pub fn plugins(&self, home: &Path) -> Result<Plugins, PluginError> {
        Python::attach(|python| {
            let function = self.module.getattr(python, "get_plugin_manager")?;
            let manager = self
                .module
                .call_method1(python, "with_home", (home, function))?;
            Ok(Plugins { manager })
        })
    }

    /// Keeps a copy of the `config.yaml` of this home, which has no mistake, and removes the oldest copies. The log says what
    /// goes wrong.
    ///
    /// Hermes: `backup_config` in `hermes_cli/config_backups.py`.
    pub fn back_up_settings(&self, home: &Path) {
        Python::attach(|python| {
            let function = self.module.getattr(python, "backup_config");
            let result = function.and_then(|function| {
                let arguments = (home, function, home.join("config.yaml"), "good");
                self.module.call_method1(python, "with_home", arguments)
            });
            report(python, result);
        });
    }

    pub(crate) fn rules(&self, home: &Path) -> Rules {
        (self.read_rules)(home)
    }

    /// Finds the plugins as [`Plugins::discover`] does, in a thread that is only for this. After an error, which the log or
    /// stderr has then, the next call of [`Plugins::discover`] tries again.
    ///
    /// Hermes: `start_background_plugin_discovery` in `hermes_cli/plugins.py`.
    pub fn discover_in_background(&self, plugins: &Plugins) {
        const NAME: &str = "plugin-discovery";
        let discover = |python: Python<'_>| {
            let result = self
                .module
                .call_method1(python, "discover_in_background", (NAME, &plugins.manager))
                .map(drop)
                .map_err(PluginError::from);
            if let Err(error) = &result
                && !error.is_exception()
            {
                self.print_failure(error);
            }
            result
        };
        let (result, logger, text) = thread::scope(|scope| {
            // Python forgets the name of a thread that did not begin in Python as soon as its outermost `attach` ends.
            let thread = thread::Builder::new()
                .name(NAME.to_owned())
                .spawn_scoped(scope, || Python::attach(discover));
            match thread.map(ScopedJoinHandle::join) {
                Ok(Ok(result)) => (result, log::LOADER, "background plugin discovery failed"),
                Ok(Err(panic)) => panic::resume_unwind(panic),
                Err(_) => (
                    Err(no_new_thread().into()),
                    log::PROGRAM,
                    "plugin discovery failed at CLI startup",
                ),
            }
        });
        if let Err(error) = result
            && error.is_exception()
        {
            self.log_failure(logger, log::WARNING, text, &error);
        }
    }

    /// From now on, the log says after each new load of these plugins how many channels of the gateway have their functions.
    /// `count_channels` gives the number of channels at that moment. Each call adds one more line.
    ///
    /// Hermes: `_subscribe_plugin_rewire` in `gateway/run_plugin_rewire.py`.
    ///
    /// # Errors
    ///
    /// Returns an error when the own code in Python fails.
    pub fn tell_of_channels(
        &self,
        plugins: &Plugins,
        count_channels: impl Fn() -> usize + Send + Sync + 'static,
    ) -> Result<(), PluginError> {
        Python::attach(|python| {
            let count = move |arguments: &Bound<'_, PyTuple>, _: Option<&Bound<'_, PyDict>>| {
                arguments.py().detach(&count_channels)
            };
            let count = PyCFunction::new_closure(python, None, None, count)?;
            self.module
                .call_method1(python, "tell_of_channels", (&plugins.manager, count))?;
            Ok(())
        })
    }

    /// Answers the verb `reload-plugins` of the control socket: unloads the plugins of the home, and finds and loads them
    /// again. `parameters` are those of the request, as JSON, and `adapters` is the number of channels that the gateway has.
    /// The inner result has the answer as JSON, or the error for the client.
    ///
    /// # Errors
    ///
    /// Returns an error when a plugin raises what is no `Exception`, such as a `KeyboardInterrupt`. The client gets no
    /// answer then, and [`Self::fail_connection`] says what else it does.
    pub fn reload(
        &self,
        home: &Path,
        parameters: &str,
        adapters: usize,
    ) -> Result<Result<String, String>, PluginError> {
        Python::attach(|python| {
            let answer =
                self.module
                    .call_method1(python, "answer_reload", (home, parameters, adapters))?;
            let (is_done, text): (bool, PythonText) = answer.extract(python)?;
            let text = text.0.to_string();
            Ok(if is_done { Ok(text) } else { Err(text) })
        })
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

    /// Loads a plugin, and notes what became of it: runs its code, or takes the parts of a package without code.
    pub(crate) fn load(
        &self,
        plugins: &Plugins,
        manifest: &Manifest,
        rules: &Rules,
    ) -> Result<(), PluginError> {
        let home = plugins.owner_home()?;
        log::debug(&[
            "Loading plugin '".as_ref(),
            manifest.key.text(),
            "' (source=".as_ref(),
            manifest.source.as_str().as_ref(),
            ", kind=".as_ref(),
            manifest.kind.as_str().as_ref(),
            ", path=".as_ref(),
            &path_text(&manifest.path),
            ")".as_ref(),
        ])?;
        if manifest.is_package {
            return Python::attach(|python| {
                let arguments = (home, &manifest.object, &plugins.manager);
                self.module
                    .call_method1(python, "load_package", arguments)?;
                Ok(())
            });
        }
        let is_on = self.load_code(plugins, manifest, &home, &rules.settings)?;
        if !is_on && matches!(manifest.source, Source::User | Source::Project) {
            self.name_the_copy(&home, manifest, &rules.places)?;
        }
        Ok(())
    }

    /// `warn_if_override`: this plugin replaced a built-in one, and now none of them works.
    fn name_the_copy(
        &self,
        home: &OsStr,
        manifest: &Manifest,
        places: &Places,
    ) -> Result<(), PluginError> {
        let built_in = discovery::built_in(self, home, places)?;
        if built_in.iter().any(|twin| twin.key == manifest.key) {
            log::write(
                log::OVERRIDES,
                log::WARNING,
                &[
                    "Your copy of '".as_ref(),
                    manifest.key.text(),
                    "' at ".as_ref(),
                    &path_text(&manifest.path),
                    " is off. Delete or rename that folder to use the built-in copy.".as_ref(),
                ],
            )?;
        }
        Ok(())
    }

    /// Runs `tools.py` of a built-in platform. The tools that send something work before the platform itself loads.
    pub(crate) fn load_client_tools(
        &self,
        plugins: &Plugins,
        manifest: &Manifest,
    ) -> Result<(), PluginError> {
        let home = plugins.owner_home()?;
        Python::attach(|python| {
            self.module.call_method1(
                python,
                "register_client_tools",
                (home, &manifest.object, &plugins.manager),
            )?;
            Ok(())
        })
    }

    /// Imports a plugin and calls its `register(ctx)`. Returns whether the plugin is on.
    fn load_code(
        &self,
        plugins: &Plugins,
        manifest: &Manifest,
        home: &OsStr,
        settings: &Settings,
    ) -> Result<bool, PluginError> {
        if let Some(reason) = self.fit_error(manifest)? {
            log::warn(&[
                "Plugin '".as_ref(),
                manifest.key.text(),
                "' skipped: ".as_ref(),
                &reason,
            ])?;
            plugins.record(manifest, State::Off(reason))?;
            return Ok(false);
        }
        let (load, needs_own_process) = Python::attach(|python| {
            let arguments = (home, &manifest.object, &plugins.manager);
            let load = self.module.call_method1(python, "Load", arguments)?;
            let needs_own_process = load.getattr(python, "needs_own_process")?.extract(python)?;
            Ok::<_, PyErr>((load, needs_own_process))
        })?;
        let result = if needs_own_process {
            Err(PyNotImplementedError::new_err(
                "ferrmes does not have plugins.isolation: host of Hermes v1.0.8 yet",
            ))
        } else {
            self.run(manifest, &load, settings)?
        };
        Python::attach(|python| {
            let is_on = matches!(result, Ok(true));
            match result {
                Ok(true) => load.call_method0(python, "succeed"),
                Ok(false) => load.call_method0(python, "end_without_register"),
                Err(error) => load.call_method1(python, "fail", (error.value(python),)),
            }?;
            Ok(is_on)
        })
    }

    /// Gives the plugin a thread of its own and waits for it, but not longer than the settings say. The inner result is that
    /// of the plugin, and false when it has no `register`.
    fn run(
        &self,
        manifest: &Manifest,
        load: &Py<PyAny>,
        settings: &Settings,
    ) -> Result<PyResult<bool>, PluginError> {
        let run_here = |method| {
            Python::attach(|python| load.call_method0(python, method)?.extract::<bool>(python))
        };
        if Python::attach(|python| load.getattr(python, "is_inside")?.extract(python))? {
            return Ok(run_here("run_inside"));
        }
        let seconds = self.load_timeout(settings)?;
        if seconds <= 0.0 {
            return Ok(run_here("run_here"));
        }
        let mut abandoned = ABANDONED.lock().unwrap_or_else(PoisonError::into_inner);
        abandoned.retain(|thread| !thread.is_finished());
        let is_full = abandoned.len() >= MOST_ABANDONED;
        drop(abandoned);
        if is_full {
            return self.too_late(&format!(
                "not loaded: {MOST_ABANDONED} abandoned plugin loader thread(s) are still running \
                 (plugins.load_timeout_seconds); restart ferrmes to retry"
            ));
        }

        let name = format!("plugin-load:{}", manifest.key);
        let (sender, receiver) = mpsc::channel();
        let its_load = Python::attach(|python| load.clone_ref(python));
        // Rust takes no name with a NUL, so only Python gets it.
        let thread = thread::Builder::new().spawn(move || {
            let result = Python::attach(|python| {
                its_load
                    .call_method1(python, "run_in_thread", (name,))?
                    .extract::<bool>(python)
            });
            // The receiver is gone when the plugin returns too late.
            drop(sender.send(result));
        });
        let Ok(thread) = thread else {
            return Ok(Err(no_new_thread()));
        };
        // Only `.nan` in the settings has no duration. As in Hermes, the plugin fails and its thread goes on.
        let Ok(timeout) = Duration::try_from_secs_f64(seconds) else {
            let text = "Invalid value NaN (not a number)";
            return Ok(Err(PyValueError::new_err(text)));
        };
        // A caller that holds Python would stop the plugin that it waits for.
        let answer = Python::attach(|python| python.detach(move || receiver.recv_timeout(timeout)));
        match answer {
            Ok(result) => Ok(result),
            Err(RecvTimeoutError::Disconnected) => Ok(Err(PyRuntimeError::new_err(
                "the thread of the plugin ended without a result",
            ))),
            Err(RecvTimeoutError::Timeout) => {
                Python::attach(|python| load.call_method0(python, "abandon"))?;
                ABANDONED
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(thread);
                self.too_late(&format!(
                    "load timed out after {}s (import + register() never returned)",
                    self.short_number(seconds)?
                ))
            }
        }
    }

    fn too_late(&self, reason: &str) -> Result<PyResult<bool>, PluginError> {
        Python::attach(|python| {
            let module = self.module.bind(python);
            let error = module.call_method1("PluginLoadTimeout", (reason,))?;
            Ok(Err(PyErr::from_value(error)))
        })
    }

    /// `_resolve_plugin_load_timeout`, in seconds. Zero means that the plugin has all the time that it wants.
    fn load_timeout(&self, settings: &Settings) -> Result<f64, PluginError> {
        const NAME: &str = "plugins.load_timeout_seconds";
        let mut seconds = DEFAULT_TIMEOUT;
        // Hermes judges it again for each plugin, and warns each time.
        if let Some(value) = settings.value(&["load_timeout_seconds"]) {
            let wanted = value.to_float();
            let text = self.short_number(wanted.unwrap_or_default())?;
            let line = match wanted {
                None => format!("{NAME} is not a number; using default {DEFAULT_TIMEOUT}s"),
                Some(wanted) if wanted < 0.0 => {
                    format!("{NAME}={text} is negative; using default {DEFAULT_TIMEOUT}s")
                }
                Some(wanted) if wanted > LONGEST_TIMEOUT => {
                    seconds = LONGEST_TIMEOUT;
                    format!("{NAME}={text} exceeds max {LONGEST_TIMEOUT}s; clamping")
                }
                Some(wanted) => {
                    seconds = wanted;
                    String::new()
                }
            };
            if !line.is_empty() {
                log::warn(&[line.as_str().as_ref()])?;
            }
        }
        Ok(seconds)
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

/// The error of `threading.Thread.start` when the system gives no thread.
pub(crate) fn no_new_thread() -> PyErr {
    PyRuntimeError::new_err("can't start new thread")
}

/// Python prints an error of the log itself, so only a failure of `loader.py` gets here.
pub(crate) fn report(python: Python<'_>, result: PyResult<Py<PyAny>>) {
    if let Err(error) = result {
        error.print(python);
    }
}
