//! New people get in with a code. It is `gateway/pairing.py` of Hermes.
//!
//! A person that the gateway does not know gets a code of 8 letters, and the owner of the bot accepts it with
//! `hermes pairing approve`. The files are in `platforms/pairing/` of the home. They never hold a code, only its check
//! sum. Several programs change them, so each change holds a lock.

use std::{
    fs, io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

use rustix::{
    process::geteuid,
    rand::{GetRandomFlags, getrandom},
};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::{
    allowed::{ADD, REMOVE},
    layout,
    people::People,
    whatsapp,
};
use crate::{
    files::{is_deleted, named_profile, resolve, write_private_json},
    python::{NoValue, parse, strip, words},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        log::blocking,
        values::{AnyText, Dict, HermesPath, Object, is_true},
    },
};

/// Letters and digits that nobody can mix up: no 0 and O, and no 1 and I. There are 32, so 5 bits choose one.
const LETTERS: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
const CODE_LENGTH: usize = 8;
/// The number of a request is as long as `secrets.token_hex(8)`.
const REQUEST_LENGTH: usize = 16;
/// A code ends after one hour.
const CODE_SECONDS: f64 = 3600.0;
/// A person can ask for a code every 10 minutes.
const ASK_AGAIN_SECONDS: f64 = 600.0;
const LOCKOUT_SECONDS: u16 = 3600;
const MAX_WAITING: usize = 3;
/// After so many wrong codes, a chat app accepts no code for a while.
const MAX_WRONG_CODES: f64 = 5.0;
/// A stranger hears only once a day that the bot does not talk to strangers.
const DECLINE_SECONDS: f64 = 24.0 * 3600.0;

const LIMITS: &str = "_rate_limits.json";
/// It is `gateway.pairing:PairingStore._decline_stamp_path` of Hermes.
const DECLINED: &str = "_declined.json";

const FOLDER: &str = "_dir";
const TIME: &str = "time:time()";
const GLOBAL_FOLDER: &str = ":PAIRING_DIR";
const HOME: &str = ":get_hermes_home()";
const ACTIVE_HOME: &str = "hermes_constants:get_hermes_home()";
const PROFILE_HOME: &str = "hermes_cli.profiles:get_profile_dir";
const NEW_LOCK: &str = "threading:RLock()";
const PRINT: &str = "builtins:print";

const STORE: &[&str] = &[
    FOLDER,
    TIME,
    whatsapp::FOLDERS,
    whatsapp::HOME,
    whatsapp::LAUNCH_HOME,
];

/// What a thread knows about its own lock of a folder. All stores of one folder share it.
async fn holder<'a>(folder: &Live<'a>) -> Result<Live<'a>, HermesError> {
    let guard = folder.other("gateway.pairing:_dir_lock_holders_guard");
    let find = async {
        let name: String = folder.function("builtins:str", [folder]).await?;
        let new = folder.other("threading:local").part_of("", ()).await?;
        let known = folder.other("gateway.pairing:_dir_lock_holders");
        known.part_of("setdefault", (name, new)).await
    };
    guard.hold("", find).await
}

/// Lets nobody else change the files. The lock between programs comes first, because the gateway needs the one of the
/// store for each message, and a program can keep the other one for 10 seconds.
async fn locked(call: &Call) -> Result<(), HermesError> {
    let store = Live::argument(call, "self");
    let HermesPath { path } = store.field(FOLDER).await?;
    let folder = store.part(FOLDER).await?;
    let holder = store.other("gateway.pairing:_dir_lock_holder");
    let holder = holder.part_of("", [folder]).await?;
    let folder = path.display();
    let late = format!("Timed out waiting for the pairing store lock ({folder})");
    let file = HermesPath {
        path: path.join(".lock"),
    };
    let lock = store.other("hermes_cli.auth:_file_lock");
    let work = async { call.give::<Value>(Value::Null).await.map(drop) };
    let work = store.hold("_lock", work);
    lock.within("", (file, holder, 10.0, late), work).await
}
const STORE_AND_PYTHON: &[&str] = &[
    FOLDER,
    TIME,
    whatsapp::FOLDERS,
    whatsapp::HOME,
    whatsapp::LAUNCH_HOME,
    ADD,
    REMOVE,
    PRINT,
];

