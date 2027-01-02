//! The pairing store: a person whom nobody allowed gets a code, and the owner of the bot approves it.
//!
//! Ported from `gateway/pairing.py` of Hermes Agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE). Both programs use the
//! same files, so the names, the fields and the locks are a contract.

use std::{
    collections::{BTreeSet, HashMap},
    fs::{self, File, Metadata, TryLockError},
    io::{self, Read as _, Write as _},
    os::unix::fs::MetadataExt as _,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use ferrmes_channels::{
    Platform, WhatsAppPeople, legacy_or, normalize_profile, publish_private, remove_env_value,
    save_env_value, whatsapp_id,
};
use ferrmes_types::{Json, JsonObject};
use sha2::{Digest as _, Sha256};
use tracing::warn;

use super::{strip, variables::Variables};
use crate::gateway::disk::managed_dir;

const LOG: &str = "gateway.pairing";

/// Without 0, O, 1 and I, which look the same. The number of signs divides 256, so each one is as likely as another.
const ALPHABET: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
const CODE_LENGTH: usize = 8;
const CODE_TTL_SECONDS: f64 = 3600.0;
const RATE_LIMIT_SECONDS: f64 = 600.0;
const LOCKOUT_SECONDS: i32 = 3600;
const MAX_PENDING_PER_PLATFORM: usize = 3;
const MAX_FAILED_ATTEMPTS: i64 = 5;
const DECLINE_DEDUPE_SECONDS: f64 = 24.0 * 3600.0;
const LOCK_TIMEOUT: Duration = Duration::from_secs(10);
/// A file that changed less than this ago can change again with the same time, so its content counts too.
const RACY_TIME: Duration = Duration::from_secs(2);

type Variable = dyn Fn(&str) -> Option<String> + Send + Sync;
type People = dyn Fn() -> Option<WhatsAppPeople> + Send + Sync;

#[derive(Debug, thiserror::Error)]
pub(crate) enum PairingError {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error("Timed out waiting for the pairing store lock ({folder}){hint}", folder = .folder.display())]
    Locked { folder: PathBuf, hint: String },
    #[error("{0}")]
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "a gateway of ferrmes serves only its own profile, and the tests hold the rule for the others"
        )
    )]
    Profile(String),
}

/// The person whose request the owner approved.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Approved {
    pub(crate) user_id: String,
    pub(crate) user_name: String,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct PendingRequest {
    pub(crate) platform: String,
    /// Empty for a request of a Hermes that saved the code as it is.
    pub(crate) request_id: String,
    pub(crate) user_id: String,
    pub(crate) user_name: String,
    pub(crate) age_minutes: i64,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ApprovedUser {
    pub(crate) platform: String,
    pub(crate) user_id: String,
    pub(crate) user_name: String,
}

/// The codes and the approved people of one profile. Its functions read and write files and can wait for a lock.
pub(crate) struct PairingStore {
    folder: PathBuf,
    home: PathBuf,
    /// The variables of the profile as they are now.
    variable: Box<Variable>,
    /// Who is who for the bot that runs. `None`: a command asks, and it reads the usual folder.
    people: Option<Box<People>>,
    /// Each change holds this one after the lock of the file. [`PairingStore::is_approved`] takes only this one, so a
    /// message never waits for another program.
    approved: Mutex<HashMap<String, (Version, Arc<JsonObject>)>>,
}

/// What shows that a file is still the same.
#[derive(PartialEq, Eq)]
struct Version {
    signs: [i128; 5],
    content: Option<[u8; 32]>,
}

struct Locked<'a> {
    file: File,
    _approved: MutexGuard<'a, HashMap<String, (Version, Arc<JsonObject>)>>,
}

impl Drop for Locked<'_> {
    fn drop(&mut self) {
        self.file.set_len(0).ok();
    }
}

impl PairingStore {
    /// Opens the store of a home, and puts the files of an older and a newer place together.
    pub(crate) fn open(
        home: &Path,
        variable: impl Fn(&str) -> Option<String> + Send + Sync + 'static,
    ) -> Result<Self, PairingError> {
        let folder = legacy_or(home, "pairing", "platforms/pairing");
        fs::create_dir_all(&folder)?;
        let store = Self {
            folder,
            home: home.to_owned(),
            variable: Box::new(variable),
            people: None,
            approved: Mutex::default(),
        };
        store.merge_other_folder()?;
        Ok(store)
    }

