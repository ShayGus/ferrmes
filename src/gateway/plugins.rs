//! The plugins of the gateway, and the one Python that runs them.
//!
//! Python starts with the gateway and ends with its process. The threads of the gateway never wait for it, because a
//! plugin can hold Python for a long time.

use std::{
    env,
    ffi::OsString,
    io::{self, Write},
    path::PathBuf,
    pin::pin,
    sync::{
        Arc, Mutex, OnceLock, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

use ferrmes_plugin_library::ProgramFolder;
use ferrmes_plugins::{HookExit, Loader, PluginError, Settings, Surroundings};
use serde_json::{Map, json};
use tokio::{
    signal::unix::Signal,
    sync::{
        mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel},
        oneshot,
    },
    task::JoinError,
};
use tokio_util::task::TaskTracker;

use crate::logging;

/// A process can start Python once.
static LOADER: OnceLock<Loader> = OnceLock::new();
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
    settings: Settings,
    /// Nothing after a search that failed. The gateway then searches again, at the moments when Hermes does.
    found: Mutex<Option<ferrmes_plugins::Plugins>>,
    are_hooks_loaded: AtomicBool,
    hook_ends: UnboundedSender<HookEnd>,
}

/// How a hook ended the gateway.
#[derive(Debug)]
pub(super) enum HookEnd {
    Exit(HookExit),
    /// An error that is not one of a single hook, as in Hermes.
    Failure(PluginError),
}

/// What comes from the hooks to the gateway.
pub(super) struct FromHooks {
    /// The numbers of the signals that a hook took for itself.
    pub(super) signals: UnboundedReceiver<i32>,
    pub(super) ends: UnboundedReceiver<HookEnd>,
}

/// The start of Python and the first search for plugins. They run beside the other work of the start.
pub(super) struct Search(oneshot::Receiver<Result<Plugins, PythonError>>);

impl Search {
    /// `home` has the name that the person gave it, because the plugins see it. `new_home` is the home that the command
    /// line names, if it does.
    pub(super) fn begin(
        home: PathBuf,
        new_home: Option<PathBuf>,
        settings: Settings,
        log_level: u8,
    ) -> Result<(Self, FromHooks), PythonError> {
        let (sender, receiver) = oneshot::channel();
        let (signal_sender, signals) = unbounded_channel();
        let (hook_ends, ends) = unbounded_channel();
        let work = move || {
            let plugins = start_python(new_home, log_level).map(|loader| Plugins {
                loader,
                found: Mutex::new(loader.discover_in_background(&home, &settings)),
                home,
                settings,
                are_hooks_loaded: AtomicBool::new(false),
                hook_ends: hook_ends.clone(),
            });
            let loader = plugins.as_ref().ok().map(|plugins| plugins.loader);
            // A gateway that gives way to another one does not wait for it.
            drop(sender.send(plugins));
            if let Some(loader) = loader {
                let on_signal = move |number| _ = signal_sender.send(number);
                let end = match loader.run_hooks(on_signal) {
                    Ok(exit) => exit.map(HookEnd::Exit),
                    Err(error) => Some(HookEnd::Failure(error)),
                };
                if let Some(end) = end {
                    drop(hook_ends.send(end));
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
        Ok((Self(receiver), FromHooks { signals, ends }))
    }

    /// Waits for the plugins. Nothing means that the gateway ends: a plugin raised `KeyboardInterrupt`, or the person
    /// pressed Ctrl-C. As in Hermes, the first Ctrl-C still waits for the plugins, and the second does not.
    pub(super) async fn end(
        self,
        interrupts: &mut Signal,
    ) -> Result<Option<Arc<Plugins>>, PythonError> {
        let mut search = pin!(async {
            let plugins = self.0.await.unwrap_or(Err(PythonError::Ended))?;
            let search = tokio::task::spawn_blocking(move || {
                let goes_on = plugins.search_for_settings();
                goes_on.then(|| Arc::new(plugins))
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
                        return Ok(None);
                    }
                    was_interrupted = true;
                }
                found = &mut search => return Ok(found?.filter(|_| !was_interrupted)),
            }
        }
    }
}

fn start_python(home: Option<PathBuf>, log_level: u8) -> Result<&'static Loader, PythonError> {
    let folder = ProgramFolder::of_this_program()
        .map_err(PythonError::Folder)?
        .ok_or(PythonError::NoFolder)?;
    let mut command = vec![folder.hermes().into_os_string()];
    command.extend(without_profile(env::args_os().skip(1)));
    let surroundings = Surroundings {
        command,
        home,
        log_level,
    };
    let loader = Loader::start(&folder, surroundings, |line| logging::write_python(&line))?;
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
    /// Hermes searches again when it reads the settings of the gateway, if the first search failed. Returns whether the
    /// gateway goes on.
    fn search_for_settings(&self) -> bool {
        let Err(error) = self.search() else {
            return true;
        };
        if !error.is_exception() {
            return false;
        }
        let text = format!("plugin discovery skipped: {error}");
        self.loader.log_failure("gateway.config", 10, &text, &error);
        true
    }

    /// The last look for plugins, then the hooks and their first event. The gateway serves its clients already. `events`
    /// has an entry as long as handlers run. `end_the_start` runs when the hooks are there, and says if the gateway goes on.
    ///
    /// Hermes: `_start_recover_previous_run` and `_start_post_connect_services` in `gateway/run_startup.py`.
    pub(super) fn start(&self, events: &TaskTracker, end_the_start: impl FnOnce() -> bool) {
        self.search_at_the_start();
        let sent = self.start_hooks(events, end_the_start);
        // The thread of the loop reports a `SystemExit` and a `KeyboardInterrupt`.
        if let Err(error) = sent
            && error.is_exception()
        {
            drop(self.hook_ends.send(HookEnd::Failure(error)));
        }
    }

    fn start_hooks(
        &self,
        events: &TaskTracker,
        end_the_start: impl FnOnce() -> bool,
    ) -> Result<(), PluginError> {
        let Some(count) = self.loader.load_hooks(&self.home)? else {
            return Ok(());
        };
        self.are_hooks_loaded.store(true, Ordering::Release);
        if !end_the_start() || count == 0 {
            return Ok(());
        }
        let _running = events.token();
        tracing::info!(target: "gateway.run", "{count} hook(s) loaded");
        // The platforms of the chat apps. None of them runs yet.
        let context = Map::from_iter([("platforms".to_owned(), json!([]))]);
        self.loader
            .send_to_hooks(&self.home, "gateway:startup", &context)?;
        Ok(())
    }

    /// Whether the start is past the point where a hook can still stop it.
    pub(super) fn are_hooks_loaded(&self) -> bool {
        self.are_hooks_loaded.load(Ordering::Acquire)
    }

    pub(super) fn print_error(&self, error: &PluginError) {
        self.loader.print_error(error);
    }

    /// Hermes: `_start_register_plugins_relay_hooks` in `gateway/run_startup.py`.
    fn search_at_the_start(&self) {
        let swept = self.loader.sweep_pending_deletes(&self.home);
        if let Err(error) = swept.and_then(|()| self.search()) {
            let text = "plugin discovery failed at gateway startup";
            self.loader.log_failure("gateway.run", 30, text, &error);
        }
    }

    /// Searches, unless an earlier search had a result.
    fn search(&self) -> Result<(), PluginError> {
        let mut found = self.found.lock().unwrap_or_else(PoisonError::into_inner);
        if found.is_none() {
            *found = Some(self.loader.discover(&self.home, &self.settings)?);
        }
        Ok(())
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
    ferrmes_python_sys::exit_now(code)
}
