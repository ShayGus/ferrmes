//! The packages that are in the store, and the variables that a program needs to use them. It is the half of
//! `pm/install.py` that installs nothing.

use std::{
    collections::HashSet,
    fs::{self, Permissions},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

use rustix::fs::{Access, access};
use serde::de::IgnoredAny;
use serde_json::{Value, json};

use crate::{
    Step,
    environments::store_root,
    facts::{Facts, Lockfile, Row},
    near::{Fields, install_error, repo_root, sent, value_error, var, variables},
    packages::{Package, package, walk},
    python::str_of,
    receipt,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{HermesPath, Plain, Record},
    },
    target,
};

const MODULE: &str = "pm.install";

macro_rules! named {
    ($name:literal) => {
        concat!("pm.install:", $name)
    };
}

pub(super) const RULES: &[Rule] = &[
    flow!(
        named!("installed_package"),
        |call, name: String, allow_outdated: bool| async {
            installed(&Live::name(call, MODULE), &name, allow_outdated).await
        }
    )
    .alone(),
    flow!(named!("is_installed"), |call, name: String| async {
        is_installed(&Live::name(call, MODULE), &name).await
    })
    .alone(),
    flow!(named!("lazy_installs_allowed"), |call| async {
        may_install(&Live::name(call, MODULE)).await
    }),
    flow!(named!("sealed"), |call| async {
        is_sealed(&Live::name(call, MODULE)).await
    })
    .alone(),
    flow!(
        named!("env_for"),
        |call, names: crate::rules::values::Items<String>, base_env: Option<Plain>| async {
            let near = Live::name(call, MODULE);
            let base = match base_env {
                Some(Plain(Value::Object(base))) => base,
                _ => variables(&near).await?,
            };
            let names: Vec<_> = names.0.iter().map(String::as_str).collect();
            let all = variables_for(&near, &names, base).await?;
            Ok::<_, HermesError>(Plain(all.into()))
        }
    )
    .alone(),
    flow!(named!("_store_path_dirs"), |call| async {
        folders(&Live::name(call, MODULE)).await
    })
    .alone(),
    flow!(named!("store_first_path"), |call, path: String| async {
        let folders = folders(&Live::name(call, MODULE)).await?;
        Ok::<_, HermesError>(store_first(&path, folders))
    })
    .alone(),
];

/// A look into the store. It reads each file one time.
pub(crate) struct Look {
    lock: Lockfile,
    pub(crate) target: String,
    places: Vec<PathBuf>,
    /// The content of the first places. A later place is read only when a package is not in an earlier one.
    known: Vec<Facts>,
}

/// A package that was found: its row and its store.
pub(crate) struct Found {
    pub(crate) version: String,
    pub(crate) folder: PathBuf,
    pub(crate) program: Option<PathBuf>,
    variables: Fields,
}

impl Look {
    pub(crate) async fn new(near: &Live<'_>) -> Step<Self> {
        let store = store_root(near, &repo_root(near).await?, true).await?;
        let mut places = vec![store];
        let writable = writable_store(near, &places[0]).await?;
        if writable != places[0] {
            places.push(writable);
        }
        Ok(Self {
            lock: Lockfile::read(near).await?,
            target: target::current(near).await?,
            places,
            known: Vec::new(),
        })
    }

    /// Looks for a package with the version that `lock.json` asks for. With `or_old`, an older one of this
    /// installation is better than nothing.
    pub(crate) async fn find(
        &mut self,
        near: &Live<'_>,
        package: &Package,
        or_old: bool,
    ) -> Step<Option<Found>> {
        let mut old = None;
        for index in 0..self.places.len() {
            if self.known.len() == index {
                let facts = Facts::read(near, self.places[index].clone()).await?;
                self.known.push(facts);
            }
            for (number, row) in self.known[index].rows(&package.name).iter().enumerate() {
                let folder = row.folder();
                let program = package.program(&folder, &self.target);
                let can_start = program.as_deref().is_none_or(is_program);
                if !folder.exists() || !can_start {
                    continue;
                }
                let found = |row: &Row<'_>| Found {
                    version: row.word("version").to_owned(),
                    folder: folder.clone(),
                    program: program.clone(),
                    variables: row.variables(),
                };
                let identity = self.lock.identity(&package.name, &self.target)?;
                if row.is(self.lock.version(&package.name), identity.as_ref()) {
                    return Ok(Some(found(row)));
                }
                if or_old && number == 0 && row.is_whole_for(&self.target) {
                    old = Some(found(row));
                }
            }
        }
        Ok(old)
    }
}

