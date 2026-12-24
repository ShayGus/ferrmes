//! The homes that share the Python environment of an installation. It is a part of `pm/plugins_state.py`.

use std::{fs, io::ErrorKind, path::PathBuf};

use crate::{
    Step,
    environments::dependency_home,
    near::{failed, sent, value_error},
    rules::{HermesError, Rule, live::Live, macros::flow},
};

const MODULE: &str = "pm.plugins_state";

pub(super) const RULES: &[Rule] = &[
    flow!("pm.plugins_state:_profiles_root", |call| async {
        let home = dependency_home(&Live::name(call, MODULE)).await?;
        Ok(sent(home.join("profiles")))
    })
    .alone(),
    flow!("pm.plugins_state:dependency_homes", |call| async {
        let homes = homes(&Live::name(call, MODULE)).await?;
        Ok::<_, HermesError>(homes.into_iter().map(sent).collect::<Vec<_>>())
    })
    .alone(),
];

/// The home of the installation, and the one of each profile that `hermes profile` lists. Without all of them, a
/// caller could take the packages of a home away.
async fn homes(near: &Live<'_>) -> Step<Vec<PathBuf>> {
    let home = dependency_home(near).await?;
    let root = home.join("profiles");
    let mut homes = vec![home];
    let folders = match fs::read_dir(&root) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(homes),
        folders => folders.and_then(Iterator::collect::<Result<Vec<_>, _>>),
    };
    let folders = folders.map_err(|error| {
        let text = format!("could not enumerate profiles: {}", root.display());
        value_error(text).because(&failed(&error, &root))
    })?;
    let mut folders: Vec<_> = folders.iter().map(fs::DirEntry::path).collect();
    folders.sort_unstable();
    for folder in folders {
        let is_folder = match fs::metadata(&folder) {
            Ok(facts) => facts.is_dir(),
            Err(error) if error.kind() == ErrorKind::NotFound => false,
            Err(error) => {
                let text = format!("could not inspect plugin directory: {}", folder.display());
                return Err(value_error(text).because(&failed(&error, &folder)));
            }
        };
        let name = folder.file_name().unwrap_or_default().to_string_lossy();
        if !is_folder || name == "default" || !is_profile_name(&name) {
            continue;
        }
        let is_live = "hermes_constants:named_profile_is_live";
        if near.function(is_live, [sent(folder.clone())]).await? {
            homes.push(folder);
        }
    }
    Ok(homes)
}

/// `PROFILE_ID_RE` of Hermes.
fn is_profile_name(name: &str) -> bool {
    let is_letter = |letter: u8| letter.is_ascii_lowercase() || letter.is_ascii_digit();
    let is_part = |letter| is_letter(letter) || b"_-".contains(&letter);
    name.len() <= 64 && name.bytes().next().is_some_and(is_letter) && name.bytes().all(is_part)
}
