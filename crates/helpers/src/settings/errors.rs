//! What Hermes says about a settings file that it cannot read. It is `hermes_cli.config_read_errors`.

use std::path::Path;

use serde_json::{Map, Value, json};

use super::{
    Dictionary,
    backend::{self, is_os},
    files::{Version, version},
};
use crate::{
    helpers::{homes::shown, paths::text},
    python::{class_name, repr, strip, words},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{AnyPath, Tuple},
    },
    step::{Step, except},
};

macro_rules! errors {
    ($name:literal) => {
        concat!("hermes_cli.config_read_errors:", $name)
    };
}

pub(super) const FAILED: &str = errors!("FailedConfigRead");
pub(super) const EMPTY: &str = errors!("EmptyConfigRead");
pub(super) const FAILURES: &str = errors!("_CONFIG_PARSE_FAILURES");
const WARNED: &str = errors!("_CONFIG_PARSE_WARNED");
const SECTIONS: &str = errors!("_SECTION_WARNED");

pub(super) const RULES: &[Rule] = &[
    flow!(errors!("_yaml_error_location"), |call| async {
        Fault::of(&Live::argument(call, "exc"))
            .await
            .map(|fault| fault.place())
    }),
    flow!(errors!("_yaml_error_details"), |call| async {
        Fault::of(&Live::argument(call, "exc"))
            .await
            .map(|fault| fault.details)
    }),
    flow!(
        errors!("format_config_parse_failure"),
        |call, config_path: AnyPath, fallback: String| async move {
            let fault = Fault::of(&Live::argument(call, "exc")).await?;
            Ok::<_, HermesError>(fault.message(&config_path.0, &fallback))
        }
    )
    .alone(),
    flow!(
        errors!("_warn_config_parse_failure"),
        |call, config_path: AnyPath, fallback: String| async move {
            let fault = Fault::of(&Live::argument(call, "exc")).await?;
            warn(&Live::name(call, WARNED), &config_path.0, &fault, &fallback).await
        }
    )
    .alone(),
    flow!(
        errors!("section_mapping"),
        |call, config: Value, key: String| async move {
            let config = Dictionary::or_empty(Some(&config));
            section(&Live::name(call, WARNED), &config, &key).await
        }
    )
    .alone(),
    flow!(
        errors!("_failure_version"),
        |call, path: AnyPath| async move {
            let version = failure_version(&Live::name(call, WARNED), &path.0).await?;
            Ok::<_, HermesError>(Tuple { items: version })
        }
    )
    .alone(),
    flow!(errors!("get_active_config_parse_failure"), |call| async {
        let near = Live::name(call, FAILURES);
        let work = async {
            let path = super::path_of_config(&near).await?;
            let name = text(&path);
            if !near.call::<bool>("__contains__", [&name]).await? {
                return Ok(None);
            }
            let version = failure_version(&near, &path).await?;
            match super::files::of_version(&near, &name, &version).await? {
                Some(row) => row.item(version.len()).await,
                None => Ok(None),
            }
        };
        except(work.await).map(|found| found.ok().flatten())
    })
    .alone(),
    flow!(
        errors!("FailedConfigRead.__init__"),
        |call, fallback: Value| async move {
            let me = Live::argument(call, "self");
            me.other("builtins:dict.__init__")
                .call::<Value>("", (&me, me.given("data")))
                .await?;
            me.set("read_error", me.given("error")).await?;
            me.set("fallback", fallback).await?;
            me.set("cache_key", me.given("cache_key")).await
        }
    ),
    flow!(
        errors!("EmptyConfigRead.__init__"),
        |call, empty: Value| async move {
            let me = Live::argument(call, "self");
            me.other("builtins:dict.__init__")
                .call::<Value>("", (&me, me.given("data")))
                .await?;
            me.set("_empty", empty).await
        }
    ),
    flow!(errors!("EmptyConfigRead.copy"), |call| async {
        let me = Live::argument(call, "self");
        let empty: Value = me.field("_empty").await?;
        let rows: Value = me.other("builtins:dict.copy").call("", [&me]).await?;
        me.other(EMPTY)
            .part_of_named("", [rows], json!({"empty": empty}))
            .await
    }),
    flow!(errors!("EmptyConfigRead.carry"), |call| async {
        let (class, data) = (Live::argument(call, "cls"), Live::argument(call, "data"));
        if is_empty_read(&Live::argument(call, "source")).await? {
            return class.part_of("", [data]).await;
        }
        Ok::<_, HermesError>(data)
    }),
    flow!(errors!("_lost_on_disk_paths"), |call,
                                           existing: Value,
                                           proposed: Value,
                                           prefix: Tuple<
        Vec<String>,
    >| async move {
        let rows = |value: &Value| Dictionary::or_empty(Some(value));
        Ok::<_, HermesError>(lost(&rows(&existing), &rows(&proposed), &prefix.items))
    }),
    flow!(
        errors!("_refuse_empty_read_overwrite"),
        |call, config_path: AnyPath, existing: Value, proposed: Value| async move {
            let source = Live::argument(call, "source");
            let (old, new) = (
                Dictionary::or_empty(Some(&existing)),
                Dictionary::or_empty(Some(&proposed)),
            );
            refuse_empty(&source, &config_path.0, &old, &new).await
        }
    )
    .alone(),
    flow!(errors!("_mark_empty_read_saved"), |call| async {
        mark_saved(&Live::argument(call, "source")).await
    }),
    flow!(errors!("_read_error_fix"), |call| async {
        Fault::of(&Live::argument(call, "exc"))
            .await
            .map(|fault| fault.fix())
    }),
    flow!(
        errors!("_refuse_failed_read"),
        |call, config_path: AnyPath| async move {
            refuse_failed(&Live::argument(call, "data"), &config_path.0).await
        }
    )
    .alone(),
    flow!(
        errors!("_refuse_overwrite"),
        |call, config_path: AnyPath, reason: String, fix: String| async move {
            let fault = Fault::of(&Live::argument(call, "exc")).await?;
            Ok::<_, HermesError>(fault.refusal(&config_path.0, &reason, &fix))
        }
    )
    .alone(),
    flow!(errors!("_backups_dir_display"), |call| async {
        shown_backups(&Live::name(call, WARNED)).await
    })
    .alone(),
];

