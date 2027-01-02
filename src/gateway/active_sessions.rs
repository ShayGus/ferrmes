//! Which chats have a turn now, also in other programs with the same home, and how many may have one at once.
//!
//! Each turn has a lease in `runtime/active_sessions.json`. Ported from `hermes_cli/active_sessions.py`,
//! `gateway/active_lease_io.py` and `gateway/run_busy.py` of Hermes Agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use std::{
    collections::{BTreeMap, HashSet},
    fs::{self, File, Permissions},
    io::{self, Write as _},
    mem,
    os::unix::fs::{MetadataExt as _, PermissionsExt as _, fchown},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError},
    time::{Duration, UNIX_EPOCH},
};

use ferrmes_settings::publication_target;
use ferrmes_tools::json_fmt::{python_json, sort_json_keys};
use ferrmes_types::Json;
use ferrmes_yaml::Yaml;
use rustix::{
    io::Errno,
    process::{Pid, test_kill_process},
};
use serde_json::{Map, Value, json};
use tokio::{runtime::Handle, task::spawn_blocking};
use tracing::{debug, info, warn};

use super::{host::PythonError, ids::random_hex, ownership::process_stat};

const LOG: &str = "hermes_cli.active_sessions";
const RUN: &str = "gateway.run";
/// The rights of the file without those of other users. The numbers of the leases are secret.
const OWNER_AND_GROUP: u32 = 0o770;

type Entry = Map<String, Value>;

/// The turns of this home.
pub(super) struct ActiveSessions {
    most: Option<usize>,
    registry: Arc<Registry>,
    /// The routes of the chats with a turn in this program.
    working: Mutex<HashSet<String>>,
}

/// The chat that wants a turn.
pub(super) struct Claim {
    pub(super) route: String,
    pub(super) platform: String,
    pub(super) chat_id: String,
    pub(super) user_id: String,
}

/// The place of one turn. Who drops it gives the place free.
pub(super) struct Slot {
    all: Arc<ActiveSessions>,
    route: String,
    /// `None`: the file did not take the turn, and the turn runs all the same.
    lease: Option<String>,
}

impl ActiveSessions {
    /// `most`: how many chats may have a turn at once. `None`: no limit.
    pub(super) fn new(home: &Path, most: Option<usize>) -> Self {
        Self {
            most,
            registry: Arc::new(Registry::new(home)),
            working: Mutex::default(),
        }
    }

    fn working(&self) -> MutexGuard<'_, HashSet<String>> {
        self.working.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn refusal_beside(&self, working: &HashSet<String>, route: &str) -> Option<String> {
        let most = self.most?;
        let is_full = working.len() >= most && !working.contains(route);
        is_full.then(|| full(working.len(), most, ""))
    }

    /// Why this chat gets no turn beside those of this program.
    pub(super) fn refusal(&self, route: &str) -> Option<String> {
        self.refusal_beside(&self.working(), route)
    }

    /// Takes a place for a turn, or says why there is none.
    pub(super) async fn claim(self: &Arc<Self>, claim: Claim) -> Result<Slot, String> {
        let route = claim.route.clone();
        let place = self.place(&route);
        let place = match place {
            Ok(slot) => {
                let most = self.most;
                // The work gives the slot back itself, so a turn that nobody waits for leaves no lease in the file.
                let work = spawn_blocking(move || slot.with_lease(&claim, most));
                work.await.unwrap_or_else(|problem| {
                    warn!(target: RUN, parent: None, "Failed to claim active session slot: {problem}");
                    self.place(&route)
                })
            }
            refused => refused,
        };
        place.inspect_err(|_| {
            info!(target: RUN, parent: None, "Rejecting new active session {route}: max_concurrent_sessions reached");
        })
    }

    /// Takes a place beside the turns of this program.
    fn place(self: &Arc<Self>, route: &str) -> Result<Slot, String> {
        let mut working = self.working();
        if let Some(refusal) = self.refusal_beside(&working, route) {
            return Err(refusal);
        }
        working.insert(route.to_owned());
        Ok(Slot {
            all: Arc::clone(self),
            route: route.to_owned(),
            lease: None,
        })
    }
}

