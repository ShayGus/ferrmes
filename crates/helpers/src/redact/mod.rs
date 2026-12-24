//! The hiding of secrets in all texts that leave Hermes: the log, the chat, a request for a yes.
//! It is `agent.redact` with its parts.

pub(crate) mod assign;
pub(crate) mod commands;
pub(crate) mod headers;
pub(crate) mod keys;
pub(crate) mod known;
pub(crate) mod log;
pub(crate) mod masks;
pub(crate) mod names;
mod patterns;
pub(crate) mod plugins;
pub(crate) mod shapes;
pub(crate) mod tokens;
pub(crate) mod urls;

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use self::{
    commands::{Reads, files_read, prints_variables},
    masks::Shown,
    patterns::BEARER_RESIDUE,
    shapes::Ways,
};
use crate::{
    helpers::{
        homes::{active, bound, key, root_for},
        paths::{expand_user, real, sent},
        scope::current,
    },
    python::{is_true, str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::AnyPath,
    },
    step::{Step, is_a},
};

macro_rules! redact {
    ($name:literal) => {
        concat!("agent.redact:", $name)
    };
}
use redact;

pub static RULES: &[&[Rule]] = &[HERE, known::RULES, log::RULES, plugins::RULES];

const MODULE: &str = redact!("__dict__");
const OF_FILES: &str = redact!("_ENV_POLICY_BY_HOME");
const OF_SETTINGS: &str = redact!("_CONFIG_POLICY_BY_HOME");

static HERE: &[Rule] = &[
    flow!(
        redact!("note_env_policy"),
        |call, home_key: String, raw: Value| async move {
            note(&Live::name(call, OF_FILES), &home_key, &raw).await
        }
    ),
    flow!(
        redact!("note_config_policy"),
        |call, home_key: String, raw: Value| async move {
            note(&Live::name(call, OF_SETTINGS), &home_key, &raw).await
        }
    ),
    flow!(
        redact!("resolve_profile_policy"),
        |call, home: AnyPath| async move { resolve(&Live::name(call, MODULE), &home.0).await }
    )
    .alone(),
    flow!(redact!("_redact_enabled"), |call| async {
        is_on(&Live::name(call, MODULE)).await
    })
    .alone(),
    flow!(
        redact!("redact_sensitive_text"),
        |call,
         text: Value,
         force: bool,
         code_file: bool,
         file_read: bool,
         secret_file: bool,
         redact_url_credentials: bool,
         keep_phone_numbers: bool| async move {
            let near = Live::name(call, MODULE);
            let ways = Ways {
                force,
                code_file,
                file_read,
                secret_file,
                redact_url_credentials,
                keep_phone_numbers,
            };
            match text_of(&near, text).await? {
                Some(text) => hide(&near, text, ways).await.map(Some),
                None => Ok(None),
            }
        }
    )
    .alone(),
    flow!(
        redact!("redact_credential_shapes"),
        |call,
         text: String,
         force: bool,
         code_file: bool,
         file_read: bool,
         secret_file: bool,
         redact_url_credentials: bool,
         keep_phone_numbers: bool| async move {
            let ways = Ways {
                force,
                code_file,
                file_read,
                secret_file,
                redact_url_credentials,
                keep_phone_numbers,
            };
            let kinds = plugins::kinds(&Live::name(call, MODULE)).await?;
            Ok::<_, HermesError>(shapes::hide(text, &kinds, ways))
        }
    )
    .alone(),
    flow!(
        redact!("redact_derived_text"),
        |call, text: Value| async move {
            let near = Live::name(call, MODULE);
            let ways = Ways {
                force: true,
                redact_url_credentials: true,
                ..Ways::default()
            };
            let text = text_of(&near, text).await?.unwrap_or_default();
            hide(&near, text, ways).await
        }
    )
    .alone(),
    flow!(
        redact!("redact_for_egress"),
        |call, text: Value, urls: bool, keep_phone_numbers: bool| async move {
            let near = Live::name(call, MODULE);
            let text = if is_true(&text) {
                text_of(&near, text).await?.unwrap_or_default()
            } else {
                String::new()
            };
            for_egress(&near, text, urls, keep_phone_numbers).await
        }
    )
    .alone(),
    flow!(
        redact!("redact_terminal_output"),
        |call, output: Option<String>, command: Option<String>, force: bool| async move {
            let near = Live::name(call, MODULE);
            let Some(output) = output.filter(|output| !output.is_empty()) else {
                return Live::optional(call, "output")
                    .map_or(Ok(Value::Null), |output| Ok(json!(output)));
            };
            let command = command.unwrap_or_default();
            let hidden = of_command(&near, output, &command, force).await?;
            Ok::<_, HermesError>(Value::from(hidden))
        }
    )
    .alone(),
    flow!(
        redact!("redact_code_output"),
        |call, output: Option<String>, force: bool| async move {
            let near = Live::name(call, MODULE);
            let Some(output) = output else {
                return Ok(None);
            };
            let ways = Ways {
                force,
                code_file: true,
                ..Ways::default()
            };
            let hidden = hide(&near, output, ways).await?;
            if !hidden.contains('=') || !(force || is_on(&near).await?) {
                return Ok(Some(hidden));
            }
            Ok::<_, HermesError>(Some(assign::hide_variables(&hidden, &masks::token)))
        }
    )
    .alone(),
    flow!(
        redact!("redact_log_urls"),
        |call, text: Option<String>| async move {
            let near = Live::name(call, MODULE);
            match text {
                Some(text) => in_log_urls(&near, text).await.map(Some),
                None => Ok(None),
            }
        }
    )
    .alone(),
    flow!(
        redact!("redact_approval_display"),
        |call, text: Value, force: bool, prose: bool| async move {
            let near = Live::name(call, MODULE);
            let ways = Ways {
                force,
                ..Ways::default()
            };
            let text = if is_true(&text) {
                text_of(&near, text).await?.unwrap_or_default()
            } else {
                String::new()
            };
            let text = hide(&near, text, ways).await?;
            Ok::<_, HermesError>(commands::shown(&text, prose))
        }
    )
    .alone(),
    plain!(
        "agent.redact_approval_display:sanitize_command_for_display",
        &[],
        |call, text: Option<String>, prose: bool| commands::shown(&text.unwrap_or_default(), prose)
    )
    .alone(),
    plain!(
        redact!("mask_secret"),
        &[],
        |call,
         value: Option<String>,
         head: i64,
         tail: i64,
         floor: i64,
         placeholder: String,
         empty: String| {
            let shown = Shown {
                head,
                tail,
                floor: usize::try_from(floor).unwrap_or(0),
                placeholder: &placeholder,
                empty: &empty,
            };
            shown.of(&value.unwrap_or_default())
        }
    )
    .alone(),
    plain!(
        redact!("_mask_token"),
        &[],
        |call, token: Option<String>| masks::token(&token.unwrap_or_default())
    )
    .alone(),
    flow!(redact!("_mask_token_nonreusable"), |call,
                                               token: Option<
        String,
    >| async move {
        let kinds = plugins::kinds(&Live::name(call, MODULE)).await?;
        let token = token.unwrap_or_default();
        Ok::<_, HermesError>(masks::not_reusable(&kinds.starts, &token))
    })
    .alone(),
    plain!(redact!("is_secret_field_name"), &[], |call, key: Value| {
        key.as_str().is_some_and(names::is_secret_field)
    })
    .alone(),
    plain!(
        redact!("_key_has_secret_keyword"),
        &[],
        |call, key: String| names::has_secret_word(&key)
    )
    .alone(),
    plain!(
        redact!("is_env_dump_command"),
        &[],
        |call, command: Value| command.as_str().is_some_and(prints_variables)
    )
    .alone(),
    flow!(
        redact!("_command_reads_secret_file"),
        |call, command: Value| async move {
            let near = Live::name(call, MODULE);
            reads_secrets(&near, command.as_str().unwrap_or_default()).await
        }
    )
    .alone(),
    flow!(
        "agent.redact_hermes_home:_is_under_hermes_home",
        |call, path: String| async move { is_of_hermes(&Live::name(call, MODULE), &path).await }
    )
    .alone(),
    flow!("agent.file_safety:_hermes_dirs", |call| async {
        let homes = folders(&Live::name(call, MODULE)).await?;
        Ok::<_, HermesError>(homes.into_iter().map(sent).collect::<Vec<_>>())
    })
    .alone(),
];

