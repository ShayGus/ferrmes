//! Profiles that a plugin runs on another computer. This one must not run them. It is
//! `hermes_cli.profiles_run_elsewhere`.
//!
//! A plugin writes a note for each such profile into the folder `profiles_run_elsewhere` of the main home. A home can
//! have more than one path, so the note of one path counts for all.

use std::{
    collections::{BTreeSet, HashMap},
    fs, io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex, MutexGuard, PoisonError},
    time::{SystemTime, UNIX_EPOCH},
};

use regex::Regex;
use serde_json::{Value, json};

use crate::{
    helpers::{
        folders::failed,
        homes::{active, root_for},
        paths::{expand_user, real, sent, text},
    },
    python::{pattern, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{AnyPath, HermesPath, Tuple},
    },
    step::{Step, new},
};

macro_rules! elsewhere {
    ($name:literal) => {
        concat!("hermes_cli.profiles_run_elsewhere:", $name)
    };
}

const HERE: &str = elsewhere!("_logged");

pub(super) const RULES: &[Rule] = &[
    flow!(elsewhere!("RunElsewhere.message"), |call| async {
        Note::of(&Live::argument(call, "self"))
            .await
            .map(|note| note.message())
    }),
    flow!(elsewhere!("RunElsewhere.keys_note"), |call| async {
        Note::of(&Live::argument(call, "self"))
            .await
            .map(|note| note.for_keys())
    }),
    flow!(elsewhere!("RunElsewhere.backend_note"), |call| async {
        Note::of(&Live::argument(call, "self"))
            .await
            .map(|note| note.for_backend())
    }),
    flow!(elsewhere!("ProfileRunsElsewhere.__init__"), |call| async {
        let (me, entry) = (Live::argument(call, "self"), Live::argument(call, "entry"));
        let text: String = entry.call("message", ()).await?;
        me.other("builtins:RuntimeError.__init__")
            .call::<Value>("", (&me, text))
            .await?;
        me.set("entry", entry).await
    }),
    flow!(
        elsewhere!("run_elsewhere_dir"),
        |call, root: Option<AnyPath>| async move {
            folder_in(&Live::name(call, HERE), root.map(|root| root.0))
                .await
                .map(sent)
        }
    )
    .alone(),
    flow!(
        elsewhere!("run_elsewhere"),
        |call, profile: Value, root: Option<AnyPath>| async move {
            let near = Live::name(call, HERE);
            let Some(profile) = profile.as_str().filter(|name| is_id(name)) else {
                return Ok(None);
            };
            let folder = folder_in(&near, root.map(|root| root.0)).await?;
            let names = Folder::read(&near, &folder).await?;
            Ok::<_, HermesError>(names.note(&folder, profile).map(Note::sent))
        }
    )
    .alone(),
    flow!(
        elsewhere!("run_elsewhere_for_home"),
        |call, home: AnyPath| async move {
            let near = Live::name(call, HERE);
            for_home(&near, &home.0)
                .await
                .map(|note| note.map(Note::sent))
        }
    )
    .alone(),
    flow!(
        elsewhere!("home_runs_elsewhere"),
        |call, home: AnyPath| async move { is_elsewhere(&Live::name(call, HERE), &home.0).await }
    )
    .alone(),
    flow!(elsewhere!("keys_note_for_this_home"), |call| async {
        let near = Live::name(call, HERE);
        let home = active(&near).await?;
        let note = for_home(&near, &home).await?;
        Ok::<_, HermesError>(note.map(|note| note.for_keys()))
    })
    .alone(),
    flow!(
        elsewhere!("without_profiles_run_elsewhere"),
        |call, profiles: Vec<Tuple<(String, HermesPath)>>| async move {
            let near = Live::name(call, HERE);
            let mut left = Vec::new();
            for profile in profiles {
                if !is_elsewhere(&near, &profile.items.1.path).await? {
                    left.push(profile);
                }
            }
            Ok::<_, HermesError>(left)
        }
    )
    .alone(),
    flow!(elsewhere!("require_home_runs_here"), |call,
                                                 home: Option<
        AnyPath,
    >| async move {
        refuse(&Live::name(call, HERE), home.map(|home| home.0)).await
    })
    .alone(),
    flow!(elsewhere!("run_elsewhere_refusal"), |call,
                                                home: Option<
        AnyPath,
    >| async move {
        let near = Live::name(call, HERE);
        let note = for_home(
            &near,
            &given_or_active(&near, home.map(|home| home.0)).await?,
        )
        .await?;
        Ok::<_, HermesError>(note.map(|note| note.message()))
    })
    .alone(),
    flow!(
        elsewhere!("exit_if_profile_runs_elsewhere"),
        |call, command: Option<String>, exit_code: i64| async move {
            let near = Live::name(call, HERE);
            if command.is_some_and(|command| command == "gateway") {
                return Ok(());
            }
            let Some(note) = for_home(&near, &active(&near).await?).await? else {
                return Ok(());
            };
            let line = note.message() + "\n";
            near.other("sys:stderr")
                .call::<Value>("write", [line])
                .await?;
            Err(HermesError::new("builtins:SystemExit", exit_code))
        }
    )
    .alone(),
    flow!(
        elsewhere!("profile_exists_here"),
        |call, name: String| async move {
            let near = Live::name(call, HERE);
            if !near
                .other("hermes_cli.profiles:profile_exists")
                .call("", [&name])
                .await?
            {
                return Ok(false);
            }
            let home: HermesPath = near
                .function("hermes_cli.profiles:get_profile_dir", [&name])
                .await?;
            Ok::<_, HermesError>(!is_elsewhere(&near, &home.path).await?)
        }
    ),
];

