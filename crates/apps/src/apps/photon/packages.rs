//! What the helper program needs: Node, and its packages from npm. A gateway installs the packages itself, because a
//! hosted one has nobody who could do it by hand.

use serde::de::IgnoredAny;
use serde_json::{Value, json};

use super::{HERE, record::own};
use crate::{
    apps::kit::read_text,
    commands::step::{Step, is_a},
    pattern::{Pattern, group},
    python::{first_letters, quoted, repr, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{HermesPath, Truth},
    },
};

pub(super) const START_ERROR: &str = "plugins.platforms.photon.adapter:PhotonSidecarStartupError";
const OS_ERROR: &str = "builtins:OSError";

/// A function of the module.
macro_rules! file {
    ($name:literal, |$near:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        flow!(
            concat!("plugins.platforms.photon.adapter:", $name),
            |call $(, $param: $type)*| async move {
                let $near = &Live::name(call, HERE);
                $work.await
            }
        )
    };
}

pub(super) const RULES: &[Rule] = &[
    // npm makes the folder of all packages first, and it can stop before it is ready. So this looks for the package.
    file!("sidecar_deps_installed", |near| async {
        let path = folder(near).await?.path.join("node_modules/spectrum-ts");
        near.function::<bool>("pathlib:Path.exists", [HermesPath { path }])
            .await
    }),
    file!(
        "_check_sidecar_node",
        |near, binary: Value, hide_flags: Value| async {
            check_node(near, &binary, &hide_flags).await
        }
    ),
    file!("check_requirements", |near| async { is_ready(near).await }),
    file!("_sidecar_deps_stale", |near| async {
        let folder = folder(near).await?;
        own(near, "_lock_newer_than_install")
            .call::<Value>("", [folder])
            .await
    }),
    // The lock ends with this program, also when it breaks.
    flow!(
        "plugins.platforms.photon.adapter:_exclusive_lock",
        |call| async {
            let file = Live::argument(call, "handle");
            let change = async |way: &str| {
                let number: i64 = file.call("fileno", ()).await?;
                let args = (number, file.other(way));
                file.function::<IgnoredAny>("fcntl:flock", args).await
            };
            change("fcntl:LOCK_EX").await?;
            let done = call.give::<IgnoredAny>(Value::Null).await;
            change("fcntl:LOCK_UN").await?;
            done.map(drop)
        }
    ),
    file!("_ensure_sidecar_deps_blocking", |near| async {
        prepare(near).await
    }),
    file!("_reinstall_sidecar_deps", |near| async {
        install(near).await
    }),
];

pub(super) async fn folder(near: &Live<'_>) -> Step<HermesPath> {
    own(near, "_sidecar_dir").call("", ()).await
}

/// The helper program cannot start. `can_help` says whether a new try can change this.
pub(super) fn no_start(text: impl Into<String>, code: &str, can_help: bool) -> HermesError {
    HermesError::new(START_ERROR, text.into())
        .with("code", code)
        .with("retryable", can_help)
}

async fn is_there(near: &Live<'_>) -> Step<bool> {
    Ok(own(near, "sidecar_deps_installed")
        .call::<Truth>("", ())
        .await?
        .0)
}

async fn can_write(near: &Live<'_>, folder: &HermesPath) -> Step<bool> {
    let ask = own(near, "_dir_writable").call::<Truth>("", [folder]);
    Ok(ask.await?.0)
}

