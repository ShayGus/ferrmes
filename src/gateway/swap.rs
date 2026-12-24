//! Puts ferrmes in the place of the gateway of an installed Hermes, and takes it out again.
//!
//! Hermes starts its gateway in many ways: by hand, as a service, and from a chat that wants a restart. All of them
//! start the Python of Hermes. So the swap is one small module in the packages of that Python (`ferrmes_swap.py`), and
//! a file that loads it (`ferrmes.pth`). No file of Hermes changes.

use std::{
    env, fs,
    io::{self, ErrorKind},
    path::{Path, PathBuf, absolute},
};

use serde_json::json;

use super::{
    files::replace_file,
    program::launch::{self, LaunchError},
};

const MODULE: &str = include_str!("swap/ferrmes_swap.py");
/// Python runs this line at each start.
const LOADER: &str = "import sys; \"gateway\" in sys.argv[1:] and __import__(\"ferrmes_swap\")\n";
const FOLDER: &str = "import sysconfig; print(sysconfig.get_path('purelib'))";

#[derive(Debug, thiserror::Error)]
pub(super) enum SwapError {
    #[error(transparent)]
    Launch(#[from] LaunchError),
    #[error("the Python of {hermes} does not say where its packages are: {text}", hermes = .hermes.display())]
    Packages { hermes: PathBuf, text: String },
    #[error("cannot start the Python of Hermes")]
    Python(#[source] io::Error),
    #[error("cannot find the path of ferrmes itself")]
    OwnPath(#[source] io::Error),
    #[error("cannot change {path}", path = .path.display())]
    Change { path: PathBuf, source: io::Error },
}

/// The places of the swap in an installed Hermes.
pub(super) struct Swap {
    hermes: PathBuf,
    module: PathBuf,
    loader: PathBuf,
}

impl Swap {
    /// Looks for the installed Hermes.
    pub(super) fn find() -> Result<Self, SwapError> {
        let hermes = launch::hermes()?;
        // Not the target of a link, because an update can change the link.
        let hermes = absolute(&hermes).unwrap_or(hermes);
        let output = launch::python(&hermes, FOLDER)?
            .output()
            .map_err(SwapError::Python)?;
        let folder = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        if !output.status.success() || !Path::new(&folder).is_dir() {
            let text = String::from_utf8_lossy(&output.stderr).trim().to_owned();
            return Err(SwapError::Packages { hermes, text });
        }
        let folder = PathBuf::from(folder);
        Ok(Self {
            hermes,
            module: folder.join("ferrmes_swap.py"),
            loader: folder.join("ferrmes.pth"),
        })
    }

    /// From its next start on, the gateway of this Hermes is this ferrmes.
    pub(super) fn on(&self) -> Result<String, SwapError> {
        let ferrmes = env::current_exe().map_err(SwapError::OwnPath)?;
        // A text of JSON is also one of Python.
        let module = MODULE
            .replacen("\"<ferrmes>\"", &json!(ferrmes).to_string(), 1)
            .replacen("\"<hermes>\"", &json!(self.hermes).to_string(), 1);
        for (path, text) in [(&self.module, module.as_str()), (&self.loader, LOADER)] {
            replace_file(path, |file| io::Write::write_all(file, text.as_bytes())).map_err(
                |source| SwapError::Change {
                    path: path.clone(),
                    source,
                },
            )?;
        }
        Ok(format!(
            "The gateway of {} is ferrmes from its next start on.\n\
             Now: hermes gateway restart\n\
             Back to the gateway of Hermes: ferrmes swap off",
            self.hermes.display()
        ))
    }

    /// From its next start on, this Hermes has its own gateway again.
    pub(super) fn off(&self) -> Result<String, SwapError> {
        // Python keeps a compiled copy of the module for each of its versions.
        let copies = fs::read_dir(self.module.with_file_name("__pycache__"))
            .into_iter()
            .flatten()
            .filter_map(|file| Some(file.ok()?.path()))
            .filter(|path| path.file_prefix() == self.module.file_prefix());
        for path in [self.loader.clone(), self.module.clone()]
            .into_iter()
            .chain(copies)
        {
            match fs::remove_file(&path) {
                Err(error) if error.kind() == ErrorKind::NotFound => {}
                done => done.map_err(|source| SwapError::Change { path, source })?,
            }
        }
        Ok(format!(
            "{} has its own gateway again from its next start on.\nNow: hermes gateway restart",
            self.hermes.display()
        ))
    }

    /// Which gateway starts next.
    pub(super) fn status(&self) -> String {
        let is_on = self.loader.exists() && self.module.exists();
        let gateway = if is_on { "ferrmes" } else { "Hermes" };
        format!("{} starts the gateway of {gateway}.", self.hermes.display())
    }
}