const SUFFIX: &str = ".json";

static ID: LazyLock<Regex> = LazyLock::new(|| pattern(r"\A[a-z0-9][a-z0-9_-]{0,63}\z"));

/// Whether it can be the name of a profile.
pub(crate) fn is_id(name: &str) -> bool {
    name == "default" || ID.is_match(name)
}

/// The note of a plugin for one profile.
struct Note {
    profile: String,
    path: PathBuf,
    plugin: Option<String>,
    since: Option<String>,
    error: Option<String>,
}

impl Note {
    async fn of(me: &Live<'_>) -> Step<Self> {
        Ok(Self {
            profile: me.field("profile").await?,
            path: me.field::<HermesPath>("path").await?.path,
            plugin: me.field("plugin").await?,
            since: me.field("since").await?,
            error: me.field("folder_error").await?,
        })
    }

    fn sent(self) -> Value {
        let known = (
            self.profile,
            sent(self.path),
            self.plugin,
            self.since,
            self.error,
        );
        json!(new(elsewhere!("RunElsewhere"), known, json!({})))
    }

    fn read(folder: &Path, profile: &str) -> Self {
        let path = folder.join(format!("{profile}{SUFFIX}"));
        let content = fs::read(&path).ok();
        let content = content
            .as_deref()
            .map(|raw| raw.strip_prefix(b"\xef\xbb\xbf").unwrap_or(raw));
        let content: Value = content
            .and_then(|raw| serde_json::from_slice(raw).ok())
            .unwrap_or_default();
        let field = |name: &str| content.get(name).and_then(Value::as_str).map(str::to_owned);
        Self {
            profile: profile.to_owned(),
            path,
            plugin: field("plugin").filter(|name| !strip(name).is_empty()),
            since: field("since"),
            error: None,
        }
    }

    fn folder(&self) -> String {
        text(self.path.parent().unwrap_or(Path::new(".")))
    }

    fn message(&self) -> String {
        let (profile, path, folder) = (&self.profile, text(&self.path), self.folder());
        match (&self.error, &self.plugin) {
            (Some(error), _) => format!(
                "Hermes cannot read {folder} ({error}), so it cannot tell whether a plugin runs profile '{profile}' elsewhere. It does not run the profile on this host until it can read that folder."
            ),
            (None, None) => format!(
                "Profile '{profile}' runs elsewhere: a plugin runs its backend (its marker {path} could not be read), so Hermes does not run it on this host. Use the profile from the Hermes desktop app, or turn this off in the plugin (or delete the marker) to run it here."
            ),
            (None, Some(plugin)) => format!(
                "Profile '{profile}' runs elsewhere: the '{plugin}' plugin runs its backend, so Hermes does not run it on this host. Use the profile from the Hermes desktop app, or turn this off in the '{plugin}' plugin to run it here. If that plugin is no longer installed or no longer loads, deleting {path} lets Hermes run the profile on this host again; do not delete it while the plugin still runs the profile."
            ),
        }
    }

    fn owner(&self) -> String {
        match &self.plugin {
            Some(plugin) => format!("the '{plugin}' plugin runs"),
            None => "a plugin runs".to_owned(),
        }
    }

    fn for_keys(&self) -> String {
        if self.error.is_some() {
            return format!(
                "Hermes cannot read {}, so it reads no profile's .env keys on this host: they show as not set here.",
                self.folder()
            );
        }
        format!(
            "Profile '{}' runs elsewhere ({} its backend): Hermes does not read its .env keys on this host, so they show as not set here.",
            self.profile,
            self.owner()
        )
    }