pub(super) const RULES: &[Rule] = &[
    Rule::plain(
        "gateway.pairing:_default_pairing_dir",
        &[GLOBAL_FOLDER, ACTIVE_HOME],
        |call| {
            let path = global_folder(call)?;
            Answer::of(&HermesPath { path })
        },
    ),
    Rule::plain("gateway.pairing:_load_json_file", &[], |call| {
        let HermesPath { path } = call.get("path")?;
        answer(load(&path))
    }),
    Rule::plain("gateway.pairing:_save_json_file", &[], |call| {
        let HermesPath { path } = call.get("path")?;
        let Dict(content) = call.get("data")?;
        answer(save(&path, &content))
    }),
    Rule::flow(
        "gateway.pairing:PairingStore.__init__",
        &[GLOBAL_FOLDER, ACTIVE_HOME, HOME, PROFILE_HOME, NEW_LOCK],
        |call| Box::pin(async move { open(&call).await }),
    ),
    function!("gateway.pairing:_dir_lock_holder", &[], |call| {
        holder(&Live::argument(&call, "directory"))
            .await
            .map(|holder| json!(holder))
    }),
    Rule::plain(
        "gateway.pairing:PairingStore.profile",
        &["_profile"],
        |call| Some(call.need::<Value>("_profile")?.into()),
    ),
    function!("gateway.pairing:PairingStore._locked", &[], |call| {
        locked(&call).await.map(|()| Value::Null)
    }),
    Rule::plain(
        "gateway.pairing:PairingStore._pending_path",
        &[FOLDER],
        |call| file_of(call, |platform| format!("{platform}-pending.json")),
    ),
    Rule::plain(
        "gateway.pairing:PairingStore._approved_path",
        &[FOLDER],
        |call| file_of(call, |platform| format!("{platform}-approved.json")),
    ),
    Rule::plain(
        "gateway.pairing:PairingStore._rate_limit_path",
        &[FOLDER],
        |call| {
            let path = call.need::<HermesPath>(FOLDER)?.path.join(LIMITS);
            Answer::of(&HermesPath { path })
        },
    ),
    Rule::plain(
        "gateway.pairing:PairingStore._cleanup_expired",
        STORE,
        |call| answer(Store::of(call)?.drop_old_codes()),
    ),
    Rule::plain("gateway.pairing:PairingStore.is_approved", STORE, |call| {
        let AnyText(id) = call.get("user_id")?;
        answer(Store::of(call)?.is_accepted(&id))
    }),
    Rule::plain(
        "gateway.pairing:PairingStore.list_approved",
        &[FOLDER, TIME],
        |call| answer(Files::of(call)?.accepted_people(call.get("platform")?)),
    ),
    Rule::flow(
        "gateway.pairing:PairingStore._approve_user",
        STORE_AND_PYTHON,
        |call| {
            Box::pin(async move {
                let AnyText(id) = call.get("user_id")?;
                let (name, store): (Value, _) = (call.get("user_name")?, Store::of(&call)?);
                let accepted = blocking(move || store.accept(&id, &name)).await;
                match accepted.unwrap_or_else(|error| Err(error.into())) {
                    Ok(id) => Some(Answer::result(tell_list(&call, ADD, id.into()).await)),
                    Err(problem) => problem.answer(),
                }
            })
        },
    ),
    Rule::flow(
        "gateway.pairing:PairingStore.revoke",
        STORE_AND_PYTHON,
        |call| {
            Box::pin(async move {
                let AnyText(id) = call.get("user_id")?;
                let store = Store::of(&call)?;
                let work = move || store.remove(&id);
                change(&call, work, async |was_accepted| {
                    if was_accepted {
                        tell_list(&call, REMOVE, call.get("user_id").unwrap_or_default()).await?;
                    }
                    Ok(was_accepted.into())
                })
                .await
            })
        },
    ),
    Rule::flow(
        "gateway.pairing:PairingStore.generate_code",
        STORE,
        |call| {
            Box::pin(async move {
                let AnyText(id) = call.get("user_id")?;
                let (name, store): (Value, _) = (call.get("user_name")?, Store::of(&call)?);
                let work = move || store.new_code(&id, &name);
                change(&call, work, async |code| Ok(code.into())).await
            })
        },
    ),
    Rule::flow(
        "gateway.pairing:PairingStore.approve_code",
        STORE_AND_PYTHON,
        |call| {
            Box::pin(async move {
                let AnyText(code) = call.get("code")?;
                let store = Store::of(&call)?;
                let work = move || store.accept_code(&code);
                change(&call, work, async |found| welcome(&call, found).await).await
            })
        },
    ),
    Rule::plain(
        "gateway.pairing:PairingStore.looks_like_request_id",
        &[],
        |call| {
            let AnyText(text) = call.get("value")?;
            let text = strip(&text);
            let is_hex = text.bytes().all(|letter| letter.is_ascii_hexdigit());
            Some((text.len() == REQUEST_LENGTH && is_hex).into())
        },
    ),
    Rule::flow(
        "gateway.pairing:PairingStore.approve_request",
        STORE_AND_PYTHON,
        |call| {
            Box::pin(async move {
                let AnyText(request) = call.get("request_id")?;
                let store = Store::of(&call)?;
                let work = move || store.accept_request(&request);
                change(&call, work, async |found| welcome(&call, found).await).await
            })
        },
    ),
    Rule::flow(
        "gateway.pairing:PairingStore.list_pending",
        &[FOLDER, TIME],
        |call| {
            Box::pin(async move {
                let (files, platform) = (Files::of(&call)?, call.get("platform")?);
                let work = move || files.waiting_people(platform);
                change(&call, work, async |rows| Ok(rows.into())).await
            })
        },
    ),
    Rule::flow(
        "gateway.pairing:PairingStore.clear_pending",
        &[FOLDER, TIME],
        |call| {
            Box::pin(async move {
                let (files, platform) = (Files::of(&call)?, call.get("platform")?);
                let work = move || files.drop_all_codes(platform);
                change(&call, work, async |count| Ok(count.into())).await
            })
        },
    ),
    Rule::plain(
        "gateway.pairing:PairingStore._is_rate_limited",
        STORE,
        |call| {
            let AnyText(id) = call.get("user_id")?;
            answer(Store::of(call)?.asked_just_now(&id))
        },
    ),
    Rule::plain(
        "gateway.pairing:PairingStore._record_rate_limit",
        STORE,
        |call| {
            let AnyText(id) = call.get("user_id")?;
            answer(Store::of(call)?.note_request(&id))
        },
    ),
    Rule::plain(
        "gateway.pairing:PairingStore.has_recent_decline",
        STORE,
        |call| {
            let AnyText(id) = call.get("user_id")?;
            answer(Store::of(call)?.was_declined(&id))
        },
    ),
    Rule::flow(
        "gateway.pairing:PairingStore.record_decline",
        STORE,
        |call| {
            Box::pin(async move {
                let AnyText(id) = call.get("user_id")?;
                let store = Store::of(&call)?;
                let work = move || store.note_decline(&id);
                change(&call, work, async |()| Ok(Value::Null)).await
            })
        },
    ),
    Rule::plain(
        "gateway.pairing:PairingStore._is_locked_out",
        STORE,
        |call| answer(Store::of(call)?.is_locked_out()),
    ),
];

