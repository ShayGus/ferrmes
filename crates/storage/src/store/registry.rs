//! The open stores of this program. All users of one file share one [`Holder`], and the last one closes it.
//!
//! Two connections that write to one file are a danger: the close of one copies the log into the file while the other
//! one writes. So a file has one holder, and a new one opens only after the old one is closed. If somebody puts another
//! file in its place, the next user gets a new holder, and the old one lives until its users leave.
//!
//! The rules are those of `_registry.py` of Hermes.

use std::{
    collections::{HashMap, HashSet},
    env,
    path::{Path, PathBuf},
    sync::{Arc, Condvar, LazyLock, Mutex, MutexGuard, PoisonError, atomic::Ordering},
    time::Duration,
};

use tracing::{debug, error};

use crate::{
    StoreError, StoreOptions,
    files::{FileId, header::release_open_files_in, private::refuse_planted_link, resolved},
};

use super::{holder::Holder, test_run, turn::Site};

const LOG: &str = "hermes_state_registry";

static REGISTRY: LazyLock<Mutex<Registry>> = LazyLock::new(Mutex::default);
/// A holder is open now, or a close ended.
static CHANGED: Condvar = Condvar::new();

#[derive(Default)]
struct Registry {
    current: HashMap<PathBuf, Generation>,
    /// Somebody put another file in their place. Nobody new gets them.
    replaced: Vec<Generation>,
    opening: HashSet<PathBuf>,
    closing: HashMap<PathBuf, Closing>,
    last_closing: u64,
    /// Whoever opens or closes a file has its lock.
    turns: HashMap<PathBuf, Arc<Mutex<()>>>,
}

struct Generation {
    path: PathBuf,
    holder: Arc<Holder>,
    users: usize,
    file: Option<FileId>,
}

/// The holders of one file that close now. A new holder waits for all of them.
struct Closing {
    /// A later close of the same file has another number.
    number: u64,
    count: usize,
}

fn registry() -> MutexGuard<'static, Registry> {
    REGISTRY.lock().unwrap_or_else(PoisonError::into_inner)
}

fn wait_for_change(registry: MutexGuard<'static, Registry>) -> MutexGuard<'static, Registry> {
    CHANGED
        .wait(registry)
        .unwrap_or_else(PoisonError::into_inner)
}

impl Registry {
    fn turn(&mut self, path: &Path) -> Arc<Mutex<()>> {
        Arc::clone(self.turns.entry(path.to_owned()).or_default())
    }

    /// Gives the holder that is there to one more user.
    fn lend(&mut self, path: &Path) -> Option<Arc<Holder>> {
        let generation = self.current.get_mut(path)?;
        let now = FileId::of(path);
        if now.is_some() && generation.file.is_some() && now != generation.file {
            self.replaced.extend(self.current.remove(path));
            return None;
        }
        generation.users += 1;
        Some(Arc::clone(&generation.holder))
    }

    /// Nobody opens the file before [`end_close`] says that this close is over.
    fn begin_close(&mut self, path: &Path) {
        self.last_closing += 1;
        let number = self.last_closing;
        self.closing
            .entry(path.to_owned())
            .or_insert(Closing { number, count: 0 })
            .count += 1;
    }

    /// The closes that somebody began, for [`wait_until_closed`].
    fn closing_now(&self, is_meant: impl Fn(&Path) -> bool) -> Vec<(PathBuf, u64)> {
        self.closing
            .iter()
            .filter(|(path, _)| is_meant(path))
            .map(|(path, closing)| (path.clone(), closing.number))
            .collect()
    }
}

fn end_close(path: &Path) {
    let mut registry = registry();
    if let Some(closing) = registry.closing.get_mut(path) {
        closing.count -= 1;
        if closing.count == 0 {
            registry.closing.remove(path);
        }
    }
    drop(registry);
    CHANGED.notify_all();
}

fn wait_until_closed(closes: Vec<(PathBuf, u64)>) {
    let mut registry = registry();
    for (path, number) in closes {
        while registry
            .closing
            .get(&path)
            .is_some_and(|closing| closing.number == number)
        {
            registry = wait_for_change(registry);
        }
    }
}

/// Ends the mark of an open file also after an error.
struct Opening<'a>(&'a Path);

