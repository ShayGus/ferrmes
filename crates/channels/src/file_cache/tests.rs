use std::{fs, os::unix::fs::PermissionsExt as _};

use pretty_assertions::assert_eq;
use serde::Deserialize;
use serde_json::{Value, json};
use tempfile::TempDir;

use super::*;
use crate::testing::cases;

const KINDS: [FileKind; 4] = [
    FileKind::Image,
    FileKind::Audio,
    FileKind::Video,
    FileKind::Document,
];

/// A new home with a cache in it.
fn file_cache(most_bytes: Option<u64>) -> (TempDir, FileCache) {
    let home = tempfile::tempdir().unwrap();
    let close = |folder: &Path| {
        fs::set_permissions(folder, fs::Permissions::from_mode(0o700)).unwrap();
    };
    let cache = FileCache::new(home.path().to_owned(), most_bytes, Some(Arc::new(close)));
    (home, cache)
}

fn bytes(digits: &str) -> Vec<u8> {
    base16ct::lower::decode_vec(digits).unwrap()
}

fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

/// What is on the disk, in the form of the answers of Hermes.
fn shown(home: &Path, path: &Path) -> Value {
    let folder = path.parent().unwrap();
    let name = path.file_name().unwrap().to_str().unwrap();
    let (start, rest) = name.split_once('_').unwrap();
    let (random, end) = rest.split_at(12);
    assert!(random.bytes().all(|digit| digit.is_ascii_hexdigit()));
    json!({
        "path": folder.strip_prefix(home).unwrap().join(format!("{start}_RANDOM{end}")),
        "bytes": base16ct::lower::encode_string(&fs::read(path).unwrap()),
        "rights": format!("{:o}", mode(path)),
        "folder_rights": format!("{:o}", mode(folder)),
    })
}

/// The rights of a document depend on the user who runs the program.
fn without_rights_of_document(mut answer: Value) -> Value {
    let path = answer["path"].as_str().unwrap_or_default();
    if path.starts_with("cache/documents") {
        answer.as_object_mut().unwrap().remove("rights");
    }
    answer
}

#[test]
fn a_file_of_a_known_kind_is_saved() {
    let (home, cache) = file_cache(None);
    for ((kind, data, extension), answer) in cases::<(String, String, String), Value>("cache") {
        let save = match kind.as_str() {
            "image" => FileCache::save_image,
            "audio" => FileCache::save_audio,
            _ => FileCache::save_video,
        };
        let shown = match save(&cache, &bytes(&data), &extension) {
            Ok(path) => shown(home.path(), &path),
            Err(error) => json!({"raised": error.to_string()}),
        };
        assert_eq!(shown, answer, "{kind} {data} {extension}");
    }
}

#[test]
fn a_document_keeps_its_name() {
    let (home, cache) = file_cache(None);
    for ((data, name), answer) in cases::<(String, String), Value>("cache_document") {
        let path = cache.save_document(&bytes(&data), &name).unwrap();
        let shown = without_rights_of_document(shown(home.path(), &path));
        assert_eq!(shown, without_rights_of_document(answer), "{name:?}");
    }
}

