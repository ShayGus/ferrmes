//! Writes what a slash command changes into `config.yaml`.

use std::path::Path;

use ferrmes_prompt::settings_file::{Leaf, Setting, change_settings};
use ferrmes_yaml::Yaml;

use crate::gateway::{agent::choices::IGNORED, disk, live_settings::is_ignored};

/// One changed value, with the names that lead to it.
pub(super) type Change<'c> = (Vec<&'c str>, Leaf<'c>);

/// Writes the values, all or none. As in Hermes, a home that a package manager owns takes these changes too. The error
/// is for the person. It reads and writes files.
pub(super) fn save(home: &Path, changes: &[Change<'_>]) -> Result<(), String> {
    save_by(home, |_| changes.to_vec())
}

/// Writes the values that `changes` makes from the settings of the file.
pub(super) fn save_by<'c>(
    home: &Path,
    changes: impl FnOnce(&Yaml) -> Vec<Change<'c>>,
) -> Result<(), String> {
    let file = home.join("config.yaml");
    let saved = change_settings(&file, true, |present| {
        let changes = changes(present);
        refuse_managed(&changes)?;
        if is_ignored() {
            return Err(IGNORED.to_owned());
        }
        let settings = changes.into_iter();
        let settings = settings.map(|(path, value)| Setting::At { path, value });
        Ok(settings.collect())
    });
    saved.map_err(|problem| problem.to_string())
}

fn refuse_managed(changes: &[Change<'_>]) -> Result<(), String> {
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
    Ok(())
}
