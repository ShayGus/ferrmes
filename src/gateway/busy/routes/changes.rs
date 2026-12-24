//! The changes of a route: a stop, a turn that starts or ends, and what a crash left behind.

use std::collections::HashSet;

use serde_json::{Value, json};

use super::own;
use crate::gateway::{
    busy::{Step, fields},
    python::{equal, is_true},
    rules::{live::Live, values::Plain},
};

/// A change that goes into memory at once, and to the database after that.
pub(super) enum Change<'a> {
    /// A function of Python makes the change. It says `False` when there is nothing to write.
    Python(Live<'a>),
    /// The same, but only an answer that counts as true is a change.
    PythonIfTrue(Live<'a>),
    /// The person stopped the chat.
    Stop,
    /// The same for more than one chat.
    StopAll(HashSet<String>),
    /// A small value that belongs to the chat.
    Metadata {
        key: String,
        value: Option<Live<'a>>,
    },
    /// Commands run without a question, or the setting of the start counts again.
    Yolo(Option<bool>),
    /// The turn ended with a restart, and it goes on.
    Resume(String),
    /// A clean stop leaves no running turn.
    Forget,
    /// After a crash, a turn that ran a short time ago goes on.
    Recover {
        now: Live<'a>,
        seconds: f64,
        most_age: f64,
    },
}

impl Change<'_> {
    /// Changes a route. `None` means no change, and `true` is one that the answer of the function counts.
    pub(super) async fn apply(&self, entry: &Live<'_>) -> Step<Option<bool>> {
        match self {
            Self::Python(change) => {
                let is_no = match change.make("", [entry]).await? {
                    Some(answer) => entry.function("operator:is_", (answer, false)).await?,
                    None => false,
                };
                Ok((!is_no).then_some(true))
            }
            Self::PythonIfTrue(change) => Ok(change.says("", [entry]).await?.then_some(true)),
            Self::Stop => {
                entry.set("suspended", true).await?;
                Ok(Some(true))
            }
            Self::StopAll(keys) => {
                let (key, is_stopped): (String, Value) =
                    fields(entry, &["session_key", "suspended"]).await?;
                if !keys.contains(&key) || is_true(&is_stopped) {
                    return Ok(None);
                }
                entry.set("suspended", true).await?;
                Ok(Some(true))
            }
            Self::Metadata { key, value } => {
                entry.put("metadata", key, value).await?;
                Ok(Some(true))
            }
            Self::Yolo(wanted) => {
                if entry.field::<Option<bool>>("yolo").await? == *wanted {
                    return Ok(None);
                }
                entry.set("yolo", wanted).await?;
                Ok(Some(true))
            }
            Self::Resume(reason) => {
                // A stop of the person is stronger than a restart.
                if entry.is_on("suspended").await? {
                    return Ok(None);
                }
                resume(
                    entry,
                    reason,
                    &own(entry, "session_lifecycle", "_now")
                        .part_of("", ())
                        .await?,
                )
                .await?;
                Ok(Some(true))
            }
            Self::Forget => {
                if !entry.is_on("active_turn_token").await?
                    && entry.child("active_turn_started_at").await?.is_none()
                {
                    return Ok(None);
                }
                forget(entry).await?;
                Ok(Some(true))
            }
            Self::Recover {
                now,
                seconds,
                most_age,
            } => {
                if !entry.is_on("active_turn_token").await? {
                    return Ok(None);
                }
                let mut is_new = false;
                if is_running(entry, *seconds, *most_age).await? {
                    is_new = !entry.is_on("resume_pending").await?;
                    if is_new {
                        resume(entry, "restart_interrupted", now).await?;
                    } else if entry.child("last_resume_marked_at").await?.is_none() {
                        entry.set("last_resume_marked_at", now).await?;
                    }
                }
                forget(entry).await?;
                Ok(Some(is_new))
            }
        }
    }
}

async fn resume(entry: &Live<'_>, reason: &str, now: &Live<'_>) -> Step<()> {
    entry.set("resume_pending", true).await?;
    entry.set("resume_reason", reason).await?;
    entry.set("last_resume_marked_at", now).await
}

async fn forget(entry: &Live<'_>) -> Step<()> {
    entry.set("active_turn_token", Value::Null).await?;
    entry.set("active_turn_started_at", Value::Null).await
}

/// Whether a turn still ran when the program died, and that was not too long ago.
pub(super) async fn is_running(entry: &Live<'_>, now: f64, most_age: f64) -> Step<bool> {
    let started_at = entry.child("active_turn_started_at").await?;
    let (token, is_stopped): (Value, Value) =
        fields(entry, &["active_turn_token", "suspended"]).await?;
    let Some(started_at) = started_at.filter(|_| is_true(&token) && !is_true(&is_stopped)) else {
        return Ok(false);
    };
    Ok(most_age <= 0.0 || now - started_at.call::<f64>("timestamp", ()).await? <= most_age)
}