    /// The store of a running bot, which can keep its session in a folder of its own.
    pub(crate) fn with_people(
        mut self,
        people: impl Fn() -> Option<WhatsAppPeople> + Send + Sync + 'static,
    ) -> Self {
        self.people = Some(Box::new(people));
        self
    }

    /// The store as a command sees it: with the variables of the home at this moment.
    pub(crate) fn of_command(home: &Path) -> Result<Self, PairingError> {
        let process = Variables::of_process();
        let variables = Variables::start(home, managed_dir().as_deref(), &process)?;
        Self::open(home, move |name| variables.value(name).map(str::to_owned))
    }

    /// Opens the store of a profile by its name. `root` is the home of the default profile.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "a gateway of ferrmes serves only its own profile, and the tests hold the rule for the others"
        )
    )]
    pub(crate) fn of_profile(
        root: &Path,
        name: &str,
        variable: impl Fn(&str) -> Option<String> + Send + Sync + 'static,
    ) -> Result<Self, PairingError> {
        let name = normalize_profile(name).map_err(PairingError::Profile)?;
        if name == "default" {
            Self::open(root, variable)
        } else {
            Self::open(&root.join("profiles").join(name), variable)
        }
    }

    fn merge_other_folder(&self) -> io::Result<()> {
        let real = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_owned());
        let old = self.home.join("pairing");
        let other = if real(&self.folder) == real(&old) {
            self.home.join("platforms/pairing")
        } else {
            old
        };
        if !other.exists() || real(&self.folder) == real(&other) {
            return Ok(());
        }
        for entry in fs::read_dir(&other)? {
            let path = entry?.path();
            if path.extension().is_none_or(|kind| kind != "json") || !path.is_file() {
                continue;
            }
            let found = load(&path);
            let Some(name) = path.file_name().filter(|_| !found.is_empty()) else {
                continue;
            };
            let ours = self.folder.join(name);
            let current = load(&ours);
            let is_new = found.iter().any(|(key, _)| get(&current, key).is_none());
            if is_new {
                let mut merged = found;
                for (key, value) in current.iter() {
                    merged = with(&merged, key, value.clone());
                }
                save(&ours, &merged)?;
            }
        }
        Ok(())
    }

    fn pending_path(&self, platform: &str) -> PathBuf {
        self.folder.join(format!("{platform}-pending.json"))
    }

    fn approved_path(&self, platform: &str) -> PathBuf {
        self.folder.join(format!("{platform}-approved.json"))
    }

    fn limits_path(&self) -> PathBuf {
        self.folder.join("_rate_limits.json")
    }

    fn declined_path(&self) -> PathBuf {
        self.folder.join("_declined.json")
    }

    /// Keeps other programs and other stores of this folder out. The lock of the file comes first: a store that waits
    /// for it must not stop [`PairingStore::is_approved`].
    fn locked(&self) -> Result<Locked<'_>, PairingError> {
        let path = self.folder.join(".lock");
        ferrmes_storage::make_profile_dir(&self.folder, Some(&self.home))
            .map_err(io::Error::other)?;
        let opened = File::options()
            .read(true)
            .append(true)
            .create(true)
            .open(&path);
        let mut file = match opened {
            // Another account made it. The lock needs no right to write.
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied && path.exists() => {
                File::open(&path)?
            }
            opened => opened?,
        };
        let start = Instant::now();
        loop {
            match file.try_lock() {
                Ok(()) => break,
                Err(TryLockError::Error(error)) => return Err(error.into()),
                Err(TryLockError::WouldBlock) if start.elapsed() >= LOCK_TIMEOUT => {
                    return Err(PairingError::Locked {
                        folder: self.folder.clone(),
                        hint: holder_hint(&path),
                    });
                }
                Err(TryLockError::WouldBlock) => thread::sleep(Duration::from_millis(50)),
            }
        }
        if file.set_len(0).is_ok() {
            writeln!(file, "{}", std::process::id()).ok();
        }
        Ok(Locked {
            file,
            _approved: self.approved.lock().unwrap_or_else(PoisonError::into_inner),
        })
    }

    fn id_of(platform: &str, user: &str) -> String {
        let user = strip(user);
        if has_whatsapp_ids(platform) {
            let id = whatsapp_id(user);
            if !id.is_empty() {
                return id;
            }
        }
        user.to_owned()
    }

    /// Every id of the same person.
    fn aliases(&self, platform: &str, user: &str) -> BTreeSet<String> {
        let user = strip(user);
        let mut ids = BTreeSet::new();
        if user.is_empty() {
            return ids;
        }
        ids.insert(user.to_owned());
        ids.insert(Self::id_of(platform, user));
        if has_whatsapp_ids(platform) {
            let people = self.people.as_ref().and_then(|people| people());
            let people = people.unwrap_or_else(|| WhatsAppPeople::of_home(&self.home));
            ids.extend(people.aliases(user));
        }
        ids
    }

    fn is_same(&self, platform: &str, ids: &BTreeSet<String>, other: &str) -> bool {
        !ids.is_disjoint(&self.aliases(platform, other))
    }

    /// Whether the owner approved this person.
    pub(crate) fn is_approved(&self, platform: &str, user: &str) -> bool {
        let approved = self.load_approved(platform);
        let ids = self.aliases(platform, user);
        approved
            .iter()
            .any(|(id, _)| self.is_same(platform, &ids, &id.to_string_lossy()))
    }

    /// It opens the file each time, so a file that nobody can read any more approves nobody.
    fn load_approved(&self, platform: &str) -> Arc<JsonObject> {
        let path = self.approved_path(platform);
        let mut cache = self.approved.lock().unwrap_or_else(PoisonError::into_inner);
        let read = || -> io::Result<Option<(Version, Arc<JsonObject>)>> {
            let mut file = File::open(&path)?;
            let version = Version::of(&path, &file.metadata()?);
            if cache.get(platform).is_some_and(|(old, _)| *old == version) {
                return Ok(None);
            }
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes)?;
            let json = Json::parse_bytes(&bytes).map_err(io::Error::other)?;
            Ok(Some((
                version,
                Arc::new(json.to_object().unwrap_or_default()),
            )))
        };
        match read() {
            Ok(Some(entry)) => {
                cache.insert(platform.to_owned(), entry);
            }
            Ok(None) => {}
            Err(_) => {
                cache.remove(platform);
                return Arc::new(load(&path));
            }
        }
        cache
            .get(platform)
            .map_or_default(|(_, users)| Arc::clone(users))
    }

    pub(crate) fn list_approved(&self) -> io::Result<Vec<ApprovedUser>> {
        let mut users = Vec::new();
        for platform in self.platforms("approved")? {
            for (id, info) in load(&self.approved_path(&platform)).iter() {
                users.push(ApprovedUser {
                    platform: platform.clone(),
                    user_id: id.to_string_lossy().into_owned(),
                    user_name: field(info, "user_name"),
                });
            }
        }
        Ok(users)
    }

    fn approve_user(&self, platform: &str, user: &str, name: Json) -> io::Result<()> {
        let path = self.approved_path(platform);
        let id = Self::id_of(platform, user);
        let ids = self.aliases(platform, &id);
        let others = without(&load(&path), |known, _| {
            self.is_same(platform, &ids, &known.to_string_lossy())
        });
        let info = object([("user_name", name), ("approved_at", now().into())]);
        save(&path, &with(&others, id.as_str().as_ref(), info))?;
        self.add_to_allowlist(platform, &id);
        Ok(())
    }

    /// Takes the approval of a person away, and also the codes that this person still has. It says if the person was
    /// approved.
    pub(crate) fn revoke(&self, platform: &str, user: &str) -> Result<bool, PairingError> {
        let path = self.approved_path(platform);
        let _locked = self.locked()?;
        let approved = load(&path);
        let count = approved.iter().count();
        let ids = self.aliases(platform, user);
        let kept = without(&approved, |id, _| {
            self.is_same(platform, &ids, &id.to_string_lossy())
        });
        if kept.iter().count() == count {
            return Ok(false);
        }
        // The codes go first. If that write fails, the person is still in the list, and the owner can try again.
        let pending_path = self.pending_path(platform);
        if let Some(pending) = load_strict(&pending_path) {
            let count = pending.iter().count();
            let others = without(&pending, |_, entry| {
                self.is_same(platform, &ids, &field(entry, "user_id"))
            });
            if others.iter().count() != count {
                save(&pending_path, &others)?;
            }
        } else {
            // One of these codes can be for this person, and it would work again when the file can be read.
            warn!(target: LOG, "Revoking {user} on {platform}: {} is unreadable; discarding all pending codes", pending_path.display());
            save(&pending_path, &JsonObject::default())?;
        }
        save(&path, &kept)?;
        self.remove_from_allowlist(platform, user);
        Ok(true)
    }

    /// Makes a code for a person. `None` if the person asked a short time ago, if the platform has enough open requests,
    /// or if it is locked. Only a hash of the code is saved.
    pub(crate) fn generate_code(
        &self,
        platform: &str,
        user: &str,
        name: &str,
    ) -> Result<Option<String>, PairingError> {
        let _locked = self.locked()?;
        let pending = self.live_pending(platform)?;
        let limits = load(&self.limits_path());
        let is_too_soon = self.is_too_soon(&limits, platform, user);
        if is_locked_out(&limits, platform)
            || is_too_soon
            || pending.iter().count() >= MAX_PENDING_PER_PLATFORM
        {
            return Ok(None);
        }
        let code: String = random::<CODE_LENGTH>()?
            .map(|byte| char::from(ALPHABET[usize::from(byte) % ALPHABET.len()]))
            .into_iter()
            .collect();
        let salt = random::<16>()?;
        let entry = object([
            ("hash", hash(&code, &salt).as_str().into()),
            ("salt", hex(&salt).as_str().into()),
            ("user_id", Self::id_of(platform, user).as_str().into()),
            ("user_name", name.into()),
            ("created_at", now().into()),
        ]);
        let id = hex(&random::<8>()?);
        save(
            &self.pending_path(platform),
            &with(&pending, id.as_str().as_ref(), entry),
        )?;
        self.save_rate_limit(limits, platform, user)?;
        Ok(Some(code))
    }

    fn is_too_soon(&self, limits: &JsonObject, platform: &str, user: &str) -> bool {
        self.aliases(platform, user).iter().any(|id| {
            let last = number(limits, &format!("{platform}:{id}"));
            now() - last < RATE_LIMIT_SECONDS
        })
    }

    fn save_rate_limit(
        &self,
        mut limits: JsonObject,
        platform: &str,
        user: &str,
    ) -> io::Result<()> {
        let time = now();
        for id in self.aliases(platform, user) {
            limits.insert(&format!("{platform}:{id}"), time.into());
        }
        save(&self.limits_path(), &limits)
    }

    /// Whether the person got an answer about a code a short time ago.
    pub(crate) fn is_rate_limited(&self, platform: &str, user: &str) -> bool {
        self.is_too_soon(&load(&self.limits_path()), platform, user)
    }

    /// Notes that the person got an answer without a code, so more messages get none.
    pub(crate) fn record_rate_limit(&self, platform: &str, user: &str) -> Result<(), PairingError> {
        let _locked = self.locked()?;
        self.save_rate_limit(load(&self.limits_path()), platform, user)?;
        Ok(())
    }

    /// Approves the person with this code. `None` if no request has the code, and also while the platform is locked:
    /// [`PairingStore::lockout_seconds`] tells which.
    pub(crate) fn approve_code(
        &self,
        platform: &str,
        code: &str,
    ) -> Result<Option<Approved>, PairingError> {
        let _locked = self.locked()?;
        let pending = self.live_pending(platform)?;
        // A chat app can show the code with space in it.
        let code: String = code
            .to_uppercase()
            .chars()
            .filter(|sign| !strip(sign.encode_utf8(&mut [0; 4])).is_empty())
            .collect();
        if is_locked_out(&load(&self.limits_path()), platform) {
            return Ok(None);
        }
        let found = pending.iter().find_map(|(id, entry)| {
            let salt = unhex(&entry.get("salt")?.to_text()?.to_string_lossy())?;
            let saved = entry.get("hash")?.to_text()?;
            is_equal(&hash(&code, &salt), &saved.to_string_lossy())
                .then(|| (id.to_owned(), entry.clone()))
        });
        if let Some((id, entry)) = found {
            return self.finish(platform, &pending, &id, &entry).map(Some);
        }
        self.record_failure(platform)?;
        Ok(None)
    }

    /// Whether a word has the form of a request id. A code has another length.
    pub(crate) fn is_request_id(word: &str) -> bool {
        let word = strip(word);
        word.len() == 16 && word.bytes().all(|sign| sign.is_ascii_hexdigit())
    }

    /// Approves a request by its id from the list. Only the owner can see the id, so a wrong one is an old one: it does
    /// not count as a failure, and a locked platform takes it.
    pub(crate) fn approve_request(
        &self,
        platform: &str,
        id: &str,
    ) -> Result<Option<Approved>, PairingError> {
        let _locked = self.locked()?;
        let pending = self.live_pending(platform)?;
        let wanted = strip(id).to_lowercase();
        if wanted.is_empty() {
            return Ok(None);
        }
        let found = pending.iter().find_map(|(id, entry)| {
            let is_modern = entry.get("salt").is_some() && entry.get("hash").is_some();
            (is_modern && is_equal(&id.to_string_lossy().to_lowercase(), &wanted))
                .then(|| (id.to_owned(), entry.clone()))
        });
        let Some((id, entry)) = found else {
            return Ok(None);
        };
        self.finish(platform, &pending, &id, &entry).map(Some)
    }

    fn finish(
        &self,
        platform: &str,
        pending: &JsonObject,
        id: &ferrmes_types::Wtf8,
        entry: &Json,
    ) -> Result<Approved, PairingError> {
        save(
            &self.pending_path(platform),
            &without(pending, |known, _| known == id),
        )?;
        self.reset_failures(platform)?;
        let user_id = field(entry, "user_id");
        let name = entry.get("user_name").unwrap_or_else(|| "".into());
        self.approve_user(platform, &user_id, name)?;
        Ok(Approved {
            user_id,
            user_name: field(entry, "user_name"),
        })
    }

    pub(crate) fn list_pending(&self) -> Result<Vec<PendingRequest>, PairingError> {
        let _locked = self.locked()?;
        let mut requests = Vec::new();
        for platform in self.platforms("pending")? {
            for (id, entry) in self.live_pending(&platform)?.iter() {
                let Some(created) = created_at(entry) else {
                    continue;
                };
                let is_text = |name| {
                    entry
                        .get(name)
                        .is_some_and(|value| value.to_text().is_some())
                };
                let is_modern = is_text("hash") && is_text("salt");
                requests.push(PendingRequest {
                    platform: platform.clone(),
                    request_id: if is_modern {
                        id.to_string_lossy().into_owned()
                    } else {
                        String::new()
                    },
                    user_id: field(entry, "user_id"),
                    user_name: field(entry, "user_name"),
                    age_minutes: whole((now() - created) / 60.0),
                });
            }
        }
        Ok(requests)
    }

    /// Removes all open requests, and says how many there were.
    pub(crate) fn clear_pending(&self) -> Result<usize, PairingError> {
        let _locked = self.locked()?;
        let mut count = 0;
        for platform in self.platforms("pending")? {
            let path = self.pending_path(&platform);
            count += load(&path).iter().count();
            save(&path, &JsonObject::default())?;
        }
        Ok(count)
    }

    /// The open requests that are not too old. The old ones leave the file, and so do those without a time.
    fn live_pending(&self, platform: &str) -> io::Result<JsonObject> {
        let path = self.pending_path(platform);
        let pending = load(&path);
        let count = pending.iter().count();
        let time = now();
        let live = without(&pending, |_, entry| {
            created_at(entry).is_none_or(|created| {
                let age = time - created;
                age.is_nan() || age > CODE_TTL_SECONDS
            })
        });
        if live.iter().count() != count {
            save(&path, &live)?;
        }
        Ok(live)
    }

    /// How long the platform still takes no code. `None` if it is not locked.
    pub(crate) fn lockout_seconds(&self, platform: &str) -> Option<i64> {
        let limits = load(&self.limits_path());
        is_locked_out(&limits, platform)
            .then(|| whole(number(&limits, &format!("_lockout:{platform}")) - now()).max(0))
    }

    fn record_failure(&self, platform: &str) -> io::Result<()> {
        let mut limits = load(&self.limits_path());
        let name = format!("_failures:{platform}");
        let count = limits.get(&name).and_then(Json::to_i64).unwrap_or(0) + 1;
        if count >= MAX_FAILED_ATTEMPTS {
            let end = now() + f64::from(LOCKOUT_SECONDS);
            limits.insert(&name, 0.into());
            limits.insert(&format!("_lockout:{platform}"), end.into());
            println!(
                "[pairing] Platform {platform} locked out for {LOCKOUT_SECONDS}s after {MAX_FAILED_ATTEMPTS} failed attempts"
            );
        } else {
            limits.insert(&name, count.into());
        }
        save(&self.limits_path(), &limits)
    }

    /// Only failures in a row lock a platform.
    fn reset_failures(&self, platform: &str) -> io::Result<()> {
        let mut limits = load(&self.limits_path());
        let name = format!("_failures:{platform}");
        if number(&limits, &name) == 0.0 {
            return Ok(());
        }
        limits.insert(&name, 0.into());
        save(&self.limits_path(), &limits)
    }

    /// Whether this person got the polite refusal in the last day.
    pub(crate) fn has_recent_decline(&self, platform: &str, user: &str) -> bool {
        let stamps = load(&self.declined_path());
        self.aliases(platform, user).iter().any(|id| {
            stamps
                .get(&format!("{platform}:{id}"))
                .is_some_and(is_recent_decline)
        })
    }

    /// Notes the polite refusal. The caller does this before it sends, so a failure to send cannot repeat it for each
    /// message.
    pub(crate) fn record_decline(&self, platform: &str, user: &str) -> Result<(), PairingError> {
        let _locked = self.locked()?;
        let path = self.declined_path();
        let mut stamps = without(&load(&path), |_, stamp| !is_recent_decline(stamp));
        let time = now();
        for id in self.aliases(platform, user) {
            stamps.insert(&format!("{platform}:{id}"), time.into());
        }
        save(&path, &stamps)?;
        Ok(())
    }

    fn platforms(&self, kind: &str) -> io::Result<Vec<String>> {
        let tail = format!("-{kind}.json");
        let mut platforms = Vec::new();
        for entry in fs::read_dir(&self.folder)? {
            let name = entry?.file_name();
            if let Some(platform) = name.to_string_lossy().strip_suffix(&tail)
                && !platform.starts_with('_')
            {
                platforms.push(platform.to_owned());
            }
        }
        Ok(platforms)
    }

    /// The allowlist of the platform, if the owner has one. Without one the store is the only record: a new list would
    /// lock everybody else out.
    fn allowlist(&self, platform: &str) -> Option<(String, Vec<String>)> {
        let name = allowlist_variable(platform)?;
        let list = (self.variable)(&name)?;
        if strip(&list).is_empty() {
            return None;
        }
        let ids = list.split(',').map(strip).filter(|id| !id.is_empty());
        let ids = ids.map(str::to_owned).collect();
        Some((name, ids))
    }

    fn add_to_allowlist(&self, platform: &str, user: &str) {
        let Some((name, mut ids)) = self.allowlist(platform) else {
            return;
        };
        if !ids.iter().any(|id| id == "*" || id == user) {
            ids.push(user.to_owned());
            self.write_allowlist(&name, &ids);
        }
    }

    fn remove_from_allowlist(&self, platform: &str, user: &str) {
        let Some((name, mut ids)) = self.allowlist(platform) else {
            return;
        };
        let count = ids.len();
        let user = self.aliases(platform, user);
        ids.retain(|id| id == "*" || !self.is_same(platform, &user, id));
        if ids.len() != count {
            self.write_allowlist(&name, &ids);
        }
    }

    /// A failure has no effect on the approval: the store has it too.
    fn write_allowlist(&self, name: &str, ids: &[String]) {
        if ids.is_empty() {
            remove_env_value(&self.home, name).ok();
        } else {
            save_env_value(&self.home, name, &ids.join(",")).ok();
        }
    }
}