impl Slot {
    /// Puts the turn into the file. If that fails, the turn runs all the same.
    fn with_lease(mut self, claim: &Claim, most: Option<usize>) -> Result<Self, String> {
        match self.all.registry.acquire(claim, most) {
            Ok(lease) => self.lease = Some(lease?),
            Err(problem) => {
                warn!(target: RUN, "Failed to claim active session slot: {problem}");
            }
        }
        Ok(self)
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.all.working().remove(&self.route);
        let Some(lease) = self.lease.take() else {
            return;
        };
        // This program sees the place free at once. The file follows, because it can be slow.
        let (registry, route) = (Arc::clone(&self.all.registry), mem::take(&mut self.route));
        registry.ended().insert(lease.clone());
        let release = move || {
            if let Err(problem) = registry.release(&route, &lease) {
                debug!(target: "gateway.active_lease_io", "Failed to release active session slot: {problem}");
            }
        };
        match Handle::try_current() {
            Ok(runtime) => drop(runtime.spawn_blocking(release)),
            Err(_) => release(),
        }
    }
}

fn full(active: usize, most: usize, held: &str) -> String {
    format!(
        "ferrmes is at the active session limit ({active}/{most}).{held} Try again when another session finishes."
    )
}

#[derive(Debug, thiserror::Error)]
enum RegistryError {
    #[error("file lock unavailable: {}", path.display())]
    Lock {
        path: PathBuf,
        #[source]
        error: io::Error,
    },
    #[error("{}", PythonError(error, path))]
    File { path: PathBuf, error: io::Error },
}

/// The file with the turns of all programs.
struct Registry {
    file: PathBuf,
    /// The leases of turns that have ended, while the file still has them.
    ended: Mutex<HashSet<String>>,
}

impl Registry {
    fn new(home: &Path) -> Self {
        Self {
            file: home.join("runtime").join("active_sessions.json"),
            ended: Mutex::default(),
        }
    }

