//! The login of a person at Google. Google takes a file only from a person, so each person gives the bot this right one
//! time. The login of each person is in a file of its own.

use std::{
    borrow::Cow,
    collections::BTreeSet,
    fs::{self, Permissions},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

use serde_json::{Map, Value, json};
use url::form_urlencoded;

use super::files::LOGIN;
use crate::{
    apps::kit::{read_text, say},
    commands::step::{Step, except, is_a, new},
    files::{make_folder, replace_private_file},
    pattern::Pattern,
    python::{is_true, parse, str_of, strip, words, write_pretty_json},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{AnyPath, HermesPath, Tuple},
    },
};

pub(super) const RULES: &[Rule] = &[
    plain!(
        "plugins.platforms.google_chat.oauth:_sanitize_email",
        &[],
        |call, email: Option<String>| file_name(email.as_deref())
    ),
    plain!(
        "plugins.platforms.google_chat.oauth:_token_rel",
        &[],
        |call, email: Option<String>| login_file(email.as_deref())
    ),
    flow!(
        "plugins.platforms.google_chat.oauth:_user_tokens_dir",
        |call| async { in_home(&any(call), FOLDER).await }
    ),
    flow!(
        "plugins.platforms.google_chat.oauth:_token_path",
        |call, email: Option<String>| async {
            in_home(&any(call), &login_file(email.as_deref())).await
        }
    ),
    flow!(
        "plugins.platforms.google_chat.oauth:_client_secret_path",
        |call| async { in_home(&any(call), "google_chat_user_client_secret.json").await }
    ),
    flow!(
        "plugins.platforms.google_chat.oauth:_pending_auth_path",
        |call, email: Option<String>| async {
            let name = match email.as_deref() {
                Some(email) if !email.is_empty() => {
                    format!(
                        "google_chat_user_oauth_pending/{}.json",
                        file_name(Some(email))
                    )
                }
                _ => "google_chat_user_oauth_pending.json".to_owned(),
            };
            in_home(&any(call), &name).await
        }
    ),
    flow!(
        "plugins.platforms.google_chat.oauth:_refresh_and_persist",
        |call, token_path: AnyPath, failure_msg: String| async {
            fresh(&Live::argument(call, "creds"), &token_path.0, &failure_msg).await
        }
    ),
    flow!(
        "plugins.platforms.google_chat.oauth:load_user_credentials",
        |call, email: Option<String>| async {
            load(&any(call), email.as_deref())
                .await
                .map(|login| json!(login))
        }
    ),
    flow!(
        "plugins.platforms.google_chat.oauth:refresh_or_none",
        |call| async {
            let Some(login) = Live::optional(call, "creds") else {
                return Ok(Value::Null);
            };
            if login.is_on("valid").await? {
                return Ok(json!(login));
            }
            let Some(request) =
                library(&login, "google.auth.transport.requests", "Request").await?
            else {
                return Ok(Value::Null);
            };
            let path: Value = own(&login, "_token_path")
                .call("", [login.given("email")])
                .await?;
            let named = json!({"failure_msg": "refresh failed"});
            own(&login, "_refresh_and_persist")
                .make_named("", (&login, path, request), named)
                .await
                .map(|login| json!(login))
        }
    ),
    flow!(
        "plugins.platforms.google_chat.oauth:build_user_chat_service",
        |call| async {
            let login = Live::argument(call, "creds");
            let named = json!({"credentials": login, "cache_discovery": false});
            login
                .other("googleapiclient.discovery:build")
                .part_of_named("", ("chat", "v1"), named)
                .await
                .map(|service| json!(service))
        }
    ),
    flow!(
        "plugins.platforms.google_chat.oauth:list_authorized_emails",
        |call| async { people(&place(&any(call), "_user_tokens_dir", ()).await?) }
    ),
    flow!(
        "plugins.platforms.google_chat.oauth:_persist_credentials",
        |call, token_path: AnyPath| async {
            let login = Live::argument(call, "creds");
            let work = async {
                let entry = with_type(json_of(&login).await?);
                save(&token_path.0, &entry)
            };
            if let Err(error) = except(work.await)? {
                tracing::debug!(
                    "[google_chat_user_oauth] failed to persist credentials at {}: {}",
                    token_path.0.display(),
                    error.text()
                );
            }
            Step::Ok(())
        }
    ),
    plain!(
        "plugins.platforms.google_chat.oauth:_normalize_authorized_user_payload",
        &[],
        |call, payload: Map<String, Value>| with_type(payload)
    ),
    plain!(
        "plugins.platforms.google_chat.oauth:_chmod_quiet",
        &[],
        |call, path: AnyPath, mode: u32| {
            fs::set_permissions(path.0, Permissions::from_mode(mode)).ok();
        }
    ),
    flow!(
        "plugins.platforms.google_chat.oauth:_write_private_json",
        |call, path: AnyPath, data: Value| async { save(&path.0, &data) }
    ),
    flow!("plugins.platforms.google_chat.oauth:_fail", |call,
                                                        lines: Vec<
        String,
    >| async {
        let lines: Vec<_> = lines.iter().map(String::as_str).collect();
        fail::<()>(&any(call), &lines).await
    }),
    flow!(
        "plugins.platforms.google_chat.oauth:_ensure_deps",
        |call| async {
            let any = any(call);
            let missing: Value = own(&any, "_missing_required_packages").call("", ()).await?;
            if is_true(&missing) && !own(&any, "install_deps").says("", ()).await? {
                return Err(stop());
            }
            Step::Ok(())
        }
    ),
    flow!(
        "plugins.platforms.google_chat.oauth:_missing_required_packages",
        |call| async { missing(&any(call)).await }
    ),
    flow!(
        "plugins.platforms.google_chat.oauth:install_deps",
        |call| async { install(&any(call)).await }
    ),
    flow!(
        "plugins.platforms.google_chat.oauth:check_auth",
        |call, email: Option<String>| async {
            let any = any(call);
            let path = place(&any, "_token_path", [&email]).await?;
            let shown = path.display();
            if !path.exists() {
                say(&any, &format!("NOT_AUTHENTICATED: No token at {shown}")).await?;
                return Ok(false);
            }
            let login = own(&any, "load_user_credentials")
                .make("", [&email])
                .await?;
            let text = match login {
                Some(_) => format!("AUTHENTICATED: Token valid at {shown}"),
                None => format!("TOKEN_INVALID: Re-run /setup-files (path: {shown})"),
            };
            say(&any, &text).await?;
            Step::Ok(login.is_some())
        }
    ),
    flow!(
        "plugins.platforms.google_chat.oauth:store_client_secret",
        |call, path: AnyPath| async { store_secret(&any(call), &path.0).await }
    ),
    flow!(
        "plugins.platforms.google_chat.oauth:_save_pending_auth",
        |call, state: String, code_verifier: String, email: Option<String>| async {
            let any = any(call);
            let back: Value = own(&any, "_REDIRECT_URI").field("").await?;
            let entry = json!({
                "state": state, "code_verifier": code_verifier, "redirect_uri": back,
                "email": email.clone().unwrap_or_default(),
            });
            save(&place(&any, "_pending_auth_path", [email]).await?, &entry)
        }
    ),
    flow!(
        "plugins.platforms.google_chat.oauth:_load_pending_auth",
        |call, email: Option<String>| async { begun(&any(call), email).await }
    ),
    plain!(
        "plugins.platforms.google_chat.oauth:_callback_params",
        &[],
        |call, code_or_url: String| page(&code_or_url)
    ),
    flow!(
        "plugins.platforms.google_chat.oauth:_extract_code_and_state",
        |call, code_or_url: String| async {
            let Some(page) = page(&code_or_url) else {
                return Ok(Tuple {
                    items: (Value::from(code_or_url), Value::Null),
                });
            };
            let first = |name: &str| page.get(name).map(|values| values[0].clone());
            let Some(code) = first("code") else {
                return fail(&any(call), &["ERROR: No 'code' parameter found in URL."]).await;
            };
            Step::Ok(Tuple {
                items: (code, first("state").unwrap_or_default()),
            })
        }
    ),
    flow!(
        "plugins.platforms.google_chat.oauth:_require_client_secret",
        |call| async {
            let any = any(call);
            if place(&any, "_client_secret_path", ()).await?.exists() {
                return Step::Ok(());
            }
            let text = "ERROR: No client secret stored. Run --client-secret first.";
            fail(&any, &[text]).await
        }
    ),
    flow!(
        "plugins.platforms.google_chat.oauth:get_auth_url",
        |call, email: Option<String>| async { ask(&any(call), email).await }
    ),
    flow!(
        "plugins.platforms.google_chat.oauth:exchange_auth_code",
        |call, code: String, email: Option<String>| async {
            exchange(&any(call), &code, email).await
        }
    ),
    flow!(
        "plugins.platforms.google_chat.oauth:revoke",
        |call, email: Option<String>| async { revoke(&any(call), email).await }
    ),
];