impl Version {
    fn of(path: &Path, meta: &Metadata) -> Self {
        let nanoseconds =
            |seconds: i64, part: i64| i128::from(seconds) * 1_000_000_000 + i128::from(part);
        let modified = nanoseconds(meta.mtime(), meta.mtime_nsec());
        let changed = nanoseconds(meta.ctime(), meta.ctime_nsec());
        let is_racy = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()
            .and_then(|time| i128::try_from(time.as_nanos()).ok())
            .is_none_or(|time| {
                time - modified.max(changed) < i128::from(RACY_TIME.as_secs()) * 1_000_000_000
            });
        Self {
            signs: [
                meta.dev().into(),
                modified,
                meta.size().into(),
                meta.ino().into(),
                changed,
            ],
            content: is_racy
                .then(|| fs::read(path).ok())
                .flatten()
                .map(|bytes| Sha256::digest(bytes).into()),
        }
    }
}

/// The variable with the allowed people of a platform. A platform that is no chat app has none.
pub(crate) fn allowlist_variable(platform: &str) -> Option<String> {
    let platform = Platform::from_name(platform)?;
    let has_none = matches!(
        platform,
        Platform::ApiServer
            | Platform::Local
            | Platform::MsGraphWebhook
            | Platform::Raft
            | Platform::Relay
            | Platform::Webhook
    );
    (!has_none).then(|| format!("{}_ALLOWED_USERS", platform.as_str().to_uppercase()))
}

