//! The home of Hermes and the current working directory, as the process sees them.
//!
//! Ported from Hermes Agent v1.0.8 `hermes_constants.py`
//! (MIT, see `test-kit/HERMES-LICENSE`).

use ferrmes_redact::python::is_space;

use crate::detection::OsFamily;
use crate::python_path::{clean, expanduser, expandvars, join, process_home};

/// The variable without white space around it. It is empty when it is not set.
fn variable(name: &str) -> String {
    std::env::var(name)
        .unwrap_or_default()
        .trim_matches(is_space)
        .to_owned()
}

pub(crate) fn process_cwd() -> String {
    std::env::current_dir().map_or_default(|cwd| cwd.to_string_lossy().into_owned())
}

fn expand(home: &str) -> String {
    let home = expandvars(home, |name| std::env::var(name).ok());
    clean(
        &expanduser(&home, &process_home(), OsFamily::current()),
        OsFamily::current(),
    )
}

fn platform_default() -> String {
    let os_family = OsFamily::current();
    let suffix = std::env::var("HERMES_DATA_DIR_SUFFIX").unwrap_or_default();
    if os_family != OsFamily::Windows {
        return join(&process_home(), &format!(".hermes{suffix}"), os_family);
    }
    let mut base = variable("LOCALAPPDATA");
    if base.is_empty() {
        base = join(&process_home(), r"AppData\Local", os_family);
    }
    join(&base, &format!("hermes{suffix}"), os_family)
}

/// `get_process_hermes_home`
pub(crate) fn hermes_home() -> String {
    match variable("HERMES_HOME") {
        home if home.is_empty() => platform_default(),
        home => expand(&home),
    }
}