/// The folder with the logins, in the home of the profile.
const FOLDER: &str = "google_chat_user_tokens";

fn any(call: &crate::rules::Call) -> Live<'_> {
    Live::name(call, "plugins.platforms.google_chat.oauth:get_hermes_home")
}

fn own<'a>(near: &Live<'a>, name: &str) -> Live<'a> {
    near.other(&format!("{LOGIN}{name}"))
}

/// The address of a person as a name for a file.
fn file_name(email: Option<&str>) -> String {
    static OTHERS: Pattern = Pattern::new(r"[^a-z0-9._@-]+", "");
    let email = strip(email.unwrap_or_default()).to_lowercase();
    if email.is_empty() {
        return "_unknown_".to_owned();
    }
    OTHERS.replace(&email, |_| "_".to_owned())
}

/// The file with the login of a person. Without a name it is the login that all people of an old setup share.
fn login_file(email: Option<&str>) -> String {
    match email {
        Some(email) if !email.is_empty() => format!("{FOLDER}/{}.json", file_name(Some(email))),
        _ => "google_chat_user_token.json".to_owned(),
    }
}

async fn in_home(any: &Live<'_>, name: &str) -> Step<HermesPath> {
    let AnyPath(home) = own(any, "get_hermes_home").call("", ()).await?;
    let path = home.join(name);
    Ok(HermesPath { path })
}

