//! The folder of the helper program of Photon. It needs packages from npm, so it runs from a copy when nobody can write
//! where Hermes is.

use std::{fs, io, path::Path};

use serde_json::Value;

use crate::{
    apps::kit::read_text,
    commands::step::{Step, is_a},
    files::resolve,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{HermesPath, Items},
    },
};

const HERE: &str = "plugins.platforms.photon.sidecar_paths";

pub(super) const RULES: &[Rule] = &[
    plain!(
        "plugins.platforms.photon.sidecar_paths:_is_in_sealed_bundle",
        &[],
        |call, path: HermesPath| is_in_app(&path.path)
    )
    .alone(),
    plain!(
        "plugins.platforms.photon.sidecar_paths:sealed_bundle_deps_missing",
        &[],
        |call, sidecar_dir: HermesPath| format!(
            "Photon sidecar deps are not installed, and {} is inside the desktop app, which must not be written to. \
             Copying the sidecar to HERMES_HOME/photon/sidecar failed (see the [photon] warning in the log); make \
             HERMES_HOME writable and retry.",
            sidecar_dir.path.display()
        )
    ),
    plain!(
        "plugins.platforms.photon.sidecar_paths:dir_writable",
        &[],
        |call, path: HermesPath| can_write(&path.path)
    )
    .alone(),
    plain!(
        "plugins.platforms.photon.sidecar_paths:_lock_newer_than_install",
        &[],
        |call, sidecar_dir: HermesPath| is_old(&sidecar_dir.path)
    )
    .alone(),
    flow!(
        "plugins.platforms.photon.sidecar_paths:resolve_sidecar_dir",
        |call| async { find(&Live::name(call, HERE)).await }
    ),
    flow!(
        "plugins.platforms.photon.sidecar_paths:_sidecar_dir",
        |call| async {
            let near = Live::name(call, HERE);
            if let Some(folder) = own(&near, "_SIDECAR_DIR").field("").await? {
                return Ok(folder);
            }
            let folder: HermesPath = own(&near, "resolve_sidecar_dir").call("", ()).await?;
            let names = own(&near, "_sidecar_dir.__globals__");
            names.put("", "_SIDECAR_DIR", &folder).await?;
            Ok(folder)
        }
    ),
    flow!(
        "plugins.platforms.photon.sidecar_paths:_npm_error_log",
        |call| async {
            let near = Live::name(call, HERE);
            let known = own(&near, "_NPM_ERROR_LOG").field::<Value>("").await?;
            if !known.is_null() {
                return Ok(known);
            }
            let folder: Value = own(&near, "_sidecar_dir").call("", ()).await?;
            near.function("operator:truediv", (folder, ".photon-npm-error.log"))
                .await
        }
    ),
];

fn own<'a>(near: &Live<'a>, name: &str) -> Live<'a> {
    near.other(&format!("{HERE}:{name}"))
}

/// Whether the folder is a part of the desktop app. On macOS its files can be written, but its signature breaks then.
fn is_in_app(path: &Path) -> bool {
    for folder in resolve(path).ancestors() {
        if folder.join(".git").exists() {
            return false;
        }
        let stamp = folder.join("install-stamp.json");
        if stamp.is_file() {
            let stamp = read_text(&stamp).ok();
            let stamp = stamp.and_then(|stamp| serde_json::from_str::<Value>(&stamp).ok());
            return stamp.is_some_and(|stamp| stamp["payload"] == "bundled");
        }
    }
    false
}

/// Only a new file shows this. The rights of a folder can be wrong on a disk of the network.
fn can_write(folder: &Path) -> bool {
    if is_in_app(folder) {
        return false;
    }
    let probe = folder.join(".hermes-write-probe");
    let made = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&probe);
    made.is_ok() && gone(fs::remove_file(&probe)).is_ok()
}

/// A file that is not there is as good as a deleted one.
pub(super) fn gone(done: io::Result<()>) -> io::Result<()> {
    match done {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        done => done,
    }
}

/// Whether the list of the packages is newer than the packages.
fn is_old(folder: &Path) -> bool {
    let time = |name: &str| fs::metadata(folder.join(name)).and_then(|file| file.modified());
    let packages = time("node_modules/.package-lock.json");
    time("package-lock.json").is_ok_and(|list| packages.is_ok_and(|packages| list > packages))
}

async fn find(near: &Live<'_>) -> Step<HermesPath> {
    let given = near
        .given("source_dir")
        .field::<Option<HermesPath>>("")
        .await?;
    let source = match given {
        Some(source) => source,
        None => own(near, "SOURCE_SIDECAR_DIR").field("").await?,
    };
    let folder = own(near, "os.getenv");
    let folder: Option<String> = folder.call("", ["PHOTON_SIDECAR_DIR"]).await?;
    if let Some(folder) = folder.filter(|folder| !folder.is_empty()) {
        return Ok(HermesPath {
            path: folder.into(),
        });
    }
    if own(near, "_dir_writable").call("", [&source]).await? {
        return Ok(source);
    }
    // The packages are there and right, and the helper program itself never writes there.
    if source.path.join("node_modules").exists()
        && !own(near, "_lock_newer_than_install")
            .call::<bool>("", [&source])
            .await?
    {
        return Ok(source);
    }
    let home: HermesPath = near
        .function("hermes_constants:get_hermes_home", ())
        .await?;
    let copy = HermesPath {
        path: home.path.join("photon/sidecar"),
    };
    let work = async {
        let make = "hermes_constants:mkdir_under_hermes_home";
        near.function::<Value>(make, [&copy]).await?;
        let names: Items<String> = own(near, "_MIRROR_FILES").field("").await?;
        for name in names.0 {
            let (from, to) = (source.path.join(&name), copy.path.join(&name));
            bring(&from, &to).map_err(|error| HermesError::os(&error))?;
        }
        Ok(())
    };
    let Err(error) = work.await else {
        return Ok(copy);
    };
    if !is_a(near, &error, &["builtins:OSError"]).await? {
        return Err(error);
    }
    tracing::warn!(
        "[photon] install tree is read-only and mirroring the sidecar to {} failed ({}) — falling back to the read-only \
         source dir; dependency installs will not be possible",
        copy.path.display(),
        error.text()
    );
    Ok(source)
}

/// Copies a file when the copy is not the same. The copy gets the time of the file too, see [`is_old`].
fn bring(from: &Path, to: &Path) -> io::Result<()> {
    if !from.exists() || (to.exists() && fs::read(from)? == fs::read(to)?) {
        return Ok(());
    }
    fs::copy(from, to)?;
    let time = fs::metadata(from)?.modified()?;
    fs::File::options().write(true).open(to)?.set_modified(time)
}