impl Drop for Opening<'_> {
    fn drop(&mut self) {
        registry().opening.remove(self.0);
        CHANGED.notify_all();
    }
}

/// The holder of the file for one more user. [`release`] ends the use.
pub(super) fn acquire(
    wait: Duration,
    path: &Path,
    options: &StoreOptions,
    site: Site,
) -> Result<Arc<Holder>, StoreError> {
    // The full name does not start with a `~` any more, so the holder cannot see that somebody means the home.
    test_run::check(path)?;
    refuse_planted_link(path)?;
    let path = resolved(path);
    loop {
        let mut now = registry();
        if let Some(holder) = now.lend(&path) {
            return Ok(holder);
        }
        if now.closing.contains_key(&path) || now.opening.contains(&path) {
            drop(wait_for_change(now));
            continue;
        }
        now.opening.insert(path.clone());
        let turn = now.turn(&path);
        // An open can take seconds, and other files must not wait for it.
        drop(now);
        let opening = Opening(&path);
        let (holder, file) = {
            let _turn = turn.lock().unwrap_or_else(PoisonError::into_inner);
            let holder = Holder::open(wait, &path, options.clone(), site)?;
            holder.set_shared(true);
            (Arc::new(holder), FileId::of(&path))
        };
        let mut now = registry();
        let closes = now.closing_now(|closing| closing == path);
        if closes.is_empty() {
            now.current.insert(
                path.clone(),
                Generation {
                    path: path.clone(),
                    holder: Arc::clone(&holder),
                    users: 1,
                    file,
                },
            );
            drop(now);
            drop(opening);
            return Ok(holder);
        }
        // The program stopped during the open, for example. This holder came too late.
        drop(now);
        drop(opening);
        tear_down(&path, &[holder]);
        wait_until_closed(closes);
    }
}

/// Ends one use. The last one closes the file, after this gave the list of the stores free.
pub(super) fn release(holder: &Arc<Holder>) {
    let mut now = registry();
    let is_it = |generation: &Generation| Arc::ptr_eq(&generation.holder, holder);
    let place = now.replaced.iter().position(is_it);
    let generation = match place {
        Some(place) => now.replaced.get_mut(place),
        None => now
            .current
            .get_mut(holder.path())
            .filter(|generation| is_it(generation)),
    };
    let Some(generation) = generation else {
        // Somebody closed all stores before. The holder can be open again since then.
        drop(now);
        close_quietly(holder);
        return;
    };
    generation.users -= 1;
    if generation.users > 0 {
        return;
    }
    let path = generation.path.clone();
    match place {
        Some(place) => drop(now.replaced.swap_remove(place)),
        None => drop(now.current.remove(&path)),
    }
    now.begin_close(&path);
    drop(now);
    let _end = EndOfClose(&path);
    tear_down(&path, std::slice::from_ref(holder));
}

struct EndOfClose<'a>(&'a Path);

impl Drop for EndOfClose<'_> {
    fn drop(&mut self) {
        end_close(self.0);
    }
}

fn tear_down(path: &Path, holders: &[Arc<Holder>]) {
    let turn = registry().turn(path);
    let _turn = turn.lock().unwrap_or_else(PoisonError::into_inner);
    for holder in holders {
        holder.set_shared(false);
        close_quietly(holder);
    }
}

fn close_quietly(holder: &Holder) {
    match holder.close() {
        Ok(()) => {}
        // Messages can be lost then, so a person must know it.
        Err(problem @ StoreError::LogNotSaved(_)) => error!(
            target: LOG,
            "StoreHolder for {} did not settle at close: {problem}",
            holder.path().display(),
        ),
        Err(problem) => debug!(target: LOG, "Error closing shared StoreHolder\n{problem}"),
    }
}

