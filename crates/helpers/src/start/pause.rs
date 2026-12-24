//! `hermes pause` stops all new work of all profiles with a file. It is `agent.estop`.

use std::{fs, path::Path};

use serde_json::{Map, Value, json};

use super::is_exception;
use crate::{
    helpers::paths::{real, sent, text},
    python::{is_true, json_dumps_pretty, str_of, strip},
    rules::{HermesError, Rule, live::Live, macros::flow, values::AnyPath},
    step::Step,
};

macro_rules! estop {
    ($name:literal) => {
        concat!("agent.estop:", $name)
    };
}

const LOG: &str = estop!("logger");
const LOGGED: &str = estop!("_logged_components");
const LOCK: &str = estop!("_log_lock");
const STAT_ERROR: &str = "<sentinel stat error>";
const FILE: &str = "ESTOP";

pub(super) const RULES: &[Rule] = &[
    flow!(estop!("sentinel_path"), |call| async { path(&Live::name(call, LOG)).await.map(|path| sent(path.0)) }).alone(),
    flow!(estop!("_candidate_sentinel_paths"), |call| async {
        let paths = paths(&Live::name(call, LOG)).await?;
        Ok::<_, HermesError>(paths.into_iter().map(|path| sent(path.0)).collect::<Vec<_>>())
    })
    .alone(),
    flow!(estop!("_sentinel_present"), |call, path: AnyPath| async move {
        is_there(&Live::name(call, LOG), &path.0).await
    })
    .alone(),
    flow!(estop!("is_engaged"), |call| async { is_engaged(&Live::name(call, LOG)).await }).alone(),
    flow!(estop!("engage"), |call, reason: Option<String>| async move {
        engage(&Live::name(call, LOG), reason).await.map(|path| sent(path.0))
    })
    .alone(),
    flow!(estop!("disengage"), |call| async { disengage(&Live::name(call, LOG)).await }).alone(),
    flow!(estop!("get_state"), |call| async { state(&Live::name(call, LOG)).await }).alone(),
    flow!(estop!("paused_reply"), |call| async {
        let Some(state) = state(&Live::name(call, LOG)).await? else {
            return Ok(None);
        };
        let reason = state.get("reason").filter(|reason| is_true(reason));
        let tag = reason.map_or_else(String::new, |reason| format!(" ({})", str_of(reason)));
        Ok::<_, HermesError>(Some(format!(
            "⏸️ Hermes is paused{tag}. New work is on hold; run `hermes resume` to pick things back up."
        )))
    })
    .alone(),
    flow!(estop!("pause_command"), |call, args: String| async move {
        command(&Live::name(call, LOG), strip(&args)).await
    })
    .alone(),
    flow!(estop!("check_paused"), |call, component: String| async move {
        let (near, logger) = (Live::name(call, LOG), Live::argument(call, "logger"));
        is_paused(&near, &component, &logger).await
    })
    .alone(),
];

async fn path(near: &Live<'_>) -> Step<AnyPath> {
    let home: AnyPath = near.other(estop!("_hermes_home")).call("", ()).await?;
    Ok(AnyPath(home.0.join(FILE)))
}

/// The file of the active home, and the one of the root of all profiles.
async fn paths(near: &Live<'_>) -> Step<Vec<AnyPath>> {
    let first = path(near).await?;
    let root = near
        .other(estop!("_canonical_root"))
        .call::<AnyPath>("", ());
    let root = match root.await {
        Err(error) if is_exception(near, &error).await? => return Ok(vec![first]),
        root => root?.0.join(FILE),
    };
    Ok(if real(&root) == real(&first.0) {
        vec![first]
    } else {
        vec![first, AnyPath(root)]
    })
}

/// A file that nobody can check counts as one that is there.
async fn is_there(near: &Live<'_>, path: &Path) -> Step<bool> {
    use std::io::ErrorKind::{NotADirectory, NotFound};
    let logged = near.other(LOGGED);
    let error = match fs::metadata(path) {
        Err(error) if !matches!(error.kind(), NotFound | NotADirectory) => error,
        found => {
            logged.call::<Value>("discard", [STAT_ERROR]).await?;
            return Ok(found.is_ok());
        }
    };
    if is_first(near, STAT_ERROR).await? {
        let text = "Cannot check pause sentinel %s (%s); treating Hermes as paused";
        let error = crate::helpers::folders::failed(&error, path);
        let args = (text, sent(path.to_owned()), error);
        near.other(LOG).call::<Value>("warning", args).await?;
    }
    Ok(true)
}