fn has_whatsapp_ids(platform: &str) -> bool {
    matches!(
        Platform::from_name(platform),
        Some(Platform::WhatsApp | Platform::WhatsAppBusiness)
    )
}

fn holder_hint(lock: &Path) -> String {
    let holder = fs::read_to_string(lock).ok();
    let holder = holder.and_then(|text| text.split_whitespace().next()?.parse::<i32>().ok());
    let is_live = |pid: i32| {
        rustix::process::Pid::from_raw(pid).is_some_and(|process| {
            rustix::process::test_kill_process(process) != Err(rustix::io::Errno::SRCH)
        })
    };
    let own = i32::try_from(std::process::id()).ok();
    match holder {
        Some(pid) if pid > 0 && Some(pid) != own && is_live(pid) => {
            format!("; another ferrmes process (pid {pid}) probably still holds it")
        }
        _ => String::new(),
    }
}

/// A file that is missing or wrong is the same as an empty one.
fn load(path: &Path) -> JsonObject {
    match fs::read(path) {
        Ok(bytes) => parse(&bytes).unwrap_or_default(),
        Err(error) => {
            if error.kind() == io::ErrorKind::PermissionDenied && path.exists() {
                warn_unreadable(path, &error);
            }
            JsonObject::default()
        }
    }
}