async fn check_node(near: &Live<'_>, node: &Value, flags: &Value) -> Step<()> {
    let env = own(near, "with_hermes_node_path").part_of("", ()).await?;
    let named = json!({
        "stdin": own(near, "subprocess.DEVNULL"), "capture_output": true, "text": true, "errors": "replace",
        "timeout": 10, "creationflags": flags, "env": env, "check": true,
    });
    let run = own(near, "subprocess.run");
    let done = match run
        .part_of_named("", [json!([node, "--version"])], named)
        .await
    {
        Err(error) if is_a(near, &error, &[OS_ERROR, "subprocess:SubprocessError"]).await? => {
            let text = format!(
                "Cannot run {}: {}. Install Node 24+ or correct PHOTON_NODE_BIN.",
                repr(node),
                error.text()
            );
            return Err(no_start(text, "SIDECAR_NODE_MISSING", false).because(&error));
        }
        done => done?,
    };
    let version: String = done.field("stdout").await?;
    let version = strip(&version);
    let form = Pattern::new(r"v?(\d{1,3})\.\d+\.\d+(?:-\S+)?", "");
    let number = form.fits(version);
    let number = number.and_then(|found| group(&found, 1)?.parse::<u32>().ok());
    if number.is_some_and(|number| number >= 24) {
        return Ok(());
    }
    let text = format!(
        "Photon requires Node 24+ (found {} at {}). Run `hermes pm install node` and unset PHOTON_NODE_BIN or point it \
         to Node 24+.",
        quoted(version),
        repr(node)
    );
    Err(no_start(text, "SIDECAR_NODE_VERSION", false))
}

/// Whether the app can work here, or can get what it needs when it connects. This installs nothing.
async fn is_ready(near: &Live<'_>) -> Step<bool> {
    let can_get: Truth = near.function("pm:lazy_installs_allowed", ()).await?;
    if !own(near, "HTTPX_AVAILABLE").is_true().await? {
        tracing::warn!("photon: httpx not installed — pip install httpx");
        return Ok(false);
    }
    let find = async |name: &str| {
        let find = own(near, "find_node_executable");
        Ok::<_, HermesError>(find.call::<Truth>("", [name]).await?.0)
    };
    let given = own(near, "_get_scoped_secret").call::<Truth>("", ["PHOTON_NODE_BIN"]);
    if !given.await?.0 && !find("node").await? && !can_get.0 {
        tracing::warn!(
            "photon: node binary not found on PATH, in the pm store, or via PHOTON_NODE_BIN"
        );
        return Ok(false);
    }
    if is_there(near).await? {
        return Ok(true);
    }
    let folder = folder(near).await?;
    if (find("npm").await? || can_get.0) && can_write(near, &folder).await? {
        return Ok(true);
    }
    let log: HermesPath = own(near, "_npm_error_log").call("", ()).await?;
    let most: usize = own(near, "_NPM_ERROR_LOG_MAX_CHARS").field("").await?;
    let log = read_text(&log.path).unwrap_or_default();
    let last = first_letters(strip(&log), most);
    let last = if last.is_empty() {
        String::new()
    } else {
        format!("(last npm error: {last}) ")
    };
    // Many places ask this all the time, and before the setup it is normal.
    tracing::debug!(
        "photon: spectrum-ts not installed at {} {last}— run: hermes photon setup",
        folder.path.display()
    );
    Ok(false)
}

/// Installs the packages when they are missing or old. All profiles use the same folder, and npm deletes the old
/// packages first. So only one of them does this at a time.
async fn prepare(near: &Live<'_>) -> Step<()> {
    let folder = folder(near).await?;
    let place = folder.path.display();
    if own(near, "_is_in_sealed_bundle")
        .call("", [&folder])
        .await?
    {
        if is_there(near).await? {
            return Ok(());
        }
        let why = own(near, "sealed_bundle_deps_missing").call::<String>("", [&folder]);
        return Err(no_start(why.await?, "SIDECAR_DEPS_MISSING", false));
    }
    let path = folder.path.join(".photon-install.lock");
    let args = (HermesPath { path: path.clone() }, "a+b");
    let file = match near.other("builtins:open").open("", args, json!({})).await {
        Err(error) if is_a(near, &error, &[OS_ERROR]).await? => {
            let error = if can_write(near, &folder).await? {
                // Another profile can be at work here, so nobody goes on without the lock.
                let (path, why) = (path.display(), error.text());
                let text = format!("Cannot open the Photon sidecar install lock {path}: {why}");
                no_start(text, "SIDECAR_LOCK_FAILED", true).because(&error)
            } else if is_there(near).await? {
                return Ok(());
            } else {
                let text = format!(
                    "Photon sidecar deps are not installed in the read-only {place}. Run: cd {place} && npm ci   (or \
                     `hermes photon setup`)"
                );
                no_start(text, "SIDECAR_DEPS_MISSING", false).because(&error)
            };
            return Err(error);
        }
        file => file?,
    };
    let lock = own(near, "_exclusive_lock");
    let done = match file.object() {
        Ok(file) => lock.within("", [file], install_missing(near)).await,
        Err(error) => Err(error),
    };
    file.leave(done).await
}