/// Why a change did not work.
#[derive(Debug)]
enum Problem {
    /// A file has a text that Rust cannot hold. Python does the work, so that nobody loses a right.
    OnlyPython,
    Hermes(HermesError),
}

impl Problem {
    fn answer(self) -> Option<Answer> {
        match self {
            Self::OnlyPython => None,
            Self::Hermes(error) => Some(Answer::raises(error)),
        }
    }

    /// Somebody wrote another kind of value into a file by hand. Python breaks with this class.
    fn wrong_type(text: String) -> Self {
        HermesError::new("builtins:TypeError", text).into()
    }
}

impl From<HermesError> for Problem {
    fn from(error: HermesError) -> Self {
        Self::Hermes(error)
    }
}

impl From<io::Error> for Problem {
    fn from(error: io::Error) -> Self {
        HermesError::os(&error).into()
    }
}

type Done<T> = Result<T, Problem>;

fn answer(result: Done<impl Into<Value>>) -> Option<Answer> {
    match result {
        Ok(value) => Some(value.into().into()),
        Err(problem) => problem.answer(),
    }
}

/// Does a change with the lock of the store, and then the rest in Python.
///
/// The lock comes from Python, because Python code can have it already when it calls this.
async fn change<T: Send + 'static>(
    call: &Call,
    work: impl FnOnce() -> Done<T> + Send + 'static,
    rest: impl AsyncFnOnce(T) -> Result<Value, HermesError>,
) -> Option<Answer> {
    let nothing = || (json!([]), json!({}));
    let ((args, named), store) = (nothing(), Object::argument("self"));
    let lock: Object = match call.python(&store, "_locked", args, named).await {
        Ok(lock) => lock,
        Err(error) => return Some(Answer::raises(error)),
    };
    let (args, named) = nothing();
    if let Err(error) = call.python::<Value>(&lock, "__enter__", args, named).await {
        return Some(Answer::raises(error));
    }
    let result = match blocking(work).await {
        Ok(Ok(value)) => rest(value).await.map_err(Problem::from),
        Ok(Err(problem)) => Err(problem),
        Err(error) => Err(error.into()),
    };
    let no_error = json!([null, null, null]);
    let end = call.python::<Value>(&lock, "__exit__", no_error, json!({}));
    if let Err(error) = end.await {
        return Some(Answer::raises(error));
    }
    answer(result)
}

/// The list of allowed people in the settings of the chat app follows each change.
async fn tell_list(call: &Call, function: &str, id: Value) -> Result<Value, HermesError> {
    let platform: Value = call.get("platform").unwrap_or_default();
    call.function(function, json!([platform, id])).await
}

/// What happened to a code.
enum Found {
    Person(Person),
    Nobody,
    /// It was one wrong code too many.
    Lockout,
}

struct Person {
    id: Value,
    name: Value,
    /// The id in the file of the accepted people.
    clean_id: String,
}