/// `None` if the file is there but nobody can read what it has.
fn load_strict(path: &Path) -> Option<JsonObject> {
    match fs::read(path) {
        Ok(bytes) => parse(&bytes),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Some(JsonObject::default()),
        Err(_) => None,
    }
}

fn parse(bytes: &[u8]) -> Option<JsonObject> {
    Json::parse_bytes(bytes).ok()?.to_object()
}

/// In a container, `docker exec` writes the file as root, and the gateway of another account cannot read it.
fn warn_unreadable(path: &Path, error: &io::Error) {
    let owner = path.metadata().map_or_else(
        |_| "<stat failed>".to_owned(),
        |meta| format!("owner_uid={} mode={:04o}", meta.uid(), meta.mode() & 0o7777),
    );
    let path = path.display();
    warn!(
        target: LOG,
        "Pairing file {path} exists but is not readable as uid={} ({owner}; [Errno {}] Permission denied: '{path}'). \
         If you ran `docker exec <container> hermes pairing approve ...` as root, \
         re-run with `docker exec -u hermes <container> ...` and \
         chown the existing file to the hermes user, or restart the \
         container so the entrypoint can fix ownership.",
        rustix::process::geteuid().as_raw(),
        error.raw_os_error().unwrap_or_default(),
    );
}

