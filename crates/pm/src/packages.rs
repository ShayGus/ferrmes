//! The packages that Hermes knows, and what each of them needs.
//!
//! `packages.json` comes from Hermes: `test-kit/pm_packages.py` writes it.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::LazyLock,
};

use serde::Deserialize;

use crate::{
    Step,
    near::{real, runtime_error, text, value_error},
    rules::{HermesError, Rule, live::Live, macros::flow, values::Plain},
};

pub(super) const RULES: &[Rule] = &[flow!(
    "pm.package:Runner.__init__",
    |call, name: String, env: Plain| async {
        let me = Live::argument(call, "self");
        me.set("name", name).await?;
        me.set("env", env).await
    }
)];

#[derive(Deserialize)]
pub(crate) struct Package {
    pub(crate) name: String,
    deps: Vec<String>,
    /// The module and the class, when the worker does not know the package from its start.
    class: Option<(String, String)>,
    /// Whether it is a state of the installation, such as the Python environment, and no program in the store.
    pub(crate) is_state: bool,
    /// Whether only the package tool uses it.
    pub(crate) is_internal: bool,
    pub(crate) is_on_path: bool,
    programs: HashMap<String, Program>,
    /// Why there is no such package for a kind of computer.
    missing: HashMap<String, String>,
    /// The oldest `glibc` that it works with.
    glibc: HashMap<String, (u32, u32)>,
}

/// Where the program of a package is in its folder.
#[derive(Deserialize)]
#[serde(untagged)]
enum Program {
    At(PathBuf),
    /// Somewhere, with one of these names.
    Named(Vec<String>),
}

static PACKAGES: LazyLock<Vec<Package>> = LazyLock::new(|| {
    // A test reads the file, so it cannot fail here.
    serde_json::from_str(include_str!("packages.json")).unwrap_or_default()
});

pub(crate) fn all() -> &'static [Package] {
    &PACKAGES
}

/// The error of an unknown name is a `KeyError`.
pub(crate) fn package(name: &str) -> Step<&'static Package> {
    let package = all().iter().find(|package| package.name == name);
    package.ok_or_else(|| HermesError::new("builtins:KeyError", format!("unknown package: {name}")))
}

/// These packages and all that they need. A package comes after the ones that it needs.
pub(crate) fn walk(names: &[&str]) -> Step<Vec<&'static Package>> {
    let mut found = Vec::new();
    for name in names {
        visit(name, &mut Vec::new(), &mut found)?;
    }
    Ok(found)
}

fn visit(name: &str, chain: &mut Vec<String>, found: &mut Vec<&'static Package>) -> Step<()> {
    chain.push(name.to_owned());
    if chain.iter().filter(|known| *known == name).count() > 1 {
        let cycle = chain.join(" -> ");
        return Err(value_error(format!("dependency cycle: {cycle}")));
    }
    if !found.iter().any(|package| package.name == name) {
        let package = package(name)?;
        for needed in &package.deps {
            visit(needed, chain, found)?;
        }
        found.push(package);
    }
    chain.pop();
    Ok(())
}

impl Package {
    pub(crate) fn missing_reason(&self, target: &str) -> Option<&str> {
        self.missing.get(target).map(String::as_str)
    }

    /// Why the program cannot start on this computer, although it is made for its kind. `target` is that kind.
    pub(crate) fn abi_reason(&self, target: &str) -> Option<String> {
        let &(major, minor) = self.glibc.get(target)?;
        let version = match glibc() {
            Ok(version) => version,
            Err(error) => {
                let error = error.text();
                return Some(format!("cannot determine host glibc version: {error}"));
            }
        };
        if version.as_slice() >= [major, minor].as_slice() {
            return None;
        }
        let version: Vec<_> = version.iter().map(u32::to_string).collect();
        let version = version.join(".");
        let name = &self.name;
        Some(format!(
            "{name} requires glibc >= {major}.{minor} on {target} (host has {version})"
        ))
    }

    /// The program in the folder of the package. It does not have to be there.
    pub(crate) fn program(&self, folder: &Path, target: &str) -> Option<PathBuf> {
        match self.programs.get(target)? {
            Program::At(path) => Some(folder.join(path)),
            Program::Named(names) => {
                let mut found = Vec::new();
                find(folder, names, &mut found);
                found.into_iter().min()
            }
        }
    }

    /// What the worker needs to know this package. It is `None` for one that it knows from its start.
    pub(crate) fn definition(&self, root: &Path) -> Option<serde_json::Value> {
        let (module, class) = self.class.as_ref()?;
        let path = root.join(module.replace('.', "/") + ".py");
        Some(serde_json::json!({
            "name": self.name, "module": module, "qualname": class, "path": text(&real(&path)),
        }))
    }
}

/// All files with one of these names in the folder and in the folders in it. Links to folders are not followed.
fn find(folder: &Path, names: &[String], found: &mut Vec<PathBuf>) {
    for file in fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = file.path();
        if file.file_type().is_ok_and(|kind| kind.is_dir()) {
            find(&path, names, found);
        } else if path.is_file() {
            let name = file.file_name();
            if names.iter().any(|known| name == known.as_str()) {
                found.push(path);
            }
        }
    }
}

/// The version of the library `glibc` of this computer. The system has a program for this question.
fn glibc() -> Step<Vec<u32>> {
    let answer = Command::new("getconf")
        .arg("GNU_LIBC_VERSION")
        .output()
        .map_err(|error| HermesError::os(&error))?;
    let answer = String::from_utf8_lossy(&answer.stdout).trim().to_owned();
    let version = answer
        .strip_prefix("glibc ")
        .map(|version| version.split('.').map(str::parse).collect());
    match version {
        Some(Ok(numbers)) => Ok(numbers),
        _ => Err(runtime_error(format!("unexpected libc version: {answer}"))),
    }
}