async fn welcome(call: &Call, found: Found) -> Result<Value, HermesError> {
    match found {
        Found::Person(Person { id, name, clean_id }) => {
            tell_list(call, ADD, clean_id.into()).await?;
            Ok(json!({"user_id": id, "user_name": name}))
        }
        Found::Nobody => Ok(Value::Null),
        Found::Lockout => {
            let AnyText(platform) = call.get("platform").unwrap_or_default();
            let text = format!(
                "[pairing] Platform {platform} locked out for {LOCKOUT_SECONDS}s after {MAX_WRONG_CODES} failed attempts"
            );
            let print = Object::need(PRINT);
            call.python(&print, "", json!([text]), json!({"flush": true}))
                .await
        }
    }
}

/// `PairingStore(profile)`.
async fn open(call: &Call) -> Option<Answer> {
    let profile: Value = call.get("profile")?;
    let home = if is_true(&profile) {
        match call
            .function::<HermesPath>(PROFILE_HOME, json!([profile]))
            .await
        {
            Ok(home) => Some(home.path),
            Err(error) => return Some(Answer::raises(error)),
        }
    } else {
        None
    };
    let folder = match &home {
        Some(home) => layout::folder(home, "platforms/pairing", "pairing"),
        None => global_folder(call)?,
    };
    let home = match home {
        Some(home) => home,
        None => call.need::<HermesPath>(HOME)?.path,
    };
    let path = HermesPath {
        path: folder.clone(),
    };
    let opened = blocking(move || {
        make_new_folder(&folder)?;
        merge_folders(&home, &folder)
    });
    match opened.await {
        Ok(Ok(())) => Some(
            Answer::from(Value::Null)
                .changes("self._dir", serde_json::to_value(path).ok()?)
                .changes(
                    "self._lock",
                    serde_json::to_value(Object::need(NEW_LOCK)).ok()?,
                )
                .changes("self._profile", profile)
                .changes("self._approved_cache", json!({})),
        ),
        Ok(Err(problem)) => problem.answer(),
        Err(error) => Some(Answer::raises(error)),
    }
}

/// The folder of the active profile. A test can give another one.
fn global_folder(call: &Call) -> Option<PathBuf> {
    if let Some(folder) = call.need::<Option<HermesPath>>(GLOBAL_FOLDER)? {
        return Some(folder.path);
    }
    let HermesPath { path: home } = call.need(ACTIVE_HOME)?;
    Some(layout::folder(&home, "platforms/pairing", "pairing"))
}

/// Unlike a later write, this can make the home of a profile. But a deleted profile never comes back.
fn make_new_folder(path: &Path) -> io::Result<()> {
    if let Some(home) = named_profile(path)
        && !home.exists()
    {
        if is_deleted(&home) {
            let name = home.file_name().unwrap_or_default().display();
            let text = format!(
                "Profile '{name}' was deleted or renamed; create it again with `hermes profile create {name}`"
            );
            return Err(io::Error::new(io::ErrorKind::NotFound, text));
        }
        fs::create_dir_all(home)?;
    }
    fs::create_dir_all(path)
}

/// An older Hermes had the files in `pairing/`. If both folders exist, the people of the other one count too. The
/// folder in use wins.
/// It is `gateway.pairing:_migrate_split_pairing_dirs` of Hermes.
fn merge_folders(home: &Path, active: &Path) -> Done<()> {
    let old = home.join("pairing");
    let other = if resolve(active) == resolve(&old) {
        home.join("platforms/pairing")
    } else {
        old
    };
    if !other.exists() || resolve(active) == resolve(&other) {
        return Ok(());
    }
    for file in fs::read_dir(&other)? {
        let file = file?;
        let (path, name) = (file.path(), file.file_name());
        if !name.as_encoded_bytes().ends_with(b".json") || !path.is_file() {
            continue;
        }
        let mut merged = load(&path)?;
        if merged.is_empty() {
            continue;
        }
        let target = active.join(name);
        let current = load(&target)?;
        merged.extend(current.clone());
        if merged != current {
            save(&target, &merged)?;
        }
    }
    Ok(())
}

/// The content of a file. A missing or a broken file has nobody in it.
fn load(path: &Path) -> Done<Map<String, Value>> {
    if !path.exists() {
        return Ok(Map::new());
    }
    match read(path) {
        Err(Problem::Hermes(error)) => {
            if error.is("builtins:PermissionError") {
                warn_about_owner(path, &error);
            }
            Ok(Map::new())
        }
        content => Ok(content?.unwrap_or_default()),
    }
}

/// `None` is a text that is not a JSON object.
/// It is `gateway.pairing:_read_pending_strict` of Hermes.
fn read(path: &Path) -> Done<Option<Map<String, Value>>> {
    let Ok(text) = String::from_utf8(fs::read(path)?) else {
        return Err(Problem::OnlyPython);
    };
    match parse(&text) {
        Ok(Value::Object(content)) => Ok(Some(content)),
        Ok(_) | Err(NoValue::Broken) => Ok(None),
        Err(NoValue::OnlyPython) => Err(Problem::OnlyPython),
    }
}

