//! What the store has, and what it must have. It is `pm/lock.py`.
//!
//! `lock.json` is a part of Hermes: it has the version and the check sums of each package. `facts.json` is in the
//! store: it has what is really there. Many installations can share one store, so a package can have a row for each
//! of them.

use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

use serde_json::{Value, json};

use crate::{
    Step,
    environments::store_root,
    near::{Fields, failed, json as parsed, real, repo_root, value_error},
    python::{is_true, repr, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{HermesPath, Plain, Tuple},
    },
};

const MODULE: &str = "pm.lock";
const SCHEMA: u32 = 1;
const STORE: &str = "{{store}}";

macro_rules! named {
    ($name:literal) => {
        concat!("pm.lock:", $name)
    };
}

pub(super) const RULES: &[Rule] = &[
    flow!(
        named!("Facts.__init__"),
        |call, path: HermesPath, strict: bool| async {
            let near = Live::name(call, MODULE);
            let packages = read(&near, &path.path, strict).await?;
            let me = Live::argument(call, "self");
            me.set("path", path).await?;
            me.set("_packages", Plain(packages.into())).await
        }
    ),
    plain!(named!("Facts.get"), &["_packages"], |call, name: String| {
        call.need::<Plain>("_packages")?
            .0
            .get(&name)
            .cloned()
            .map(Plain)
    }),
    plain!(
        named!("Facts.variants"),
        &["_packages"],
        |call, name: String| {
            let Plain(packages) = call.need("_packages")?;
            let rows = packages.get(&name).map_or_else(Vec::new, rows);
            Tuple {
                items: rows
                    .into_iter()
                    .map(|row| Plain(row.clone().into()))
                    .collect::<Vec<_>>(),
            }
        }
    ),
    plain!(
        named!("Facts.env_for"),
        &["_packages"],
        |call, name: String, store_root: HermesPath| {
            let Plain(packages) = call.need("_packages")?;
            let fields = packages.get(&name).and_then(Value::as_object);
            let variables = fields.map(|fields| {
                let store = &store_root.path;
                Row { fields, store }.variables()
            });
            Plain(variables.unwrap_or_default().into())
        }
    ),
];

/// The packages in a file with a state. A file that is not there, or that nobody can read, has none.
///
/// A text that is no state is kept next to it for a look, because the next change would delete it.
pub(crate) async fn read(near: &Live<'_>, path: &Path, is_strict: bool) -> Step<Fields> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if is_strict && error.kind() != ErrorKind::NotFound => {
            return Err(failed(&error, path));
        }
        Err(_) => return Ok(Fields::new()),
    };
    let text = String::from_utf8(bytes)
        .map_err(|error| value_error(format!("'utf-8' codec can't decode the file: {error}")))?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    if let Ok(Value::Object(mut state)) = parsed(text)
        && state.get("schema") == Some(&json!(SCHEMA))
        && let Some(Value::Object(packages)) = state.remove("packages")
    {
        return Ok(packages);
    }
    if is_strict {
        let path = path.display();
        return Err(value_error(format!(
            "cannot read recorded package state: {path}"
        )));
    }
    if !text.trim().is_empty() {
        let store = store_root(near, &repo_root(near).await?, true).await?;
        let is_shipped =
            path.parent() == Some(&store) && store.with_file_name("manifest.json").is_file();
        if is_shipped {
            tracing::warn!(target: "pm.lock", "invalid shipped state file: {}", path.display());
        } else {
            // The copy is only for a look, so the work goes on without it.
            fs::write(path.with_extension("corrupt"), text).ok();
        }
    }
    Ok(Fields::new())
}

/// The row of this installation, and then the rows of the other ones.
fn rows(fact: &Value) -> Vec<&Fields> {
    let with_entry = |row: &'_ Value| row.as_object().is_some_and(|row| row.contains_key("entry"));
    if !with_entry(fact) {
        return Vec::new();
    }
    let others = fact["previous"].as_array().into_iter().flatten();
    std::iter::once(fact)
        .chain(others.filter(|row| with_entry(row)))
        .filter_map(Value::as_object)
        .collect()
}

/// What is in a store.
pub(crate) struct Facts {
    pub(crate) store: PathBuf,
    packages: Fields,
}

impl Facts {
    pub(crate) async fn read(near: &Live<'_>, store: PathBuf) -> Step<Self> {
        let packages = read(near, &store.join("facts.json"), false).await?;
        Ok(Self { store, packages })
    }