/// A path that a function of this module gives.
async fn place(any: &Live<'_>, function: &str, args: impl serde::Serialize) -> Step<PathBuf> {
    let AnyPath(path) = own(any, function).call("", args).await?;
    Ok(path)
}

/// A class of a library, or `None` when the library is not there.
async fn library<'a>(any: &Live<'a>, module: &str, class: &str) -> Step<Option<Live<'a>>> {
    let load = any.other("importlib:import_module");
    let class = async { load.part_of("", [module]).await?.part(class).await };
    match class.await {
        Err(error) if is_a(any, &error, &["builtins:ImportError"]).await? => Ok(None),
        class => class.map(Some),
    }
}

/// Makes a login that has ended valid again and keeps it. `None` is a login that nobody can use.
async fn fresh(login: &Live<'_>, path: &Path, line: &str) -> Step<Value> {
    if login.is_on("valid").await? {
        return Ok(json!(login));
    }
    if !login.is_on("expired").await? || !login.is_on("refresh_token").await? {
        return Ok(Value::Null);
    }
    let work = async {
        let request = login.given("request_cls").part_of("", ()).await?;
        login.run("refresh", [request]).await
    };
    if let Err(error) = except(work.await)? {
        tracing::warn!("[google_chat_user_oauth] {line}: {}", error.text());
        return Ok(Value::Null);
    }
    let path = HermesPath {
        path: path.to_owned(),
    };
    own(login, "_persist_credentials")
        .run("", (login, path))
        .await?;
    Ok(json!(login))
}

/// The login of a person from its file. It is `None` when the person has to log in again.
async fn load<'a>(any: &Live<'a>, email: Option<&str>) -> Step<Option<Live<'a>>> {
    let path = place(any, "_token_path", [email]).await?;
    if !path.exists() {
        return Ok(None);
    }
    let file = HermesPath { path: path.clone() };
    let named = json!({"label": "[google_chat_user_oauth]", "log": own(any, "logger")});
    any.other("utils:warn_if_credential_file_broadly_readable")
        .run_named("", [&file], named)
        .await?;
    let class = library(any, "google.oauth2.credentials", "Credentials").await?;
    let request = library(any, "google.auth.transport.requests", "Request").await?;
    let (Some(class), Some(request)) = (class, request) else {
        tracing::warn!(
            "[google_chat_user_oauth] google-auth not installed; user-OAuth attachment delivery is disabled. Run `hermes setup` to install Google Chat support."
        );
        return Ok(None);
    };
    // Without a list of rights: a person can give fewer rights, and Google would refuse a longer list later.
    let login = class.part_of("from_authorized_user_file", [path.to_string_lossy()]);
    let login = match except(login.await)? {
        Ok(login) => login,
        Err(error) => {
            tracing::warn!(
                "[google_chat_user_oauth] token at {} is corrupt: {}",
                path.display(),
                error.text()
            );
            return Ok(None);
        }
    };
    let named = json!({"failure_msg": "token refresh failed (user should re-run /setup-files)"});
    own(any, "_refresh_and_persist")
        .make_named("", (login, file, request), named)
        .await
}