/// In a container, a person can write the file as root. Then the gateway cannot read it, and nobody has access.
fn warn_about_owner(path: &Path, error: &HermesError) {
    let owner = fs::metadata(path).map_or_else(
        |_| "<stat failed>".to_owned(),
        |file| {
            let mode = file.mode() & 0o7777;
            format!("owner_uid={} mode={mode:04o}", file.uid())
        },
    );
    tracing::warn!(
        "Pairing file {} exists but is not readable as uid={} ({owner}; {}). If you ran `docker exec <container> \
         hermes pairing approve ...` as root, re-run with `docker exec -u hermes <container> ...` and chown the \
         existing file to the hermes user, or restart the container so the entrypoint can fix ownership.",
        path.display(),
        geteuid(),
        error.text(),
    );
}

fn save(path: &Path, content: &Map<String, Value>) -> Done<()> {
    Ok(write_private_json(path, content)?)
}

fn file_of(call: &Call, name: fn(&str) -> String) -> Option<Answer> {
    let HermesPath { path } = call.need(FOLDER)?;
    let platform: String = call.get("platform")?;
    let path = path.join(name(&platform));
    Answer::of(&HermesPath { path })
}

/// The files of all chat apps.
struct Files {
    folder: PathBuf,
    now: f64,
}

impl Files {
    fn of(call: &Call) -> Option<Self> {
        let HermesPath { path: folder } = call.need(FOLDER)?;
        let now = call.need(TIME)?;
        Some(Self { folder, now })
    }

    fn pending(&self, platform: &str) -> PathBuf {
        self.folder.join(format!("{platform}-pending.json"))
    }

    fn approved(&self, platform: &str) -> PathBuf {
        self.folder.join(format!("{platform}-approved.json"))
    }

    /// This chat app, or all that have such a file. The other files begin with `_`.
    /// It is `gateway.pairing:PairingStore._platforms` of Hermes and
    /// `gateway.pairing:PairingStore._all_platforms` of Hermes.
    fn platforms(&self, only: Option<String>, ending: &str) -> Done<Vec<String>> {
        if let Some(only) = only.filter(|platform| !platform.is_empty()) {
            return Ok(vec![only]);
        }
        let mut platforms = Vec::new();
        for file in fs::read_dir(&self.folder)? {
            let name = file?.file_name();
            let name = name.to_string_lossy();
            if let Some(platform) = name.strip_suffix(ending)
                && !platform.starts_with('_')
            {
                platforms.push(platform.to_owned());
            }
        }
        Ok(platforms)
    }

    fn accepted_people(&self, platform: Option<String>) -> Done<Vec<Value>> {
        let mut rows = Vec::new();
        for platform in self.platforms(platform, "-approved.json")? {
            for (id, person) in load(&self.approved(&platform))? {
                let Value::Object(person) = person else {
                    let text = format!("{person} is not a mapping");
                    return Err(Problem::wrong_type(text));
                };
                let mut row = Map::from_iter([
                    ("platform".to_owned(), platform.clone().into()),
                    ("user_id".to_owned(), id.into()),
                ]);
                row.extend(person);
                rows.push(row.into());
            }
        }
        Ok(rows)
    }

    /// The people that wait for the owner. It never shows a code. The number of the request is for
    /// [`Store::accept_request`].
    fn waiting_people(&self, platform: Option<String>) -> Done<Vec<Value>> {
        let mut rows = Vec::new();
        for platform in self.platforms(platform, "-pending.json")? {
            for (number, entry) in self.waiting(&platform)? {
                let Some(begin) = made_at(&entry) else {
                    continue;
                };
                let is_new = entry["hash"].is_string() && entry["salt"].is_string();
                let field = |name| entry.get(name).cloned().unwrap_or_else(|| "".into());
                #[expect(clippy::cast_possible_truncation, reason = "it is `int(minutes)`")]
                let age = ((self.now - begin) / 60.0) as i64;
                rows.push(json!({
                    "platform": platform,
                    "request_id": if is_new { &number } else { "" },
                    "user_id": field("user_id"),
                    "user_name": field("user_name"),
                    "age_minutes": age,
                }));
            }
        }
        Ok(rows)
    }

    fn drop_all_codes(&self, platform: Option<String>) -> Done<usize> {
        let mut count = 0;
        for platform in self.platforms(platform, "-pending.json")? {
            let file = self.pending(&platform);
            count += load(&file)?.len();
            save(&file, &Map::new())?;
        }
        Ok(count)
    }

    /// The codes that still work. The others go out of the file, and so do entries without a time.
    fn waiting(&self, platform: &str) -> Done<Map<String, Value>> {
        let file = self.pending(platform);
        let mut waiting = load(&file)?;
        let count = waiting.len();
        waiting.retain(|_, entry| {
            made_at(entry).is_some_and(|begin| self.now - begin <= CODE_SECONDS)
        });
        if waiting.len() != count {
            save(&file, &waiting)?;
        }
        Ok(waiting)
    }
}

/// The codes and the accepted people of one chat app.
struct Store {
    files: Files,
    platform: String,
    people: People,
}