async fn note(policies: &Live<'_>, home: &str, raw: &Value) -> Step<()> {
    let raw = match raw {
        Value::Null => None,
        raw => text_of(policies, raw.clone()).await?,
    };
    policies.put("", home, raw).await
}

/// `str(text)`, or nothing for `None`.
async fn text_of(near: &Live<'_>, text: Value) -> Step<Option<String>> {
    match text {
        Value::Null => Ok(None),
        Value::String(text) => Ok(Some(text)),
        other => near.function("builtins:str", [other]).await.map(Some),
    }
}

/// Reads whether a profile wants the hiding of secrets, before its first text.
async fn resolve(near: &Live<'_>, home: &Path) -> Step<()> {
    let work = async {
        let key = key(near, &active(near).await?).await?;
        let of_file = near
            .function::<Value>("hermes_cli.config:load_env", ())
            .await?;
        let of_file = of_file.get("HERMES_REDACT_SECRETS");
        note(&near.other(OF_FILES), &key, of_file.unwrap_or(&Value::Null)).await?;
        let given = known::security(near).await?.value("redact_secrets");
        note(&near.other(OF_SETTINGS), &key, &given).await
    };
    let scope = near.other("agent.runtime_scope:bind_profile_scope");
    let named = json!({"hydrate_secrets": false});
    let home = sent(home.to_owned());
    let Err(error) = scope.within_named("", [&home], named, work).await else {
        return Ok(());
    };
    let classes = ["builtins:Exception", "builtins:SystemExit"];
    if !is_a(near, &error, &classes).await? {
        return Err(error);
    }
    let text = "redaction policy for %s not read: %s";
    let logger = near
        .other("logging:getLogger")
        .part_of("", ["agent.redact"]);
    logger.await?.call("debug", (text, home, error)).await
}

