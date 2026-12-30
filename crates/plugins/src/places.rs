use std::{
    ffi::OsStr,
    fmt, fs,
    path::{Component, Path, PathBuf},
};

use ferrmes_types::Wtf8Buf;
use pyo3::{exceptions::PyValueError, prelude::*};

use crate::{log::path_text, settings::is_on};

/// Where a plugin comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// It comes with the program.
    Bundled,
    /// `<home>/plugins`.
    User,
    /// `.hermes/plugins` of the folder where the program runs.
    Project,
    /// An installed Python package.
    EntryPoint,
}

impl Source {
    /// The word of Hermes for it.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Bundled => "bundled",
            Self::User => "user",
            Self::Project => "project",
            Self::EntryPoint => "entrypoint",
        }
    }
}

/// Takes the word of Hermes.
impl<'py> FromPyObject<'_, 'py> for Source {
    type Error = PyErr;

    fn extract(word: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
        let word: &str = word.extract()?;
        [Self::Bundled, Self::User, Self::Project, Self::EntryPoint]
            .into_iter()
            .find(|source| source.as_str() == word)
            .ok_or_else(|| PyValueError::new_err(format!("no source of a plugin: {word}")))
    }
}

impl fmt::Display for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The folders outside the home that can have plugins.
#[derive(Clone, Debug)]
pub struct Places {
    pub(crate) bundled: PathBuf,
    pub(crate) project: Option<PathBuf>,
}

impl Places {
    /// `program` is the folder of the program and has the built-in plugins in `plugins`. `bundled` is the variable
    /// `HERMES_BUNDLED_PLUGINS`, which names another folder for them. `project_plugins` is the variable
    /// `HERMES_ENABLE_PROJECT_PLUGINS`, and `folder` the folder where the program runs.
    #[must_use]
    pub fn new(
        program: &Path,
        bundled: Option<&OsStr>,
        project_plugins: Option<&str>,
        folder: &Path,
    ) -> Self {
        let bundled = bundled
            .filter(|bundled| !bundled.is_empty())
            .map_or_else(|| program.join("plugins"), PathBuf::from);
        Self {
            bundled: plain(&bundled),
            project: project_plugins
                .is_some_and(is_on)
                .then(|| project_folder(folder)),
        }
    }
}

/// What a gateway says in a new session when a client on the same computer asks for the plugins of its project: a gateway
/// never loads them. `project_plugins` is the variable `HERMES_ENABLE_PROJECT_PLUGINS` of the client, and `folder` the
/// folder of the session. There is no notice when the project has no plugins, or when nobody can read their folder.
#[must_use]
pub fn project_plugins_notice(project_plugins: Option<&str>, folder: &Path) -> Option<Wtf8Buf> {
    let folder = project_folder(folder);
    if !project_plugins.is_some_and(is_on) {
        return None;
    }
    fs::read_dir(&folder).ok()?.next()?.ok()?;
    let mut notice = Wtf8Buf::from("project plugins in ");
    notice.push_wtf8(&path_text(&folder));
    notice.push_str(
        " are not loaded: the gateway that runs ferrmes sessions does not load ./.hermes/plugins, so \
         HERMES_ENABLE_PROJECT_PLUGINS has no effect here.",
    );
    Some(notice)
}

fn project_folder(folder: &Path) -> PathBuf {
    plain(folder).join(".hermes/plugins")
}

/// The path as `pathlib` writes it in the log: without `.`, and without a second `/`.
fn plain(path: &Path) -> PathBuf {
    let parts = path
        .components()
        .filter(|part| *part != Component::CurDir)
        .collect::<PathBuf>();
    if parts.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        parts
    }
}
