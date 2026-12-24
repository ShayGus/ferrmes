//! When a gateway should start again to let go of an old Python environment. It is `pm/generation_retirement.py`.
//!
//! Each new set of packages is a new folder. A running process holds the folder that it began with, so nobody can
//! delete it. A supervisor starts a gateway again that ends for this reason.

use std::path::{Path, PathBuf};

use crate::{
    Step,
    environments::{selected_venv, state_dir},
    near::{real, sent},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{AnyPath, HermesPath},
    },
};

const MODULE: &str = "pm.generation_retirement";

macro_rules! named {
    ($name:literal) => {
        concat!("pm.generation_retirement:", $name)
    };
}

pub(super) const RULES: &[Rule] = &[
    flow!(
        named!("superseded_generations"),
        |call, project_root: AnyPath| async {
            let near = Live::name(call, MODULE);
            let old = old(&near, &project_root.0).await?;
            Ok::<_, HermesError>(old.into_iter().map(sent).collect::<Vec<_>>())
        }
    )
    .alone(),
    flow!(
        named!("superseded_reason"),
        |call, project_root: AnyPath| async {
            reason(&Live::name(call, MODULE), project_root).await
        }
    ),
];

/// The folders of this installation that the Python of Hermes holds, and that no new process uses.
async fn old(near: &Live<'_>, project: &Path) -> Step<Vec<PathBuf>> {
    let state = state_dir(near, project).await?;
    let place = real(&state.join("environments"));
    let held = "hermes_cli.runtime_state:held_generations";
    let mut held: Vec<HermesPath> = near.function(held, ()).await?;
    held.retain(|folder| folder.path.parent().map(real).as_ref() == Some(&place));
    // Somebody installs now, and can still go back to the old folder.
    if held.is_empty() || state.join("publication.json").exists() {
        return Ok(Vec::new());
    }
    let selected = match selected_venv(near, project).await {
        Ok(venv) => venv.parent().map(real),
        Err(error) if error.is_cancel() => return Err(error),
        Err(_) => return Ok(Vec::new()),
    };
    let held = held.into_iter().map(|folder| folder.path);
    Ok(held
        .filter(|folder| Some(real(folder)) != selected)
        .collect())
}

/// Why this process should start again. There is no reason while an update changes the code of Hermes.
async fn reason(near: &Live<'_>, project: AnyPath) -> Step<Option<String>> {
    let old = old(near, &project.0).await?;
    if old.is_empty() || is_updating(near, project).await? {
        return Ok(None);
    }
    let name = |folder: &PathBuf| {
        folder
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
    };
    let mut names: Vec<_> = old.iter().filter_map(name).collect();
    names.sort_unstable();
    let names = names.join(", ");
    Ok(Some(format!(
        "this process still pins dependency generation(s) {names}, which the install no longer selects; \
         restarting so its supervisor boots the selected one and the old one can be reclaimed"
    )))
}

/// A state that nobody can read counts as an update.
async fn is_updating(near: &Live<'_>, project: AnyPath) -> Step<bool> {
    let check = "hermes_cli.update_lock:update_in_progress";
    match near.function(check, [sent(project.0)]).await {
        Err(error) if error.is_cancel() => Err(error),
        Err(error) => {
            let error = error.text();
            tracing::debug!(target: MODULE, error, "update lock unreadable; treating as an update in progress");
            Ok(true)
        }
        answer => answer,
    }
}
