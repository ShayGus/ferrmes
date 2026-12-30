//! The files with the whole text of long results, and how the program makes files in folders that others can guess.
//!
//! The cases are the ones of Hermes Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`): `tests/utils/test_spill_safety.py`,
//! `tests/test_session_spillover_cleanup.py` and `tests/tools/test_archive_reference_scan.py`.

mod logged;

use std::{
    collections::BTreeSet,
    error::Error,
    fs::{self, File, Permissions},
    io::{ErrorKind, Write as _},
    os::unix::fs::{MetadataExt as _, PermissionsExt as _, symlink},
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use ferrmes_storage::{ReadOptions, Reader, Store, StoreOptions};
use ferrmes_tools::{
    spill_safety::{
        Access, ensure_owned_private_dir, ensure_spill_dir, open_exclusive, write_text_exclusive,
    },
    spillover::{Archives, PRUNED_SUBDIR, SPILLOVER_SUBDIR},
};
use ferrmes_types::{
    BatchMessage, Content, Json, NewMessage, NewSession, SessionId, Source, ToolMessage,
};
use logged::logged;
use serde_json::{Value, json};
use tempfile::{TempDir, tempdir};
use tracing::Level;

type Outcome = Result<(), Box<dyn Error>>;

const HOUR: Duration = Duration::from_hours(1);

fn mode(path: &Path) -> Result<u32, Box<dyn Error>> {
    Ok(fs::symlink_metadata(path)?.mode() & 0o7777)
}

fn set_mode(path: &Path, mode: u32) -> Outcome {
    Ok(fs::set_permissions(path, Permissions::from_mode(mode))?)
}

fn names(folder: &Path) -> Result<BTreeSet<String>, Box<dyn Error>> {
    let mut names = BTreeSet::new();
    for file in fs::read_dir(folder)? {
        names.insert(file?.file_name().to_string_lossy().into_owned());
    }
    Ok(names)
}

/// An archive that nobody wrote to for some hours.
fn old_file(home: &Path, subdir: &str, name: &str, hours: u32) -> Result<PathBuf, Box<dyn Error>> {
    let path = home.join(subdir).join(name);
    fs::create_dir_all(home.join(subdir))?;
    fs::write(&path, "archived tool result")?;
    let written = SystemTime::now() - HOUR * hours;
    File::options()
        .write(true)
        .open(&path)?
        .set_modified(written)?;
    Ok(path)
}

/// Saves the results in the `state.db` of the home and closes it.
fn chat(home: &Path, results: impl IntoIterator<Item = NewMessage>) -> Outcome {
    let mut store = Store::open(&home.join("state.db"), StoreOptions::default())?;
    let id = SessionId::new("s")?;
    store.create_session(&NewSession::new(id.clone(), Source::new("cli")?))?;
    let results: Vec<BatchMessage> = results.into_iter().map(BatchMessage::from).collect();
    store.append_batch(&id, &results)?;
    store.close().map_err(|(_, error)| error)?;
    Ok(())
}

fn result(text: impl Into<Content>) -> NewMessage {
    ToolMessage::new(text).into()
}

fn home() -> Result<(TempDir, Archives), Box<dyn Error>> {
    let home = tempdir()?;
    let archives = Archives::new(home.path().to_owned());
    Ok((home, archives))
}

/// `test_write_creates_file_with_content`, `test_private_file_is_0600` and `test_open_exclusive_streaming_write`.
#[test]
fn only_the_user_can_read_a_private_file() -> Outcome {
    let folder = tempdir()?;
    let private = folder.path().join("private.txt");
    write_text_exclusive(&private, "hello\n", true, false)?;
    assert_eq!(fs::read_to_string(&private)?, "hello\n");
    assert_eq!(mode(&private)?, 0o600);

    let usual = folder.path().join("usual.txt");
    let mut file = open_exclusive(&usual, false, false)?;
    file.write_all(b"chunk1")?;
    file.write_all(b"chunk2")?;
    assert_eq!(fs::read_to_string(&usual)?, "chunk1chunk2");
    let other = folder.path().join("other.txt");
    fs::write(&other, "")?;
    assert_eq!(mode(&usual)?, mode(&other)?);
    Ok(())
}

/// `test_private_dir_is_0700_and_tightened` and the folders of `ensure_spill_dir(private=False)`.
#[test]
fn only_the_user_can_open_a_private_folder() -> Outcome {
    let folder = tempdir()?;
    let old = folder.path().join("old");
    fs::create_dir(&old)?;
    set_mode(&old, 0o755)?;
    ensure_spill_dir(&old, Access::Private)?;
    assert_eq!(mode(&old)?, 0o700);

    let new = folder.path().join("parent/new");
    ensure_spill_dir(&new, Access::Private)?;
    assert_eq!(mode(&new)?, 0o700);

    // A container sees these folders, so an older one keeps its rights.
    let usual = folder.path().join("usual");
    ensure_spill_dir(&usual, Access::Usual)?;
    assert_eq!(mode(&usual)?, mode(&folder.path().join("parent"))?);
    set_mode(&usual, 0o775)?;
    ensure_spill_dir(&usual, Access::Usual)?;
    assert_eq!(mode(&usual)?, 0o775);
    Ok(())
}

/// `test_keep_group_tightens_only_world_bits`.
#[test]
fn a_group_keeps_its_folder() -> Outcome {
    let folder = tempdir()?;
    let shared = folder.path().join("shared");
    fs::create_dir(&shared)?;
    set_mode(&shared, 0o2777)?;
    ensure_spill_dir(&shared, Access::PrivateOrGroup)?;
    assert_eq!(mode(&shared)?, 0o2770);

    let fresh = folder.path().join("fresh");
    ensure_spill_dir(&fresh, Access::PrivateOrGroup)?;
    assert_eq!(mode(&fresh)?, 0o700);
    Ok(())
}

/// `test_ensure_spill_dir_refuses_symlinked_leaf`.
#[test]
fn a_link_is_no_folder_for_files() -> Outcome {
    let folder = tempdir()?;
    let victim = folder.path().join("victim");
    fs::create_dir(&victim)?;
    set_mode(&victim, 0o755)?;
    let link = folder.path().join("link");
    symlink(&victim, &link)?;
    for access in [Access::Private, Access::PrivateOrGroup, Access::Usual] {
        assert!(ensure_spill_dir(&link, access).is_err());
    }
    assert!(ensure_owned_private_dir(&link).is_err());
    assert_eq!(mode(&victim)?, 0o755);

    let to_nothing = folder.path().join("to-nothing");
    symlink(folder.path().join("missing"), &to_nothing)?;
    assert!(ensure_spill_dir(&to_nothing, Access::Private).is_err());
    let file = folder.path().join("file");
    fs::write(&file, "")?;
    assert!(ensure_spill_dir(&file, Access::Private).is_err());
    Ok(())
}

/// `utils/spill_safety.py::ensure_owned_private_dir`, as in `tests/terminal_backends/test_ssh_control_dir_root.py`.
#[test]
fn a_folder_of_another_user_is_refused() -> Outcome {
    let folder = tempdir()?;
    let own = folder.path().join("own");
    fs::create_dir(&own)?;
    set_mode(&own, 0o755)?;
    ensure_owned_private_dir(&own)?;
    assert_eq!(mode(&own)?, 0o700);
    // Python changes only a folder that others can use.
    set_mode(&own, 0o500)?;
    ensure_owned_private_dir(&own)?;
    assert_eq!(mode(&own)?, 0o500);
    if fs::metadata(folder.path())?.uid() == 0 {
        return Ok(());
    }
    let error = ensure_owned_private_dir(Path::new("/")).err();
    let error = error.ok_or("the folder of root is not mine")?;
    assert_eq!(error.kind(), ErrorKind::PermissionDenied);
    assert_eq!(
        error.to_string(),
        "refusing to use /: owned by another user (uid 0)"
    );
    Ok(())
}

/// `test_refuses_planted_symlink` and `test_refuses_dangling_symlink`.
#[test]
fn a_write_never_follows_a_link() -> Outcome {
    let folder = tempdir()?;
    let victim = folder.path().join("victim.txt");
    fs::write(&victim, "original")?;
    let link = folder.path().join("link.txt");
    symlink(&victim, &link)?;
    assert!(write_text_exclusive(&link, "of an attacker", true, false).is_err());
    assert_eq!(fs::read_to_string(&victim)?, "original");

    let missing = folder.path().join("missing.txt");
    let to_nothing = folder.path().join("to-nothing.txt");
    symlink(&missing, &to_nothing)?;
    assert!(write_text_exclusive(&to_nothing, "x", true, false).is_err());
    assert!(!missing.exists());
    Ok(())
}

/// `test_overwrite_removes_symlink_not_its_target`, `test_overwrite_replaces_regular_file`,
/// `test_overwrite_refuses_directory` and `test_exclusive_create_fails_on_existing_without_overwrite`.
#[test]
fn only_an_overwrite_replaces_an_older_file() -> Outcome {
    let folder = tempdir()?;
    let file = folder.path().join("file.txt");
    fs::write(&file, "first")?;
    set_mode(&file, 0o644)?;
    assert!(write_text_exclusive(&file, "second", true, false).is_err());
    assert_eq!(fs::read_to_string(&file)?, "first");
    write_text_exclusive(&file, "redacted", true, true)?;
    assert_eq!(fs::read_to_string(&file)?, "redacted");
    assert_eq!(mode(&file)?, 0o600);

    let link = folder.path().join("link.txt");
    symlink(&file, &link)?;
    write_text_exclusive(&link, "copy", true, true)?;
    assert!(!link.is_symlink());
    assert_eq!(fs::read_to_string(&link)?, "copy");
    assert_eq!(fs::read_to_string(&file)?, "redacted");

    let directory = folder.path().join("directory");
    fs::create_dir(&directory)?;
    let refused =
        write_text_exclusive(&directory, "x", true, true).map_err(|error| error.to_string());
    let expected = format!("refusing to overwrite a directory: {}", directory.display());
    assert_eq!(refused, Err(expected));
    assert!(directory.is_dir());
    let new = folder.path().join("new.txt");
    write_text_exclusive(&new, "x", true, true)?;
    assert_eq!(fs::read_to_string(&new)?, "x");
    Ok(())
}

/// `tools/results.py::_write_to_spillover`: only `exclusive=True` protects the file of another call.
#[test]
fn a_new_archive_never_replaces_an_older_one() -> Outcome {
    let (home, archives) = home()?;
    let path = archives.write("one \u{1f600}\n", "a.json", PRUNED_SUBDIR, true);
    let path = path.ok_or("no archive")?;
    assert_eq!(path, home.path().join("cache/pruned/a.json"));
    let (second, log) = logged(Level::INFO, || {
        archives.write("two", "a.json", PRUNED_SUBDIR, true)
    });
    assert_eq!(second, None);
    assert_eq!(fs::read_to_string(&path)?, "one \u{1f600}\n");
    let expected = format!(
        "Archive write to cache/pruned failed for a.json: [Errno 17] File exists: '{}'",
        path.display()
    );
    assert_eq!(log, [json!(["WARNING", "tools.results", expected])]);

    let first = archives.write("one", "a.txt", SPILLOVER_SUBDIR, false);
    let second = archives.write("2", "a.txt", SPILLOVER_SUBDIR, false);
    assert_eq!(first, second);
    assert_eq!(fs::read_to_string(second.ok_or("no archive")?)?, "2");
    Ok(())
}

/// `tools/results.py::_write_to_spillover`: a model gets no path to a file that lost some of the text.
#[test]
fn a_file_without_the_whole_text_is_no_archive() -> Outcome {
    let (home, archives) = home()?;
    let folder = home.path().join(SPILLOVER_SUBDIR);
    fs::create_dir_all(&folder)?;
    // The device takes each text and gives nothing back.
    symlink("/dev/null", folder.join("lost.txt"))?;
    let (path, log) = logged(Level::INFO, || {
        archives.write("text", "lost.txt", SPILLOVER_SUBDIR, false)
    });
    assert_eq!(path, None);
    assert_eq!(names(&folder)?, BTreeSet::new());
    let expected = "Spillover write for lost.txt is not lossless (0 bytes on disk, expected 4, or the bytes differ) — \
                    discarding archive";
    assert_eq!(log, [json!(["WARNING", "tools.results", expected])]);
    Ok(())
}

/// A failed write leaves a file that was there before, because it can be of another call.
#[test]
#[cfg(target_os = "linux")]
fn a_full_disk_costs_no_older_file() -> Outcome {
    let (home, archives) = home()?;
    let folder = home.path().join(SPILLOVER_SUBDIR);
    fs::create_dir_all(&folder)?;
    symlink("/dev/full", folder.join("full.txt"))?;
    let (path, log) = logged(Level::INFO, || {
        archives.write("text", "full.txt", SPILLOVER_SUBDIR, false)
    });
    assert_eq!(path, None);
    assert_eq!(names(&folder)?, BTreeSet::from(["full.txt".to_owned()]));
    let expected =
        "Archive write to cache/spillover failed for full.txt: [Errno 28] No space left on device";
    assert_eq!(log, [json!(["WARNING", "tools.results", expected])]);
    Ok(())
}

/// `tools/results.py::_prune_spillover_once`: a program with many profiles cleans each of them once.
#[test]
fn the_first_archive_of_a_home_removes_the_old_ones() -> Outcome {
    for _ in 0..2 {
        let (home, archives) = home()?;
        let archives = archives.with_retention_days(Some(2.0));
        let first = old_file(home.path(), SPILLOVER_SUBDIR, "first.txt", 49)?;
        let young = old_file(home.path(), SPILLOVER_SUBDIR, "young.txt", 47)?;
        let (written, log) = logged(Level::DEBUG, || {
            archives.write("text", "a.txt", SPILLOVER_SUBDIR, false)
        });
        assert!(written.is_some());
        let expected = "Pruned 1 expired spillover file(s)";
        assert_eq!(log, [json!(["DEBUG", "tools.results", expected])]);
        assert!(!first.exists());
        assert!(young.exists());

        let second = old_file(home.path(), SPILLOVER_SUBDIR, "second.txt", 49)?;
        let links = tempdir()?;
        let other_way = links.path().join("link");
        symlink(home.path(), &other_way)?;
        for archives in [archives, Archives::new(other_way).with_retention_days(None)] {
            let (written, log) = logged(Level::DEBUG, || {
                archives.write("text", "b.txt", SPILLOVER_SUBDIR, false)
            });
            assert!(written.is_some());
            assert_eq!(log, Vec::<Value>::new());
        }
        assert!(second.exists());
    }
    Ok(())
}

/// `test_unreferenced_spill_still_sweeps_by_age` and `test_nonfinite_retention_falls_back_and_still_sweeps`.
#[test]
fn an_old_file_that_no_chat_names_goes_away() -> Outcome {
    let (home, archives) = home()?;
    assert_eq!(archives.clean(Some(Duration::ZERO)), 0);
    let make = || -> Outcome {
        old_file(home.path(), SPILLOVER_SUBDIR, "a.txt", 49)?;
        old_file(home.path(), PRUNED_SUBDIR, "b.json", 49)?;
        old_file(home.path(), SPILLOVER_SUBDIR, "young.txt", 47)?;
        Ok(())
    };
    make()?;
    fs::create_dir(home.path().join("cache/spillover/folder"))?;
    assert_eq!(archives.clean(None), 0);
    assert_eq!(archives.clean(Some(Duration::MAX)), 0);
    assert_eq!(archives.clean(Some(HOUR * 48)), 2);
    let kept = BTreeSet::from(["folder", "young.txt"].map(str::to_owned));
    assert_eq!(names(&home.path().join(SPILLOVER_SUBDIR))?, kept);
    assert_eq!(names(&home.path().join(PRUNED_SUBDIR))?, BTreeSet::new());

    // A setting that is no usual number leads to one day.
    let archives = archives.with_retention_days(Some(f64::INFINITY));
    make()?;
    assert_eq!(archives.clean(None), 3);

    // The same with a chat that names no file.
    chat(home.path(), [result("spillover without a name")])?;
    make()?;
    assert_eq!(archives.clean(None), 3);
    Ok(())
}

/// `test_retained_sessions_spill_survives_the_age_sweep`, `test_structured_and_backslashed_pointers_are_owned` and
/// `test_shared_pointer_survives_until_the_last_session_dies`, as far as they read the chats.
#[test]
fn an_old_file_that_a_chat_names_stays() -> Outcome {
    let (home, archives) = home()?;
    let path = |name: &str| format!("Full output saved to: /h/cache/spillover/{name}\n");
    let parts = json!([
        {"type": "text", "text": path("parts.txt")},
        {"type": "image_url", "image_url": {"url": "data:image/png;base64,AA"}},
    ]);
    let mut shown = result("[Old tool output cleared]");
    shown.details.api_content = Some(path("sent.txt"));
    let results = [
        result(path("plain.txt")),
        result(Json::parse(&parts.to_string())?),
        result("Full output saved to: C:\\h\\cache\\spillover\\win.txt"),
        result("original: cache/pruned/short.json"),
        shown,
    ];
    chat(home.path(), results)?;
    let named = ["parts.txt", "plain.txt", "sent.txt", "win.txt"].map(str::to_owned);
    for name in &named {
        old_file(home.path(), SPILLOVER_SUBDIR, name, 4800)?;
    }
    old_file(home.path(), SPILLOVER_SUBDIR, "orphan.txt", 4800)?;
    // The same name in the other folder is another file.
    old_file(home.path(), SPILLOVER_SUBDIR, "short.json", 4800)?;
    old_file(home.path(), PRUNED_SUBDIR, "short.json", 4800)?;
    old_file(home.path(), PRUNED_SUBDIR, "plain.txt", 4800)?;
    assert_eq!(archives.clean(Some(HOUR * 24)), 3);
    let spillover = names(&home.path().join(SPILLOVER_SUBDIR))?;
    assert_eq!(spillover, BTreeSet::from(named));
    let pruned = names(&home.path().join(PRUNED_SUBDIR))?;
    assert_eq!(pruned, BTreeSet::from(["short.json".to_owned()]));
    Ok(())
}

/// `test_sweep_removes_only_unreferenced_files_past_the_old_row_cap`.
#[test]
fn a_file_in_the_last_of_many_results_stays() -> Outcome {
    let (home, archives) = home()?;
    let results = (0..20_001).map(|index| result(format!("cache/pruned/{index}.json")));
    chat(home.path(), results)?;
    for name in ["0.json", "20000.json", "orphan.json"] {
        old_file(home.path(), PRUNED_SUBDIR, name, 2)?;
    }
    assert_eq!(archives.clean(Some(HOUR)), 1);
    let kept = BTreeSet::from(["0.json", "20000.json"].map(str::to_owned));
    assert_eq!(names(&home.path().join(PRUNED_SUBDIR))?, kept);
    Ok(())
}

/// `test_unreadable_db_fails_closed_keeps_files` and `test_mid_iteration_error_keeps_every_archive`.
#[test]
fn a_damaged_database_costs_no_file() -> Outcome {
    let (home, archives) = home()?;
    let database = home.path().join("state.db");
    fs::write(&database, "this is not a sqlite database".repeat(100))?;
    old_file(home.path(), SPILLOVER_SUBDIR, "unknown.txt", 49)?;
    assert_eq!(archives.clean(Some(HOUR * 48)), 0);

    fs::remove_file(&database)?;
    let text = "word ".repeat(200);
    // With more results, a page that leads to all of them is in the damaged half.
    let results = (0..300).map(|index| result(format!("spillover/{index}.txt {text}")));
    chat(home.path(), results)?;
    let mut data = fs::read(&database)?;
    let half = data.len() / 2;
    data[half..].fill(0xff);
    fs::write(&database, data)?;
    let reader = Reader::open(&database, &StoreOptions::default(), ReadOptions::default())?;
    let mut seen = 0;
    assert!(reader.each_text_with_archive(|_| seen += 1).is_err());
    assert!(seen > 0, "the reader stops before the damage");
    assert_eq!(archives.clean(Some(HOUR * 48)), 0);
    assert!(home.path().join("cache/spillover/unknown.txt").exists());
    Ok(())
}