    fn ended(&self) -> MutexGuard<'_, HashSet<String>> {
        self.ended.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn lock(&self) -> Result<File, RegistryError> {
        let path = self.file.with_extension("lock");
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder).map_err(|error| RegistryError::File {
                path: folder.to_owned(),
                error,
            })?;
        }
        let mut options = File::options();
        let file = options.append(true).read(true).create(true).open(&path);
        let file = file.map_err(|error| RegistryError::File {
            path: path.clone(),
            error,
        })?;
        match file.lock() {
            Ok(()) => Ok(file),
            Err(error) => Err(RegistryError::Lock { path, error }),
        }
    }

    /// Puts a turn into the file. Returns the number of its lease, or why it gets none.
    fn acquire(
        &self,
        claim: &Claim,
        most: Option<usize>,
    ) -> Result<Result<String, String>, RegistryError> {
        let Claim {
            route, platform, ..
        } = claim;
        let surface = format!("gateway:{platform}");
        let lease = random_hex();
        let entry = entry(claim, &surface, &lease);
        let _lock = self.lock()?;
        let Some((before, mut entries)) = self.running(route) else {
            warn!(
                target: LOG,
                "Active-session registry is unavailable; refusing the session rather than risking a concurrent writer"
            );
            return Ok(Err(format!(
                "ferrmes could not read the active-session registry at {}, so it cannot prove this session has no other \
                 live owner. Fix or remove that file and try again.",
                self.file.display()
            )));
        };
        if before > entries.len() {
            info!(target: LOG, "Pruned {} stale active session lease(s)", before - entries.len());
        }
        let owner = entries
            .iter_mut()
            .find(|entry| text(entry, "session_id") == *route);
        if let Some(owner) = owner {
            // An older turn of this chat lost its lease, for example because its task broke.
            if is_of_the_same(owner, route) {
                *owner = entry;
                self.write(&entries)?;
                return Ok(Ok(lease));
            }
            let refusal = already_open(route, owner);
            let (pid, surface) = (shown(owner.get("pid")), shown(owner.get("surface")));
            self.write(&entries)?;
            info!(target: LOG, "Refused active session {route}: already held by pid={pid} surface={surface}");
            return Ok(Err(refusal));
        }
        let active = entries.len();
        if let Some(most) = most.filter(|most| active >= *most) {
            self.write(&entries)?;
            info!(target: LOG, "Active session limit reached: active={active} max={most} surface={surface}");
            return Ok(Err(full(active, most, &holders(&entries))));
        }
        entries.push(entry);
        self.write(&entries)?;
        Ok(Ok(lease))
    }

    fn release(&self, route: &str, lease: &str) -> Result<(), RegistryError> {
        let _lock = self.lock()?;
        self.ended().remove(lease);
        let Some((_, mut entries)) = self.running(route) else {
            warn!(
                target: LOG,
                "Active-session registry is unavailable; preserving it while releasing an untracked lease"
            );
            return Ok(());
        };
        let before = entries.len();
        entries.retain(|entry| text(entry, "lease_id") != lease);
        if entries.len() < before {
            self.write(&entries)?;
        }
        Ok(())
    }

    /// How many entries the file has, and those whose program still runs. `None`: nobody can say who has this chat.
    fn running(&self, route: &str) -> Option<(usize, Vec<Entry>)> {
        let entries = self.read()?;
        let before = entries.len();
        let mut running = Vec::with_capacity(before);
        for entry in entries {
            // Another chat only counts for the limit, so there it is no harm not to know.
            let is_running = match is_running(&entry) {
                None if text(&entry, "session_id") == route => return None,
                is_running => is_running.unwrap_or(true),
            };
            if is_running {
                running.push(entry);
            }
        }
        Some((before, running))
    }

    fn read(&self) -> Option<Vec<Entry>> {
        let content = match fs::read_to_string(&self.file) {
            Ok(content) => content,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Some(Vec::new()),
            Err(_) => return None,
        };
        let content = content.strip_prefix('\u{feff}').unwrap_or(&content);
        // Hermes also takes the rights away from a file that only Python can read, for example with `Infinity`.
        Json::parse(content).ok()?;
        close_to_others(&self.file);
        self.file.parent().map(close_to_others);
        let mut content: Value = serde_json::from_str(content).ok()?;
        let entries = match &mut content {
            Value::Object(content) => content.get_mut("entries")?.take(),
            _ => content,
        };
        let Value::Array(entries) = entries else {
            return None;
        };
        let entries = entries.into_iter().map(|entry| match entry {
            Value::Object(entry) => Some(entry),
            _ => None,
        });
        let mut entries: Vec<_> = entries.collect::<Option<_>>()?;
        let leases: HashSet<_> = entries
            .iter()
            .map(|entry| text(entry, "lease_id"))
            .collect();
        if leases.len() < entries.len() || !entries.iter().all(is_valid) {
            return None;
        }
        let ended = self.ended();
        entries.retain(|entry| !ended.contains(&text(entry, "lease_id")));
        Some(entries)
    }

    fn write(&self, entries: &[Entry]) -> Result<(), RegistryError> {
        self.replace(entries).map_err(|error| RegistryError::File {
            path: self.file.clone(),
            error,
        })
    }

    fn replace(&self, entries: &[Entry]) -> io::Result<()> {
        const NEW: u32 = 0o666 & OWNER_AND_GROUP;
        let target = publication_target(&self.file)?;
        let folder = target.parent().ok_or(io::ErrorKind::InvalidInput)?;
        let old = fs::metadata(&target).ok();
        // The system takes the bits of the umask from the rights of a new file.
        let rights = if old.is_some() { 0o600 } else { NEW };
        let mut next = tempfile::Builder::new()
            .prefix(".active_sessions_")
            .permissions(Permissions::from_mode(rights))
            .tempfile_in(folder)?;
        let content = sort_json_keys(&json!({"entries": entries}));
        next.write_all(python_json(&content).as_bytes())?;
        next.as_file().sync_all()?;
        if let Some(old) = old {
            // Only an administrator can keep the file for another owner.
            drop(fchown(next.as_file(), Some(old.uid()), Some(old.gid())));
            let rights = Permissions::from_mode(old.mode() & OWNER_AND_GROUP);
            next.as_file().set_permissions(rights)?;
        }
        next.persist(&target)?;
        self.file.parent().map(close_to_others);
        Ok(())
    }
}

/// Takes the rights of other users away, if the system lets this program do it.
fn close_to_others(path: &Path) {
    const OTHERS: u32 = 0o007;
    if let Ok(about) = fs::metadata(path)
        && about.mode() & OTHERS != 0
    {
        drop(fs::set_permissions(
            path,
            Permissions::from_mode(about.mode() & 0o7777 & !OTHERS),
        ));
    }
}