/// Whether the current profile wants the hiding of secrets.
pub(crate) async fn is_on(near: &Live<'_>) -> Step<bool> {
    if bound(near).await?.is_none() {
        return near.other(redact!("_REDACT_ENABLED")).field("").await;
    }
    let home = key(near, &active(near).await?).await?;
    let mut raw = Value::Null;
    if let Some(secrets) = current(near).await?.child("secrets").await? {
        let secrets = secrets.part("mapping").await?;
        raw = secrets.call("get", ["HERMES_REDACT_SECRETS"]).await?;
    } else {
        let known = near.other(OF_FILES);
        if !known.call::<bool>("__contains__", [&home]).await? {
            return Ok(true);
        }
        raw = known.call("get", [&home]).await.unwrap_or(raw);
    }
    if raw.is_null() {
        raw = near.other(OF_SETTINGS).call("get", [&home]).await?;
    }
    if raw.is_null() {
        return Ok(true);
    }
    let word = strip(&str_of(&raw)).to_lowercase();
    Ok(["1", "true", "yes", "on"].contains(&word.as_str()))
}

/// Hides the secrets of a text. It is the way through all of the work: the secrets that Hermes knows, and those that
/// show by their form.
pub(crate) async fn hide(near: &Live<'_>, text: String, ways: Ways) -> Step<String> {
    if text.is_empty() {
        return Ok(text);
    }
    let text = known::hide_values(near, known::hide_vault(near, text).await?).await?;
    if !ways.force && !is_on(near).await? {
        return Ok(text);
    }
    let kinds = plugins::kinds(near).await?;
    Ok(shapes::hide(text, &kinds, ways))
}

/// Hides the secrets of a text that goes to a person or to the internet, also when the settings do not want it.
pub(crate) async fn for_egress(
    near: &Live<'_>,
    text: String,
    urls: bool,
    keep_phone_numbers: bool,
) -> Step<String> {
    let ways = Ways {
        force: true,
        redact_url_credentials: urls,
        keep_phone_numbers,
        ..Ways::default()
    };
    let text = match hide(near, text, ways).await {
        Ok(text) => text,
        Err(error) if error.is_cancel() => return Err(error),
        Err(_) => return Ok("[redaction-unavailable]".to_owned()),
    };
    if !text.to_lowercase().contains("earer") {
        return Ok(text);
    }
    Ok(BEARER_RESIDUE.replace(&text, |_| "Bearer [redacted]".to_owned()))
}

async fn in_log_urls(near: &Live<'_>, text: String) -> Step<String> {
    if !text.contains("://") || !is_on(near).await? {
        return Ok(text);
    }
    Ok(urls::hide_strictly(&text))
}

/// Hides the secrets in the output of a command.
async fn of_command(near: &Live<'_>, output: String, command: &str, force: bool) -> Step<String> {
    let secret_file = reads_secrets(near, command).await?;
    let code_file = !(secret_file || prints_variables(command));
    let ways = Ways {
        force,
        code_file,
        secret_file,
        ..Ways::default()
    };
    let hidden = hide(near, output, ways).await?;
    let may_have_fields = code_file && hidden.contains(':') && hidden.contains(['\'', '"']);
    if !may_have_fields || !(force || is_on(near).await?) {
        return Ok(hidden);
    }
    Ok(assign::hide_error_fields(&hidden))
}

async fn reads_secrets(near: &Live<'_>, command: &str) -> Step<bool> {
    for file in files_read(command) {
        match file {
            Reads::Secrets => return Ok(true),
            Reads::Settings(path) if is_of_hermes(near, &path).await? => return Ok(true),
            Reads::Settings(_) | Reads::Other => {}
        }
    }
    Ok(false)
}

/// The home of the profile and the folder of all profiles, without links in their paths.
/// It is also `agent.file_safety:_resolve_each` of Hermes.
async fn folders(near: &Live<'_>) -> Step<Vec<PathBuf>> {
    let mut homes = vec![real(&active(near).await?)];
    let root = real(&root_for(near, None).await?);
    if root != homes[0] {
        homes.push(root);
    }
    Ok(homes)
}

/// Whether a file is in the folder of Hermes.
async fn is_of_hermes(near: &Live<'_>, path: &str) -> Step<bool> {
    if path.contains('\0') {
        return Ok(false);
    }
    // Commands of a task for another computer have the paths of that computer.
    let there = near.other("terminal_backends.hosted_scope:sandbox_lexical_path");
    let target = match there.call::<Option<String>>("", [path]).await? {
        Some(path) => PathBuf::from(path),
        None => real(&expand_user(near, path).await?),
    };
    let homes = folders(near).await?;
    let homes = homes.iter().map(|home| real(home));
    Ok(homes.into_iter().any(|home| target.starts_with(home)))
}