/// The people with a login.
fn people(folder: &Path) -> Step<BTreeSet<String>> {
    if !folder.exists() {
        return Ok(BTreeSet::new());
    }
    let files = fs::read_dir(folder).map_err(|error| HermesError::os(&error))?;
    let files = files.filter_map(Result::ok).map(|file| file.path());
    let files = files.filter(|file| {
        file.is_file()
            && file
                .extension()
                .is_some_and(|extension| extension == "json")
    });
    Ok(files
        .filter_map(|file| Some(file.file_stem()?.to_string_lossy().into_owned()))
        .collect())
}

/// What a login writes about itself.
async fn json_of(login: &Live<'_>) -> Step<Map<String, Value>> {
    let text: String = login.call("to_json", ()).await?;
    let entry = parse(&text).ok().and_then(|entry| match entry {
        Value::Object(entry) => Some(entry),
        _ => None,
    });
    entry.ok_or_else(|| HermesError::new("builtins:ValueError", "the login is no JSON"))
}

/// The library of Google needs the kind of the login in its file.
fn with_type(mut entry: Map<String, Value>) -> Map<String, Value> {
    if !entry.get("type").is_some_and(is_true) {
        entry.insert("type".to_owned(), "authorized_user".into());
    }
    entry
}

/// Writes a file that only this user can read, in a folder of the same kind.
fn save(path: &Path, value: &impl serde::Serialize) -> Step<()> {
    let folder = path.parent().unwrap_or(Path::new(""));
    let work = || {
        make_folder(folder)?;
        fs::set_permissions(folder, Permissions::from_mode(0o700)).ok();
        replace_private_file(path, |file| write_pretty_json(file, value))?;
        fs::set_permissions(path, Permissions::from_mode(0o600)).ok();
        Ok(())
    };
    work().map_err(|error| HermesError::os(&error))
}

/// The end of a command that did not work.
fn stop() -> HermesError {
    HermesError::new("builtins:SystemExit", 1).with("code", 1)
}

/// Prints the lines of an error and ends the command.
async fn fail<T>(any: &Live<'_>, lines: &[&str]) -> Step<T> {
    for line in lines {
        say(any, line).await?;
    }
    Err(stop())
}

/// The packages of Python that are not there, or that have another version.
async fn missing(any: &Live<'_>) -> Step<Vec<String>> {
    let needed: Vec<String> = own(any, "_REQUIRED_PACKAGES").field("").await?;
    let version = own(any, "_distribution_version");
    let mut missing = Vec::new();
    for package in needed {
        let (name, wanted) = package.split_once("==").unwrap_or((&package, ""));
        let is_there = except(version.call::<String>("", [name]).await)?
            .is_ok_and(|version| version == wanted);
        if !is_there {
            missing.push(package);
        }
    }
    Ok(missing)
}

async fn install(any: &Live<'_>) -> Step<bool> {
    let missing = own(any, "_missing_required_packages");
    if missing.call::<Vec<String>>("", ()).await?.is_empty() {
        say(any, "Dependencies already installed.").await?;
        return Ok(true);
    }
    say(any, "Installing Google Chat dependencies...").await?;
    let work = async {
        let parts = own(any, "_DEPENDENCY_EXTRAS");
        any.other("pm:sync_venv")
            .run_named("", [parts], json!({"explicit": true}))
            .await?;
        let still: Vec<String> = missing.call("", ()).await?;
        if !still.is_empty() {
            let text = format!(
                "dependencies remain stale after install: {}",
                still.join(" ")
            );
            return Err(HermesError::new("builtins:RuntimeError", text));
        }
        say(
            any,
            "Dependencies installed. Restart Hermes to activate any new dependency environment.",
        )
        .await
    };
    if let Err(error) = except(work.await)? {
        let text = format!("ERROR: Failed to install dependencies: {}", error.text());
        say(any, &text).await?;
        let text = "Run `hermes setup` to repair the managed installation, then retry.";
        say(any, text).await?;
        return Ok(false);
    }
    Ok(true)
}