    fn for_backend(&self) -> String {
        if self.error.is_some() {
            return format!(
                "Hermes cannot read {}, so it cannot tell whether a plugin runs profile '{}' elsewhere: it does not move this backend to the gateway on this host.",
                self.folder(),
                self.profile
            );
        }
        format!(
            "Profile '{}' runs elsewhere ({} its backend): Hermes does not move this backend to the gateway on this host.",
            self.profile,
            self.owner()
        )
    }
}

/// The names of the profiles that have a note.
#[derive(Default)]
struct Folder {
    names: BTreeSet<String>,
    error: Option<String>,
}

impl Folder {
    async fn read(near: &Live<'_>, folder: &Path) -> Step<Self> {
        let rows = match fs::read_dir(folder) {
            Ok(rows) => rows,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => {
                let (level, text, args) = if error.kind() == io::ErrorKind::PermissionDenied {
                    (
                        20,
                        "Cannot list %s (permission denied): this process is a backend a plugin runs elsewhere, so it refuses no profile",
                        vec![text(folder)],
                    )
                } else {
                    (
                        40,
                        "Cannot read %s (%s); running no profile and loading no profile's env files until it can be read",
                        vec![text(folder), failed(&error, folder).to_string()],
                    )
                };
                let line = args
                    .iter()
                    .fold(text.to_owned(), |line, arg| line.replacen("%s", arg, 1));
                log_once(near, level, &line).await?;
                let error = (level == 40).then(|| failed(&error, folder).to_string());
                return Ok(Self {
                    error,
                    ..Self::default()
                });
            }
        };
        let names = rows
            .flatten()
            .filter_map(|row| row.file_name().into_string().ok());
        let names = names.filter_map(|name| name.strip_suffix(SUFFIX).map(str::to_owned));
        Ok(Self {
            names: names.filter(|name| is_id(name)).collect(),
            error: None,
        })
    }

    fn note(&self, folder: &Path, profile: &str) -> Option<Note> {
        if let Some(error) = &self.error {
            return Some(Note {
                profile: profile.to_owned(),
                path: folder.join(format!("{profile}{SUFFIX}")),
                plugin: None,
                since: None,
                error: Some(error.clone()),
            });
        }
        self.names
            .contains(profile)
            .then(|| Note::read(folder, profile))
    }
}

async fn log_once(near: &Live<'_>, level: i64, line: &str) -> Step<()> {
    let known = near.other(HERE);
    if known.call("__contains__", [line]).await? {
        return Ok(());
    }
    known.call::<Value>("add", [line]).await?;
    let logger = near.other(elsewhere!("logger"));
    logger.call("log", (level, "%s", line)).await
}

async fn folder_in(near: &Live<'_>, root: Option<PathBuf>) -> Step<PathBuf> {
    let root = match root {
        Some(root) => root,
        None => root_for(near, None).await?,
    };
    Ok(root.join("profiles_run_elsewhere"))
}

/// The names that a home can have, each with its main home: from the path as it is, and from its real path.
fn readings(home: &Path) -> Vec<(String, PathBuf)> {
    let mut all: Vec<(String, PathBuf)> = Vec::new();
    for path in [home.to_owned(), real(home)] {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let parent = path.parent().unwrap_or(Path::new("."));
        let is_named = parent.file_name().is_some_and(|name| name == "profiles");
        let reading = match parent.parent() {
            Some(root) if is_named && name != "default" && is_id(&name) => (name, root.to_owned()),
            _ => ("default".to_owned(), path),
        };
        if !all.contains(&reading) {
            all.push(reading);
        }
    }
    all
}

/// The folder on the disk behind a path: its disk and its number. An error has its number.
type Target = Result<(u64, u64), Option<i32>>;

fn target(home: &Path) -> Target {
    let facts = fs::metadata(home).map_err(|error| error.raw_os_error())?;
    Ok((facts.dev(), facts.ino()))
}

/// The note for a home, and the homes of other notes that it was compared with.
async fn note_over(
    near: &Live<'_>,
    readings: &[(String, PathBuf)],
    target_of_home: Target,
) -> Step<(Option<Note>, Vec<(PathBuf, Target)>)> {
    let mut lists: Vec<(&Path, PathBuf, Folder)> = Vec::new();
    for (profile, root) in readings {
        if !lists.iter().any(|(known, ..)| known == root) {
            let folder = folder_in(near, Some(root.clone())).await?;
            let names = Folder::read(near, &folder).await?;
            lists.push((root, folder, names));
        }
        let list = lists.iter().find(|(known, ..)| known == root);
        if let Some(note) = list.and_then(|(_, folder, names)| names.note(folder, profile)) {
            return Ok((Some(note), Vec::new()));
        }
    }
    let mut compared = Vec::new();
    for (root, folder, names) in &lists {
        for profile in &names.names {
            if !target_of_home.is_ok_and(|(_, number)| number != 0) {
                return Ok((None, Vec::new()));
            }
            let other = if profile == "default" {
                root.to_path_buf()
            } else {
                root.join("profiles").join(profile)
            };
            let target = target(&expand_user(near, &text(&other)).await?);
            compared.push((other, target));
            if target == target_of_home {
                return Ok((Some(Note::read(folder, profile)), compared));
            }
        }
    }
    Ok((None, compared))
}

