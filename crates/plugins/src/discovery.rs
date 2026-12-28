use std::{
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
};

use ferrmes_types::str_repr;

use crate::{
    LOG,
    python::{Loader, Manifest, PluginError},
};

/// The folders where plugins hold the manifests of other programs.
const FOREIGN: [&str; 5] = [
    ".claude-plugin",
    ".codex-plugin",
    ".cursor-plugin",
    ".devin-plugin",
    ".kimi-plugin",
];

/// `scan_directory`: the plugins in `<folder>/<name>`, and one level deeper in `<folder>/<category>/<name>`.
pub(crate) fn scan(
    loader: &Loader,
    home: &Path,
    folder: &Path,
    category: Option<&str>,
) -> Result<Vec<Manifest>, PluginError> {
    let mut found = Vec::new();
    if !folder.is_dir() {
        return Ok(found);
    }
    let children = match sorted_children(folder) {
        Ok(children) => children,
        Err(error) => {
            tracing::warn!(
                target: LOG,
                "Skipping unreadable plugin directory {}: {}",
                folder.display(),
                os_error(&error, folder)
            );
            return Ok(found);
        }
    };
    for child in children {
        let name = child
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        if is_skipped(&name) || !child.is_dir() {
            continue;
        }
        let file = ["plugin.yaml", "plugin.yml"]
            .map(|file| child.join(file))
            .into_iter()
            .find(|file| file.exists());
        let portable = child.join("plugin.json");
        if let Some(file) = file {
            found.extend(loader.manifest(home, &file, &child, category.unwrap_or_default())?);
        } else if portable.exists() || portable.is_symlink() {
            tracing::warn!(
                target: LOG,
                "ferrmes does not load plugins with plugin.json of Hermes v1.0.8 yet: {}",
                child.display()
            );
        } else if category.is_none() {
            found.extend(scan(loader, home, &child, Some(&name))?);
        }
    }
    Ok(found)
}

fn sorted_children(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let mut children = fs::read_dir(folder)?
        .map(|entry| Ok(entry?.path()))
        .collect::<io::Result<Vec<_>>>()?;
    children.sort_by(|one, other| one.file_name().cmp(&other.file_name()));
    Ok(children)
}

/// `is_skipped_plugin_dir`.
fn is_skipped(name: &str) -> bool {
    (name.starts_with("__") && name.ends_with("__"))
        || FOREIGN.contains(&name)
        || name.starts_with(".install-")
        || name.starts_with(".update-")
}

/// `str(error)` of an `OSError` of Python.
fn os_error(error: &io::Error, path: &Path) -> String {
    let text = error.to_string();
    let Some(number) = error.raw_os_error() else {
        return text;
    };
    let text = text
        .strip_suffix(&format!(" (os error {number})"))
        .unwrap_or(&text);
    let path = str_repr(OsStr::to_string_lossy(path.as_os_str()).as_ref());
    format!("[Errno {number}] {text}: {path}")
}