/// Whether the log has no line about this part since the pause began.
async fn is_first(near: &Live<'_>, component: &str) -> Step<bool> {
    let logged = near.other(LOGGED);
    let work = async {
        let is_known: bool = logged.call("__contains__", [component]).await?;
        logged.call::<Value>("add", [component]).await?;
        Ok(!is_known)
    };
    near.other(LOCK).hold("", work).await
}

async fn is_engaged(near: &Live<'_>) -> Step<bool> {
    for path in paths(near).await? {
        if is_there(near, &path.0).await? {
            return Ok(true);
        }
    }
    Ok(false)
}

async fn engage(near: &Live<'_>, reason: Option<String>) -> Step<AnyPath> {
    let path = path(near).await?;
    let utc = near.other(estop!("UTC"));
    let now = near.other(estop!("datetime")).part_of("now", [utc]).await?;
    let now: String = now.call("isoformat", ()).await?;
    let reason = reason.filter(|reason| !reason.is_empty());
    let note = json_dumps_pretty(&json!({"engaged_at": now, "reason": reason}));
    let folder = path.0.parent().unwrap_or(Path::new("/"));
    let written = note.is_ok_and(|note| {
        fs::create_dir_all(folder)
            .and_then(|()| fs::write(&path.0, note + "\n"))
            .is_ok()
    });
    if !written {
        // A file without a note stops the work too. When this fails, nothing else can help.
        drop(
            fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&path.0),
        );
    }
    Ok(path)
}

async fn disengage(near: &Live<'_>) -> Step<bool> {
    let mut lifted = false;
    for path in paths(near).await? {
        lifted |= fs::remove_file(&path.0).is_ok();
    }
    Ok(lifted)
}

/// Since when Hermes pauses and why. `None` when it does not.
async fn state(near: &Live<'_>) -> Step<Option<Map<String, Value>>> {
    if !is_engaged(near).await? {
        return Ok(None);
    }
    let mut is_found = false;
    let mut state = Value::Null;
    for path in paths(near).await? {
        if !is_there(near, &path.0).await? {
            continue;
        }
        is_found = true;
        let note = fs::read_to_string(&path.0).ok();
        let note = note.and_then(|note| {
            crate::python::parse(note.strip_prefix('\u{feff}').unwrap_or(&note)).ok()
        });
        if let Some(note) = note.filter(Value::is_object) {
            state = note;
            break;
        }
    }
    let field = |name: &str| {
        let value = state.get(name).filter(|value| is_true(value));
        (name.to_owned(), value.cloned().unwrap_or_default())
    };
    Ok(is_found.then(|| Map::from_iter([field("reason"), field("engaged_at")])))
}

async fn command(near: &Live<'_>, args: &str) -> Step<String> {
    let say = |key: &str, values: Value| near.other(estop!("t")).call_named("", [key], values);
    if ["off", "resume", "stop", "disengage"].contains(&args.to_lowercase().as_str()) {
        let is_lifted = disengage(near).await?;
        let key = if is_lifted {
            "gateway.pause.resumed"
        } else {
            "gateway.pause.not_paused"
        };
        return say(key, json!({})).await;
    }
    let suffix = async |reason: Value| -> Step<String> {
        if !is_true(&reason) {
            return Ok(String::new());
        }
        say("gateway.pause.reason_suffix", json!({"reason": reason})).await
    };
    if args.is_empty()
        && let Some(mut state) = state(near).await?
    {
        let suffix = suffix(state.remove("reason").unwrap_or_default()).await?;
        return say("gateway.pause.already_paused", json!({"suffix": suffix})).await;
    }
    engage(near, Some(args.to_owned())).await?;
    let suffix = suffix(args.into()).await?;
    say("gateway.pause.paused", json!({"suffix": suffix})).await
}

async fn is_paused(near: &Live<'_>, component: &str, logger: &Live<'_>) -> Step<bool> {
    if !is_engaged(near).await? {
        let forget = near.other(LOGGED).call::<Value>("discard", [component]);
        near.other(LOCK).hold("", forget).await?;
        return Ok(false);
    }
    if is_first(near, component).await? {
        let state = state(near).await?.unwrap_or_default();
        let reason = state.get("reason").filter(|reason| is_true(reason));
        let suffix = reason.map(|reason| format!(" (reason: {})", str_of(reason)));
        let text =
            "%s dispatch paused by global emergency stop%s — remove with `hermes resume` (%s)";
        let path = text_of(near).await?;
        let args = (text, component, suffix.unwrap_or_default(), path);
        logger.call::<Value>("info", args).await?;
    }
    Ok(true)
}

async fn text_of(near: &Live<'_>) -> Step<String> {
    Ok(text(&path(near).await?.0))
}
