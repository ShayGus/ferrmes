//! What the comparison with Hermes (`test-kit/pm_compare.py`) cannot see on one computer.

use std::{collections::HashSet, fs};

use crate::{RULES, locks::MovedLock, packages};

#[test]
fn each_package_of_the_table_has_its_needs_first() {
    for package in packages::all() {
        let chain = packages::walk(&[&package.name]).unwrap();
        let names: Vec<_> = chain.iter().map(|package| package.name.as_str()).collect();
        assert_eq!(names.last(), Some(&package.name.as_str()));
        assert_eq!(names.iter().collect::<HashSet<_>>().len(), names.len());
    }
    assert!(packages::package("no such program").is_err());
}

#[test]
fn each_function_is_there_one_time() {
    let names: Vec<_> = RULES
        .iter()
        .copied()
        .flatten()
        .map(|rule| rule.name)
        .collect();
    assert_eq!(names.iter().collect::<HashSet<_>>().len(), names.len());
}

/// The older Hermes takes the lock at the old place only, so the new one has to hold both.
#[tokio::test]
async fn a_moved_lock_holds_both_places() {
    let folder = tempfile::tempdir().unwrap();
    let (old, new) = (folder.path().join("old"), folder.path().join("new"));
    fs::write(&old, "").unwrap();
    let held = MovedLock::take(&old, &new).await.unwrap();
    let is_free = |path| fs::File::open(path).unwrap().try_lock().is_ok();
    assert!(!is_free(&old) && !is_free(&new));
    drop(held);
    assert!(is_free(&old) && is_free(&new));
}
