//! Who controls the screen: the bot, or one person that looks at it: `bots.desktop.lease`.
//!
//! The answer is in a file of the profile, because the gateway, a command and the workers all use the same screen.

use std::{
    fs::{DirBuilder, File, OpenOptions},
    io::{self, Write as _},
    os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _},
    path::{Path, PathBuf},
};

use ferrmes_commands::function;
use rustix::fs::{FlockOperation, flock};
use serde_json::{Map, Value, json};
use sha2::{Digest as _, Sha256};

use crate::{
    files::replace_private_file,
    python::json_dumps,
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{HermesPath, Record},
    },
    skins::texts,
    step::{Step, except, new},
};

const FIELDS: [&str; 5] = ["holder", "viewer_id", "since", "reason", "epoch"];
const CLASS: &str = "bots.desktop.lease:Lease";

type Lease = Map<String, Value>;

pub const RULES: &[Rule] = &[
    Rule::plain("bots.desktop.lease:public_view", &[], |call| {
        let lease: Record<Lease> = call.get("lease")?;
        Answer::of(&public(lease.fields))
    }),
    function!("bots.desktop.lease:_path", |call| {
        let profile: Option<String> = call.get("profile_key")?;
        path(&near(&call), profile.as_deref())
            .await
            .map(|path| HermesPath { path })
    }),
    function!("bots.desktop.lease:_read", |call| {
        let file: HermesPath = call.get("path")?;
        read(&near(&call), &file.path).await.map(made)
    }),
    function!("bots.desktop.lease:get", |call| {
        let profile: Option<String> = call.get("profile_key")?;
        let near = near(&call);
        async {
            let file = path(&near, profile.as_deref()).await?;
            read(&near, &file).await.map(made)
        }
        .await
    }),
    function!("bots.desktop.lease:on_change", |call| {
        let near = near(&call);
        let work = async {
            let listeners = near.other("bots.desktop.lease:_listeners");
            let listener = near.given("listener");
            listeners.call::<Value>("append", [&listener]).await?;
            near.callback(OFF, json!({"listener": listener}), &[]).await
        };
        near.hold("", work).await.map(|off| json!(off))
    }),
    function!(OFF, |call| {
        let near = near(&call);
        let work = async {
            let listeners = near.other("bots.desktop.lease:_listeners");
            let listener = near.given("listener");
            if listeners.call("__contains__", [&listener]).await? {
                listeners.call::<Value>("remove", [&listener]).await?;
            }
            Ok(())
        };
        near.hold("", work).await
    }),
    function!("bots.desktop.lease:acquire", |call| {
        let (viewer, reason): (String, Option<String>) =
            (call.get("viewer_id")?, call.get("reason")?);
        let profile: Option<String> = call.get("profile_key")?;
        let take = Take {
            viewer,
            reason: reason.unwrap_or_default(),
        };
        change(&near(&call), profile.as_deref(), &Change::Take(take)).await
    }),
    function!("bots.desktop.lease:release", |call| {
        let (viewer, epoch): (Option<String>, Option<Value>) =
            (call.get("viewer_id")?, call.get("epoch")?);
        let profile: Option<String> = call.get("profile_key")?;
        let unless_human: bool = call.get("unless_human")?;
        let give = Give {
            viewer,
            epoch,
            unless_human,
        };
        change(&near(&call), profile.as_deref(), &Change::Give(give)).await
    }),
];

const OFF: &str = "bots.desktop.lease:on_change.<locals>._off";

/// The lock of the listeners.
fn near(call: &Call) -> Live<'_> {
    Live::name(call, "bots.desktop.lease:_lock")
}

/// What others can see of it. The name of the viewer would let them take the control, so they get only a mark of it.
fn public(mut lease: Lease) -> Lease {
    let viewer = lease.insert("viewer_id".into(), Value::Null);
    let viewer = viewer.as_ref().and_then(Value::as_str).unwrap_or_default();
    let mut mark = base16ct::lower::encode_string(&Sha256::digest(viewer));
    mark.truncate(12);
    let mark = (!viewer.is_empty()).then_some(mark);
    lease.insert("viewer_hash".into(), json!(mark));
    lease
}

async fn path(near: &Live<'_>, profile: Option<&str>) -> Step<PathBuf> {
    let home = match profile.filter(|profile| !profile.is_empty()) {
        Some(profile) => profile.into(),
        None => {
            let home: HermesPath = near
                .function("bots.desktop.lease:get_hermes_home", ())
                .await?;
            home.path
        }
    };
    Ok(home.join("bot-desktop").join("lease.json"))
}

/// `Lease(**fields)`.
fn made(lease: Lease) -> Value {
    new(CLASS, (), lease)
}

async fn now(near: &Live<'_>) -> Step<Value> {
    near.function("bots.desktop.lease:time.time", ()).await
}

