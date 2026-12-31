//! Writes what a slash command changes into `config.yaml`.

use std::path::Path;

use ferrmes_prompt::settings_file::{Leaf, Setting, change_settings};

use crate::gateway::{
    agent::choices::{IGNORED, is_managed},
    disk,
    live_settings::is_ignored,
};

/// One changed value, with the names that lead to it.
pub(super) type Change<'c> = (Vec<&'c str>, Leaf<'c>);

/// Writes the values, all or none. With a home that a package manager owns, nothing changes. The error is for the
/// person. It reads and writes files.
pub(super) fn save(home: &Path, changes: &[Change<'_>]) -> Result<(), String> {
    if is_managed(home) {
        return Ok(());
    }
    for (path, _) in changes {
        let Some((section, below)) = path.split_first() else {
            continue;
        };
        if let Some(folder) = disk::owner_of_setting(section, below.first().copied()) {
            return Err(format!(
                "Cannot set '{}': it is managed by your administrator ({}) and cannot be changed. Contact your \
                 administrator to modify it.",
                path.join("."),
                folder.join("config.yaml").display()
            ));
        }
    }
    if is_ignored() {
        return Err(IGNORED.to_owned());
    }
    let settings = changes.iter().map(|(path, value)| Setting::At {
        path: path.clone(),
        value: *value,
    });
    let settings: Vec<_> = settings.collect();
    change_settings(&home.join("config.yaml"), true, |_| Ok(settings))
        .map_err(|problem| problem.to_string())
}
