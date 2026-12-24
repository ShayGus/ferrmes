//! What the package tool asks the rest of Hermes: variables, the home and the folder of the installed Hermes. And the
//! values that both give each other.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use serde_json::{Map, Value};

use crate::{
    Step, files,
    python::{self, strip},
    rules::{HermesError, live::Live, values::HermesPath},
};

/// The fields of a JSON object.
pub(crate) type Fields = Map<String, Value>;

const ENVIRON: &str = "os:environ";

/// The path as an object of Python.
pub(crate) fn sent(path: PathBuf) -> HermesPath {
    HermesPath { path }
}

/// The text of a path.
pub(crate) fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// `Path(path).resolve()`. The last parts do not have to exist.
pub(crate) fn real(path: &Path) -> PathBuf {
    if let Ok(real) = fs::canonicalize(path) {
        return real;
    }
    let full = if path.is_absolute() {
        path.to_owned()
    } else {
        std::env::current_dir().unwrap_or_default().join(path)
    };
    files::resolve(&full)
}

/// The variable with this name, also when it is empty.
pub(crate) async fn var(near: &Live<'_>, name: &str) -> Step<Option<String>> {
    near.other(ENVIRON).call("get", [name]).await
}

/// The variable without the space around it. It is empty when there is none.
pub(crate) async fn word(near: &Live<'_>, name: &str) -> Step<String> {
    let text = var(near, name).await?;
    Ok(text.map_or_else(String::new, |text| strip(&text).to_owned()))
}

/// `dict(os.environ)`.
pub(crate) async fn variables(near: &Live<'_>) -> Step<Fields> {
    near.function("builtins:dict", [near.other(ENVIRON)]).await
}

/// The folder with the code of the installed Hermes.
pub(crate) async fn repo_root(near: &Live<'_>) -> Step<PathBuf> {
    let root: HermesPath = near.function("pm.paths:repo_root", ()).await?;
    Ok(root.path)
}

/// The home of Hermes that this task has.
pub(crate) async fn hermes_home(near: &Live<'_>) -> Step<PathBuf> {
    let home: HermesPath = near
        .function("hermes_constants:get_hermes_home", ())
        .await?;
    Ok(home.path)
}

/// A name of a module that can change while the program runs.
pub(crate) async fn global<T: serde::de::DeserializeOwned>(
    near: &Live<'_>,
    module: &str,
    name: &str,
) -> Step<Option<T>> {
    let names = near.other(&format!("{module}:__dict__"));
    names.call("get", [name]).await
}

pub(crate) async fn set_global(
    near: &Live<'_>,
    module: &str,
    name: &str,
    value: impl serde::Serialize,
) -> Step<()> {
    let names = near.other(&format!("{module}:__dict__"));
    names.put("", name, value).await
}

/// The error of Python for a step with this file.
pub(crate) fn failed(error: &io::Error, path: &Path) -> HermesError {
    HermesError::os(error).with("filename", text(path))
}

pub(crate) fn value_error(text: impl Into<Value>) -> HermesError {
    HermesError::new("builtins:ValueError", text)
}

pub(crate) fn runtime_error(text: impl Into<Value>) -> HermesError {
    HermesError::new("builtins:RuntimeError", text)
}

/// `path.read_text(encoding="utf-8-sig")`.
pub(crate) fn read_text(path: &Path) -> Step<String> {
    let bytes = fs::read(path).map_err(|error| failed(&error, path))?;
    let text = String::from_utf8(bytes).map_err(|error| {
        // `UnicodeDecodeError` is a `ValueError`, and nobody reads its fields.
        value_error(format!("'utf-8' codec can't decode the file: {error}"))
    })?;
    Ok(match text.strip_prefix('\u{feff}') {
        Some(rest) => rest.to_owned(),
        None => text,
    }
    .replace("\r\n", "\n")
    .replace('\r', "\n"))
}

/// `json.loads(text)`.
pub(crate) fn json(text: &str) -> Step<Value> {
    python::parse(text)
        .map_err(|_| HermesError::new("json.decoder:JSONDecodeError", "this text is no JSON"))
}

/// The JSON in a file.
pub(crate) fn read_json(path: &Path) -> Step<Value> {
    json(&read_text(path)?)
}

/// `InstallError(package, cause, remedy)`.
pub(crate) fn install_error(package: &str, cause: &str, remedy: &str) -> HermesError {
    install_error_of("pm.package:InstallError", package, cause, remedy)
}

/// The same for a class that comes from `InstallError`.
pub(crate) fn install_error_of(
    class: &str,
    package: &str,
    cause: &str,
    remedy: &str,
) -> HermesError {
    let remedy = if remedy.is_empty() {
        "retry, or run `hermes pm doctor`"
    } else {
        remedy
    };
    HermesError::new(class, format!("{package}: {cause} — {remedy}"))
        .with("package", package)
        .with("cause", cause)
        .with("remedy", remedy)
}
