//! The folder in which a terminal works: the one that it named, the one of its chat, or the one of the settings.
//!
//! The settings can say that commands run on another computer or in a container. Then the folder is one of that
//! computer, and this program cannot look at it.

use std::path::Path;

use serde_json::{Map, Value, json};

use super::super::{
    loose::text,
    step::{Step, except, is_a, new},
};
use crate::gateway::{
    python::strip,
    rules::{
        Call, Rule,
        live::Live,
        values::{HermesPath, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!("tui_gateway.session_workdir:_completion_cwd", |call| {
        let request: Option<Map<String, Value>> = call.get("params")?;
        folder(&Settings::of(&call), &request.unwrap_or_default()).await
    }),
    function!(
        "tui_gateway.session_workdir:_workdir_terminal_cfg",
        |call| {
            let name: String = call.get("key")?;
            Settings::of(&call).get(&name).await
        }
    ),
    function!(
        "tui_gateway.session_workdir:_profile_terminal_policy",
        |call| {
            let home: Value = call.get("profile_home")?;
            let policy = Settings::of(&call).policy(&home).await;
            policy.map(|policy| policy.map_or_else(|| json!({}), |policy| json!(policy)))
        }
    ),
    function!("tui_gateway.session_workdir:_policy_backend", |call| {
        let policy = Live::argument(&call, "policy");
        read(Some(&policy), "TERMINAL_ENV")
            .await
            .map(|word| kind(&word))
    }),
    function!(
        "tui_gateway.session_workdir:_bound_terminal_backend",
        |call| {
            let home: Value = call.get("profile_home")?;
            Settings::of(&call).kind_of(&home).await
        }
    ),
    function!("tui_gateway.session_workdir:_cwd_is_remote", |call| {
        let home: Value = call.get("profile_home")?;
        Settings::of(&call).is_remote(&home).await
    }),
    function!(
        "tui_gateway.session_workdir:_declared_remote_profile_cwd",
        |call| {
            let home: Value = call.get("profile_home")?;
            Settings::of(&call).folder_there(&home).await
        }
    ),
    function!("tui_gateway.session_workdir:_is_remote_cwd_shape", |call| {
        let folder: String = call.get("raw")?;
        Settings::of(&call).fits_there(&folder).await
    }),
    Rule::plain(
        "tui_gateway.session_workdir:_is_container_path",
        &[],
        |call| Some(is_whole(&call.get::<String>("raw")?).into()),
    ),
    function!(
        "tui_gateway.session_workdir:_sandbox_workspace_cwd",
        |call| {
            let home: Value = call.get("profile_home")?;
            Settings::of(&call).folder_in_container(&home).await
        }
    ),
    function!(
        "tui_gateway.session_workdir:_profile_workspace_cwd",
        |call| {
            let home: Value = call.get("profile_home")?;
            Settings::of(&call).folder_of(&home).await
        }
    ),
    function!("tui_gateway.session_workdir:_profile_default_cwd", |call| {
        let home: Value = call.get("profile_home")?;
        Settings::of(&call).first_folder_of(&home).await
    }),
    function!("tui_gateway.session_workdir:_session_cwd", |call| {
        let session: Option<Live<'_>> = Live::optional(&call, "session");
        let known = match session {
            Some(session) => session.call("get", ["cwd"]).await,
            None => Ok(Value::Null),
        };
        match known {
            Ok(folder) if is_true(&folder) => Ok(text(&folder)),
            Ok(_) => {
                let ask = Live::name(&call, "tui_gateway.server:_completion_cwd");
                ask.call("", ()).await
            }
            Err(error) => Err(error),
        }
    }),
    function!(
        "tui_gateway.session_workdir:_effective_terminal_backend",
        |call| { Settings::of(&call).own_kind().await }
    ),
    function!("tui_gateway.session_workdir:_session_source", |call| {
        let source = match Live::optional(&call, "session") {
            Some(session) => session.call("get", ["source"]).await,
            None => Ok(Value::Null),
        };
        match source.map(|source| clean(&source)) {
            Ok(source) if source.is_empty() => {
                let ask = Live::name(&call, "tui_gateway.server:_resolve_session_platform");
                ask.call("", ()).await
            }
            source => source,
        }
    }),
];

/// `str(value or "").strip()`.
fn clean(value: &Value) -> String {
    strip(&text(value)).to_owned()
}

/// Where commands run: `local`, `ssh`, `docker` and so on.
fn kind(word: &str) -> String {
    let word = word.to_lowercase();
    if word.is_empty() {
        "local".to_owned()
    } else {
        word
    }
}

async fn read(policy: Option<&Live<'_>>, name: &str) -> Step<String> {
    let value: Value = match policy {
        Some(policy) => policy.call("get", [name]).await?,
        None => Value::Null,
    };
    Ok(clean(&value))
}

/// Whether it begins with one slash. A path with two is one of a network drive on Windows.
fn is_whole(folder: &str) -> bool {
    folder.starts_with('/') && !folder.starts_with("//")
}

/// The settings of the profile that started the gateway, and those of the other profiles.
struct Settings<'a> {
    any: Live<'a>,
}

impl<'a> Settings<'a> {
    fn of(call: &'a Call) -> Self {
        Self {
            any: Live::name(call, "tui_gateway.server:_load_cfg"),
        }
    }

    fn server(&self, name: &str) -> Live<'a> {
        self.any.other(&format!("tui_gateway.server:{name}"))
    }

    async fn environment(&self, name: &str) -> Step<Value> {
        self.any.function("os:environ.get", [name]).await
    }

    /// A setting of the terminal. A config file that nobody can read has none.
    async fn get(&self, name: &str) -> Step<String> {
        let config = self.any.part_of("", ());
        let read = async { config.await?.call::<Value>("get", ["terminal"]).await };
        let terminal = except(read.await)?.unwrap_or_default();
        Ok(clean(&terminal[name]))
    }

    /// The settings of another profile for its commands.
    async fn policy(&self, home: &Value) -> Step<Option<Live<'a>>> {
        if !is_true(home) {
            return Ok(None);
        }
        let make = "terminal_backends.terminal_scope:build_profile_terminal_scope";
        let path = new("pathlib:Path", [home], json!({}));
        match self.any.other(make).part_of("", [path]).await {
            Ok(policy) => Ok(Some(policy)),
            Err(error) => {
                let none = "terminal_backends.terminal_scope:TerminalPolicyUnavailable";
                if is_a(&self.any, &error, &[none]).await? {
                    Ok(None)
                } else {
                    Err(error)
                }
            }
        }
    }

    async fn own_kind(&self) -> Step<String> {
        let word = clean(&self.environment("TERMINAL_ENV").await?).to_lowercase();
        if word.is_empty() || word == "local" {
            self.get("backend").await.map(|word| kind(&word))
        } else {
            Ok(word)
        }
    }

    async fn kind_of(&self, home: &Value) -> Step<String> {
        if is_true(home) {
            let policy = self.policy(home).await?;
            read(policy.as_ref(), "TERMINAL_ENV")
                .await
                .map(|word| kind(&word))
        } else {
            let own = self.server("_effective_terminal_backend");
            own.call("", ()).await
        }
    }

    async fn is_remote(&self, home: &Value) -> Step<bool> {
        Ok(self.kind_of(home).await? == "ssh")
    }

    /// Whether it can be a folder of another computer.
    async fn fits_there(&self, folder: &str) -> Step<bool> {
        if folder.starts_with('/') {
            return Ok(true);
        }
        let ask = "hermes_cli.config:_is_ssh_remote_tilde_cwd";
        self.any.function(ask, ("ssh", folder)).await
    }

    /// The folder on another computer that the profile names.
    async fn folder_there(&self, home: &Value) -> Step<Option<String>> {
        let policy = self.policy(home).await?;
        if kind(&read(policy.as_ref(), "TERMINAL_ENV").await?) != "ssh" {
            return Ok(None);
        }
        let folder = read(policy.as_ref(), "TERMINAL_CWD").await?;
        let fits = self.fits_there(&folder).await?;
        Ok(fits.then_some(folder))
    }

    /// The folder in a container. `None` when this computer has it too.
    async fn folder_in_container(&self, home: &Value) -> Step<Option<String>> {
        let (kind, folder) = if is_true(home) {
            let policy = self.policy(home).await?;
            (
                kind(&read(policy.as_ref(), "TERMINAL_ENV").await?),
                read(policy.as_ref(), "TERMINAL_CWD").await?,
            )
        } else {
            let folder = clean(&self.environment("TERMINAL_CWD").await?);
            let folder = if folder.is_empty() {
                self.get("cwd").await?
            } else {
                folder
            };
            (self.kind_of(home).await?, folder)
        };
        let is_one = !["local", "ssh"].contains(&kind.as_str()) && is_whole(&folder);
        Ok(Some(folder).filter(|folder| is_one && !Path::new(folder).is_dir()))
    }

    /// The folder that the settings of a profile name.
    async fn folder_of(&self, home: &Value) -> Step<Option<String>> {
        if let Some(folder) = self.folder_there(home).await? {
            return Ok(Some(folder));
        }
        let ask = self.server("_profile_configured_cwd");
        let folder: Option<String> = ask.call("", [home]).await?;
        if folder.as_ref().is_some_and(|folder| !folder.is_empty()) {
            return Ok(folder);
        }
        if is_true(home) {
            self.folder_in_container(home).await
        } else {
            Ok(None)
        }
    }

    async fn first_folder_of(&self, home: &Value) -> Step<Option<Value>> {
        if let Some(folder) = self.folder_of(home).await? {
            return Ok(Some(folder.into()));
        }
        if home.is_null() || self.kind_of(home).await? != "local" {
            return Ok(None);
        }
        let path: Option<HermesPath> = serde_json::from_value(home.clone()).ok();
        let path = path.map(|path| path.path.to_string_lossy().into_owned());
        Ok(Some(path.map_or_else(|| home.clone(), Value::from)))
    }
}