/// Keeps the file with the secret of the app, that a person got from Google.
async fn store_secret(any: &Live<'_>, given: &Path) -> Step<()> {
    let text = given.to_string_lossy();
    let file: AnyPath = any
        .other("os.path:expanduser")
        .call("", [Cow::as_ref(&text)])
        .await?;
    let file = crate::files::resolve(&file.0);
    if !file.exists() {
        let text = format!("ERROR: File not found: {}", file.display());
        return fail(any, &[&text]).await;
    }
    let text = read_text(&file).map_err(|error| HermesError::os(&error))?;
    let Ok(secret) = parse(&text) else {
        return fail(any, &["ERROR: File is not valid JSON."]).await;
    };
    if secret.get("installed").is_none() && secret.get("web").is_none() {
        let lines = [
            "ERROR: Not a Google OAuth client secret file (missing 'installed' or 'web' key).",
            "Download from: https://console.cloud.google.com/apis/credentials",
        ];
        return fail(any, &lines).await;
    }
    let path = place(any, "_client_secret_path", ()).await?;
    save(&path, &secret)?;
    let text = format!("OK: Client secret saved to {}", path.display());
    say(any, &text).await
}

/// The login that a person began, with the secret that proves it.
async fn begun(any: &Live<'_>, email: Option<String>) -> Step<Value> {
    let path = place(any, "_pending_auth_path", [email]).await?;
    if !path.exists() {
        let text = "ERROR: No pending OAuth session found. Run --auth-url first.";
        return fail(any, &[text]).await;
    }
    let entry = read_text(&path)
        .map_err(|error| error.to_string())
        .and_then(|text| parse(&text).map_err(|_| "it is no JSON".to_owned()));
    let entry = match entry {
        Ok(entry) => entry,
        Err(error) => {
            let text = format!("ERROR: Could not read pending OAuth session: {error}");
            let more = "Run --auth-url again to start a fresh session.";
            return fail(any, &[&text, more]).await;
        }
    };
    if !is_true(&entry["state"]) || !is_true(&entry["code_verifier"]) {
        let lines = [
            "ERROR: Pending OAuth session is missing PKCE data.",
            "Run --auth-url again.",
        ];
        return fail(any, &lines).await;
    }
    Ok(entry)
}

/// The values in the address of the page that Google opened at the end. The person copies it into the chat.
fn page(given: &str) -> Option<Map<String, Value>> {
    if !given.starts_with("http") {
        return None;
    }
    let (address, _) = given.split_once('#').unwrap_or((given, ""));
    let (_, query) = address.split_once('?').unwrap_or_default();
    let mut all = Map::new();
    for (name, value) in form_urlencoded::parse(query.as_bytes()) {
        if value.is_empty() {
            continue;
        }
        let values = all.entry(name.into_owned()).or_insert_with(|| json!([]));
        if let Value::Array(values) = values {
            values.push(value.into_owned().into());
        }
    }
    Some(all)
}

/// The login of Google with the secret of the app.
async fn flow<'a>(any: &Live<'a>, named: Value) -> Step<Live<'a>> {
    let secret = place(any, "_client_secret_path", ()).await?;
    any.other("google_auth_oauthlib.flow:Flow")
        .part_of_named(
            "from_client_secrets_file",
            [secret.to_string_lossy()],
            named,
        )
        .await
}

/// Prints the address where the person gives the right to the bot.
async fn ask(any: &Live<'_>, email: Option<String>) -> Step<()> {
    own(any, "_require_client_secret").run("", ()).await?;
    own(any, "_ensure_deps").run("", ()).await?;
    let named = json!({
        "scopes": own(any, "SCOPES"), "redirect_uri": own(any, "_REDIRECT_URI"),
        "autogenerate_code_verifier": true,
    });
    let flow = flow(any, named).await?;
    let named = json!({"access_type": "offline", "prompt": "consent"});
    let Tuple {
        items: (address, state),
    }: Tuple<(String, Value)> = flow.call_named("authorization_url", (), named).await?;
    let secret: Value = flow.field("code_verifier").await?;
    let named = json!({"state": state, "code_verifier": secret, "email": email});
    own(any, "_save_pending_auth")
        .run_named("", (), named)
        .await?;
    say(any, &address).await
}

