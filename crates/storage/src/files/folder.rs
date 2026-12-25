//! The folder of the database.

use std::{
    fs, io,
    path::{Component, Path, PathBuf},
};

use crate::StoreError;

/// The files that only a real Hermes home has.
const HOME_FILES: [&str; 3] = ["config.yaml", ".env", "state.db"];
/// Hermes puts an entry with the name of each deleted profile here.
const DELETED: &str = ".deleted";

/// Makes the folder if it is missing. It never makes the home of a named profile: a program that still knows a deleted
/// profile would bring it back.
pub(crate) fn make(folder: &Path, hermes_home: Option<&Path>) -> Result<(), StoreError> {
    let profile_home = profile_home(folder, hermes_home);
    if let Some(home) = &profile_home {
        let name = home.file_name().unwrap_or_default();
        let is_deleted = home.with_file_name(DELETED).join(name).exists();
        if is_deleted || !home.exists() {
            return Err(StoreError::NoProfileHome(home.clone()));
        }
    }
    let made = match profile_home {
        Some(home) => make_below(&home, folder),
        None => fs::create_dir_all(folder),
    };
    made.map_err(|source| StoreError::File {
        path: folder.to_owned(),
        source,
    })
}

/// Makes the missing folders between the home of a profile and this one.
fn make_below(home: &Path, folder: &Path) -> io::Result<()> {
    if folder == home || folder.is_dir() {
        return Ok(());
    }
    match fs::create_dir(folder) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let parent = folder.parent().filter(|parent| *parent != home);
            make_below(home, parent.ok_or(error)?)?;
            fs::create_dir(folder)
        }
        result => result,
    }
}

/// `ROOT/profiles/NAME`, if the path is this folder or in it, and ROOT is a Hermes home.
pub(crate) fn profile_home(path: &Path, hermes_home: Option<&Path>) -> Option<PathBuf> {
    let path = without_parent_steps(&std::path::absolute(path).ok()?);
    for home in path.ancestors() {
        let name = home.file_name()?.as_encoded_bytes();
        let profiles = home.parent()?;
        if profiles.file_name().is_some_and(|name| name == "profiles")
            && !name.starts_with(b".")
            && is_hermes_home(profiles.parent()?, profiles, hermes_home)
        {
            return Some(home.to_owned());
        }
        if name == b".hermes" {
            return None;
        }
    }
    None
}

/// `a/../b` is `b`. If `a` is a link, the system goes to the folder above the target of the link.
fn without_parent_steps(path: &Path) -> PathBuf {
    let mut clean = PathBuf::new();
    for part in path.components() {
        if part == Component::ParentDir {
            if clean.is_symlink() {
                clean = super::resolved(&clean);
            }
            clean.pop();
        } else {
            clean.push(part);
        }
    }
    clean
}

fn is_hermes_home(root: &Path, profiles: &Path, hermes_home: Option<&Path>) -> bool {
    let is_own_root = |home: &Path| {
        let folder = home.parent();
        let is_profile = folder.is_some_and(|folder| folder.ends_with("profiles"));
        let own_root = if is_profile {
            folder.and_then(Path::parent)
        } else {
            Some(home)
        };
        own_root.is_some_and(|own| super::resolved(own) == super::resolved(root))
    };
    root.file_name().is_some_and(|name| name == ".hermes")
        || HOME_FILES.iter().any(|name| root.join(name).exists())
        || profiles.join(DELETED).is_dir()
        || hermes_home.is_some_and(is_own_root)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_home_of_a_profile_is_never_made() -> Result<(), Box<dyn std::error::Error>> {
        let outside = tempfile::tempdir()?;
        let root = outside.path().join(".hermes");
        let profiles = root.join("profiles");
        let refused = |folder: &Path| matches!(make(folder, None), Err(StoreError::NoProfileHome(home)) if home == profiles.join("gone"));
        make(&root.join("a").join("b"), None)?;
        assert!(root.join("a").join("b").is_dir());
        fs::create_dir_all(profiles.join("lives"))?;
        for folder in ["gone", "gone/sub", "lives/../gone/sub"] {
            assert!(refused(&profiles.join(folder)), "{folder}");
        }
        assert!(!profiles.join("gone").exists());
        make(&profiles.join("lives"), None)?;
        make(&profiles.join("lives/a/b"), None)?;
        make(&profiles.join("lives/a/b"), None)?;
        fs::write(profiles.join("lives/file"), "")?;
        let error = make(&profiles.join("lives/file/c"), None).unwrap_err();
        assert!(
            matches!(error, StoreError::File { source, .. } if source.kind() == io::ErrorKind::NotADirectory)
        );
        assert!(profiles.join("lives/a/b").is_dir());
        // A program can have made the home of a deleted profile again.
        fs::create_dir_all(profiles.join("gone"))?;
        fs::create_dir_all(profiles.join(".deleted"))?;
        fs::write(profiles.join(".deleted/gone"), "deleted\n")?;
        assert!(refused(&profiles.join("gone")));
        Ok(())
    }

    #[test]
    fn a_folder_with_the_name_profiles_can_be_in_no_hermes_home()
    -> Result<(), Box<dyn std::error::Error>> {
        let outside = tempfile::tempdir()?;
        let folder = outside.path().join("profiles").join("me");
        assert_eq!(profile_home(&folder, None), None);
        assert_eq!(profile_home(&folder, Some(&folder.join("other"))), None);
        assert_eq!(
            profile_home(&folder, Some(outside.path())),
            Some(folder.clone())
        );
        assert_eq!(profile_home(&folder, Some(&folder)), Some(folder.clone()));
        make(&folder, None)?;
        fs::write(outside.path().join("config.yaml"), "")?;
        assert_eq!(profile_home(&folder.join("a"), None), Some(folder.clone()));
        assert_eq!(profile_home(&folder.with_file_name(".deleted"), None), None);
        assert_eq!(profile_home(&folder.join(".hermes"), None), None);
        Ok(())
    }
}