/// The folder of a request that can name one, and its chat and its profile.
async fn folder(settings: &Settings<'_>, request: &Map<String, Value>) -> Step<String> {
    let get = |name: &str| request.get(name).unwrap_or(&Value::Null);
    let (named, profile, id) = (get("cwd"), get("profile"), text(get("session_id")));
    let is_named = is_true(named);
    // A client can send its own folder without a choice of the person.
    let is_guess = is_named && !is_true(get("cwd_explicit"));
    let session = settings.server("_sessions").make("get", [id]).await?;
    let of_chat: Value = match session {
        Some(session) => session.call("get", ["cwd"]).await?,
        None => Value::Null,
    };
    let home = if is_true(profile) {
        match settings.server("_profile_home").call("", [profile]).await {
            Ok(home) => home,
            Err(error) => {
                let gone = "tui_gateway.server:ProfileUnavailableError";
                let is_known = is_named || is_true(&of_chat);
                if is_guess || !is_known || !is_a(&settings.any, &error, &[gone]).await? {
                    return Err(error);
                }
                Value::Null
            }
        }
    } else {
        Value::Null
    };
    if is_guess && let Some(folder) = settings.folder_of(&home).await? {
        return Ok(folder);
    }
    let is_there = !home.is_null() && settings.is_remote(&home).await?;
    let here = async || settings.any.function::<String>("os:getcwd", ()).await;
    let raw = if is_named {
        text(named)
    } else if is_true(&of_chat) {
        text(&of_chat)
    } else if let Some(folder) = settings.first_folder_of(&home).await?.filter(is_true) {
        text(&folder)
    } else if is_there {
        "~".to_owned()
    } else {
        let own = settings.server("_launch_configured_cwd");
        let mut folder = text(&own.call("", ()).await?);
        if folder.is_empty() {
            folder = text(&settings.environment("TERMINAL_CWD").await?);
        }
        if folder.is_empty() {
            let known = settings.folder_in_container(&Value::Null).await?;
            folder = known.unwrap_or_default();
        }
        if folder.is_empty() {
            folder = here().await?;
        }
        folder
    };
    if is_there {
        return Ok(if settings.fits_there(&raw).await? {
            raw
        } else {
            let folder = settings.folder_there(&home).await?;
            folder.unwrap_or_else(|| "~".to_owned())
        });
    }
    let is_own = home.is_null();
    if is_own && raw.starts_with('~') && settings.is_remote(&home).await? {
        return Ok(raw);
    }
    let path = new("os.path:expanduser", [&raw], json!({}));
    let path = settings.any.function::<String>("os.path:abspath", [path]);
    if let Ok(path) = except(path.await)?
        && Path::new(&path).is_dir()
    {
        return Ok(path);
    }
    if is_own && settings.fits_there(&raw).await? && settings.is_remote(&home).await? {
        return Ok(raw);
    }
    if is_whole(&raw) && settings.kind_of(&home).await? != "local" {
        return Ok(raw);
    }
    here().await
}