/// Closes the shared stores of these files, also those that somebody uses. Returns how many.
fn close_if(is_meant: impl Fn(&Path) -> bool, note: impl Fn(&Holder)) -> usize {
    let mut now = registry();
    let before = now.closing_now(&is_meant);
    let current = now.current.extract_if(|path, _| is_meant(path));
    let mut generations: Vec<_> = current.map(|(_, generation)| generation).collect();
    let replaced = |generation: &mut Generation| is_meant(&generation.path);
    generations.extend(now.replaced.extract_if(.., replaced));
    let count = generations.len();
    let mut files: HashMap<PathBuf, Vec<Arc<Holder>>> = HashMap::new();
    for Generation { path, holder, .. } in generations {
        note(&holder);
        files.entry(path).or_default().push(holder);
    }
    for path in files.keys() {
        now.begin_close(path);
    }
    drop(now);
    for (path, holders) in &files {
        let _end = EndOfClose(path);
        tear_down(path, holders);
    }
    wait_until_closed(before);
    count
}

/// See [`Store::close_all`](super::Store::close_all).
pub(super) fn close_all() -> usize {
    close_if(
        |_| true,
        |holder| holder.was_stopped.store(true, Ordering::Release),
    )
}

/// See [`Store::close_all_in`](super::Store::close_all_in).
pub(super) fn close_all_in(folder: &Path) -> usize {
    let folder = resolved(&with_user_home(folder));
    let count = close_if(|path| path.starts_with(&folder), |_| {});
    release_open_files(&folder);
    count
}

/// `Path.expanduser` for the own home. A name after the `~` stays, because it needs the list of the users.
fn with_user_home(folder: &Path) -> PathBuf {
    match (folder.strip_prefix("~"), env::home_dir()) {
        (Ok(rest), Some(home)) => home.join(rest),
        _ => folder.to_owned(),
    }
}

/// Closes the files that this program only looks into. Nobody opens or closes a store in this folder in the meantime.
fn release_open_files(folder: &Path) {
    release_open_files_in(folder, |paths, release| {
        let mut turns: Vec<_> = {
            let mut now = registry();
            let turn = |path: &PathBuf| (path.clone(), now.turn(path));
            paths.iter().map(turn).collect()
        };
        // The same order for all, so that two of these calls do not wait for each other.
        turns.sort_by(|(first, _), (second, _)| first.cmp(second));
        turns.dedup_by(|(first, _), (second, _)| first == second);
        let _turns: Vec<_> = turns
            .iter()
            .map(|(_, turn)| turn.lock().unwrap_or_else(PoisonError::into_inner))
            .collect();
        release();
    });
}

/// Whether the shared store of this file has a write-ahead log, and whether it still has the file with these numbers.
pub(super) fn has_log(path: &Path, file: Option<FileId>, number: Option<u32>) -> bool {
    let now = registry();
    let Some(generation) = now.current.get(&resolved(path)) else {
        return false;
    };
    let is_same_number = match (generation.holder.number(), number) {
        (Some(known), Some(number)) => known == number,
        _ => true,
    };
    generation.holder.uses_log() && file.is_some() && generation.file == file && is_same_number
}

#[cfg(test)]
pub(super) fn users(path: &Path) -> Vec<usize> {
    let path = resolved(path);
    let now = registry();
    let current = now.current.get(&path).into_iter();
    let replaced = now.replaced.iter().filter(|other| other.path == path);
    current
        .chain(replaced)
        .map(|generation| generation.users)
        .collect()
}

#[cfg(test)]
mod tests {
    use std::{
        fs, io,
        sync::{Barrier, mpsc},
        thread,
    };

    use ferrmes_types::{NewSession, SessionId, Source, UserMessage};

    use crate::{
        DatabaseSettings, Store,
        testing::{Log, can_write_in_other_program, is_alone, open_in_other_program},
    };

    use super::*;

    fn open(path: &Path) -> Store {
        Store::open(path, StoreOptions::default()).unwrap()
    }

    fn id(name: &str) -> SessionId {
        SessionId::new(name).unwrap()
    }

