use std::{
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
};

use ferrmes_types::str_repr;

use crate::{
    log::{self, path_text},
    manifest::{File, Manifest},
    places::{Places, Source},
    python::{Loader, PluginError},
};

/// The folders where plugins hold the manifests of other programs.
const FOREIGN: [&str; 5] = [
    ".claude-plugin",
    ".codex-plugin",
    ".cursor-plugin",
    ".devin-plugin",
    ".kimi-plugin",
];

/// The built-in plugins that another part of Hermes looks for.
const OWN_DISCOVERY: [&str; 7] = [
    "computer_use",
    "config_backends",
    "context_engine",
    "cron_providers",
    "memory",
    "model-providers",
    "secret_store",
];

/// `collect_directory_manifests`: the plugins in all folders. A later one with the same key can replace an earlier one.
pub(crate) fn folders(
    loader: &Loader,
    home: &OsStr,
    user: &Path,
    places: &Places,
) -> Result<Vec<Manifest>, PluginError> {
    let mut found = Vec::new();
    let mut add = |name: &str, label: &str, folder: &Path, source| {
        log::debug(&[
            "Scanning ".as_ref(),
            name.as_ref(),
            " plugins: ".as_ref(),
            &path_text(folder),
        ])?;
        let more = scan(loader, home, folder, source, None)?;
        let count = format!("  {label}: {} manifest(s)", more.len());
        log::debug(&[count.as_str().as_ref()])?;
        found.extend(more);
        Ok::<_, PluginError>(())
    };
    add(
        "bundled",
        "bundled (top-level)",
        &places.bundled,
        Source::Bundled,
    )?;
    add("user", "user", user, Source::User)?;
    if let Some(project) = &places.project {
        add("project", "project", project, Source::Project)?;
    } else {
        log::debug(&[
            "Project plugins disabled (set HERMES_ENABLE_PROJECT_PLUGINS=1 to enable)".as_ref(),
        ])?;
    }
    Ok(found)
}

pub(crate) fn built_in(
    loader: &Loader,
    home: &OsStr,
    places: &Places,
) -> Result<Vec<Manifest>, PluginError> {
    scan(loader, home, &places.bundled, Source::Bundled, None)
}

/// `scan_directory`: the plugins in `<folder>/<name>`, and one level deeper in `<folder>/<category>/<name>`.
fn scan(
    loader: &Loader,
    home: &OsStr,
    folder: &Path,
    source: Source,
    category: Option<&OsStr>,
) -> Result<Vec<Manifest>, PluginError> {
    let mut found = Vec::new();
    if !folder.is_dir() {
        return Ok(found);
    }
    let children = match sorted_children(folder) {
        Ok(children) => children,
        Err(error) => {
            log::warn(&[
                "Skipping unreadable plugin directory ".as_ref(),
                &path_text(folder),
                ": ".as_ref(),
                os_error(&error, folder).as_str().as_ref(),
            ])?;
            return Ok(found);
        }
    };
    for child in children {
        let name = child.file_name().unwrap_or_default();
        let text = name.to_string_lossy();
        if is_skipped(&text) {
            log::debug(&[
                "Skipping ".as_ref(),
                &path_text(&child),
                " (dunder or foreign-harness manifest dir)".as_ref(),
            ])?;
            continue;
        }
        let has_own_discovery = source == Source::Bundled
            && category.is_none()
            && OWN_DISCOVERY.contains(&text.as_ref());
        if !child.is_dir() || has_own_discovery {
            continue;
        }
        let native = ["plugin.yaml", "plugin.yml"]
            .map(|file| child.join(file))
            .into_iter()
            .find(|file| file.exists());
        let package = child.join("plugin.json");
        let file = match native {
            Some(file) => File::Native(file),
            None if package.exists() || package.is_symlink() => File::Package(package),
            None if category.is_none() => {
                found.extend(scan(loader, home, &child, source, Some(name))?);
                continue;
            }
            None => {
                log::debug(&[
                    "Skipping ".as_ref(),
                    &path_text(&child),
                    " (no plugin.yaml, depth cap reached)".as_ref(),
                ])?;
                continue;
            }
        };
        found.extend(loader.manifest(home, &file, &child, source, category.unwrap_or_default())?);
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
    let path = str_repr(&path_text(path));
    format!("[Errno {number}] {text}: {path}")
}
