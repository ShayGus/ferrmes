//! Writes what a slash command changes into `config.yaml`.

use std::path::Path;

use ferrmes_prompt::settings_file::{Leaf, Part, Setting, change_settings};
use ferrmes_yaml::Yaml;

use crate::gateway::{
    agent::choices::{CONFIG_VERSION, IGNORED, is_managed},
    config::OldEntry,
    disk,
    live_settings::is_ignored,
};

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

/// Keeps the models that a server of `custom_providers:` named, for the times when nobody asks it. It reads and writes
/// files.
pub(super) fn save_models(home: &Path, server: &OldEntry, models: &[String]) {
    const LIST: &str = "custom_providers";
    if is_managed(home) || disk::owner_of_setting(LIST, None).is_some() || is_ignored() {
        return;
    }
    let saved = change_settings(&home.join("config.yaml"), false, |file| {
        let places = server.places_without(file, models);
        if places.is_empty() {
            return Err("it has them already".to_owned());
        }
        let in_item = |place, key, value| Setting::InItem {
            list: LIST,
            place,
            key,
            value,
        };
        let changes = places.into_iter().flat_map(|place| {
            [
                in_item(place, "models", Part::Names(models)),
                in_item(place, "models_discovered", Part::Leaf(Leaf::Switch(true))),
            ]
        });
        let version = Setting::Default {
            key: "_config_version",
            value: CONFIG_VERSION,
        };
        Ok(changes.chain([version]).collect())
    });
    // Hermes says nothing about a problem here: the card has the models already.
    saved.ok();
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