async fn for_home(near: &Live<'_>, home: &Path) -> Step<Option<Note>> {
    let home = expand_user(near, &text(home)).await?;
    note_over(near, &readings(&home), target(&home))
        .await
        .map(|(note, _)| note)
}

async fn given_or_active(near: &Live<'_>, home: Option<PathBuf>) -> Step<PathBuf> {
    match home {
        Some(home) => Ok(home),
        None => active(near).await,
    }
}

/// An error when a plugin runs the profile of this home on another computer.
pub(crate) async fn refuse(near: &Live<'_>, home: Option<PathBuf>) -> Step<()> {
    let home = given_or_active(near, home).await?;
    match for_home(near, &home).await? {
        Some(note) => {
            let class = elsewhere!("ProfileRunsElsewhere");
            let error = near.other(class).part_of("", [note.sent()]).await?;
            Err(HermesError::made(class, &error))
        }
        None => Ok(()),
    }
}

/// What a path was when Rust looked: the mode, the size and the time of the last change, or the number of the error.
type Stamp = Vec<Result<(u32, u64, i64), Option<i32>>>;

struct Answer {
    target: Target,
    markers: Vec<(PathBuf, PathBuf)>,
    others: Vec<PathBuf>,
    stamp: Stamp,
    led_to: Vec<Target>,
    is_settled: bool,
    is_elsewhere: bool,
}

const KEPT: usize = 4096;

/// A folder that changed a shorter time ago can change again without a new time.
const SETTLES: i64 = 2_000_000_000;

fn answers() -> MutexGuard<'static, HashMap<PathBuf, Answer>> {
    static KNOWN: LazyLock<Mutex<HashMap<PathBuf, Answer>>> = LazyLock::new(Mutex::default);
    KNOWN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The state of the notes, and the newest change of their folders.
fn stamp(markers: &[(PathBuf, PathBuf)]) -> (Stamp, i64) {
    let (mut stamp, mut newest) = (Stamp::new(), 0);
    for (folder, marker) in markers {
        for path in [folder, marker] {
            match fs::metadata(path) {
                Ok(facts) => {
                    let changed = facts.mtime() * 1_000_000_000 + facts.mtime_nsec();
                    stamp.push(Ok((facts.mode(), facts.len(), changed)));
                    if path == folder {
                        newest = newest.max(changed);
                    }
                }
                Err(error) => {
                    stamp.push(Err(error.raw_os_error()));
                    if path == folder && error.kind() == io::ErrorKind::NotFound {
                        break;
                    }
                }
            }
        }
    }
    (stamp, newest)
}

/// Whether a plugin runs the profile of this home on another computer. Rust remembers the answer until a note changes.
pub(crate) async fn is_elsewhere(near: &Live<'_>, home: &Path) -> Step<bool> {
    let full = expand_user(near, &text(home)).await?;
    let target_now = target(&full);
    if let Some(known) = answers().get(home)
        && known.is_settled
        && known.target == target_now
        && stamp(&known.markers).0 == known.stamp
        && known
            .others
            .iter()
            .map(|other| target(other))
            .eq(known.led_to.iter().copied())
    {
        return Ok(known.is_elsewhere);
    }
    let readings = readings(&full);
    let mut markers = Vec::new();
    for (profile, root) in &readings {
        let folder = folder_in(near, Some(root.clone())).await?;
        let marker = folder.join(format!("{profile}{SUFFIX}"));
        markers.push((folder, marker));
    }
    let asked = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let (stamp, newest) = stamp(&markers);
    let (note, compared) = note_over(near, &readings, target_now).await?;
    let mut answers = answers();
    if answers.len() >= KEPT {
        answers.clear();
    }
    let is_elsewhere = note.is_some();
    if note.is_some_and(|note| note.error.is_some()) {
        answers.remove(home);
        return Ok(true);
    }
    let (others, led_to) = compared.into_iter().unzip();
    let is_settled = i64::try_from(asked).unwrap_or(i64::MAX) - newest >= SETTLES;
    let answer = Answer {
        target: target_now,
        markers,
        others,
        stamp,
        led_to,
        is_settled,
        is_elsewhere,
    };
    answers.insert(home.to_owned(), answer);
    Ok(is_elsewhere)
}