/// What the messages say about an error.
pub(crate) struct Fault {
    /// The error itself, for a function that keeps it.
    pub(crate) error: Value,
    line: Option<i64>,
    pub(crate) details: String,
    text: String,
    pub(crate) is_os: bool,
    is_denied: bool,
    exit: Option<Value>,
}

pub(super) const FIX_RIGHTS: &str = "Fix the file permissions or move it aside first.";

fn details(problem: &Value, text: &str) -> String {
    let text = match problem {
        Value::String(problem) if !problem.is_empty() => problem,
        _ => strip(text),
    };
    words(text).collect::<Vec<_>>().join(" ")
}

impl Fault {
    async fn of(error: &Live<'_>) -> Step<Self> {
        let mut line = None;
        for name in ["problem_mark", "context_mark"] {
            if let Some(mark) = error.known_field::<Value>(name).await?
                && !mark.is_null()
            {
                let mark = error.part(name).await?;
                line = mark
                    .known_field("line")
                    .await?
                    .and_then(|line: Value| line.as_i64());
                break;
            }
        }
        let text: String = error.function("builtins:str", [error]).await?;
        let problem = error.known_field("problem").await?.unwrap_or_default();
        let exit = error.is_one_of(&["builtins:SystemExit"]).await?;
        Ok(Self {
            error: json!(error),
            line,
            details: details(&problem, &text),
            is_os: error.is_one_of(&["builtins:OSError"]).await?,
            is_denied: error.is_one_of(&["builtins:PermissionError"]).await?,
            exit: if exit {
                Some(error.field("code").await?)
            } else {
                None
            },
            text,
        })
    }

    pub(crate) async fn known(near: &Live<'_>, error: &HermesError) -> Step<Self> {
        let text = error.text();
        Ok(Self {
            error: json!(error),
            line: error.field("problem_line").as_i64(),
            details: details(error.field("problem"), &text),
            is_os: is_os(near, error).await?,
            is_denied: error.is("builtins:PermissionError"),
            exit: None,
            text,
        })
    }

    fn place(&self) -> String {
        self.line
            .map_or_else(String::new, |line| format!("line {}", line + 1))
    }