fn entry(claim: &Claim, surface: &str, lease: &str) -> Entry {
    let now = seconds();
    let entry = json!({
        "lease_id": lease,
        "session_id": claim.route,
        "surface": surface,
        "pid": std::process::id(),
        "process_start_time": own_start(),
        "started_at": now,
        "updated_at": now,
        "metadata": {
            "platform": claim.platform,
            "chat_id": claim.chat_id,
            "user_id": claim.user_id,
            "live_session_id": claim.route,
        },
    });
    match entry {
        Value::Object(entry) => entry,
        _ => Entry::new(),
    }
}

fn seconds() -> f64 {
    UNIX_EPOCH.elapsed().unwrap_or_default().as_secs_f64()
}

/// When this program started. The clock of the computer can move the number later, so all leases get the first one.
fn own_start() -> Option<f64> {
    static START: OnceLock<Option<f64>> = OnceLock::new();
    *START.get_or_init(|| process_stat("self")?.created())
}

fn text_of<'e>(entry: &'e Entry, name: &str) -> Option<&'e str> {
    entry.get(name)?.as_str()
}

fn text(entry: &Entry, name: &str) -> String {
    text_of(entry, name).unwrap_or_default().to_owned()
}

/// `float(value)`. An empty text is no number.
fn number(value: Option<&Value>) -> Option<f64> {
    match value? {
        Value::Bool(is_one) => Some(f64::from(u8::from(*is_one))),
        Value::Number(number) => number.as_f64(),
        Value::String(text) => Yaml::Text(text.clone()).to_float(),
        _ => None,
    }
}

fn pid(entry: &Entry) -> Option<u32> {
    let pid = match entry.get("pid")? {
        Value::Number(number) => number.as_i64(),
        Value::String(text) => Yaml::Text(text.clone()).to_integer(),
        _ => None,
    };
    u32::try_from(pid?).ok().filter(|pid| *pid > 0)
}

fn is_valid(entry: &Entry) -> bool {
    let has_text = |name| text_of(entry, name).is_some_and(|text| !text.trim().is_empty());
    let is_free_or = |name: &str, is_right: fn(&Value) -> bool| {
        entry
            .get(name)
            .is_none_or(|value| value.is_null() || is_right(value))
    };
    let start = entry.get("process_start_time");
    has_text("lease_id")
        && has_text("session_id")
        && pid(entry).is_some()
        && is_free_or("surface", Value::is_string)
        && is_free_or("track_liveness", Value::is_boolean)
        && is_free_or("metadata", Value::is_object)
        && (start.is_none_or(|start| start.is_null() || start == "")
            || number(start).is_some_and(f64::is_finite))
}

/// Whether the program of this entry runs. The number of a program that has ended can belong to a new one, which then
/// has another start. `None`: nobody can say it, and the entry wants to know.
fn is_running(entry: &Entry) -> Option<bool> {
    let Some(pid) = pid(entry) else {
        return Some(false);
    };
    let current = if pid == std::process::id() {
        own_start()
    } else {
        match process_stat(&pid.to_string()) {
            Some(stat) if stat.state == "Z" => return Some(false),
            Some(stat) => stat.created(),
            None if exists(pid) => None,
            None => return Some(false),
        }
    };
    let expected = number(entry.get("process_start_time"));
    match (expected, current) {
        (None, _) => Some(true),
        (Some(expected), Some(current)) => Some((current - expected).abs() < 0.001),
        (Some(_), None) => {
            (entry.get("track_liveness") != Some(&Value::Bool(true))).then_some(true)
        }
    }
}

/// Whether the system knows the program, also one that hides its times.
pub(super) fn exists(pid: u32) -> bool {
    let pid = i32::try_from(pid).ok().and_then(Pid::from_raw);
    pid.is_some_and(|pid| test_kill_process(pid) != Err(Errno::SRCH))
}

/// Whether this program made the entry for the same chat.
fn is_of_the_same(entry: &Entry, route: &str) -> bool {
    let chat = entry
        .get("metadata")
        .and_then(|about| about.get("live_session_id"));
    pid(entry) == Some(std::process::id()) && chat.is_some_and(|chat| chat == route)
}