pub(super) async fn iso(time: Option<&Live<'_>>) -> Step<Option<String>> {
    match time {
        Some(time) => time.call("isoformat", ()).await,
        None => Ok(None),
    }
}

/// What a change does that goes to the database first.
pub(super) enum Plan<'a> {
    /// There is nothing to change, and the answer is no.
    Stop,
    /// It is as wanted already.
    Same,
    /// Write this row, and change the route in memory after that. The second part goes to that change.
    Write(Value, Option<Live<'a>>),
}

/// A change that goes to the database first, and into memory only when that worked.
pub(super) enum Candidate<'a> {
    Python {
        prepare: Live<'a>,
        publish: Live<'a>,
    },
    /// A turn starts or ends. With `expected`, only the turn with this name can end.
    Turn {
        token: Option<String>,
        started_at: Option<Live<'a>>,
        expected: Option<String>,
    },
    /// The chat went on after a restart.
    Resumed,
    /// The person chose another model for the chat.
    Model(Value),
}

impl<'a> Candidate<'a> {
    pub(super) async fn prepare(&self, entry: &Live<'a>) -> Step<Plan<'a>> {
        match self {
            Self::Python { prepare, .. } => {
                let plan = prepare.part_of("", [entry]).await?;
                let action: String = plan.value(0).await?;
                Ok(match action.as_str() {
                    "abort" => Plan::Stop,
                    "noop" => Plan::Same,
                    _ => {
                        let Plain(row) = plan.value(1).await?;
                        Plan::Write(row, plan.item(2).await?)
                    }
                })
            }
            Self::Turn {
                token,
                started_at,
                expected,
            } => {
                if is_other(entry, expected.as_ref()).await? {
                    return Ok(Plan::Stop);
                }
                let Plain(mut row) = entry.call("to_dict", ()).await?;
                row["active_turn_token"] = json!(token);
                row["active_turn_started_at"] = json!(iso(started_at.as_ref()).await?);
                let touched = match started_at {
                    Some(_) => Some(
                        own(entry, "session_lifecycle", "_now")
                            .part_of("", ())
                            .await?,
                    ),
                    None => None,
                };
                if let Some(now) = iso(touched.as_ref()).await? {
                    // An older program looks at this time after a crash.
                    row["updated_at"] = json!(now);
                }
                Ok(Plan::Write(row, touched))
            }
            Self::Resumed => {
                if !entry.is_on("resume_pending").await? {
                    return Ok(Plan::Stop);
                }
                let Plain(mut row) = entry.call("to_dict", ()).await?;
                row["resume_pending"] = json!(false);
                row["resume_reason"] = Value::Null;
                row["last_resume_marked_at"] = Value::Null;
                Ok(Plan::Write(row, None))
            }
            Self::Model(model) => {
                if equal(&entry.field("model_override").await?, model) {
                    return Ok(Plan::Same);
                }
                let replace = entry.other("dataclasses:replace");
                let new = replace
                    .part_of_named("", [entry], json!({"model_override": model}))
                    .await?;
                let Plain(row) = new.call("to_dict", ()).await?;
                Ok(Plan::Write(row, None))
            }
        }
    }

    pub(super) async fn publish(&self, entry: &Live<'a>, state: Option<Live<'a>>) -> Step<bool> {
        match self {
            Self::Python { publish, .. } => publish.says("", (entry, state)).await,
            Self::Turn {
                token,
                started_at,
                expected,
            } => {
                if is_other(entry, expected.as_ref()).await? {
                    return Ok(false);
                }
                entry.set("active_turn_token", token).await?;
                entry.set("active_turn_started_at", started_at).await?;
                if let Some(touched) = state {
                    entry.set("updated_at", touched).await?;
                }
                Ok(true)
            }
            Self::Resumed => {
                if !entry.is_on("resume_pending").await? {
                    return Ok(false);
                }
                entry.set("resume_pending", false).await?;
                entry.set("resume_reason", Value::Null).await?;
                entry.set("last_resume_marked_at", Value::Null).await?;
                Ok(true)
            }
            Self::Model(model) => {
                entry.set("model_override", model).await?;
                Ok(true)
            }
        }
    }
}

/// Whether another turn has the chat now.
async fn is_other(entry: &Live<'_>, expected: Option<&String>) -> Step<bool> {
    match expected {
        Some(expected) => {
            let known: Option<String> = entry.field("active_turn_token").await?;
            Ok(known.as_ref() != Some(expected))
        }
        None => Ok(false),
    }
}