fn save(path: &Path, data: &JsonObject) -> io::Result<()> {
    publish_private(path, Json::from(data).to_pretty_text().as_bytes())
}

fn object<const N: usize>(fields: [(&str, Json); N]) -> Json {
    let mut object = JsonObject::default();
    for (name, value) in fields {
        object.insert(name, value);
    }
    Json::from(&object)
}

fn get<'a>(object: &'a JsonObject, key: &ferrmes_types::Wtf8) -> Option<&'a Json> {
    object
        .iter()
        .find_map(|(known, value)| (known == key).then_some(value))
}

/// The object with one more field at its end, or with a new value in the place of the old one.
fn with(object: &JsonObject, key: &ferrmes_types::Wtf8, value: Json) -> JsonObject {
    let is_known = get(object, key).is_some();
    let mut fields: Vec<_> = object
        .iter()
        .map(|(known, old)| {
            let value = if known == key { &value } else { old };
            (known.to_owned(), value.clone())
        })
        .collect();
    if !is_known {
        fields.push((key.to_owned(), value));
    }
    fields.into_iter().collect()
}

fn without(
    object: &JsonObject,
    mut is_out: impl FnMut(&ferrmes_types::Wtf8, &Json) -> bool,
) -> JsonObject {
    object
        .iter()
        .filter(|(key, value)| !is_out(key, value))
        .map(|(key, value)| (key.to_owned(), value.clone()))
        .collect()
}