/// Without a file the bot has the control. With a broken file a person has it: the bot must not use a screen on which
/// somebody can write a password.
async fn read(near: &Live<'_>, file: &Path) -> Step<Lease> {
    let mut lease = match File::open(file).and_then(io::read_to_string) {
        Ok(text) => {
            let data = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')).ok();
            let data = data.and_then(|data| texts(&data)).filter(|data| {
                matches!(
                    data.get("holder").and_then(Value::as_str),
                    Some("agent" | "human")
                ) && data
                    .values()
                    .all(|value| !value.is_object() && !value.is_array())
            });
            data.unwrap_or_else(|| unreadable("corrupt"))
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Lease::new(),
        Err(error) if error.kind() == io::ErrorKind::InvalidData => unreadable("corrupt"),
        Err(_) => unreadable("unreadable"),
    };
    let mut known = Lease::new();
    for name in FIELDS {
        let value = match (lease.remove(name), name) {
            (Some(value), _) => value,
            (None, "holder") => "agent".into(),
            (None, "since") => now(near).await?,
            (None, "reason") => "".into(),
            (None, "epoch") => 0.into(),
            (None, _) => Value::Null,
        };
        known.insert(name.into(), value);
    }
    Ok(known)
}

fn unreadable(how: &str) -> Lease {
    let reason = format!("lease file {how}");
    let lease = json!({"holder": "human", "viewer_id": "unreadable-lease", "reason": reason});
    texts(&lease).unwrap_or_default()
}

/// A person takes the control. The last one wins.
struct Take {
    viewer: String,
    reason: String,
}

/// The bot gets the control back.
struct Give {
    /// Only this viewer can give it back.
    viewer: Option<String>,
    /// Only the control with this number ends. After a change it has another one.
    epoch: Option<Value>,
    /// Nothing changes while a person has it.
    unless_human: bool,
}

enum Change {
    Take(Take),
    Give(Give),
}

impl Change {
    /// The new holder and the reason, or `None` when it stays as it is.
    async fn of(&self, near: &Live<'_>, lease: &Lease) -> Step<Option<Lease>> {
        let is_human = lease["holder"] == "human";
        let (holder, viewer, reason) = match self {
            Self::Take(Take { viewer, reason }) => {
                if is_human && lease["viewer_id"] == *viewer {
                    return Ok(None);
                }
                ("human", Some(viewer), reason.as_str())
            }
            Self::Give(give) => {
                let log = near.other("bots.desktop.lease:logger");
                let text = "bot-desktop lease: ";
                if let Some(epoch) = give
                    .epoch
                    .as_ref()
                    .filter(|epoch| **epoch != lease["epoch"])
                {
                    let text =
                        format!("{text}release of epoch %d ignored, the lease changed since");
                    log.call::<Value>("info", (text, epoch)).await?;
                    return Ok(None);
                }
                if give.unless_human && is_human {
                    let text = format!("{text}bare release ignored, a human holds");
                    log.call::<Value>("info", [text]).await?;
                    return Ok(None);
                }
                let is_other = |viewer: &&String| is_human && lease["viewer_id"] != **viewer;
                if let Some(viewer) = give.viewer.as_ref().filter(is_other) {
                    let text = format!("{text}release by %r ignored, another viewer holds");
                    log.call::<Value>("info", (text, viewer)).await?;
                    return Ok(None);
                }
                if lease["holder"] == "agent" {
                    return Ok(None);
                }
                ("agent", None, "")
            }
        };
        let mut lease = lease.clone();
        lease.insert("holder".into(), holder.into());
        lease.insert("viewer_id".into(), json!(viewer));
        lease.insert("since".into(), now(near).await?);
        lease.insert("reason".into(), reason.into());
        let epoch = lease["epoch"].as_i64().unwrap_or_default();
        lease.insert("epoch".into(), (epoch + 1).into());
        Ok(Some(lease))
    }
}

/// Makes the folder for this user only, also when the control is the first thing in it.
async fn make_folder(near: &Live<'_>, file: &Path) -> Step<()> {
    let folder = file.parent().unwrap_or(file);
    let made = DirBuilder::new().recursive(true).mode(0o700).create(folder);
    made.map_err(|error| HermesError::os(&error))?;
    let path = HermesPath { path: file.into() };
    near.function::<Value>("bots.desktop.lease:secure_parent_dir", [path])
        .await?;
    Ok(())
}

/// Waits until no other program changes the control. The lock ends with the file.
pub(super) async fn locked(file: PathBuf) -> io::Result<File> {
    let wait = move || {
        let file = OpenOptions::new()
            .read(true)
            .append(true)
            .create(true)
            .mode(0o600)
            .open(file)?;
        flock(&file, FlockOperation::LockExclusive)?;
        Ok(file)
    };
    tokio::task::spawn_blocking(wait).await?
}

async fn change<'a>(near: &Live<'a>, profile: Option<&str>, change: &Change) -> Step<Value> {
    let key: Vec<&str> = profile.filter(|key| !key.is_empty()).into_iter().collect();
    let key: String = near
        .function("bots.desktop.lease:hermes_home_key", key)
        .await?;
    let file = path(near, profile).await?;
    make_folder(near, &file).await?;
    let lock = locked(file.with_extension("lock")).await;
    let lock = lock.map_err(|error| HermesError::os(&error))?;
    let lease = read(near, &file).await?;
    let Some(lease) = change.of(near, &lease).await? else {
        return Ok(made(lease));
    };
    make_folder(near, &file).await?;
    let text = json_dumps(&lease).unwrap_or_default();
    replace_private_file(&file, |to| to.write_all(text.as_bytes()))
        .map_err(|error| HermesError::os(&error))?;
    drop(lock);
    let work = async {
        near.call::<Value>("notify_all", ()).await?;
        let listeners = near.other("bots.desktop.lease:_listeners");
        listeners.part_of("copy", ()).await
    };
    let listeners = near.hold("", work).await?;
    let lease = near
        .other(CLASS)
        .part_of_named("", (), Value::Object(lease))
        .await?;
    for place in 0..listeners.length().await? {
        if let Some(listener) = listeners.item(place).await? {
            // A broken listener must not stop the change.
            except(listener.call::<Value>("", (&key, &lease)).await)?.ok();
        }
    }
    Ok(json!(lease))
}