    fn create(store: &mut Store, name: &str) -> Result<(), StoreError> {
        store.create_session(&NewSession::new(id(name), Source::new("cli").unwrap()))
    }

    fn has(store: &Store, name: &str) -> bool {
        store.session(&id(name)).unwrap().is_some()
    }

    /// The files in this folder that this program has open.
    #[cfg(target_os = "linux")]
    fn open_files_in(folder: &Path) -> Vec<PathBuf> {
        let links = fs::read_dir("/proc/self/fd").unwrap();
        links
            .filter_map(|link| fs::read_link(link.unwrap().path()).ok())
            .filter(|file| file.starts_with(folder))
            .collect()
    }

    /// `test_handles_and_backends_on_one_file_share_the_registry_holder` in
    /// `tests/persistence_sqlite/core/test_backend.py` of Hermes.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_last_store_of_a_file_closes_it() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let first = open(&path);
        let second = open(&home.path().join(".").join("state.db"));
        assert_eq!(users(&path), [2]);
        // `tests/persistence_sqlite/core/test_header_probe_release.py`: another program keeps its lock.
        let mut other = open_in_other_program(&path, "BEGIN IMMEDIATE").unwrap();
        drop(first);
        assert!(!has(&second, "a"));
        assert_ne!(open_files_in(home.path()), Vec::<PathBuf>::new());
        second.close().unwrap();
        assert_eq!(users(&path), [0; 0]);
        Store::close_all_in(home.path());
        assert_eq!(open_files_in(home.path()), Vec::<PathBuf>::new());
        assert!(!can_write_in_other_program(&path));
        drop(other.stdin.take());
        assert!(other.wait().unwrap().success());
        assert!(can_write_in_other_program(&path));
    }

    /// `test_each_profile_has_its_own_file` and
    /// `test_a_store_opens_with_its_own_profiles_database_settings_whichever_profile_the_caller_runs_as` in
    /// `tests/persistence_sqlite/core/test_backend.py` of Hermes.
    #[test]
    fn each_profile_has_its_own_data_and_settings() {
        let root = tempfile::tempdir().unwrap();
        let mut stores = ["wal", "delete"].map(|mode| {
            let home = root.path().join("profiles").join(mode);
            fs::create_dir_all(&home).unwrap();
            let config = format!("database: {{journal_mode: {mode}}}");
            let options = StoreOptions {
                profile: Some(mode.to_owned()),
                home: Some(home.clone()),
                database: DatabaseSettings::from_config(&config, |text| text),
            };
            Store::open(&home.join("state.db"), options).unwrap()
        });
        create(&mut stores[0], "a").unwrap();
        create(&mut stores[1], "b").unwrap();
        for (store, mode, own, other) in [
            (&stores[0], "wal", "a", "b"),
            (&stores[1], "delete", "b", "a"),
        ] {
            let journal = store.with_conn(|conn| {
                conn.pragma_query_value(None, "journal_mode", |row| row.get::<_, String>(0))
            });
            assert_eq!(journal.unwrap(), mode);
            assert!(has(store, own) && !has(store, other));
        }
    }

    /// `test_a_store_in_a_folder_without_its_own_settings_opens_without_setting_the_folder_up_as_a_home` in
    /// `tests/persistence_sqlite/core/test_backend.py` of Hermes.
    #[test]
    fn an_open_does_not_make_a_home_of_its_folder() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("state.db");
        create(&mut open(&path), "a").unwrap();
        let made = ["sessions", "cron", "logs", "memories", "skills", "SOUL.md"]
            .map(|name| folder.path().join(name).exists());
        assert!(path.exists());
        assert_eq!(made, [false; 6]);
    }

    /// `test_an_unknown_provider_raises_at_first_use_and_at_ready` in
    /// `tests/persistence_sqlite/core/test_assembly.py` of Hermes.
    #[test]
    fn a_provider_that_nobody_knows_is_refused() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let config = "persistence: {provider: postgres}";
        let options = StoreOptions {
            database: DatabaseSettings::from_config(config, |text| text),
            ..StoreOptions::default()
        };
        let refused = Store::open(&path, options).unwrap_err().to_string();
        assert!(refused.contains("postgres"), "{refused}");
        assert!(!path.exists());
    }

    /// `test_maintenance_borrow_pins_connection_until_scope_exits` and
    /// `test_waits_for_admitted_teardown_after_generation_is_gone` in
    /// `tests/persistence_sqlite/core/test_shared_holder_registry.py` of Hermes, for a delete of a profile.
    #[test]
    fn a_delete_waits_for_the_work_and_the_close() {
        let root = tempfile::tempdir().unwrap();
        let home = root.path().join("profiles/a");
        fs::create_dir_all(&home).unwrap();
        let path = home.join("state.db");
        let store = open(&path);
        let (say_ready, is_ready) = mpsc::channel();
        let (say_end, is_end) = mpsc::channel();
        thread::scope(|scope| {
            let (store, say_ready) = (&store, say_ready);
            scope.spawn(move || {
                let written = store.write(|_| {
                    say_ready.send(()).unwrap();
                    is_end.recv().unwrap();
                    Ok(())
                });
                written.unwrap();
            });
            is_ready.recv().unwrap();
            let delete = scope.spawn(|| -> io::Result<usize> {
                let closed = Store::close_all_in(&home);
                fs::remove_dir_all(&home)?;
                fs::create_dir(&home)?;
                Ok(closed)
            });
            thread::sleep(Duration::from_millis(100));
            assert!(!delete.is_finished() && path.exists());
            say_end.send(()).unwrap();
            assert_eq!(delete.join().unwrap().unwrap(), 1);
        });
        drop(store);
        create(&mut open(&path), "new").unwrap();
    }

    /// `TestCloseAllUnder` in `tests/persistence_sqlite/core/test_shared_holder_registry.py` of Hermes.
    #[test]
    fn all_stores_in_a_folder_close_together() {
        let root = tempfile::tempdir().unwrap();
        let paths = ["a/state.db", "a/work/state.db", "ab/state.db"].map(|name| {
            let path = root.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            path
        });
        let stores = paths.each_ref().map(|path| open(path));
        assert_eq!(Store::close_all_in(&root.path().join("a")), 2);
        assert_eq!(paths.each_ref().map(|path| users(path).len()), [0, 0, 1]);
        drop(stores);
    }

    /// `tests/persistence_sqlite/conversation_store/test_append_message_after_close.py` of Hermes.
    #[test]
    fn a_write_after_a_close_opens_the_file_again() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let mut store = open(&path);
        create(&mut store, "s").unwrap();
        let message = |text| UserMessage::new(text).into();
        store.append(&id("s"), &message("before")).unwrap();
        // The first one closes the file under the store, and the second one closes a file that is open again.
        for text in ["after", "after two closes"] {
            assert_eq!(Store::close_all_in(home.path()), 1);
            store.append(&id("s"), &message(text)).unwrap();
        }
        let bodies: Vec<_> = store
            .messages(&id("s"))
            .unwrap()
            .into_iter()
            .map(|message| message.body)
            .collect();
        let expected = ["before", "after", "after two closes"];
        assert_eq!(bodies, expected.map(|text| UserMessage::new(text).into()));
        drop(store);
        assert_eq!(users(&path), [0; 0]);
    }

    /// `tests/persistence_sqlite/core/test_swept_holder_reopen_warning.py` of Hermes.
    #[test]
    fn a_store_that_works_after_the_stop_says_so() {
        if !is_alone("store::registry::tests::a_store_that_works_after_the_stop_says_so") {
            return;
        }
        let log = Log::start();
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let mut store = open(&path);
        assert!(!has(&store, "late"));
        let mut expected = Vec::new();
        for work in ["read", "write"] {
            assert_eq!(Store::close_all(), 1);
            if work == "write" {
                create(&mut store, "late").unwrap();
            }
            assert_eq!(has(&store, "late"), work == "write");
            expected.push(format!(
                "WARNING hermes_state: state.db connection for {} was closed while a {work} was still in flight — \
                 reopening (teardown/worker race, #94736)",
                path.display()
            ));
        }
        let lines = log.lines();
        let warnings = lines.iter().filter(|line| line.starts_with("WARNING"));
        assert_eq!(
            warnings.collect::<Vec<_>>(),
            expected.iter().collect::<Vec<_>>()
        );
    }

    /// `test_inode_replacement_retires_the_old_generation` in
    /// `tests/persistence_sqlite/core/test_registry_lifecycle.py` of Hermes.
    #[test]
    fn a_new_file_in_the_same_place_gets_a_new_store() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let donor = home.path().join("donor.db");
        create(&mut open(&donor), "donor").unwrap();
        let (mut old, peer) = (open(&path), open(&path));
        create(&mut old, "old").unwrap();
        // The log of the old file stays in its place, and must have nothing for the new one.
        old.with_conn(|conn| conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)"))
            .unwrap();
        fs::rename(&donor, &path).unwrap();

        let mut new = open(&path);
        assert!(has(&new, "donor") && !has(&new, "old"));
        assert_eq!(users(&path), [1, 2]);
        assert!(matches!(
            create(&mut old, "lost"),
            Err(StoreError::Replaced)
        ));
        create(&mut new, "new").unwrap();
        drop(old);
        assert_eq!(users(&path), [1, 1]);
        drop(peer);
        assert_eq!(users(&path), [1]);
        create(&mut new, "after the old one").unwrap();
        drop(new);
        let next = open(&path);
        assert!(has(&next, "new") && has(&next, "after the old one") && !has(&next, "lost"));
    }

    /// `test_profile_delete_and_recreate_gets_a_fresh_holder` in
    /// `tests/persistence_sqlite/core/test_registry_lifecycle.py` of Hermes.
    #[test]
    fn a_store_of_a_deleted_profile_does_not_write_into_the_new_one() {
        let root = tempfile::tempdir().unwrap();
        let home = root.path().join("profiles/a");
        fs::create_dir_all(&home).unwrap();
        let path = home.join("state.db");
        let holder = {
            let store = open(&path);
            store.set_small_value("who", "deleted").unwrap();
            assert_eq!(Store::close_all_in(&home), 1);
            Arc::clone(&store.lease.lock().unwrap().holder)
        };
        fs::remove_dir_all(&home).unwrap();
        fs::create_dir(&home).unwrap();
        let new = open(&path);
        assert_eq!(new.small_value("who").unwrap(), None);
        let late = holder.write(Duration::ZERO, Site::here(), |_| Ok(()));
        assert!(matches!(late, Err(StoreError::Replaced)));
        new.set_small_value("who", "new").unwrap();
        assert_eq!(new.small_value("who").unwrap().as_deref(), Some("new"));
    }

    /// `TestTeardownOutsideLock` in `tests/persistence_sqlite/core/test_shared_holder_registry.py` of Hermes, with work
    /// of all parts.
    #[test]
    fn many_parts_of_the_program_use_the_file_at_the_same_time() {
        const PARTS: usize = 12;
        const ROUNDS: usize = 8;
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let start = Barrier::new(PARTS);
        thread::scope(|scope| {
            for part in 0..PARTS {
                let (path, start) = (&path, &start);
                scope.spawn(move || {
                    start.wait();
                    for round in 0..ROUNDS {
                        let mut store = open(path);
                        let name = format!("{part}-{round}");
                        create(&mut store, &name).unwrap();
                        assert!(
                            store
                                .reader()
                                .unwrap()
                                .session(&id(&name))
                                .unwrap()
                                .is_some()
                        );
                        store.close().unwrap();
                    }
                });
            }
        });
        assert_eq!(users(&path), [0; 0]);
        let count = open(&path).with_conn(|conn| {
            conn.query_one("SELECT COUNT(*) FROM sessions", [], |row| {
                row.get::<_, i64>(0)
            })
        });
        assert_eq!(count.unwrap(), 96);
    }
}
