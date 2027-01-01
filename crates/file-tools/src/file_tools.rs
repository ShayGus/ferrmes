//! The entry of this crate: the four tools for a registry, and what they remember between two calls.

use std::{
    collections::HashSet,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use ferrmes_tools::{
    CheckFn, RegistryError, SyncToolHandler, ToolContext, ToolError, ToolOutput, ToolRegistration,
    ToolRegistry,
};
use serde_json::{Map, Value};

use crate::{
    arguments::Arguments, patch_tool, places::Places, posix, python, read_tool, schemas,
    search_tool, settings::FileToolSettings, state::State, task::Task, write_tool,
};

/// `max_result_size_chars` of each file tool.
const MOST_RESULT_CHARS: f64 = 100_000.0;

type Settings = dyn Fn(Option<&ToolContext>) -> FileToolSettings + Send + Sync;
type Variables = dyn Fn(&str) -> Option<String> + Send + Sync;
pub(crate) type ChildEnvironment =
    dyn Fn(&ToolContext) -> Option<Vec<(String, String)>> + Send + Sync;
pub(crate) type ShellSource = dyn Fn(&ToolContext) -> Result<ChatShell, String> + Send + Sync;
pub(crate) type ScriptSource = dyn Fn(&ToolContext, &str) -> Option<String> + Send + Sync;
type Run = fn(&Task<'_>, &Arguments) -> Result<String, ToolError>;

/// The shell of a chat, as these tools need it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatShell {
    /// A shell with another name is a new one: then the tools look for programs again.
    pub name: String,
    /// How long a read may wait that Hermes does with a command, such as the one of a named pipe.
    pub limit: Duration,
}

/// The tools `read_file`, `write_file`, `patch` and `search_files`.
///
/// All clones share what they remember: which chat read which file. One set has to serve all chats of a program, or a chat
/// does not see that another one changed its file.
#[derive(Clone)]
pub struct FileTools {
    settings: Arc<Settings>,
    pub(crate) variables: Arc<Variables>,
    child_environment: Option<Arc<ChildEnvironment>>,
    shell: Option<Arc<ShellSource>>,
    script: Option<Arc<ScriptSource>>,
    check: Option<CheckFn>,
    pub(crate) ripgrep: Option<String>,
    state: Arc<State>,
}

impl FileTools {
    /// `settings` gives the settings of the person for each call. Without a call, a model reads about the tools.
    #[must_use]
    pub fn new(
        settings: impl Fn(Option<&ToolContext>) -> FileToolSettings + Send + Sync + 'static,
    ) -> Self {
        Self {
            settings: Arc::new(settings),
            variables: Arc::new(|name| {
                std::env::var_os(name).map(|value| python::decode(value.as_bytes()))
            }),
            child_environment: None,
            shell: None,
            script: None,
            check: None,
            ripgrep: None,
            state: Arc::default(),
        }
    }

    /// Takes the variables of the environment from `variables` and not from this process.
    #[must_use]
    pub fn with_variables(
        mut self,
        variables: impl Fn(&str) -> Option<String> + Send + Sync + 'static,
    ) -> Self {
        self.variables = Arc::new(variables);
        self
    }

    /// The environment for a program that a tool runs, such as ripgrep or a linter. Without it, such a program gets a short
    /// list of harmless variables.
    #[must_use]
    pub fn with_child_environment(
        mut self,
        environment: impl Fn(&ToolContext) -> Option<Vec<(String, String)>> + Send + Sync + 'static,
    ) -> Self {
        self.child_environment = Some(Arc::new(environment));
        self
    }

    /// Opens the shell of the chat before a tool works on a file, or keeps it open. The text of an error is the answer of the
    /// tool.
    #[must_use]
    pub fn with_shell(
        mut self,
        open: impl Fn(&ToolContext) -> Result<ChatShell, String> + Send + Sync + 'static,
    ) -> Self {
        self.shell = Some(Arc::new(open));
        self
    }

    /// Gives the script that the shell of the chat puts around a command in a folder, from its start up to the command. In
    /// Hermes these tools run commands in that shell, and an error can say where in the whole script it happened.
    #[must_use]
    pub fn with_script_before_command(
        mut self,
        script: impl Fn(&ToolContext, &str) -> Option<String> + Send + Sync + 'static,
    ) -> Self {
        self.script = Some(Arc::new(script));
        self
    }

    /// A model gets the tools only if `check` says yes.
    #[must_use]
    pub fn with_check(mut self, check: CheckFn) -> Self {
        self.check = Some(check);
        self
    }

    /// The ripgrep that belongs to this program. It counts before the one of the person, which can be too old. Without both,
    /// `search_files` uses `grep` and `find`.
    #[must_use]
    pub fn with_ripgrep(mut self, program: &Path) -> Self {
        self.ripgrep = Some(posix::text(program));
        self
    }

    /// Adds the four tools to the toolset `file`. False if one of the names belongs to a tool of another toolset: that tool
    /// stays, and the registry writes it to the log.
    ///
    /// # Errors
    ///
    /// The registry does not take a schema.
    pub fn register(&self, registry: &ToolRegistry) -> Result<bool, RegistryError> {
        let read = self.tool("read_file", "📖", read_tool::read_file);

        let mut write = self.tool("write_file", "✍️", write_tool::write_file);
        write.compat_args = names(&["cross_profile"]);
        write.self_checked_args = names(&["path", "content"]);

        let mut patch = self.tool("patch", "🔧", patch_tool::patch);
        patch.compat_args = names(&["mode", "patch", "cross_profile"]);
        let settings = Arc::clone(&self.settings);
        patch.dynamic_schema_overrides = Some(Arc::new(move || {
            Ok(schemas::patch_overrides(&settings(None)))
        }));

        let mut search = self.tool("search_files", "🔎", search_tool::search_files);
        search.self_checked_args = names(&["pattern"]);

        let mut are_all_in = true;
        for tool in [read, write, patch, search] {
            are_all_in &= registry.register(tool, false)?;
        }
        Ok(are_all_in)
    }

    fn tool(&self, name: &str, emoji: &str, run: Run) -> ToolRegistration {
        let tools = self.clone();
        let handler = SyncToolHandler::new(move |arguments, ctx: &ToolContext| {
            let settings = (tools.settings)(Some(ctx));
            let mut task = Task::new(ctx, settings, &tools.state, &*tools.variables);
            task.environment_source = tools.child_environment.as_deref();
            task.shell_source = tools.shell.as_deref();
            task.script_source = tools.script.as_deref();
            task.ripgrep.clone_from(&tools.ripgrep);
            let arguments = match arguments {
                Value::Object(arguments) => arguments,
                _ => Map::new(),
            };
            run(&task, &Arguments::new(arguments, ctx)).map(ToolOutput::Text)
        });
        let mut tool = ToolRegistration::new(name, "file", schemas::of(name), Arc::new(handler));
        emoji.clone_into(&mut tool.emoji);
        tool.check_fn.clone_from(&self.check);
        tool.max_result_size_chars = Some(MOST_RESULT_CHARS);
        tool
    }

    /// What `~` is in a path for these tools. It looks for folders on the disk.
    #[must_use]
    pub fn home(&self, hermes_home: &Path) -> PathBuf {
        Places::new(hermes_home, &*self.variables).home().into()
    }

    /// A tool that is no `read_file` and no `search_files` ran in this task. So the same read again is no loop, and the
    /// files may be other ones.
    pub fn other_tool_ran(&self, task: &str) {
        self.state.other_tool_ran(task);
    }

    /// The contents that the chat had are gone from it, so the next read of a file gives its content again. Without a task:
    /// for all of them.
    pub fn chat_was_compressed(&self, task: Option<&str>) {
        self.state.chat_was_compressed(task);
    }

    /// The task is over.
    pub fn forget_task(&self, task: &str) {
        self.state.forget_task(task);
    }
}

fn names(names: &[&str]) -> HashSet<String> {
    names.iter().map(|&name| name.to_owned()).collect()
}