/// Whether the file can start. An archive can lose this right of its file, so Hermes gives it back.
fn is_program(file: &Path) -> bool {
    let can_start = || access(file, Access::EXEC_OK).is_ok();
    let Ok(facts) = fs::metadata(file) else {
        return false;
    };
    if !facts.is_file() || can_start() {
        return facts.is_file();
    }
    let rights = Permissions::from_mode(facts.permissions().mode() | 0o111);
    fs::set_permissions(file, rights).is_ok() && can_start()
}

/// The store that Hermes can change. The one of a payload is only for reading.
async fn writable_store(near: &Live<'_>, store: &Path) -> Step<PathBuf> {
    if !store.with_file_name("manifest.json").is_file() {
        return Ok(store.to_owned());
    }
    let root = "hermes_constants:get_default_hermes_root";
    let root: HermesPath = near.function(root, ()).await?;
    Ok(root.path.join("tools"))
}

/// Whether the store is a part of a payload.
pub(crate) async fn is_sealed(near: &Live<'_>) -> Step<bool> {
    let store = store_root(near, &repo_root(near).await?, true).await?;
    Ok(store.with_file_name("manifest.json").is_file())
}

async fn installed(near: &Live<'_>, name: &str, or_old: bool) -> Step<Option<Record<Value>>> {
    let package = package(name)?;
    if package.is_internal {
        let text = format!("{name} is internal PM tooling, not an application package");
        return Err(value_error(text));
    }
    let mut look = Look::new(near).await?;
    if package.abi_reason(&look.target).is_some() {
        return Ok(None);
    }
    let found = look.find(near, package, or_old).await?;
    Ok(found.map(|found| Record {
        class: "pm.install:InstalledPackage".into(),
        fields: json!({
            "path": sent(found.folder), "version": found.version, "binary": found.program.map(sent),
        }),
    }))
}

pub(crate) async fn is_installed(near: &Live<'_>, name: &str) -> Step<bool> {
    let package = package(name)?;
    let mut look = Look::new(near).await?;
    if package.abi_reason(&look.target).is_some() {
        return Ok(false);
    }
    Ok(look.find(near, package, false).await?.is_some())
}

/// Whether Hermes may install something that nobody asked for. A setting that nobody can read says no.
pub(crate) async fn may_install(near: &Live<'_>) -> Step<bool> {
    let refused = var(near, "HERMES_DISABLE_LAZY_INSTALLS").await?;
    let refused = refused.unwrap_or_default().trim().to_lowercase();
    if ["1", "true", "yes"].contains(&refused.as_str()) {
        return Ok(false);
    }
    match setting(near).await {
        Err(error) if error.is_cancel() => Err(error),
        // Only a program without the code of the command line has no settings. It is the installer.
        Err(error) if error.is("builtins:ModuleNotFoundError") => {
            let text = error.text();
            Ok(["'hermes_cli'", "'hermes_cli.config'"]
                .iter()
                .any(|name| text.ends_with(name)))
        }
        Err(_) => Ok(false),
        Ok(setting) => Ok(setting == Value::Bool(true)),
    }
}

async fn setting(near: &Live<'_>) -> Step<Value> {
    let check = "hermes_cli.config:require_readable_config_before_write";
    near.function::<IgnoredAny>(check, ()).await?;
    let config = near
        .made_by("hermes_cli.config:load_config_readonly", ())
        .await?;
    let names = ("security", "allow_lazy_installs");
    let get = near.other("hermes_cli.config:cfg_get");
    get.call_named("", (config, names.0, names.1), json!({"default": true}))
        .await
}

/// The error when something is missing and Hermes may not install it.
pub(crate) async fn refusal(near: &Live<'_>, name: &str, what: &str) -> Step<HermesError> {
    let error = install_error(
        name,
        &format!("not installed and lazy installs are disabled: {what}"),
        "enable security.allow_lazy_installs or run `hermes pm install`",
    );
    receipt::record_refusal(near, "lazy-install", &error.text()).await?;
    Ok(error)
}