#[test]
fn the_kind_of_a_file_comes_from_its_name_and_its_type() {
    #[derive(Debug, Deserialize)]
    struct Input(String, String, String, #[serde(default)] Option<String>);
    let (home, cache) = file_cache(None);
    for (input, answer) in cases::<Input, Value>("cache_media") {
        let Input(data, name, media_type, kind) = &input;
        let has_name = |kind: &FileKind, name: &str| kind.as_str() == name;
        let hint = FileHint {
            name,
            media_type,
            kind: KINDS
                .into_iter()
                .find(|other| kind.as_deref().is_some_and(|kind| has_name(other, kind))),
        };
        let file = cache.save(&bytes(data), &hint).unwrap();
        let shown = file.map_or(Value::Null, |file| {
            let mut shown = shown(home.path(), &file.path);
            shown["media_type"] = json!(file.media_type);
            shown["kind"] = json!(file.kind.as_str());
            shown["display_name"] = json!(file.display_name);
            shown
        });
        let shown = without_rights_of_document(shown);
        assert_eq!(shown, without_rights_of_document(answer), "{input:?}");
    }
}

/// The texts of the errors are the ones of `validate_inbound_media_size` in Hermes.
#[test]
fn a_limit_of_zero_is_no_limit() {
    let (_home, cache) = file_cache(Some(0));
    cache.save_video(b"video", ".mp4").unwrap();
}

#[test]
fn a_file_that_is_too_large_is_refused() {
    let (_home, cache) = file_cache(Some(4));
    let png = b"\x89PNG\r\n\x1a\n";
    let text = |saved: Result<_, CacheError>| saved.unwrap_err().to_string();
    assert_eq!(
        text(cache.save_image(png, ".png")),
        "Inbound image payload is too large (8 bytes > 4 bytes)"
    );
    assert_eq!(
        text(cache.save_audio(b"12345", ".ogg")),
        "Inbound audio payload is too large (5 bytes > 4 bytes)"
    );
    assert_eq!(
        text(cache.save_video(b"12345", ".mp4")),
        "Inbound video payload is too large (5 bytes > 4 bytes)"
    );
    cache.save_video(b"1234", ".mp4").unwrap();
    // Hermes has no limit for a document here, and gives no error for an image.
    cache.save_document(b"12345", "a.txt").unwrap();
    let hint = FileHint {
        name: "a.png",
        ..FileHint::default()
    };
    assert_eq!(cache.save(png, &hint).unwrap(), None);
}

#[test]
fn a_folder_of_an_older_hermes_is_used_if_it_has_files() {
    let (home, cache) = file_cache(None);
    let folder = || {
        let path = cache.save_video(b"video", ".mp4").unwrap();
        path.parent().unwrap().to_owned()
    };
    let old = home.path().join("video_cache");
    fs::create_dir(&old).unwrap();
    assert_eq!(folder(), home.path().join("cache/videos"));
    fs::write(old.join("old.mp4"), "").unwrap();
    assert_eq!(folder(), old);
    assert_eq!(mode(&old), 0o700);
}

#[test]
fn a_package_manager_chooses_the_rights_of_the_folders() {
    let home = tempfile::tempdir().unwrap();
    let cache = FileCache::new(home.path().to_owned(), None, None);
    cache.save_video(b"video", ".mp4").unwrap();
    let folder = home.path().join("cache");
    assert_eq!(mode(&folder.join("videos")), mode(&folder));
}

#[test]
fn a_folder_that_cannot_be_made_is_an_error() {
    let (home, cache) = file_cache(None);
    fs::write(home.path().join("cache"), "").unwrap();
    assert!(matches!(
        cache.save_video(b"video", ".mp4"),
        Err(CacheError::Io(_))
    ));
    cache
        .delete_old(FileKind::Video, Duration::ZERO)
        .unwrap_err();
}

#[test]
fn a_file_in_the_place_of_a_folder_is_an_error() {
    let home = tempfile::tempdir().unwrap();
    let close = |_: &Path| unreachable!();
    let cache = FileCache::new(home.path().to_owned(), None, Some(Arc::new(close)));
    fs::create_dir(home.path().join("cache")).unwrap();
    fs::write(home.path().join("cache/videos"), "").unwrap();
    cache.save_video(b"video", ".mp4").unwrap_err();
}

#[test]
fn old_files_are_deleted() {
    const HOUR: Duration = Duration::from_hours(1);
    let (home, cache) = file_cache(None);
    let old = cache.save_video(b"old", ".mp4").unwrap();
    let new = cache.save_video(b"new", ".mp4").unwrap();
    let file = fs::File::options().write(true).open(&old).unwrap();
    file.set_modified(SystemTime::now() - 3 * HOUR).unwrap();
    fs::create_dir(home.path().join("cache/videos/folder")).unwrap();
    assert_eq!(cache.delete_old(FileKind::Video, 4 * HOUR).unwrap(), 0);
    assert_eq!(cache.delete_old(FileKind::Video, 2 * HOUR).unwrap(), 1);
    assert!(!old.exists() && new.exists());
    assert_eq!(cache.delete_old(FileKind::Image, 2 * HOUR).unwrap(), 0);
}

#[test]
fn creation_errors_log_the_failed_path_as_in_hermes() {
    use crate::testing::{Log, read_json};
    let mut lines = Vec::new();
    for blocked in ["cache/videos", "cache"] {
        let (home, cache) = file_cache(None);
        let blocked = home.path().join(blocked);
        fs::create_dir_all(blocked.parent().unwrap()).unwrap();
        fs::write(blocked, b"occupied").unwrap();
        Log::start();
        assert!(cache.save_video(b"body", ".mp4").is_err());
        lines.extend(
            Log::lines()
                .into_iter()
                .map(|line| line.replace(home.path().to_str().unwrap(), "HOME")),
        );
    }
    assert_eq!(
        json!(lines),
        read_json::<Value>("support_answers.json")["cache_errors"]
    );
}