/// `str(entry.get(name) or "")`.
fn field(entry: &Json, name: &str) -> String {
    let Some(value) = entry.get(name).filter(|value| !value.is_null()) else {
        return String::new();
    };
    value.to_text().map_or_else(
        || value.to_string(),
        |text| text.to_string_lossy().into_owned(),
    )
}

fn number(object: &JsonObject, name: &str) -> f64 {
    object.get(name).and_then(float).unwrap_or(0.0)
}

/// A number with or without a point: `Json::to_f64` takes only the first kind.
fn float(value: &Json) -> Option<f64> {
    value.to_f64().or_else(|| {
        value.to_i64()?;
        value.to_string().parse().ok()
    })
}

fn created_at(entry: &Json) -> Option<f64> {
    float(&entry.get("created_at")?)
}

fn is_recent_decline(stamp: &Json) -> bool {
    float(stamp).is_some_and(|time| now() - time < DECLINE_DEDUPE_SECONDS)
}

fn is_locked_out(limits: &JsonObject, platform: &str) -> bool {
    now() < number(limits, &format!("_lockout:{platform}"))
}

#[cfg(test)]
thread_local! {
    pub(super) static TEST_CLOCK: std::cell::Cell<Option<f64>> = const { std::cell::Cell::new(None) };
}

fn now() -> f64 {
    #[cfg(test)]
    if let Some(time) = TEST_CLOCK.get() {
        return time;
    }
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |time| time.as_secs_f64())
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "as int() of Python it cuts the part, and no time is too large"
)]
fn whole(number: f64) -> i64 {
    number as i64
}

/// Random bytes of the system, which nobody can guess.
fn random<const N: usize>() -> io::Result<[u8; N]> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(io::Error::from)?;
    Ok(bytes)
}

fn hash(code: &str, salt: &[u8]) -> String {
    let digest = Sha256::new().chain_update(salt).chain_update(code);
    hex(&digest.finalize())
}

pub(super) fn hex(bytes: &[u8]) -> String {
    base16ct::lower::encode_string(bytes)
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    // `bytes.fromhex` allows space between two bytes.
    let digits: String = text.split_ascii_whitespace().collect();
    base16ct::mixed::decode_vec(digits).ok()
}

/// The time does not show where two texts begin to differ.
fn is_equal(left: &str, right: &str) -> bool {
    let pairs = left.bytes().zip(right.bytes());
    left.len() == right.len()
        && pairs.fold(0, |different, (a, b)| {
            std::hint::black_box(different | (a ^ b))
        }) == 0
}
