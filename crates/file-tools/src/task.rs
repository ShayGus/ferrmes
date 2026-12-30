//! One call of a tool: its chat, its folder and the homes (`terminal_backends/workspace_paths.py`).

use std::{cell::OnceCell, fs, time::Duration};

use ferrmes_tools::ToolContext;
use rustix::fs::{Access, access};

use crate::{
    file_tools::{ChildEnvironment, ScriptSource, ShellSource},
    places::{Places, Variable},
    posix::{PathError, is_absolute, is_inside, join, os, real, split_entry, text, try_real},
    python::{reason, repr},
    settings::FileToolSettings,
    state::State,
};

/// `terminal.timeout` without a setting.
const USUAL_LIMIT: Duration = Duration::from_secs(180);

/// The shell of the chat in one call.
struct Shell {
    /// Where a program starts.
    folder: String,
    limit: Duration,
}

pub(crate) struct Task<'c> {
    pub(crate) ctx: &'c ToolContext,
    pub(crate) places: Places,
    pub(crate) settings: FileToolSettings,
    pub(crate) state: &'c State,
    pub(crate) variable: Variable<'c>,
    pub(crate) id: String,
    /// Where a relative path starts. It is the folder of the terminal of this chat, never the one of this process.
    pub(crate) folder: String,
    /// Opens the shell of the chat. Without it, the chat has none.
    pub(crate) shell_source: Option<&'c ShellSource>,
    /// The shell, or why the chat has none.
    shell: OnceCell<Result<Shell, String>>,
    /// Gives what the shell runs before a command.
    pub(crate) script_source: Option<&'c ScriptSource>,
    /// Gives the variables for a program that a tool runs. Without it, a short list of harmless ones.
    pub(crate) environment_source: Option<&'c ChildEnvironment>,
    /// The variables from there. The source runs a shell for them, so only a call that needs them asks for them.
    pub(crate) environment: OnceCell<Vec<(String, String)>>,
    /// The ripgrep of this program. Without it, the one on the `PATH`.
    pub(crate) ripgrep: Option<String>,
}

impl<'c> Task<'c> {
    pub(crate) fn new(
        ctx: &'c ToolContext,
        settings: FileToolSettings,
        state: &'c State,
        variable: Variable<'c>,
    ) -> Self {
        let places = Places::new(&ctx.hermes_home, variable);
        let folder = real(&places.expand(&text(&ctx.cwd.get())));
        let id = ctx.call_ids.effective_task_id().to_owned();
        Self {
            ctx,
            places,
            settings,
            state,
            variable,
            id,
            folder,
            shell_source: None,
            shell: OnceCell::new(),
            script_source: None,
            environment_source: None,
            environment: OnceCell::new(),
            ripgrep: None,
        }
    }

    /// `_get_file_ops`: opens the shell of the chat, or keeps it open. Gives the folder where a program starts, and with it a
    /// search. It is another one than `folder` if that was not there when the shell opened.
    ///
    /// # Errors
    ///
    /// The text for the model if the chat can have no shell.
    pub(crate) fn open_shell(&self) -> Result<&str, String> {
        self.shell().map(|shell| shell.folder.as_str())
    }

    fn shell(&self) -> Result<&Shell, String> {
        let shell = self.shell.get_or_init(|| {
            let mut limit = USUAL_LIMIT;
            if let Some(open) = self.shell_source {
                let shell = open(self.ctx)?;
                self.state.use_shell(&self.id, &shell.name);
                limit = shell.limit;
            }
            let first = || nearest_usable(&self.folder).to_owned();
            let folder = self.state.shell_folder(&self.id, &self.folder, first);
            Ok(Shell { folder, limit })
        });
        shell.as_ref().map_err(Clone::clone)
    }

    /// How long a command may run that has no limit of its own.
    pub(crate) fn shell_limit(&self) -> Duration {
        self.shell().map_or(USUAL_LIMIT, |shell| shell.limit)
    }

    /// The script that Hermes puts around a command in `folder`, up to the command.
    pub(crate) fn before_command(&self, folder: &str) -> String {
        self.script_source
            .and_then(|script| script(self.ctx, folder))
            .unwrap_or_default()
    }

    pub(crate) fn shell_folder(&self) -> &str {
        self.open_shell().unwrap_or(&self.folder)
    }