/// The variables for a program that uses these packages. A package that is not there changes nothing.
pub(crate) async fn variables_for(near: &Live<'_>, names: &[&str], base: Fields) -> Step<Fields> {
    let known: Vec<_> = names
        .iter()
        .copied()
        .filter(|name| walk(&[name]).is_ok())
        .collect();
    let mut packages = walk(&known)?;
    packages.retain(|package| !package.is_internal);
    if packages.is_empty() {
        return Ok(base);
    }
    let mut look = Look::new(near).await?;
    let mut changes = Vec::new();
    for package in packages {
        if let Some(found) = look.find(near, package, false).await? {
            changes.push(found.variables);
        }
    }
    Ok(joined(base, &changes))
}

/// A later package wins over an earlier one, because it needs the earlier one.
fn joined(mut all: Fields, changes: &[Fields]) -> Fields {
    let mut folders: Vec<String> = Vec::new();
    for change in changes.iter().rev() {
        for folder in folders_of(change) {
            if !folders.contains(&folder) {
                folders.push(folder);
            }
        }
    }
    for (name, value) in changes.iter().flatten() {
        if name != "PATH" {
            all.insert(name.clone(), str_of(value).into());
        }
    }
    if !folders.is_empty() {
        let name = all.keys().find(|name| name.to_uppercase() == "PATH");
        let name = name.map_or_else(|| "PATH".to_owned(), Clone::clone);
        let old = all.get(&name).and_then(Value::as_str).unwrap_or_default();
        folders.extend((!old.is_empty()).then(|| old.to_owned()));
        all.insert(name, folders.join(":").into());
    }
    all
}

/// The folders with programs in the variables of a package.
pub(crate) fn folders_of(variables: &Fields) -> Vec<String> {
    match variables.get("PATH") {
        Some(Value::Array(folders)) => folders.iter().map(str_of).collect(),
        Some(folder) => vec![str_of(folder)],
        None => Vec::new(),
    }
}

/// The folders with programs of all packages in the store. A package comes before the ones that it needs, because
/// Node.js has an `npm` of its own.
pub(crate) async fn folders(near: &Live<'_>) -> Step<Vec<String>> {
    let mut look = Look::new(near).await?;
    let names: Vec<String> = look.lock.names().into_iter().map(str::to_owned).collect();
    let mut folders = Vec::new();
    for name in users_first(names) {
        let (Ok(package), Ok(needed)) = (package(&name), walk(&[&name])) else {
            continue;
        };
        if package.is_internal
            || !package.is_on_path
            || package.missing_reason(&look.target).is_some()
        {
            continue;
        }
        let mut found = None;
        for needed in needed {
            if needed.missing_reason(&look.target).is_some() {
                continue;
            }
            found = look.find(near, needed, false).await?;
            if found.is_none() {
                break;
            }
        }
        // The package itself is the last one of the walk.
        for folder in found.iter().flat_map(|found| folders_of(&found.variables)) {
            if !folder.is_empty() && !folders.contains(&folder) {
                folders.push(folder);
            }
        }
    }
    Ok(folders)
}

/// Puts each package before the ones that it needs. The others keep their places.
fn users_first(names: Vec<String>) -> Vec<String> {
    let mut order = names.clone();
    for name in names {
        let Ok(needed) = walk(&[&name]) else {
            continue;
        };
        let place = |wanted: &str| order.iter().position(|known| known == wanted);
        let first = needed
            .iter()
            .filter(|package| package.name != name)
            .filter_map(|package| place(&package.name))
            .min();
        let own = place(&name);
        if let (Some(first), Some(own)) = (first, own)
            && first < own
        {
            let name = order.remove(own);
            order.insert(first, name);
        }
    }
    order
}

/// `PATH` with these folders at its start.
fn store_first(path: &str, mut folders: Vec<String>) -> String {
    if folders.is_empty() {
        return path.to_owned();
    }
    let known: HashSet<_> = folders.iter().map(|folder| folder.to_lowercase()).collect();
    let others = path
        .split(':')
        .filter(|folder| !folder.is_empty() && !known.contains(&folder.to_lowercase()));
    folders.extend(others.map(str::to_owned));
    folders.join(":")
}