impl Store {
    fn of(call: &Call) -> Option<Self> {
        let platform: String = call.get("platform")?;
        Some(Self {
            files: Files::of(call)?,
            people: People::of(call, &platform)?,
            platform,
        })
    }

    fn drop_old_codes(&self) -> Done<()> {
        self.files.waiting(&self.platform).map(|_| ())
    }

    /// It is `gateway.pairing:PairingStore._load_approved` of Hermes.
    fn accepted(&self) -> Done<Map<String, Value>> {
        load(&self.files.approved(&self.platform))
    }

    /// It is `gateway.pairing:_matching_ids` of Hermes.
    fn is_accepted(&self, id: &str) -> Done<bool> {
        let person = self.people.ids(id);
        let accepted = self.accepted()?;
        Ok(accepted
            .keys()
            .any(|other| !person.is_disjoint(&self.people.ids(other))))
    }

    /// Accepts a person, and gives the id in the file. The caller has the lock.
    fn accept(&self, id: &str, name: &Value) -> Done<String> {
        self.write_accepted(self.accepted()?, id, name)
    }

    fn write_accepted(&self, mut all: Map<String, Value>, id: &str, name: &Value) -> Done<String> {
        let id = self.people.clean(id);
        all.retain(|other, _| !self.people.are_same(other, &id));
        let entry = json!({"user_name": name, "approved_at": self.files.now});
        all.insert(id.clone(), entry);
        save(&self.files.approved(&self.platform), &all)?;
        Ok(id)
    }

    /// Takes the right of a person away. The codes of the person end too, or an old code would give the right back.
    /// They go first: if that does not work, the person is still in the list, and the owner can try again.
    fn remove(&self, id: &str) -> Done<bool> {
        let mut accepted = self.accepted()?;
        let count = accepted.len();
        accepted.retain(|other, _| !self.people.are_same(other, id));
        if accepted.len() == count {
            return Ok(false);
        }
        let file = self.files.pending(&self.platform);
        let content = match read(&file) {
            Err(Problem::Hermes(error)) if error.is("builtins:FileNotFoundError") => {
                Some(Map::new())
            }
            Err(Problem::Hermes(_)) => None,
            content => content?,
        };
        if let Some(mut waiting) = content {
            let count = waiting.len();
            waiting.retain(|_, entry| {
                let other = entry.get("user_id").cloned().map(serde_json::from_value);
                !matches!(other, Some(Ok(AnyText(other))) if self.people.are_same(&other, id))
            });
            if waiting.len() != count {
                save(&file, &waiting)?;
            }
        } else {
            tracing::warn!(
                "Revoking {id} on {}: {} is unreadable; discarding all pending codes",
                self.platform,
                file.display()
            );
            save(&file, &Map::new())?;
        }
        save(&self.files.approved(&self.platform), &accepted)?;
        Ok(true)
    }

    /// A code for a new person. `None` if the person asked a short time ago, if too many people wait, or if the chat
    /// app is locked.
    fn new_code(&self, id: &str, name: &Value) -> Done<Option<String>> {
        let mut waiting = self.files.waiting(&self.platform)?;
        if self.is_locked_out()? || self.asked_just_now(id)? || waiting.len() >= MAX_WAITING {
            return Ok(None);
        }
        let code: String = random::<CODE_LENGTH>()?
            .map(|byte| char::from(LETTERS[usize::from(byte % 32)]))
            .iter()
            .collect();
        let salt = random::<16>()?;
        let entry = json!({
            "hash": check_sum(&code, &salt),
            "salt": base16ct::lower::encode_string(&salt),
            "user_id": self.people.clean(id),
            "user_name": name,
            "created_at": self.files.now,
        });
        waiting.insert(base16ct::lower::encode_string(&random::<8>()?), entry);
        save(&self.files.pending(&self.platform), &waiting)?;
        self.note_request(id)?;
        Ok(Some(code))
    }

    fn accept_code(&self, code: &str) -> Done<Found> {
        let waiting = self.files.waiting(&self.platform)?;
        // A chat app can show the letters with spaces between them.
        let code: String = words(&code.to_uppercase()).collect();
        // It comes first, so that a right code does not work either.
        if self.is_locked_out()? {
            return Ok(Found::Nobody);
        }
        let number = waiting.iter().find_map(|(number, entry)| {
            let mut salt = Vec::new();
            let text = entry.get("salt")?.as_str()?;
            salt.resize(text.len() / 2, 0);
            let salt = base16ct::mixed::decode(text, &mut salt).ok()?;
            is_same(&check_sum(&code, salt), entry.get("hash")?.as_str()?).then(|| number.clone())
        });
        match number {
            Some(number) => self.finish(waiting, &number),
            None => self.note_wrong_code(),
        }
    }