    fn fix(&self) -> &'static str {
        if self.is_denied {
            FIX_RIGHTS
        } else {
            "Try again; run `hermes config check` if it keeps failing."
        }
    }

    fn message(&self, path: &Path, fallback: &str) -> String {
        let (path, place) = (text(path), self.place());
        let now = match fallback {
            "last-known-good" => {
                "Hermes is running on the settings it loaded before the edit until it is fixed, so recent changes are not applied."
            }
            "last-known-good-backup" => {
                "Hermes is running on your last good settings until it is fixed, so recent changes are not applied."
            }
            "refuse-write" => "Nothing was written, so the existing file is preserved.",
            _ => {
                "Hermes is running on default settings until it is fixed, so none of your saved settings are applied."
            }
        };
        if self.is_os {
            return format!(
                "Your settings file ({path}) could not be read. {now} {}",
                self.fix()
            );
        }
        let at = if place.is_empty() {
            String::new()
        } else {
            format!(" at {place}")
        };
        let place = if place.is_empty() {
            "the problem"
        } else {
            &place
        };
        format!(
            "Your settings file ({path}) has a formatting error{at}. {now} Open it with `hermes config edit`, fix {place}, then run `hermes config check`."
        )
    }

    /// The error of a function that does not write over a file it could not read.
    pub(crate) fn refusal(&self, path: &Path, reason: &str, fix: &str) -> HermesError {
        let place = self.place();
        let at = if place.is_empty() {
            String::new()
        } else {
            format!(" ({place})")
        };
        let text = format!(
            "Your settings file ({}) {reason}{at}, so this change was not saved. {fix} Details: {}",
            text(path),
            self.details
        );
        HermesError::new("builtins:RuntimeError", text)
    }
}

async fn failure_version(near: &Live<'_>, path: &Path) -> Step<Version> {
    if let Ok(version) = version(path, true) {
        return Ok(version);
    }
    let mut version = backend::version(near, path).await?;
    version.push(Value::Null);
    Ok(version)
}

/// Says one time for each version of the file that Hermes cannot read it, and keeps a copy of it.
pub(crate) async fn warn(near: &Live<'_>, path: &Path, fault: &Fault, fallback: &str) -> Step<()> {
    let name = text(path);
    let note = async {
        let version = backend::version(near, path).await?;
        let mut row = failure_version(near, path).await?;
        row.push(fault.text.clone().into());
        near.other(FAILURES)
            .put("", &name, Tuple { items: row })
            .await?;
        Ok(version)
    };
    let version = match backend::or_none(near, note.await).await? {
        Some(version) => version,
        None => vec![json!(0); 4],
    };
    let key: Vec<Value> = std::iter::once(name.into()).chain(version).collect();
    let (warned, key) = (near.other(WARNED), Tuple { items: key });
    if warned.call("__contains__", [&key]).await? {
        return Ok(());
    }
    warned.call::<Value>("add", [&key]).await?;
    let mut line = fault.message(path, fallback);
    if !fault.is_os
        && let Some(copy) = super::backups::make(near, path, "corrupt").await?
    {
        line = format!(
            "{line} A copy of the broken file was saved to {}.",
            text(&copy)
        );
    }
    let logger = near.other(errors!("logger"));
    logger
        .call::<()>("warning", ("%s Details: %s", &line, &fault.details))
        .await?;
    let line = format!(
        "⚠️  hermes config: {line}\n    Details: {}\n",
        fault.details
    );
    let screen = near.other("sys:stderr");
    let write = async {
        screen.call::<Value>("write", [line]).await?;
        screen.call::<Value>("flush", ()).await
    };
    except(write.await)?.ok();
    Ok(())
}

/// A part of the settings. Another kind of value there gives a warning, and the part is empty.
pub(crate) async fn section(near: &Live<'_>, config: &Dictionary, key: &str) -> Step<Dictionary> {
    let value = config.value(key);
    if let Some(section) = Dictionary::of(&value) {
        return Ok(section);
    }
    if value.is_null() {
        return Ok(Dictionary::default());
    }
    let kind = class_name(&value);
    let number: Value = near.function("builtins:hash", [repr(&value)]).await?;
    let (warned, seen) = (
        near.other(SECTIONS),
        Tuple {
            items: (key, kind, number),
        },
    );
    if !warned.call::<bool>("__contains__", [&seen]).await? {
        warned.call::<Value>("add", [&seen]).await?;
        let text = "Ignoring the '%s' section of config.yaml: expected settings, found a value of type %s. Run `hermes config edit` to fix it.";
        near.other(errors!("logger"))
            .call::<()>("warning", (text, key, kind))
            .await?;
    }
    Ok(Dictionary::default())
}