    /// `_resolve_path_for_task`: the absolute path of the file, after each link.
    ///
    /// # Errors
    ///
    /// The error of Python for a path that no file can have.
    pub(crate) fn try_resolve(&self, path: &str) -> Result<String, PathError> {
        try_real(&join(&self.folder, &self.places.try_expand(path)?))
    }

    /// `_resolved_or_raw`: [`try_resolve`](Self::try_resolve), or `path` itself after an error.
    pub(crate) fn resolve(&self, path: &str) -> String {
        self.try_resolve(path).unwrap_or_else(|_| path.to_owned())
    }

    /// `_resolve_entry_for_task`: like [`resolve`](Self::resolve), but a link stays a link. A delete or a move is for the
    /// link, and not for its file.
    pub(crate) fn resolve_entry(&self, path: &str) -> String {
        let (parent, name) = split_entry(path);
        if matches!(name, "" | "." | "..") || parent.is_empty() && name.starts_with('~') {
            return self.resolve(path);
        }
        join(&self.resolve(parent), name)
    }

    /// `session_cwd_usable`: a chat remembers its folder after somebody removed it.
    pub(crate) fn is_folder_usable(&self) -> bool {
        is_usable(self.shell_folder())
    }

    /// `cwd_error`: what comes back instead of the output of a command, if no program can start in the folder of the chat.
    /// Hermes writes, and reads most files, without a program.
    pub(crate) fn shell_failure(&self) -> Option<String> {
        if self.is_folder_usable() {
            return None;
        }
        let folder = self.shell_folder();
        let why = match fs::metadata(os(folder)) {
            Err(error) => reason(&error),
            Ok(found) if found.is_dir() => "Permission denied".to_owned(),
            Ok(_) => "Not a directory".to_owned(),
        };
        let bash = self.find_program("bash").unwrap_or("bash".to_owned());
        let script = self.before_command(folder);
        let is_change = |line: &str| line.starts_with("builtin cd -- ");
        let line = script.split('\n').position(is_change).unwrap_or_default() + 1;
        Some(format!(
            "working directory {} does not exist on the active terminal backend (check terminal.cwd or the session cwd). \
             {bash}: line {line}: cd: {folder}: {why}",
            repr(folder)
        ))
    }

    /// `has_command`: Hermes looks for a program once in a chat, from the folder of the chat.
    pub(crate) fn has_command(&self, name: &str) -> bool {
        let can_look = self.is_folder_usable();
        self.state.ask_once(&self.id, name, || {
            can_look.then(|| self.find_program(name).is_some())
        })
    }

    /// `lookup_cwd`: where a program starts that gets only absolute paths.
    pub(crate) fn lookup_folder(&self) -> &str {
        if self.is_folder_usable() {
            self.shell_folder()
        } else {
            "/"
        }
    }

    /// `_path_resolution_warning`: a relative path that leaves the folder, for example through `..`.
    pub(crate) fn outside_warning(&self, path: &str, resolved: &str) -> Option<String> {
        if is_absolute(&self.places.expand(path)) || is_inside(resolved, &self.folder) {
            return None;
        }
        Some(format!(
            "Relative path {} resolved to {}, which is OUTSIDE the active workspace ({}). The edit will land in a \
             different directory than the terminal's cwd. If this is not intended (e.g. a git-worktree session writing \
             into the main checkout), pass an absolute path under the workspace instead.",
            repr(path),
            repr(resolved),
            repr(&self.folder)
        ))
    }

    /// `HERMES_DISABLE_FILE_STATE_GUARD=1`: the person does not want a refusal for a file that nobody read.
    pub(crate) fn is_ledger_off(&self) -> bool {
        (self.variable)("HERMES_DISABLE_FILE_STATE_GUARD")
            .is_some_and(|value| crate::python::strip(&value) == "1")
    }
}

/// `_cwd_usable`: a program can start in this folder.
fn is_usable(folder: &str) -> bool {
    let folder = os(folder);
    folder.is_dir() && access(&folder, Access::EXEC_OK).is_ok()
}

/// `_resolve_safe_cwd`: `folder`, or the nearest one above it where a program can start.
fn nearest_usable(folder: &str) -> &str {
    let mut nearest = folder;
    while !is_usable(nearest) && nearest != "/" {
        nearest = nearest.rfind('/').map_or("/", |end| &nearest[..end.max(1)]);
    }
    nearest
}