    /// For a page of the owner, which must not show the code. A wrong number does not count as a wrong code, because
    /// only the owner can see the numbers.
    fn accept_request(&self, number: &str) -> Done<Found> {
        let waiting = self.files.waiting(&self.platform)?;
        let number = strip(number).to_lowercase();
        let known = waiting.iter().find(|(other, entry)| {
            // It is `gateway.pairing:_is_hashed_entry` of Hermes.
            let has_code = entry.get("salt").is_some() && entry.get("hash").is_some();
            has_code && is_same(&other.to_lowercase(), &number)
        });
        match known.map(|(number, _)| number.clone()) {
            Some(number) => self.finish(waiting, &number),
            None => Ok(Found::Nobody),
        }
    }

    /// It is `gateway.pairing:PairingStore._finish_approval` of Hermes.
    fn finish(&self, mut waiting: Map<String, Value>, number: &str) -> Done<Found> {
        // Everything that can go wrong with a file must go wrong before the code is gone.
        let accepted = self.accepted()?;
        let entry = waiting.shift_remove(number).unwrap_or_default();
        let Some(id) = entry.get("user_id").cloned() else {
            return Err(HermesError::new("builtins:KeyError", "user_id").into());
        };
        let name = entry.get("user_name").cloned();
        let name = name.unwrap_or_else(|| "".into());
        let AnyText(person) =
            serde_json::from_value(id.clone()).map_err(|_| Problem::OnlyPython)?;
        save(&self.files.pending(&self.platform), &waiting)?;
        self.forget_wrong_codes()?;
        let clean_id = self.write_accepted(accepted, &person, &name)?;
        Ok(Found::Person(Person { id, name, clean_id }))
    }

    /// It is `gateway.pairing:PairingStore._limits` of Hermes.
    fn limits(&self) -> Done<Limits> {
        let file = self.files.folder.join(LIMITS);
        let entries = load(&file)?;
        Ok(Limits { file, entries })
    }

    /// The keys of the person in the files for the whole gateway.
    fn keys(&self, id: &str) -> impl Iterator<Item = String> {
        let ids = self.people.ids(id).into_iter();
        ids.map(|id| format!("{}:{id}", self.platform))
    }