/// `str(value)` of a text or a number.
fn shown(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => "None".to_owned(),
        Some(Value::String(text)) => text.clone(),
        Some(value) => value.to_string(),
    }
}

fn already_open(route: &str, owner: &Entry) -> String {
    let surface = text_of(owner, "surface").filter(|surface| !surface.is_empty());
    let started = number(owner.get("started_at")).filter(|started| *started != 0.0);
    let age = started.map(|started| format!(" {} ago", age(seconds() - started)));
    format!(
        "This chat is open in another ferrmes window/terminal. Use it there, or start a new chat here.\n\
         Details: session {route} opened by {}{}.",
        surface.unwrap_or("another surface"),
        age.unwrap_or_default()
    )
}

/// The programs that have the places, those with the most places first.
fn holders(entries: &[Entry]) -> String {
    let mut counts = BTreeMap::<&str, usize>::new();
    for entry in entries {
        let surface = text_of(entry, "surface").filter(|surface| !surface.is_empty());
        *counts.entry(surface.unwrap_or("unknown")).or_default() += 1;
    }
    let mut counts: Vec<_> = counts.into_iter().collect();
    counts.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    let counts = counts.into_iter().map(|(surface, count)| match count {
        1 => surface.to_owned(),
        count => format!("{surface} x{count}"),
    });
    let counts: Vec<_> = counts.collect();
    if counts.is_empty() {
        return String::new();
    }
    let starts = entries
        .iter()
        .filter_map(|entry| number(entry.get("started_at")));
    let oldest = starts
        .filter(|started| *started != 0.0)
        .min_by(f64::total_cmp);
    let oldest = oldest.map(|started| format!(", oldest {} ago", age(seconds() - started)));
    format!(
        " Held by: {}{}.",
        counts.join(", "),
        oldest.unwrap_or_default()
    )
}

/// `1m`, `2h` or `1h30m`.
fn age(seconds: f64) -> String {
    let minutes = Duration::try_from_secs_f64(seconds).map_or(0, |age| age.as_secs() / 60);
    match (minutes / 60, minutes % 60) {
        (0, minutes) => format!("{minutes}m"),
        (hours, 0) => format!("{hours}h"),
        (hours, minutes) => format!("{hours}h{minutes}m"),
    }
}

/// `tests/gateway/hermes/active_sessions.json` has the answers of Hermes v1.0.8, which `test-kit/active_sessions_oracle.py`
/// makes. The task asked for the same limit as in Hermes, over all programs and chat apps.
#[cfg(test)]
mod tests {
    use std::{
        process::{Child, Command},
        sync::LazyLock,
    };

    use regex::{Captures, Regex};
    use tempfile::TempDir;
    use tokio::runtime::Runtime;

    use super::*;
    use crate::gateway::{capture_logs, config::Config};

    mod brand {
        include!("../../tests/common/mod.rs");
    }

    static SAVED: LazyLock<Value> = LazyLock::new(|| {
        let saved = include_str!("../../tests/gateway/hermes/active_sessions.json");
        brand::apply_json(serde_json::from_str(saved).unwrap())
    });