/// Turns the code of Google into a login and keeps it.
async fn exchange(any: &Live<'_>, given: &str, email: Option<String>) -> Step<()> {
    own(any, "_require_client_secret").run("", ()).await?;
    let begun: Value = own(any, "_load_pending_auth").call("", [&email]).await?;
    let Tuple {
        items: (code, state),
    }: Tuple<(String, Value)> = own(any, "_extract_code_and_state")
        .call("", [given])
        .await?;
    if is_true(&state) && state != begun["state"] {
        let text = "ERROR: OAuth state mismatch. Run --auth-url again to start a fresh session.";
        return fail(any, &[text]).await;
    }
    own(any, "_ensure_deps").run("", ()).await?;
    let usual: Vec<String> = own(any, "SCOPES").field("").await?;
    let shown = page(given).and_then(|page| page.get("scope")?.get(0).cloned());
    let shown = shown.map(|shown| str_of(&shown)).unwrap_or_default();
    let mut scopes: Vec<_> = words(&shown).map(str::to_owned).collect();
    if scopes.is_empty() {
        scopes.clone_from(&usual);
    }
    let back = match begun.get("redirect_uri") {
        Some(back) => back.clone(),
        None => own(any, "_REDIRECT_URI").field("").await?,
    };
    let named = json!({
        "scopes": scopes, "redirect_uri": back, "state": begun["state"], "code_verifier": begun["code_verifier"],
    });
    let flow = flow(any, named).await?;
    let work = async {
        // A person can give fewer rights than the bot wants.
        own(any, "os.environ")
            .put("", "OAUTHLIB_RELAX_TOKEN_SCOPE", "1")
            .await?;
        flow.run_named("fetch_token", (), json!({"code": code}))
            .await
    };
    if let Err(error) = except(work.await)? {
        let text = format!("ERROR: Token exchange failed: {}", error.text());
        let more = "The code may have expired. Run --auth-url to get a fresh URL.";
        return fail(any, &[&text, more]).await;
    }
    let login = flow.part("credentials").await?;
    let mut entry = with_type(json_of(&login).await?);
    let given: Option<Value> = login.known_field("granted_scopes").await?;
    if let Some(given) = given.filter(is_true) {
        let given = login.function::<Value>("builtins:list", [given]).await?;
        entry.insert("scopes".to_owned(), given);
    } else if scopes != usual {
        entry.insert("scopes".to_owned(), json!(scopes));
    }
    let path = place(any, "_token_path", [&email]).await?;
    save(&path, &entry)?;
    remove(&place(any, "_pending_auth_path", [&email]).await?)?;
    let text = format!("OK: Authenticated. Token saved to {}", path.display());
    say(any, &text).await?;
    let home: String = own(any, "display_hermes_home").call("", ()).await?;
    let text = format!("Profile path: {home}/{}", login_file(email.as_deref()));
    say(any, &text).await
}

/// `path.unlink(missing_ok=True)`.
fn remove(path: &Path) -> Step<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(HermesError::os(&error)),
        _ => Ok(()),
    }
}

/// Takes the right away from the bot: at Google and in the file.
async fn revoke(any: &Live<'_>, email: Option<String>) -> Step<()> {
    let path = place(any, "_token_path", [&email]).await?;
    if !path.exists() {
        return say(any, "No token to revoke.").await;
    }
    own(any, "_ensure_deps").run("", ()).await?;
    let work = async {
        let args = json!([path.to_string_lossy(), own(any, "SCOPES")]);
        let login = any
            .other("google.oauth2.credentials:Credentials.from_authorized_user_file")
            .part_of("", args)
            .await?;
        if login.is_on("expired").await? && login.is_on("refresh_token").await? {
            let request = any.other("google.auth.transport.requests:Request");
            let request = request.part_of("", ()).await?;
            login.run("refresh", [request]).await?;
        }
        let token = str_of(&login.field("token").await?);
        let request = new(
            "urllib.request:Request",
            [format!(
                "https://oauth2.googleapis.com/revoke?token={token}"
            )],
            json!({"method": "POST", "headers": {"Content-Type": "application/x-www-form-urlencoded"}}),
        );
        any.other("urllib.request:urlopen")
            .make_named("", [request], json!({"timeout": 15}))
            .await?;
        say(any, "Token revoked with Google.").await
    };
    if let Err(error) = except(work.await)? {
        let text = format!(
            "Remote revocation failed (token may already be invalid): {}",
            error.text()
        );
        say(any, &text).await?;
    }
    remove(&path)?;
    remove(&place(any, "_pending_auth_path", [&email]).await?)?;
    say(any, &format!("Deleted {}", path.display())).await
}