    fn asked_just_now(&self, id: &str) -> Done<bool> {
        let limits = self.limits()?;
        for key in self.keys(id) {
            if self.files.now - limits.number(&key)? < ASK_AGAIN_SECONDS {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn note_request(&self, id: &str) -> Done<()> {
        let mut limits = self.limits()?;
        for key in self.keys(id) {
            limits.entries.insert(key, self.files.now.into());
        }
        limits.save()
    }

    fn is_locked_out(&self) -> Done<bool> {
        let end = self
            .limits()?
            .number(&format!("_lockout:{}", self.platform))?;
        Ok(self.files.now < end)
    }

    /// It is `gateway.pairing:PairingStore._record_failed_attempt` of Hermes.
    fn note_wrong_code(&self) -> Done<Found> {
        let mut limits = self.limits()?;
        let key = format!("_failures:{}", self.platform);
        let count = limits.number(&key)? + 1.0;
        let is_too_much = count >= MAX_WRONG_CODES;
        if is_too_much {
            let end = self.files.now + f64::from(LOCKOUT_SECONDS);
            let lockout = format!("_lockout:{}", self.platform);
            limits.entries.insert(lockout, end.into());
        }
        #[expect(clippy::cast_possible_truncation, reason = "it counts to 5")]
        let count = if is_too_much { 0 } else { count as i64 };
        limits.entries.insert(key, count.into());
        limits.save()?;
        Ok(if is_too_much {
            Found::Lockout
        } else {
            Found::Nobody
        })
    }

    /// Only wrong codes in a row lead to a lockout.
    /// It is `gateway.pairing:PairingStore._reset_failed_attempts` of Hermes.
    fn forget_wrong_codes(&self) -> Done<()> {
        let mut limits = self.limits()?;
        let key = format!("_failures:{}", self.platform);
        if limits.entries.get(&key).is_some_and(is_true) {
            limits.entries.insert(key, 0.into());
            limits.save()?;
        }
        Ok(())
    }

    fn was_declined(&self, id: &str) -> Done<bool> {
        let declined = load(&self.files.folder.join(DECLINED))?;
        let is_new = |key: String| {
            let at = declined.get(&key).and_then(number);
            at.is_some_and(|at| self.files.now - at < DECLINE_SECONDS)
        };
        Ok(self.keys(id).any(is_new))
    }

    fn note_decline(&self, id: &str) -> Done<()> {
        let file = self.files.folder.join(DECLINED);
        let mut declined = load(&file)?;
        declined.retain(|_, at| number(at).is_some_and(|at| self.files.now - at < DECLINE_SECONDS));
        for key in self.keys(id) {
            declined.insert(key, self.files.now.into());
        }
        save(&file, &declined)
    }
}

/// When a person asked for a code, how many wrong codes came, and until when a chat app is locked.
struct Limits {
    file: PathBuf,
    entries: Map<String, Value>,
}

impl Limits {
    /// A value that is no number stops the work, so that nobody gets around a limit.
    fn number(&self, key: &str) -> Done<f64> {
        let Some(value) = self.entries.get(key) else {
            return Ok(0.0);
        };
        number(value).ok_or_else(|| Problem::wrong_type(format!("{key} is not a number: {value}")))
    }

    /// It is `gateway.pairing:PairingStore._save_limits` of Hermes.
    fn save(&self) -> Done<()> {
        save(&self.file, &self.entries)
    }
}

/// An `int`, a `float` or a `bool` of Python.
fn number(value: &Value) -> Option<f64> {
    value.as_f64().or_else(|| value.as_bool().map(Into::into))
}

/// When the person got the code. An entry of an old Hermes has no time.
/// It is `gateway.pairing:_entry_created_at` of Hermes.
fn made_at(entry: &Value) -> Option<f64> {
    entry.get("created_at").and_then(number)
}

/// It is `gateway.pairing:PairingStore._hash_code` of Hermes.
fn check_sum(code: &str, salt: &[u8]) -> String {
    let sum = Sha256::new().chain_update(salt).chain_update(code);
    base16ct::lower::encode_string(&sum.finalize())
}

/// It always takes the same time, so nobody can guess a text letter by letter.
fn is_same(one: &str, other: &str) -> bool {
    let pairs = one.bytes().zip(other.bytes());
    one.len() == other.len() && pairs.fold(0, |all, (one, other)| all | (one ^ other)) == 0
}

/// Random bytes of the system, for a secret.
fn random<const N: usize>() -> io::Result<[u8; N]> {
    let mut bytes = [0; N];
    // The system never gives a part of so few bytes.
    getrandom(&mut bytes, GetRandomFlags::empty())?;
    Ok(bytes)
}

/// Hermes has tests for these things too, but they replace parts of Python, and Rust does not see that.
#[cfg(test)]
mod tests {
    use std::{fs::Permissions, os::unix::fs::PermissionsExt};

    use tempfile::TempDir;

    use super::*;

    fn store(folder: &TempDir) -> Store {
        Store {
            files: Files {
                folder: folder.path().to_owned(),
                now: 1_000_000.0,
            },
            platform: "telegram".to_owned(),
            people: People::with_one_id(),
        }
    }

    fn accept(store: &Store, id: &str) {
        store.accept(id, &"Alice".into()).unwrap();
    }

    #[test]
    fn another_program_can_replace_the_file_of_the_accepted_people() {
        let folder = TempDir::new().unwrap();
        let store = store(&folder);
        accept(&store, "user1");
        assert!(store.is_accepted("user1").unwrap());
        let file = store.files.approved("telegram");
        assert_eq!(fs::metadata(&file).unwrap().mode() & 0o777, 0o600);
        fs::write(&file, r#"{"user2": {}}"#).unwrap();
        assert!(!store.is_accepted("user1").unwrap());
        assert!(store.is_accepted("user2").unwrap());
        fs::remove_file(&file).unwrap();
        assert!(!store.is_accepted("user2").unwrap());
    }

    #[test]
    fn a_file_that_the_gateway_cannot_read_gives_nobody_a_right() {
        let folder = TempDir::new().unwrap();
        let store = store(&folder);
        accept(&store, "user1");
        let file = store.files.approved("telegram");
        fs::set_permissions(&file, Permissions::from_mode(0o000)).unwrap();
        // Root can read each file.
        assert_eq!(store.is_accepted("user1").unwrap(), geteuid().is_root());
    }

    #[test]
    fn a_text_that_only_python_can_read_is_never_taken_for_an_empty_file() {
        let folder = TempDir::new().unwrap();
        let store = store(&folder);
        let file = store.files.approved("telegram");
        fs::write(&file, r#"{"user1": {"user_name": "\ud83d"}}"#).unwrap();
        assert!(matches!(
            store.is_accepted("user1"),
            Err(Problem::OnlyPython)
        ));
        assert!(matches!(
            store.accept("user2", &Value::Null),
            Err(Problem::OnlyPython)
        ));
    }

    #[test]
    fn a_person_stays_accepted_when_the_old_codes_cannot_be_removed() {
        let folder = TempDir::new().unwrap();
        let store = store(&folder);
        accept(&store, "user1");
        let codes = store.files.pending("telegram");
        fs::create_dir(&codes).unwrap();
        assert!(store.remove("user1").is_err());
        assert!(store.is_accepted("user1").unwrap());
        fs::remove_dir(&codes).unwrap();
        assert!(store.remove("user1").unwrap());
        assert!(!store.is_accepted("user1").unwrap());
    }

    #[test]
    fn a_wrong_kind_of_limit_stops_the_work() {
        let folder = TempDir::new().unwrap();
        let store = store(&folder);
        fs::write(folder.path().join(LIMITS), r#"{"_lockout:telegram": "x"}"#).unwrap();
        assert!(store.accept_code("ABCDEFGH").is_err());
    }
}
