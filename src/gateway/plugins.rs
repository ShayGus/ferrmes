//! The plugins of the gateway, and the one Python that runs them.
//!
//! Python starts with the gateway and ends with its process.

use std::{
    env,
    ffi::OsString,
    io::{self, Write},
    path::{Path, PathBuf},
    pin::pin,
    sync::{
        Arc, LazyLock, OnceLock,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

use ferrmes_plugin_library::ProgramFolder;
use ferrmes_plugins::{
    CommandCall, HookExit, Loader, Places, PluginCommand, PluginError, Rules, Settings,
    Surroundings,
};
use serde_json::{Map, json, value::RawValue};
use tokio::{
    signal::unix::Signal,
    sync::{
        mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel},
        oneshot,
    },
    task::JoinError,
};
use tokio_util::task::TaskTracker;

use super::{chat_apps, live_settings::LiveSettings, python_gate};
use crate::logging;

/// A process can start Python once.
static LOADER: OnceLock<Loader> = OnceLock::new();
/// The settings that the plugins see. They belong to [`LOADER`].
static LIVE_SETTINGS: LazyLock<LiveSettings> = LazyLock::new(|| {
    LiveSettings::new(|home| {
        if let Some(loader) = LOADER.get() {
            loader.back_up_settings(home);
        }
    })
});
/// How long the end of the program waits for the last words of the plugins.
const TIME_TO_FLUSH: Duration = Duration::from_secs(2);
/// How long it waits for the tasks that hooks left behind. `POST_TEARDOWN_EXIT_GRACE_S` in Hermes.
const TIME_TO_CLEAN_UP: Duration = Duration::from_secs(10);

#[derive(Debug, thiserror::Error)]
pub(crate) enum PythonError {
    #[error(
        "this program is not in a folder with the Python of ferrmes. ferrmes-program-folder makes such a folder, and \
         its .venv/bin/hermes is the program to start. See README.md"
    )]
    NoFolder,
    #[error("cannot find the folder of this program")]
    Folder(#[source] io::Error),
    #[error("cannot start the thread of Python")]
    Thread(#[source] io::Error),
    #[error("the thread of Python ended before the plugins were there")]
    Ended,
    #[error("cannot finish the search for plugins")]
    Task(#[source] JoinError),
    #[error("Python did not start")]
    Loader(#[from] PluginError),
}

/// The plugins of one home.
pub(super) struct Plugins {
    loader: &'static Loader,
    home: PathBuf,
    loaded: ferrmes_plugins::Plugins,
    are_hooks_loaded: AtomicBool,
    reloads: TaskTracker,
    ends: UnboundedSender<PythonEnd>,
}

/// How a program ends after Ctrl-C.
const CTRL_C: HookExit = HookExit {
    code: 0,
    is_interrupt: true,
};

/// How code in Python ended the gateway: a hook, or a plugin that loads or unloads.
#[derive(Debug)]
pub(super) enum PythonEnd {
    Exit(HookExit),
    /// An error that is not one of a single hook, as in Hermes.
    Failure(PluginError),
}

/// What comes from Python to the gateway.
pub(super) struct FromPython {
    /// The numbers of the signals that a hook took for itself.
    pub(super) signals: UnboundedReceiver<i32>,
    pub(super) ends: UnboundedReceiver<PythonEnd>,
    pub(super) hooks_path: Option<oneshot::Receiver<Result<(), PluginError>>>,
}

/// The variables of the start that decide which plugins load.
pub(super) struct Variables {
    /// `HERMES_BUNDLED_PLUGINS`
    pub(super) built_in: Option<OsString>,
    /// `HERMES_SAFE_MODE`
    pub(super) safe_mode: Option<String>,
}

/// What the Python startup phase sends before discovery starts.
pub(super) enum Prepared {
    /// Python and package recovery finished. Send on this channel once `SIGINT` is handled by Tokio.
    Ready(oneshot::Sender<()>),
    /// Ctrl-C interrupted package recovery before the gateway started; close logs and send to re-raise `SIGINT`.
    Interrupted(oneshot::Sender<()>),
}

/// The handles returned when Python starts beside gateway setup.
pub(super) struct StartedSearch {
    pub(super) prepared: oneshot::Receiver<Result<Prepared, PythonError>>,
    pub(super) search: Search,
    pub(super) from_python: FromPython,
}

/// The start of Python and the first search for plugins. They run beside the other work of the start.
pub(super) struct Search(oneshot::Receiver<Result<Plugins, PythonError>>);

impl Search {
    /// `home` has the name that the person gave it, because the plugins see it. `new_home` is the home that the command
    /// line names, if it does.
    pub(super) fn begin(
        home: PathBuf,
        new_home: Option<PathBuf>,
        variables: Variables,
        log_level: u8,
        check_hooks_path: bool,
    ) -> Result<StartedSearch, PythonError> {
        let (prepared_sender, prepared) = oneshot::channel();
        let (sender, receiver) = oneshot::channel();
        let (signal_sender, signals) = unbounded_channel();
        let (end_sender, ends) = unbounded_channel();
        let (checked, hooks_path) = if check_hooks_path {
            let (send, receive) = oneshot::channel();
            (Some(send), Some(receive))
        } else {
            (None, None)
        };
        let work = move || {
            let started = start_python(new_home, variables, log_level);
            let runtime = match started {
                Ok(loader) => {
                    let (allow_sender, allow_receiver) = oneshot::channel();
                    if prepared_sender
                        .send(Ok(Prepared::Ready(allow_sender)))
                        .is_err()
                    {
                        loop {
                            thread::park();
                        }
                    }
                    if allow_receiver.blocking_recv().is_err() {
                        loop {
                            thread::park();
                        }
                    }
                    Ok(loader)
                }
                Err(PythonError::Loader(error)) if error.is_interrupt() => {
                    error.print_to_stderr();
                    let (close_sender, close_receiver) = oneshot::channel();
                    prepared_sender
                        .send(Ok(Prepared::Interrupted(close_sender)))
                        .ok();
                    close_receiver.blocking_recv().ok();
                    ferrmes_plugins::end_by_interrupt().ok();
                    ferrmes_python_sys::exit_now(130);
                }
                Err(error) => {
                    prepared_sender.send(Err(error)).ok();
                    Err(PythonError::Ended)
                }
            };
            let plugins = runtime.and_then(|loader| {
                if let Some(checked) = checked {
                    let result = loader.check_hooks_path(&home);
                    let failed = result.is_err();
                    checked.send(result).ok();
                    if failed {
                        return Err(PythonError::Ended);
                    }
                }
                let discovered = loader.plugins(&home)?;
                loader.discover_in_background(&discovered);
                let reloads = TaskTracker::new();
                // Status needs to wait for the currently active reloads, without preventing the next reload.
                reloads.close();
                Ok(Plugins {
                    loader,
                    home,
                    loaded: discovered,
                    are_hooks_loaded: AtomicBool::new(false),
                    reloads,
                    ends: end_sender.clone(),
                })
            });
            let loader = plugins.as_ref().ok().map(|plugins| plugins.loader);
            // A gateway that gives way to another one does not wait for it.
            drop(sender.send(plugins));
            if let Some(loader) = loader {
                python_gate::register_loop(loader);
                let on_signal = move |number| _ = signal_sender.send(number);
                let end = match loader.run_hooks_observed(on_signal, python_gate::set_loop_state) {
                    Ok(exit) => exit.map(PythonEnd::Exit),
                    Err(error) => Some(PythonEnd::Failure(error)),
                };
                if let Some(end) = end {
                    end_sender.send(end).ok();
                }
            }
            // Python takes the thread that starts it for its main thread, as long as the process lives.
            loop {
                thread::park();
            }
        };
        thread::Builder::new()
            .name("python".to_owned())
            .spawn(work)
            .map_err(PythonError::Thread)?;
        Ok(StartedSearch {
            prepared,
            search: Self(receiver),
            from_python: FromPython {
                signals,
                ends,
                hooks_path,
            },
        })
    }

    /// Waits for the plugins. The inner error means that the gateway ends: a plugin raised what is no `Exception`, or the
    /// person pressed Ctrl-C. As in Hermes, the first Ctrl-C still waits for the plugins, and the second does not.
    pub(super) async fn end(
        self,
        interrupts: &mut Signal,
    ) -> Result<Result<Arc<Plugins>, PythonEnd>, PythonError> {
        let mut search = pin!(async {
            let plugins = self.0.await.unwrap_or(Err(PythonError::Ended))?;
            let search = tokio::task::spawn_blocking(move || {
                plugins.search_for_settings()?;
                Ok(Arc::new(plugins))
            });
            search.await.map_err(PythonError::Task)
        });
        let mut was_interrupted = false;
        loop {
            tokio::select! {
                // First: a Ctrl-C can be older than the plugins.
                biased;
                _ = interrupts.recv() => {
                    if was_interrupted {
                        return Ok(Err(PythonEnd::Exit(CTRL_C)));
                    }
                    was_interrupted = true;
                }
                found = &mut search => {
                    let found = found?;
                    return Ok(if was_interrupted { Err(PythonEnd::Exit(CTRL_C)) } else { found });
                }
            }
        }
    }
}

pub(super) fn live_settings() -> &'static LiveSettings {
    &LIVE_SETTINGS
}

pub(crate) fn program_folder() -> Result<ProgramFolder, PythonError> {
    ProgramFolder::of_this_program()
        .map_err(PythonError::Folder)?
        .ok_or(PythonError::NoFolder)
}

fn start_python(
    home: Option<PathBuf>,
    variables: Variables,
    log_level: u8,
) -> Result<&'static Loader, PythonError> {
    let folder = program_folder()?;
    let mut command = vec![folder.hermes().into_os_string()];
    command.extend(without_profile(env::args_os().skip(1)));
    let surroundings = Surroundings {
        command,
        home,
        log_level,
        taken_commands: chat_apps::taken_commands(),
    };
    let root = folder.root().to_owned();
    let read_rules = move |home: &Path| Rules {
        // A gateway of Hermes never loads the plugins of a project.
        places: Places::new(&root, variables.built_in.as_deref(), None, &root),
        settings: Settings::new(LIVE_SETTINGS.plugins(home), variables.safe_mode.as_deref()),
    };
    let write = |line| logging::write_python(&line);
    let loader = Loader::start(&folder, surroundings, read_rules, write)?;
    Ok(LOADER.get_or_init(|| loader))
}

/// Hermes takes the profile out of `sys.argv` before a plugin sees it.
///
/// Hermes: `scan_profile_flag` in `hermes_cli/_parser.py`.
fn without_profile(arguments: impl Iterator<Item = OsString>) -> Vec<OsString> {
    let mut rest: Vec<_> = arguments.collect();
    let option = rest
        .iter()
        .take_while(|argument| *argument != "--")
        .position(|argument| {
            argument == "-p"
                || argument == "--profile"
                || argument.as_encoded_bytes().starts_with(b"--profile=")
        });
    if let Some(start) = option {
        let has_name = rest[start].as_encoded_bytes().contains(&b'=');
        let end = if has_name { start + 1 } else { start + 2 };
        rest.drain(start..end.min(rest.len()));
    }
    rest
}

impl Plugins {
    pub(super) fn loader(&self) -> &'static Loader {
        self.loader
    }

    /// Hermes searches again when it reads the settings of the gateway, if the first search failed. An error ends the
    /// gateway.
    fn search_for_settings(&self) -> Result<(), PythonEnd> {
        let Err(error) = self.search() else {
            return Ok(());
        };
        if !error.is_exception() {
            return Err(self.end_after(error));
        }
        let text = format!("plugin discovery skipped: {error}");
        self.loader.log_failure("gateway.config", 10, &text, &error);
        Ok(())
    }

    fn end_after(&self, error: PluginError) -> PythonEnd {
        match self.loader.exit_of(&error) {
            Ok(Some(exit)) => PythonEnd::Exit(exit),
            Ok(None) => PythonEnd::Failure(error),
            Err(error) => PythonEnd::Failure(error),
        }
    }

    /// The last look for plugins, then the hooks and their first event. The gateway serves its clients already. `events`
    /// has an entry as long as handlers run. Runtime admission opens only after `gateway:startup` finishes. The chat apps
    /// connect between the hooks and their event, and `connect` gives their names, or nothing when the start ends there.
    ///
    /// Hermes: `_start_recover_previous_run` and `_start_post_connect_services` in `gateway/run_startup.py`.
    pub(super) fn start(
        &self,
        events: &TaskTracker,
        connect: impl FnOnce() -> Option<Vec<&'static str>>,
        write_started_state: impl FnOnce() -> bool,
        tell_of_retry: impl FnOnce(),
        publish_ready: impl FnOnce(),
        count_channels: impl Fn() -> usize + Send + Sync + 'static,
    ) {
        let found = self
            .search_at_the_start()
            .and_then(|()| self.loader.tell_of_channels(&self.loaded, count_channels));
        if let Err(error) = found {
            if error.is_exit() {
                // On the loop, so that its tasks end too.
                self.loader.end_with(&error);
            } else {
                drop(self.ends.send(PythonEnd::Failure(error)));
            }
            return;
        }
        // The thread of the loop reports a `SystemExit` and a `KeyboardInterrupt`.
        if let Err(error) = self.start_hooks(
            events,
            connect,
            write_started_state,
            tell_of_retry,
            publish_ready,
        ) && !error.is_exit()
        {
            drop(self.ends.send(PythonEnd::Failure(error)));
        }
    }

    fn start_hooks(
        &self,
        events: &TaskTracker,
        connect: impl FnOnce() -> Option<Vec<&'static str>>,
        write_started_state: impl FnOnce() -> bool,
        tell_of_retry: impl FnOnce(),
        publish_ready: impl FnOnce(),
    ) -> Result<(), PluginError> {
        let import = python_gate::HookImport::begin();
        let count = self.loader.load_hooks(&self.home);
        drop(import);
        let Some(count) = count? else {
            return Ok(());
        };
        let Some(platforms) = connect() else {
            return Ok(());
        };
        self.are_hooks_loaded.store(true, Ordering::Release);
        if !write_started_state() {
            return Ok(());
        }
        let _running = events.token();
        let mut goes_on = true;
        if count > 0 {
            tracing::info!(target: "gateway.run", "{count} hook(s) loaded");
            let context = Map::from_iter([("platforms".to_owned(), json!(platforms))]);
            goes_on = self
                .loader
                .send_to_hooks(&self.home, "gateway:startup", &context)?;
        }
        if goes_on {
            if !platforms.is_empty() {
                tracing::info!(target: "gateway.run", "Gateway running with {} platform(s)", platforms.len());
            }
            tell_of_retry();
            tracing::info!(target: "gateway.run", "Press Ctrl+C to stop");
            publish_ready();
        }
        Ok(())
    }

    /// Whether the start is past the point where a hook can still stop it.
    pub(super) fn are_hooks_loaded(&self) -> bool {
        self.are_hooks_loaded.load(Ordering::Acquire)
    }

    /// An error ends the gateway.
    ///
    /// Hermes: `_start_register_plugins_relay_hooks` in `gateway/run_startup.py`.
    fn search_at_the_start(&self) -> Result<(), PluginError> {
        let swept = self.loader.sweep_pending_deletes(&self.home);
        let Err(error) = swept.and_then(|()| self.search()) else {
            return Ok(());
        };
        if !error.is_exception() {
            return Err(error);
        }
        let text = "plugin discovery failed at gateway startup";
        self.loader.log_failure("gateway.run", 30, text, &error);
        Ok(())
    }

    /// Searches, unless an earlier search had a result.
    fn search(&self) -> Result<(), PluginError> {
        self.loaded.discover(false)
    }

    pub(super) async fn wait_for_reloads(&self) {
        self.reloads.wait().await;
    }

    /// Loads the plugins again, and returns what the control socket answers, or the text of the error. `parameters` is
    /// the JSON of a map, and `connection` the number of the socket that they came from. Nothing means that the client gets
    /// no answer: a plugin raised what is no `Exception`, and some of those errors end the gateway. `channels` is the
    /// number of channels of the gateway.
    pub(super) fn reload(
        &self,
        parameters: &str,
        channels: usize,
        connection: i32,
    ) -> Option<Result<Box<RawValue>, String>> {
        let _reloading = self.reloads.token();
        match self.loader.reload(&self.home, parameters, channels) {
            Ok(answer) => {
                Some(answer.and_then(|text| {
                    RawValue::from_string(text).map_err(|error| error.to_string())
                }))
            }
            Err(error) => {
                self.loader.fail_connection(&error, connection);
                None
            }
        }
    }
}

