//! Which files hold keys (`_is_secret_file_arg` in `agent/redact.py`). In their content, each value of a field with the name
//! of a key is hidden.

use crate::{
    places::Places,
    posix::{is_inside, real},
    safety::PROJECT_SECRETS,
};

const FILES: &[&str] = &[
    // The start files of a shell
    ".bashrc",
    ".bash_profile",
    ".bash_login",
    ".profile",
    ".zshrc",
    ".zprofile",
    ".zlogin",
    ".zshenv",
    // The keys of a person
    ".netrc",
    "_netrc",
    ".pgpass",
    ".npmrc",
    ".pypirc",
    ".git-credentials",
];

/// `path` is absolute.
pub(crate) fn holds_keys(path: &str, places: &Places) -> bool {
    let path = path.trim_matches(['"', '\'']).replace('\\', "/");
    if path.contains('$') {
        return false;
    }
    let lower = path.to_lowercase();
    let parts: Vec<&str> = lower.split('/').filter(|part| !part.is_empty()).collect();
    let Some((name, folders)) = parts.split_last() else {
        return false;
    };
    let is_aws = matches!(*name, "credentials" | "config") && folders.last() == Some(&".aws");
    // Hermes keeps copies of its configuration in `backups/config`.
    let is_config = *name == "config.yaml"
        || ["config.yaml.good.", "config.yaml.corrupt."]
            .iter()
            .any(|start| name.starts_with(start));
    let is_of_hermes = || {
        folders.contains(&".hermes")
            || places
                .hermes_dirs
                .iter()
                .any(|home| is_inside(&real(&path), home))
    };
    FILES.contains(name) || PROJECT_SECRETS.contains(name) || is_aws || is_config && is_of_hermes()
}
