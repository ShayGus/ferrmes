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
///
/// # Errors
/// Returns a profile error for a deleted home and a file error when directory creation fails.
pub fn make(folder: &Path, hermes_home: Option<&Path>) -> Result<(), StoreError> {
    let error = |source| StoreError::File {
        path: folder.to_owned(),
        source,
    };
    let landed = without_parent_steps(&std::path::absolute(folder).map_err(error)?);
    let parent_step = folder.components().next_back() == Some(Component::ParentDir);
    if let Some(home) = owning_profile(&landed, hermes_home) {
        let name = home.file_name().unwrap_or_default();
        if home.with_file_name(DELETED).join(name).exists() || !home.exists() {
            return Err(StoreError::NoProfileHome(home));
        }
        if !parent_step && landed == home {
            return match folder.metadata() {
                Ok(meta) if meta.is_dir() => Ok(()),
                Ok(_) => Err(error(rustix::io::Errno::EXIST.into())),
                Err(source) => Err(error(source)),
            };
        }
    }
    if folder.is_dir() {
        return Ok(());
    }
    match fs::create_dir(folder) {
        Err(source) if source.kind() == io::ErrorKind::NotFound => {
            let parent = folder
                .parent()
                .filter(|path| !path.as_os_str().is_empty())
                .ok_or_else(|| error(source))?;
            make(parent, hermes_home)?;
            if parent_step {
                return Ok(());
            }
            fs::create_dir(folder)
        }
        result => result,
    }
    .or_else(|source| {
        if source.kind() == io::ErrorKind::AlreadyExists && folder.is_dir() {
            Ok(())
        } else {
            Err(error(source))
        }
    })
}

/// `ROOT/profiles/NAME`, if the path is this folder or in it, and ROOT is a Hermes home.
pub(crate) fn profile_home(path: &Path, hermes_home: Option<&Path>) -> Option<PathBuf> {
    let path = without_parent_steps(&std::path::absolute(path).ok()?);
    owning_profile(&path, hermes_home)
}

fn owning_profile(path: &Path, hermes_home: Option<&Path>) -> Option<PathBuf> {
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
pub(crate) fn without_parent_steps(path: &Path) -> PathBuf {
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
    fn parent_steps_never_create_a_missing_profile() -> Result<(), Box<dyn std::error::Error>> {
        let outside = tempfile::tempdir()?;
        let profiles = outside.path().join(".hermes/profiles");
        fs::create_dir_all(profiles.join("live"))?;
        for path in [
            "gone/../live/sub",
            "gone/../live",
            "gone/..",
            "gone/../../other",
        ] {
            assert!(make(&profiles.join(path), None).is_err());
            assert!(!profiles.join("gone").exists());
        }
        make(&profiles.join("live/missing/../sub"), None)?;
        assert!(profiles.join("live/sub").is_dir());
        fs::write(profiles.join("file"), "")?;
        for path in ["file", "live/../file"] {
            assert!(
                matches!(make(&profiles.join(path), None), Err(StoreError::File { source, .. }) if source.kind() == io::ErrorKind::AlreadyExists)
            );
        }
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
