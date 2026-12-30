//! The answers to `/personality` against those of Hermes v1.0.8. `test-kit/prompt_commands_oracle.py` made the answers in
//! `tests/hermes/personality_command.json` (MIT, see `test-kit/HERMES-LICENSE`).

#![cfg(unix)]

use std::{
    fs::{self, File, Permissions},
    os::unix::fs::{MetadataExt, PermissionsExt, symlink},
    path::Path,
    thread,
    time::{Duration, Instant},
};

use ferrmes_prompt::{personality_answer, resolve_ephemeral_system_prompt};
use ferrmes_yaml::{Yaml, safe_load};
use pretty_assertions::assert_eq;
use serde_json::Value;

mod brand_oracle {
    include!("../../../tests/common/mod.rs");
}

#[test]
fn the_answers_to_personality_are_those_of_hermes() {
    let file: Value =
        serde_json::from_str(include_str!("hermes/personality_command.json")).unwrap();
    for case in file["cases"].as_array().unwrap() {
        let (name, hermes) = (&case["name"], &case["answer"]);
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("config.yaml");
        if let Some(text) = case["config"].as_str() {
            fs::write(&path, text).unwrap();
            let mode = case["mode"].as_str().unwrap_or("600");
            let mode = u32::from_str_radix(mode, 8).unwrap();
            fs::set_permissions(&path, Permissions::from_mode(mode)).unwrap();
        }
        let before = number_of(&path);
        let words = case["words"].as_str().unwrap();
        let answer = personality_answer(&path, settings(&path).as_ref(), words, false);

        let lines = hermes["text"].as_array().unwrap();
        let lines: Vec<&str> = lines.iter().map(|line| line.as_str().unwrap()).collect();
        assert_eq!(
            answer.text,
            brand_oracle::apply_str(&lines.join("\n")),
            "{name}"
        );
        let is_changed = number_of(&path) != before;
        let text = is_changed.then(|| fs::read_to_string(&path).unwrap());
        let wanted = hermes["config"].as_str();
        if case["other_layout"] == true {
            let values = |text: &str| safe_load(text).unwrap().to_text();
            assert_eq!(text.as_deref().map(values), wanted.map(values), "{name}");
        } else {
            assert_eq!(text.as_deref(), wanted, "{name}");
        }
        let mode = fs::metadata(&path).map(|file| format!("{:o}", file.mode() & 0o7777));
        assert_eq!(mode.ok().as_deref(), hermes["mode"].as_str(), "{name}");
        let settings = settings(&path);
        let overlay = resolve_ephemeral_system_prompt(settings.as_ref());
        assert_eq!(Some(overlay.as_str()), hermes["overlay"].as_str(), "{name}");
        if let Some(saved) = answer.saved {
            let read = settings.unwrap();
            let read = read
                .get("display.personality")
                .or_else(|| read.get("display")?.get("personality"));
            assert_eq!(read, Some(&Yaml::Text(saved)), "{name}");
        } else {
            assert!(!is_changed, "{name}");
        }
    }
}

/// Another number is another file.
fn number_of(path: &Path) -> Option<u64> {
    Some(fs::metadata(path).ok()?.ino())
}

fn settings(path: &Path) -> Option<Yaml> {
    safe_load(&fs::read_to_string(path).ok()?).ok()
}

#[test]
fn a_change_that_would_damage_another_setting_is_no_change() {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("config.yaml");
    for text in [
        "base: &base\n  streaming: true\ndisplay: *base\n",
        "display:\n  personality: &one pirate\nother: *one\n",
    ] {
        fs::write(&path, text).unwrap();
        let answer = personality_answer(&path, settings(&path).as_ref(), "concise", false);
        assert!(answer.text.contains("Failed to save"), "{}", answer.text);
        assert_eq!(answer.saved, None);
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
    }
}

#[test]
fn a_linked_file_changes_in_its_own_folder_and_after_the_other_program() {
    let home = tempfile::tempdir().unwrap();
    let shared = home.path().join("shared");
    fs::create_dir(&shared).unwrap();
    let (file, link) = (shared.join("house.yaml"), home.path().join("config.yaml"));
    fs::write(&file, "model: gpt-5.6-terra\n").unwrap();
    fs::set_permissions(&file, Permissions::from_mode(0o640)).unwrap();
    symlink(&file, &link).unwrap();
    let lock = File::create(shared.join("house.yaml.lock")).unwrap();
    lock.lock().unwrap();
    let other = thread::spawn(move || {
        thread::sleep(Duration::from_millis(300));
        fs::write(&file, "model: gpt-5.6-sol\n").unwrap();
        drop(lock);
    });

    let start = Instant::now();
    let answer = personality_answer(&link, None, "concise", true);
    other.join().unwrap();

    assert!(start.elapsed() >= Duration::from_millis(250));
    assert_eq!(answer.saved.as_deref(), Some("concise"));
    assert!(link.is_symlink());
    let text = fs::read_to_string(&link).unwrap();
    assert_eq!(
        text,
        "model: gpt-5.6-sol\ndisplay:\n  personality: concise\n"
    );
    assert_eq!(fs::metadata(&link).unwrap().mode() & 0o777, 0o640);
    let names = fs::read_dir(&shared).unwrap();
    assert_eq!(names.count(), 2, "the file and its lock");
}