/// The Python loader, if Python was started in this process.
pub(super) fn loader() -> Option<&'static Loader> {
    LOADER.get()
}

/// The slash commands of the plugins. A program without Python has none. It can wait for the search at the start.
pub(super) fn commands(home: &Path) -> Result<Vec<PluginCommand>, PluginError> {
    LOADER
        .get()
        .map_or_else(|| Ok(Vec::new()), |loader| loader.commands(home))
}

/// Calls the command of a plugin. `None`: this program has no Python.
pub(super) async fn run_command(
    home: &Path,
    call: CommandCall,
) -> Option<Result<Option<String>, PluginError>> {
    Some(LOADER.get()?.run_command(home, call).await)
}

/// Writes the error of a command into the log, with what Python was doing. It needs Python, so it can wait.
pub(super) fn log_command_failure(logger: &str, level: u8, text: &str, error: &PluginError) {
    if let Some(loader) = LOADER.get() {
        loader.log_failure(logger, level, text, error);
    }
}

/// Ends the gateway as the `SystemExit` or the Ctrl-C in a command of a plugin says.
pub(super) fn end_after_command(error: &PluginError) {
    if let Some(loader) = LOADER.get() {
        loader.end_with(error);
    }
}

/// Prints the error of code in Python that ended the gateway.
pub(super) fn print_error(error: &PluginError) {
    if let Some(loader) = LOADER.get() {
        loader.print_error(error);
    }
}

/// Ends the process of a gateway. The threads of plugins still run, so nothing may take their Python away.
pub fn end_gateway(code: u8) -> ! {
    let (sender, receiver) = mpsc::channel();
    // A plugin can hold Python, and nobody has to read the pipes.
    let work = move || {
        if let Some(loader) = LOADER.get() {
            loader.flush();
            sender.send(TIME_TO_CLEAN_UP).ok();
            loader.end_hooks();
            loader.flush();
        }
        io::stdout().flush().ok();
    };
    if thread::Builder::new().spawn(work).is_ok() {
        let mut time = TIME_TO_FLUSH;
        // The work is done when its sender is gone.
        while let Ok(longer) = receiver.recv_timeout(time) {
            time = longer;
        }
    }
    // Hermes cannot run its exit helpers while native plugin code still owns the interpreter lock.
    ferrmes_python_sys::take_turn(|| ());
    logging::close();
    ferrmes_python_sys::exit_now(code)
}