async fn install_missing(near: &Live<'_>) -> Step<()> {
    let folder = folder(near).await?;
    let place = folder.path.display();
    let install = own(near, "_reinstall_sidecar_deps");
    if !is_there(near).await? {
        tracing::info!("[photon] sidecar deps not installed; installing into {place}");
        install.call::<IgnoredAny>("", ()).await?;
        if !is_there(near).await? {
            let text = format!(
                "Photon sidecar deps could not be installed into {place} (see log for the npm error). Run: cd {place} \
                 && npm ci   (or `hermes photon setup`)"
            );
            return Err(no_start(text, "SIDECAR_DEPS_MISSING", false));
        }
    }
    // An update of Hermes brings a new list of packages, and not the packages.
    if own(near, "_sidecar_deps_stale")
        .call::<Truth>("", ())
        .await?
        .0
    {
        tracing::warn!(
            "[photon] sidecar deps are stale (lockfile newer than install); reinstalling before start"
        );
        install.call::<IgnoredAny>("", ()).await?;
    }
    Ok(())
}

/// Installs the packages from the list, and never fails: the start of the helper program shows the problem.
async fn install(near: &Live<'_>) -> Step<()> {
    let npm = match near.other("pm:npm_command").part_of("", ()).await {
        Err(error) if is_a(near, &error, &["pm:InstallError", OS_ERROR]).await? => {
            let why = error.text();
            tracing::warn!("[photon] cannot prepare sidecar dependencies: {why}");
            return Ok(());
        }
        npm => npm?,
    };
    let run = async |way: &str| {
        let flags = "hermes_cli._subprocess_compat:windows_hide_flags";
        let named = json!({
            "stdin": own(near, "subprocess.DEVNULL"), "cwd": folder(near).await?.path.to_string_lossy(),
            "capture_output": true, "text": true, "encoding": "utf-8", "errors": "replace", "check": false,
            "env": npm.item(1).await?, "timeout": own(near, "_NPM_REINSTALL_TIMEOUT"),
            "creationflags": near.function::<Value>(flags, ()).await?,
        });
        let words = json!([npm.value::<Value>(0).await?, way]);
        let run = own(near, "subprocess.run");
        let done = run.part_of_named("", [words], named).await?;
        let code: i64 = done.field("returncode").await?;
        Ok::<_, HermesError>((code, done))
    };
    let work = async {
        let done = run("ci").await?;
        if done.0 == 0 {
            return Ok(done);
        }
        tracing::warn!("[photon] sidecar `npm ci` failed; falling back to `npm install`");
        run("install").await
    };
    let (code, done) = match work.await {
        Err(error) if is_a(near, &error, &["subprocess:TimeoutExpired"]).await? => {
            let limit: u64 = own(near, "_NPM_REINSTALL_TIMEOUT").field("").await?;
            tracing::error!("[photon] sidecar dependency reinstall timed out after {limit}s");
            return Ok(());
        }
        done => done?,
    };
    if code == 0 {
        tracing::info!("[photon] sidecar dependencies reinstalled from lockfile");
    } else {
        let why = said(&done).await?;
        tracing::error!("[photon] sidecar dependency reinstall failed: {why}");
    }
    Ok(())
}

/// What a program wrote about its problem, or else what it wrote.
pub(super) async fn said(done: &Live<'_>) -> Step<String> {
    for field in ["stderr", "stdout"] {
        let text: Option<String> = done.field(field).await?;
        if let Some(text) = text.filter(|text| !text.is_empty()) {
            return Ok(strip(&text).to_owned());
        }
    }
    Ok(String::new())
}