    /// All rows of a package. The first one is the selected one.
    pub(crate) fn rows(&self, name: &str) -> Vec<Row<'_>> {
        let rows = self.packages.get(name).map_or_else(Vec::new, rows);
        rows.into_iter()
            .map(|fields| Row {
                fields,
                store: &self.store,
            })
            .collect()
    }
}

/// A package in a store.
#[derive(Clone, Copy)]
pub(crate) struct Row<'a> {
    fields: &'a Fields,
    store: &'a Path,
}

impl Row<'_> {
    /// The folder of the package.
    pub(crate) fn folder(&self) -> PathBuf {
        self.store.join(self.word("entry"))
    }

    pub(crate) fn word(&self, name: &str) -> &str {
        self.fields
            .get(name)
            .and_then(Value::as_str)
            .unwrap_or_default()
    }

    /// Whether it is exactly what `lock.json` asks for.
    pub(crate) fn is(&self, version: Option<&str>, identity: Option<&Identity>) -> bool {
        let has_version = version.is_none_or(|version| self.word("version") == version);
        let has_identity = identity.is_none_or(|(target, sums)| {
            let known = self.fields.get("artifacts").and_then(Value::as_array);
            self.word("target") == target
                && known.is_some_and(|known| {
                    known
                        .iter()
                        .map(Value::as_str)
                        .eq(sums.iter().map(|sum| Some(sum.as_str())))
                })
        });
        has_version && has_identity
    }

    /// Whether somebody can still use it, although `lock.json` asks for another version.
    pub(crate) fn is_whole_for(&self, target: &str) -> bool {
        let has = |name| self.fields.get(name).is_some_and(is_true);
        self.word("target") == target && has("artifacts") && has("digest")
    }

    /// The variables that a program needs for this package. `PATH` is a list of folders.
    pub(crate) fn variables(&self) -> Fields {
        let store = self.store.to_string_lossy();
        let full = |value: &Value| Value::from(str_of(value).replace(STORE, &store));
        let variables = self.fields.get("env").and_then(Value::as_object);
        variables
            .into_iter()
            .flatten()
            .map(|(name, value)| {
                let value = match value {
                    Value::Array(items) => items.iter().map(full).collect(),
                    value => full(value),
                };
                (name.clone(), value)
            })
            .collect()
    }
}

/// The kind of computer, and the check sums of the archives that a package comes from.
pub(crate) type Identity = (String, Vec<String>);

/// `lock.json`: what must be there.
pub(crate) struct Lockfile(Fields);

impl Lockfile {
    pub(crate) async fn read(near: &Live<'_>) -> Step<Self> {
        let path: HermesPath = near.function("pm.paths:lockfile_path", ()).await?;
        Ok(Self(read(near, &real(&path.path), false).await?))
    }

    pub(crate) fn version(&self, name: &str) -> Option<&str> {
        self.0.get(name)?.get("version")?.as_str()
    }

    pub(crate) fn names(&self) -> Vec<&str> {
        let mut names: Vec<_> = self.0.keys().map(String::as_str).collect();
        names.sort_unstable();
        names
    }

    /// The check sums that a package must have. It is `None` when there is no archive for this kind of computer.
    pub(crate) fn identity(&self, name: &str, target: &str) -> Step<Option<Identity>> {
        let all = self
            .0
            .get(name)
            .map_or(&Value::Null, |row| &row["artifacts"]);
        let of = |target| all.get(target).filter(|found| !found.is_null());
        let Some(found) = of(target).or_else(|| of("any")) else {
            return Ok(None);
        };
        let archives = match found {
            Value::Array(archives) => archives.iter().collect(),
            archive => vec![archive],
        };
        let sums: Vec<String> = archives
            .into_iter()
            .map(|archive| {
                check_sum(archive).map(str::to_owned).ok_or_else(|| {
                    let archive = repr(archive);
                    value_error(format!(
                        "malformed artifact pin for {name}/{target}: {archive}"
                    ))
                })
            })
            .collect::<Result<_, HermesError>>()?;
        Ok((!sums.is_empty()).then(|| (target.to_owned(), sums)))
    }
}

/// The check sum of an archive with an address. Without one, nobody can say that the archive is the right one.
fn check_sum(archive: &Value) -> Option<&str> {
    let address = archive.get("url")?.as_str()?;
    let sum = archive.get("sha256")?.as_str()?;
    let is_sum = sum.len() == 64
        && sum
            .bytes()
            .all(|letter| matches!(letter, b'0'..=b'9' | b'a'..=b'f'));
    (!address.is_empty() && is_sum).then_some(sum)
}