    fn cases(part: &str) -> &'static Vec<Value> {
        SAVED[part].as_array().unwrap()
    }

    /// The lines as the oracle writes them.
    fn lines(logged: &str) -> Vec<String> {
        let line = |line: &str| {
            let (_, line) = line.trim_start().split_once(' ').unwrap();
            line.trim_start().replacen("WARN ", "WARNING ", 1)
        };
        logged.lines().map(line).collect()
    }

    #[test]
    fn the_limit_is_the_one_of_hermes() {
        let runtime = Runtime::new().unwrap();
        for case in cases("limits") {
            let home = TempDir::new().unwrap();
            let text = case["config"].as_str().unwrap();
            fs::write(home.path().join("config.yaml"), text).unwrap();
            let config = runtime.block_on(Config::read(home.path())).unwrap();
            let (most, logged) = capture_logs(|| config.most_sessions());
            let found = json!({"most": most, "log": lines(&logged)});
            let expected = json!({"most": case["most"], "log": case["log"]});
            assert_eq!(found, expected, "{}", case["name"]);
        }
    }

    /// A program that runs until the test ends.
    struct Other(Child);

    impl Other {
        /// Linux gives a start in steps of 1/100 second. `Words` tells the two programs apart by their starts, so this one
        /// needs another start than the test.
        fn new() -> Self {
            loop {
                let other = Self(Command::new("sleep").arg("600").spawn().unwrap());
                if Some(other.start()) != own_start() {
                    return other;
                }
            }
        }

        fn start(&self) -> f64 {
            let stat = process_stat(&self.0.id().to_string()).unwrap();
            stat.created().unwrap()
        }
    }

    impl Drop for Other {
        fn drop(&mut self) {
            self.0.kill().unwrap();
            self.0.wait().unwrap();
        }
    }

    /// The words that stand for what is different in each run.
    struct Words {
        began: f64,
        known: Vec<(&'static str, String)>,
        ages: HashSet<(String, String)>,
    }

    impl Words {
        fn new(other: &Other) -> Self {
            let mut dead = Command::new("true").spawn().unwrap();
            dead.wait().unwrap();
            Self {
                began: seconds(),
                known: vec![
                    ("OWN_START", format!("{:?}", own_start().unwrap())),
                    ("OTHER_START", format!("{:?}", other.start())),
                    ("OWN", std::process::id().to_string()),
                    ("OTHER", other.0.id().to_string()),
                    ("DEAD", dead.id().to_string()),
                ],
                ages: HashSet::new(),
            }
        }

        fn with_numbers(&mut self, text: &str) -> String {
            let ago = Regex::new(r"\bAGO_(\d+)\b").unwrap();
            let mut ages = HashSet::new();
            let text = ago.replace_all(text, |found: &Captures<'_>| {
                let time = format!("{:?}", seconds() - found[1].parse::<f64>().unwrap());
                ages.insert((time.clone(), found[0].to_owned()));
                time
            });
            self.ages.extend(ages);
            let word = Regex::new(r"\b(OWN_START|OWN|OTHER_START|OTHER|DEAD)\b").unwrap();
            let number = |found: &Captures<'_>| {
                let known = self.known.iter().find(|(word, _)| *word == &found[1]);
                known.unwrap().1.clone()
            };
            word.replace_all(&text, number).into_owned()
        }

        fn of_number(&self, number: &str) -> String {
            let known = self.known.iter().find(|(_, known)| known == number);
            known.map_or(number, |(word, _)| word).to_owned()
        }

        fn to_words(&self, text: &str) -> String {
            let numbers = r#""(started_at|updated_at|pid|process_start_time)": ("?)([0-9.]+)("?)"#;
            let numbers = Regex::new(numbers).unwrap();
            let text = numbers.replace_all(text, |found: &Captures<'_>| {
                let (name, number) = (&found[1], &found[3]);
                if !name.ends_with("_at") {
                    let word = self.of_number(number);
                    return format!(r#""{name}": {}{word}{}"#, &found[2], &found[4]);
                }
                let age = self.ages.iter().find(|(time, _)| time == number);
                let is_now = number.parse::<f64>().unwrap() >= self.began;
                let word = age.map(|(_, word)| &**word).or(is_now.then_some("NOW"));
                format!(r#""{name}": {}"#, word.unwrap_or(number))
            });
            let lease = Regex::new(r#""lease_id": "[0-9a-f]{32}""#).unwrap();
            let text = lease.replace_all(&text, r#""lease_id": "LEASE""#);
            text.into_owned()
        }
    }

    fn rights(path: &Path) -> Option<String> {
        let mode = fs::metadata(path).ok()?.mode() & 0o7777;
        Some(format!("{mode:o}"))
    }

    fn claim(route: &str) -> Claim {
        Claim {
            route: route.to_owned(),
            platform: "telegram".to_owned(),
            chat_id: "1".to_owned(),
            user_id: "1".to_owned(),
        }
    }

    #[test]
    fn the_file_of_the_turns_is_the_one_of_hermes() {
        let other = Other::new();
        let mut words = Words::new(&other);
        let pid = Regex::new(r"\bpid=(\d+)").unwrap();
        for case in cases("claims") {
            let home = TempDir::new().unwrap();
            let registry = Registry::new(home.path());
            let folder = registry.file.parent().unwrap();
            if let Some(before) = case["before"].as_str() {
                fs::create_dir(folder).unwrap();
                fs::write(&registry.file, words.with_numbers(before)).unwrap();
                let mode = case["mode"].as_str().unwrap_or("644");
                let mode = u32::from_str_radix(mode, 8).unwrap();
                fs::set_permissions(&registry.file, Permissions::from_mode(mode)).unwrap();
            }
            let most = case["most"].as_u64();
            let most = most.map(|most| usize::try_from(most).unwrap());
            let mut leases = Vec::new();
            for step in case["steps"].as_array().unwrap() {
                let text = |name: &str| step[name].as_str().unwrap_or_default().to_owned();
                let work = || {
                    if let Some(place) = step["ends"].as_u64() {
                        let place: &Option<(String, String)> =
                            &leases[usize::try_from(place).unwrap()];
                        let (route, lease) = place.as_ref().unwrap();
                        registry.release(route, lease).unwrap();
                    } else if step["writes"].is_string() {
                        fs::write(&registry.file, words.with_numbers(&text("writes"))).unwrap();
                    } else {
                        let claim = Claim {
                            chat_id: text("chat"),
                            user_id: text("user"),
                            ..claim(&text("route"))
                        };
                        return Some(registry.acquire(&claim, most).unwrap());
                    }
                    None
                };
                let (answer, logged) = capture_logs(work);
                let (lease, refusal) = match answer {
                    Some(Ok(lease)) => (Some((text("route"), lease)), None),
                    Some(Err(refusal)) => (None, Some(refusal)),
                    None => (None, None),
                };
                leases.push(lease);
                let shown = home.path().display().to_string();
                let after = fs::read_to_string(&registry.file).ok();
                let with_words = |line: String| {
                    let named =
                        |found: &Captures<'_>| format!("pid={}", words.of_number(&found[1]));
                    pid.replace_all(&line, named).into_owned()
                };
                let found = json!({
                    "refusal": refusal.map(|refusal| refusal.replace(&shown, "HOME")),
                    "after": after.map(|after| words.to_words(&after)),
                    "rights": [rights(&registry.file), rights(folder)],
                    "log": lines(&logged).into_iter().map(with_words).collect::<Vec<_>>(),
                });
                for name in ["refusal", "after", "rights", "log"] {
                    assert_eq!(
                        found[name], step[name],
                        "{}: {name} of {step}",
                        case["name"]
                    );
                }
            }
        }
    }

    /// Hermes: `tests/gateway/test_active_lease_release_off_loop.py` and `test_active_lease_release_order.py`.
    #[tokio::test]
    async fn an_ended_turn_gives_its_place_free_at_once() {
        let home = TempDir::new().unwrap();
        let active = Arc::new(ActiveSessions::new(home.path(), Some(1)));
        let first = active.claim(claim("one")).await.ok().unwrap();
        let refusal = "ferrmes is at the active session limit (1/1). Try again when another session finishes.";
        assert_eq!(active.refusal("two").as_deref(), Some(refusal));
        assert_eq!(active.refusal("one"), None);
        let refused = active.claim(claim("two")).await.err();
        assert_eq!(refused.as_deref(), Some(refusal));
        // Another program holds the file, so the end of the first turn cannot get into it.
        let lock = active.registry.lock().unwrap();
        drop(first);
        assert_eq!(active.refusal("two"), None);
        assert_eq!(active.registry.running("two").unwrap().1.len(), 0);
        drop(lock);
        let second = active.claim(claim("two")).await.ok().unwrap();
        assert!(second.lease.is_some());
        let entries = active.registry.read().unwrap();
        let routes: Vec<_> = entries
            .iter()
            .map(|entry| text(entry, "session_id"))
            .collect();
        assert_eq!(routes, ["two"]);
    }

    /// Hermes: `_claim_active_session_slot` in `gateway/run_busy.py` runs the turn when the file has an error.
    #[tokio::test]
    async fn a_turn_runs_without_the_file() {
        let home = TempDir::new().unwrap();
        fs::write(home.path().join("runtime"), "").unwrap();
        let active = Arc::new(ActiveSessions::new(home.path(), Some(1)));
        let first = active.claim(claim("one")).await.ok().unwrap();
        assert!(first.lease.is_none());
        assert!(active.claim(claim("two")).await.is_err());
        drop(first);
        assert!(active.claim(claim("two")).await.is_ok());
    }
}