async fn is_empty_read(source: &Live<'_>) -> Step<bool> {
    Ok(source.is_one_of(&[EMPTY]).await? && source.part("_empty").await?.is_true().await?)
}

pub(crate) async fn mark_saved(source: &Live<'_>) -> Step<()> {
    if source.is_one_of(&[EMPTY]).await? {
        source.set("_empty", false).await?;
    }
    Ok(())
}

fn lost(old: &Dictionary, new: &Dictionary, prefix: &[String]) -> Vec<String> {
    let mut all = Vec::new();
    for (key, old_value) in &old.0 {
        let mut path = prefix.to_vec();
        path.push(crate::python::str_of(key));
        let Some(new_value) = new.get(key) else {
            all.push(path.join("."));
            continue;
        };
        if let Some(old) = Dictionary::of(old_value) {
            match Dictionary::of(new_value) {
                Some(new) => all.extend(lost(&old, &new, &path)),
                None => all.push(path.join(".")),
            }
        } else if new_value.is_boolean() != old_value.is_boolean()
            || !crate::python::equal(new_value, old_value)
        {
            all.push(path.join("."));
        }
    }
    all
}

/// The first names of a list, and how many more there are.
pub(crate) fn first_names(names: &[String]) -> String {
    let more = if names.len() > 12 {
        format!(", +{} more", names.len() - 12)
    } else {
        String::new()
    };
    names
        .iter()
        .take(12)
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(", ")
        + &more
}

/// An error when the settings were empty at the read, and another program wrote some in between.
pub(crate) async fn refuse_empty(
    source: &Live<'_>,
    path: &Path,
    existing: &Dictionary,
    proposed: &Dictionary,
) -> Step<()> {
    if existing.0.is_empty() || !is_empty_read(source).await? {
        return Ok(());
    }
    backend::refuse(source).await?;
    let lost = lost(existing, proposed, &[]);
    if lost.is_empty() {
        return Ok(());
    }
    let line = format!(
        "Your settings file ({}) was empty when these settings were loaded, but now holds saved settings this write would lose or reset ({}), so this change was not saved. Retry once the other writer finishes.",
        text(path),
        first_names(&lost)
    );
    source
        .other(errors!("logger"))
        .call::<()>("error", ("%s", &line))
        .await?;
    Err(backend::write_error(line, "config_empty_read_refused"))
}

/// An error when the settings to write come from a read that failed.
pub(crate) async fn refuse_failed(data: &Live<'_>, path: &Path) -> Step<()> {
    if !data.is_one_of(&[FAILED]).await? {
        return Ok(());
    }
    let fault = Fault::of(&data.part("read_error").await?).await?;
    if fault.is_os {
        return Err(fault.refusal(path, "could not be read", fault.fix()));
    }
    if let Some(code) = &fault.exit {
        let code = crate::python::str_of(code);
        let text = format!("The config could not be read, so this change was not saved: {code}");
        return Err(HermesError::new("builtins:RuntimeError", text));
    }
    Err(fault.refusal(path, "has a formatting error", &fix_yaml(data).await?))
}

async fn shown_backups(near: &Live<'_>) -> Step<String> {
    Ok(format!("{}/backups/config/", shown(near, None).await?))
}

pub(super) async fn fix_yaml(near: &Live<'_>) -> Step<String> {
    Ok(format!(
        "Fix it with `hermes config edit` and check with `hermes config check`, or copy the newest good file from {} over config.yaml.",
        shown_backups(near).await?
    ))
}

/// The error of a file that has no dictionary at its top.
pub(super) fn no_mapping(value: &Value) -> HermesError {
    let text = format!(
        "top-level YAML must be a mapping, got {}",
        class_name(value)
    );
    HermesError::new("builtins:TypeError", text)
}

/// Settings that Hermes made without the file, with the error that says why.
pub(super) async fn failed_read<'a>(
    near: &Live<'a>,
    data: Value,
    fault: &Fault,
    more: Value,
) -> Step<Live<'a>> {
    let mut named: Map<String, Value> = more.as_object().cloned().unwrap_or_default();
    named.insert("error".to_owned(), fault.error.clone());
    near.other(FAILED)
        .part_of_named("", [data], Value::Object(named))
        .await
}

pub(super) async fn empty_read<'a>(near: &Live<'a>, data: Option<Value>) -> Step<Live<'a>> {
    match data {
        Some(data) => near.other(EMPTY).part_of("", [data]).await,
        None => near.other(EMPTY).part_of("", ()).await,
    }
}
