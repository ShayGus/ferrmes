//! Puts the files with variables into the environment of the program. It is `hermes_cli.env_loader`.
//!
//! A value that came from a file stays marked. So a later read can tell it from a value that the program had at its
//! start, and a name that is no longer in the file gets its first value again.

use std::{
    collections::{BTreeSet, HashMap},
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicI64, Ordering},
};

use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::{
    dotenv::{Assignment, Binding, assignments, bindings, decode, resolve, table},
    elsewhere::is_elsewhere,
    env_files::{self, is_global, is_of_launch, is_of_process},
    log_warning, sources,
};
use crate::{
    helpers::{
        env::{ENVIRON, var, word},
        folders::failed,
        homes::{bound, key, of_process, of_routing},
        paths::{path, real, sent, text},
        write::put_new,
    },
    python::{is_printable, is_space, quoted, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{AnyPath, Bytes, Set, Tuple},
    },
    step::{Step, except},
};

macro_rules! loader {
    ($name:literal) => {
        concat!("hermes_cli.env_loader:", $name)
    };
}
pub(super) use loader;

const LOG: &str = "hermes_cli.env_loader";
const LOCK: &str = loader!("_DOTENV_LOCK");
const PUBLISHED: &str = loader!("_DOTENV_PUBLISHED");
const RECEIPTS: &str = loader!("_RELOAD_RECEIPTS");
const LAUNCH: &str = loader!("_LAUNCH_ENVIRON");
const LOADED: &str = loader!("_LOADED_DOTENV_KEYS");
const MANAGED: &str = loader!("_MANAGED_DOTENV_KEYS");
const BACKEND: &str = "HERMES_CONFIG_BACKEND";
/// The mark of a variable that has its value from `config.yaml`.
pub(super) const BRIDGE: &str = "HERMES_BRIDGED_";

pub(super) const RULES: &[Rule] = &[
    flow!(loader!("_env_keys_defined_in_dotenv"), |call, path: AnyPath| async move {
        let rows = env_files::load(&Live::name(call, LOADED), &path.0, false).await?;
        Ok::<_, HermesError>(set(rows.into_iter().map(|(name, _)| name)))
    })
    .alone(),
    flow!(loader!("_clear_known_keys_missing_from_dotenv"), |call, path: AnyPath| async move {
        forget_missing(&Live::name(call, LOADED), &path.0).await
    })
    .alone(),
    flow!(loader!("launch_dotenv_keys"), |call| async { frozen(&Live::name(call, LOADED)).await }).alone(),
    flow!(loader!("managed_dotenv_keys"), |call| async { frozen(&Live::name(call, MANAGED)).await }).alone(),
    flow!(loader!("dotenv_published_values"), |call, name: String| async move {
        let items = published_values(&Live::name(call, LOCK), &name).await?;
        Ok::<_, HermesError>(Set { items, is_frozen: true })
    })
    .alone(),
    flow!(loader!("has_nonblank_dotenv_value"), |call, name: String| async move {
        let near = Live::name(call, LOCK);
        near.hold("", async {
            let mut names = names_in(&near.other(LOADED)).await?;
            names.extend(names_in(&near.other(MANAGED)).await?);
            if !names.contains(&name) {
                return Ok(false);
            }
            let known = published(&near).await?;
            Ok::<_, HermesError>(known.get(&name).is_none_or(|row| !row.items.1.trim_matches(is_space).is_empty()))
        })
        .await
    })
    .alone(),
    flow!(loader!("env_provenance"), |call| async {
        let near = Live::name(call, LOADED);
        Ok::<_, HermesError>(json!({
            "source_supplied": sources::supplied(&near).await?,
            "dotenv_loaded": names_in(&near).await?,
            "managed": names_in(&near.other(MANAGED)).await?,
        }))
    })
    .alone(),
    flow!(loader!("adopt_env_provenance"), |call, provenance: HashMap<String, Vec<String>>| async move {
        for (part, place) in [
            ("source_supplied", sources::SUPPLIED), ("dotenv_loaded", LOADED), ("managed", MANAGED),
        ] {
            let names = provenance.get(part).cloned().unwrap_or_default();
            Live::name(call, place).call::<()>("update", [names]).await?;
        }
        Ok::<_, HermesError>(())
    }),
    plain!(loader!("cleaned_credential"), &[], |call, key: String, value: String| cleaned(&key, &value)),
    plain!(loader!("_format_offending_chars"), &[], |call, value: String, limit: usize| {
        wrong_signs(&value, limit)
    }),
    flow!(loader!("_sanitize_loaded_credentials"), |call| async { clean_all(&Live::name(call, ENVIRON)).await })
        .alone(),
    flow!(loader!("_dotenv_lookup_env"), |call, load_pass: Option<i64>| async move {
        before_files(&Live::name(call, ENVIRON), load_pass).await
    })
    .alone(),
    plain!(
        loader!("_peel_dotenv_output"),
        &[],
        |call, env: Map<String, Value>, published: HashMap<String, Row>, load_pass: Option<i64>| {
            peel(env, &published, load_pass)
        }
    ),
    flow!(loader!("dotenv_publication_lock"), |call| async {
        Ok::<_, HermesError>(json!(Live::name(call, LOCK)))
    }),
    flow!(loader!("dotenv_publication_record"), |call| async {
        let near = Live::name(call, LOCK);
        near.hold("", near.function::<Value>("builtins:dict", [near.other(PUBLISHED)])).await
    }),
    plain!(
        loader!("dotenv_lookup_from"),
        &[],
        |call, env: Map<String, Value>, record: HashMap<String, Row>| peel(env, &record, None)
    ),
    flow!(loader!("_capture_launch_environ"), |call| async { remember_start(&Live::name(call, LOCK)).await })
        .alone(),
    flow!(loader!("_reload_published_names"), |call, env: Map<String, Value>| async move {
        let known: HashMap<String, Bytes> = Live::name(call, RECEIPTS).field("").await?;
        let items = known.into_iter().filter(|(name, sum)| env.get(name).is_some_and(|value| receipt(value) == sum.0));
        let items: Vec<_> = items.map(|(name, _)| name).collect();
        Ok::<_, HermesError>(Set { items, is_frozen: true })
    }),
    flow!(loader!("is_dotenv_publication"), |call, name: String, value: String| async move {
        let near = Live::name(call, LOCK);
        let is_ours = near.hold("", async {
            let known: Option<Bytes> = near.other(RECEIPTS).call("get", [&name]).await?;
            let is_reload = known.is_some_and(|sum| sum.0 == receipt(&json!(value)));
            Ok::<_, HermesError>(is_reload || published_values(&near, &name).await?.contains(&value))
        });
        if is_ours.await? {
            return Ok(true);
        }
        match policy(&near).await? {
            Some(policy) => policy.call("_launch_env_dotenv_publication", (name, value)).await,
            None => Ok(false),
        }
    })
    .alone(),
    flow!(
        loader!("publish_env_changes"),
        |call, before: Map<String, Value>, staged: Map<String, Value>, dotenv_names: Vec<String>| async move {
            let near = Live::name(call, LOCK);
            let names: BTreeSet<&String> = before.keys().chain(staged.keys()).collect();
            let changed: Vec<_> = names.into_iter().filter(|name| staged.get(*name) != before.get(*name)).collect();
            near.hold("", async {
                for name in &dotenv_names {
                    if let Some(value) = staged.get(name) {
                        near.other(RECEIPTS).put("", name, Bytes(receipt(value))).await?;
                    }
                }
                for name in &changed {
                    match staged.get(*name) {
                        Some(value) => set_var(&near, name, value).await?,
                        None => drop_var(&near, name).await?,
                    }
                }
                Ok(())
            })
            .await?;
            let is_known = |name: &&&String| before.contains_key(**name) || dotenv_names.contains(**name);
            Ok::<_, HermesError>(changed.iter().filter(is_known).count())
        }
    )
    .alone(),
    flow!(loader!("disown_launch_value"), |call, name: String| async move {
        let near = Live::name(call, LOCK);
        near.hold("", async {
            match near.other(loader!("__dict__")).make("get", ["_LAUNCH_ENVIRON"]).await? {
                Some(start) => start.call::<Value>("pop", (name, Value::Null)).await.map(drop),
                None => Ok(()),
            }
        })
        .await
    })
    .alone(),
    flow!(loader!("launch_supplied"), |call, name: String| async move {
        let near = Live::name(call, LOCK);
        near.hold("", async {
            if names_in(&near.other(LOADED)).await?.contains(&name) {
                return Ok(false);
            }
            let Some(first) = at_start(&near).await?.remove(&name) else {
                return Ok(false);
            };
            let first = str_of(&first);
            let now = var(&near, &name).await?;
            Ok::<_, HermesError>(now.is_some_and(|now| now == first || now == cleaned(&name, &first)))
        })
        .await
    })
    .alone(),
    flow!(loader!("environ_before_dotenv"), |call, name: String| async move {
        Ok::<_, HermesError>(locked_before_files(&Live::name(call, LOCK)).await?.remove(&name))
    })
    .alone(),
    flow!(loader!("environ_before_dotenv_all"), |call| async {
        locked_before_files(&Live::name(call, LOCK)).await
    })
    .alone(),
    flow!(
        loader!("resolve_project_dotenv"),
        |call, project_env: AnyPath, home: AnyPath, removed: Vec<String>| async move {
            let near = Live::name(call, LOCK);
            let mut known = locked_before_files(&near).await?;
            let file = home.0.join(".env");
            let mut own = read(&near, &file).await.unwrap_or_default();
            own.retain(|(name, _)| !removed.contains(name));
            known.extend(given(resolve(&own, &known, true)));
            let Ok(project) = read(&near, &project_env.0).await else {
                return Ok(Map::new());
            };
            let wins = !file.exists();
            let mut all = resolve(&project, &known, wins);
            all.retain(|name, value| !value.is_null() && (wins || !known.contains_key(name)));
            Ok::<_, HermesError>(all)
        }
    )
    .alone(),
    flow!(
        loader!("resolve_home_dotenv"),
        |call, home: AnyPath, include_managed: bool, process_home: Option<bool>, lookup_env: Option<Map<String, Value>>| async move {
            let near = Live::name(call, LOCK);
            let ask = Ask {
                with_managed: include_managed,
                is_process: process_home,
                known: lookup_env,
                live_names: Live::optional(call, "live_names"),
                ..Ask::default()
            };
            let (mut own, managed) = layers(&near, &home.0, ask).await?;
            own.extend(managed);
            Ok::<_, HermesError>(own)
        }
    )
    .alone(),
    flow!(
        loader!("resolve_home_dotenv_layers"),
        |call, home: AnyPath, include_managed: bool, process_home: Option<bool>, lookup_env: Option<Map<String, Value>>, source_fill: Option<Map<String, Value>>, source_overrides: Option<Map<String, Value>>| async move {
            let near = Live::name(call, LOCK);
            let ask = Ask {
                with_managed: include_managed,
                is_process: process_home,
                known: lookup_env,
                live_names: Live::optional(call, "live_names"),
                fill: source_fill.unwrap_or_default(),
                overrides: source_overrides.unwrap_or_default(),
            };
            let (own, managed) = layers(&near, &home.0, ask).await?;
            Ok::<_, HermesError>(Tuple { items: [own, managed] })
        }
    )
    .alone(),
    flow!(loader!("_release_bridge_claim"), |call, name: String| async move {
        drop_var(&Live::name(call, ENVIRON), &format!("{BRIDGE}{name}")).await
    })
    .alone(),
    flow!(
        loader!("_load_dotenv_with_fallback"),
        |call, path: AnyPath, r#override: bool, load_pass: Option<i64>, managed: bool| async move {
            load_file(&Live::name(call, LOCK), &path.0, r#override, load_pass, managed).await
        }
    )
    .alone(),
    flow!(loader!("_warn_launch_only_key"), |call, source: String, name: String| async move {
        warn_of_launch(&Live::name(call, LOCK), &source, &name).await
    })
    .alone(),
    flow!(loader!("bridge_config_scalars"), |call| async {
        let (near, target) = (Live::name(call, LOCK), Live::argument(call, "target"));
        for row in near.other("builtins:list").part_of("", [Live::argument(call, "cfg").part_of("items", ()).await?]).await?.items().await? {
            let (Ok(name), Ok(value)) = (row.value::<String>(0).await, row.value::<Value>(1).await) else {
                continue;
            };
            if !(value.is_string() || value.is_number() || value.is_boolean()) || target.call::<bool>("__contains__", [&name]).await? {
                continue;
            }
            if is_of_launch(&name) {
                warn_of_launch(&near, "config.yaml", &name).await?;
            } else {
                target.put("", &name, str_of(&value)).await?;
            }
        }
        Ok::<_, HermesError>(())
    })
    .alone(),
    flow!(loader!("_dotenv_assignments"), |call, path: AnyPath| async move {
        let rows = read(&Live::name(call, LOCK), &path.0).await?;
        Ok::<_, HermesError>(rows.into_iter().map(|items| Tuple { items }).collect::<Vec<_>>())
    })
    .alone(),
    flow!(loader!("_home_runs_elsewhere"), |call, home: AnyPath| async move {
        is_elsewhere(&Live::name(call, LOCK), &home.0).await
    })
    .alone(),
    flow!(loader!("load_launch_home_dotenv"), |call, home: AnyPath, project_env: AnyPath| async move {
        let near = Live::name(call, LOCK);
        let is_far = is_elsewhere(&near, &home.0).await?;
        let start = Start { home: Some(home.0), project: Some(project_env.0), with_sources: true, is_far: Some(is_far) };
        start.load(&near).await?;
        Ok::<_, HermesError>(is_far)
    })
    .alone(),
    flow!(
        loader!("_bootstrap_env"),
        |call, home: Option<AnyPath>, project_env: Option<AnyPath>, home_elsewhere: Option<bool>| async move {
            let near = Live::name(call, LOCK);
            first_variables(&near, home.map(|it| it.0), project_env.map(|it| it.0), home_elsewhere).await
        }
    )
    .alone(),
    flow!(loader!("selected_config_backend_name"), |call, home: Option<AnyPath>| async move {
        let env = first_variables(&Live::name(call, LOCK), home.map(|it| it.0), None, None).await?;
        Ok::<_, HermesError>(backend_of(&env))
    })
    .alone(),
    flow!(
        loader!("apply_config_bootstrap_env"),
        |call, home: Option<AnyPath>, project_env: Option<AnyPath>, home_elsewhere: Option<bool>| async move {
            let near = Live::name(call, LOCK);
            if crate::settings::worker(&near).await?.is_some() {
                return Ok(());
            }
            let env = first_variables(&near, home.map(|it| it.0), project_env.map(|it| it.0), home_elsewhere).await?;
            let names = Live::argument(call, "backend_names").part_of("", [backend_of(&env)]).await?;
            let mut names: BTreeSet<String> = near.function::<Vec<String>>("builtins:list", [names]).await?.into_iter().collect();
            names.insert(BACKEND.to_owned());
            for name in names {
                if let Some(value) = env.get(&name)
                    && var(&near, &name).await?.as_deref() != value.as_str()
                {
                    set_var(&near, &name, value).await?;
                }
            }
            Ok::<_, HermesError>(())
        }
    )
    .alone(),
    plain!(loader!("_dotenv_rewrite"), &[], |call, raw: Bytes| repaired(&raw.0)),
    plain!(loader!("dotenv_text_for_load"), &[], |call, raw: Bytes| {
        let new = repaired(&raw.0).map(String::into_bytes);
        decode(&new.unwrap_or(raw.0), true, true)
    }),
    plain!("hermes_cli.config:_sanitize_env_lines", &[], |call, lines: Vec<String>| {
        lines.iter().map(|line| clean_line(line)).collect::<Vec<_>>()
    }),
    flow!(loader!("_sanitize_env_file_if_needed"), |call, path: AnyPath| async move {
        repair(&Live::name(call, LOCK), &path.0).await
    })
    .alone(),
    flow!(loader!("dotenv_unreadable"), |call, path: AnyPath| async move {
        let opened = fs::File::open(&path.0);
        Ok::<_, HermesError>(opened.is_err_and(|error| error.kind() == std::io::ErrorKind::PermissionDenied))
    })
    .alone(),
    flow!(loader!("remove_whole_dotenv_assignments"), |call, env_path: AnyPath, key: String| async move {
        let raw = fs::read(&env_path.0).map_err(|error| failed(&error, &env_path.0))?;
        let latin: String = raw.iter().copied().map(char::from).collect();
        let all = bindings(latin.strip_prefix("\u{ef}\u{bb}\u{bf}").unwrap_or(&latin));
        let has_lines = all.iter().any(Binding::has_lines);
        let is_quoted = all.iter().any(|it| it.key.as_ref() == Some(&key) && !it.is_error && it.is_quoted());
        if !has_lines && !is_quoted {
            return Ok(None);
        }
        let Ok(content) = String::from_utf8(raw) else {
            if all.iter().any(|it| it.key.as_ref() == Some(&key) && !it.is_error) {
                let text = format!("{} is not UTF-8 text, so {key} cannot be removed from it safely: remove it there by hand", text(&env_path.0));
                return Err(HermesError::new(loader!("DotenvNotUtf8"), text));
            }
            return Ok(Some(false));
        };
        let (mark, body) = content.split_at(if content.starts_with('\u{feff}') { 3 } else { 0 });
        let (mut kept, mut found) = (mark.to_owned(), false);
        for binding in bindings(body) {
            if binding.key.as_ref() == Some(&key) && !binding.is_error {
                let original = &binding.original;
                let lead = &original[..original.len() - original.trim_start_matches(is_space).len()];
                kept += &lead[..lead.rfind('\n').map_or(0, |at| at + 1)];
                found = true;
            } else {
                kept += &binding.original;
            }
        }
        if found {
            let write = Live::argument(call, "write");
            let named = json!({"preserve_mode": true, "newline": ""});
            write.call_named::<Value>("", (sent(env_path.0), [kept]), named).await?;
        }
        Ok::<_, HermesError>(Some(found))
    })
    .alone(),
    flow!(loader!("_load_user_dotenv"), |call, path: AnyPath, load_pass: i64, r#override: bool| async move {
        load_own(&Live::name(call, LOCK), &path.0, load_pass, r#override).await
    })
    .alone(),
    flow!(
        loader!("load_hermes_dotenv"),
        |call, hermes_home: Option<AnyPath>, project_env: Option<AnyPath>, load_external_secrets: bool, home_elsewhere: Option<bool>| async move {
            let start = Start {
                home: hermes_home.map(|it| it.0).filter(|home| !home.as_os_str().is_empty()),
                project: project_env.map(|it| it.0).filter(|file| !file.as_os_str().is_empty()),
                with_sources: load_external_secrets,
                is_far: home_elsewhere,
            };
            let loaded = start.load(&Live::name(call, LOCK)).await?;
            Ok::<_, HermesError>(loaded.into_iter().map(sent).collect::<Vec<_>>())
        }
    )
    .alone(),
    flow!(loader!("_reapply_terminal_config_bridge"), |call, home_path: AnyPath| async move {
        let env = Live::optional(call, "env");
        terminal(&Live::name(call, LOCK), &home_path.0, env).await
    }),
    flow!(loader!("_apply_managed_env"), |call, load_pass: Option<i64>| async move {
        load_managed(&Live::name(call, LOCK), load_pass).await
    })
    .alone(),
    flow!(loader!("_process_hermes_home"), |call| async {
        of_routing(&Live::name(call, LOCK)).await.map(sent)
    })
    .alone(),
    flow!("hermes_cli.terminal_notify:claim_osc7577_token", |call| async {
        take_token(&Live::name(call, ENVIRON)).await
    })
    .alone(),
    flow!("hermes_cli._early_recovery:_should_skip_external_secret_sources", |call| async {
        is_in_update(&Live::name(call, ENVIRON)).await
    })
    .alone(),
    flow!("pm.environments:remember_inherited_path", |call| async {
        remember_path(&Live::name(call, ENVIRON)).await
    })
    .alone(),
];

/// The value before the first file, the value of the file, and the number of the read.
type Row = Tuple<(Option<String>, String, i64)>;

/// The number of the next read of all files.
static PASSES: AtomicI64 = AtomicI64::new(0);

fn next_pass() -> i64 {
    PASSES.fetch_add(1, Ordering::Relaxed)
}

fn set(items: impl Iterator<Item = String>) -> Set<String> {
    Set {
        items: items.collect(),
        is_frozen: false,
    }
}

/// The names of a set, in the order of the alphabet.
pub(super) async fn names_in(names: &Live<'_>) -> Step<BTreeSet<String>> {
    let all: Vec<String> = names.function("builtins:list", [names]).await?;
    Ok(all.into_iter().collect())
}

async fn frozen(names: &Live<'_>) -> Step<Set<String>> {
    let items = names_in(names).await?.into_iter().collect();
    Ok(Set {
        items,
        is_frozen: true,
    })
}

pub(super) async fn environ(near: &Live<'_>) -> Step<Map<String, Value>> {
    let all: Value = near
        .function("builtins:dict", [near.other(ENVIRON)])
        .await?;
    Ok(table(&all))
}

pub(super) async fn set_var(near: &Live<'_>, name: &str, value: &Value) -> Step<()> {
    near.other(ENVIRON).put("", name, value).await
}

pub(super) async fn drop_var(near: &Live<'_>, name: &str) -> Step<()> {
    near.other(ENVIRON)
        .call::<Value>("pop", (name, Value::Null))
        .await
        .map(drop)
}

/// `tui_gateway.launch_profile_policy`, when the program has it. It is `hermes_cli.env_loader:_launch_policy` of Hermes.
pub(super) async fn policy<'a>(near: &Live<'a>) -> Step<Option<Live<'a>>> {
    near.other("sys:modules")
        .make("get", ["tui_gateway.launch_profile_policy"])
        .await
}

fn receipt(value: &Value) -> Vec<u8> {
    Sha256::digest(str_of(value)).to_vec()
}

async fn forget_missing(near: &Live<'_>, path: &Path) -> Step<()> {
    if !path.exists() {
        return Ok(());
    }
    let known = env_files::load(near, path, false).await?;
    for name in names_in(&near.other(loader!("_PROFILE_MANAGED_ENV_KEYS"))).await? {
        if !known.contains_key(&name) {
            drop_var(near, &name).await?;
        }
    }
    Ok(())
}

async fn published(near: &Live<'_>) -> Step<HashMap<String, Row>> {
    near.other(PUBLISHED).field("").await
}

async fn published_values(near: &Live<'_>, name: &str) -> Step<Vec<String>> {
    let name = name.to_uppercase();
    let rows = published(near).await?.into_iter();
    Ok(rows
        .filter(|(key, _)| key.to_uppercase() == name)
        .map(|(_, row)| row.items.1)
        .collect())
}

/// Takes out what the files of another read put into the environment.
fn peel(
    mut env: Map<String, Value>,
    published: &HashMap<String, Row>,
    pass: Option<i64>,
) -> Map<String, Value> {
    for (
        name,
        Tuple {
            items: (before, value, number),
        },
    ) in published
    {
        if Some(*number) != pass && env.get(name).and_then(Value::as_str) == Some(value) {
            match before {
                None => env.shift_remove(name),
                Some(before) => env.insert(name.clone(), before.clone().into()),
            };
        }
    }
    env
}

async fn before_files(near: &Live<'_>, pass: Option<i64>) -> Step<Map<String, Value>> {
    Ok(peel(environ(near).await?, &published(near).await?, pass))
}

async fn locked_before_files(near: &Live<'_>) -> Step<Map<String, Value>> {
    near.other(LOCK).hold("", before_files(near, None)).await
}

async fn remember_start(near: &Live<'_>) -> Step<()> {
    let work = async {
        if near.other(LAUNCH).field::<Value>("").await?.is_null() {
            let now = near
                .other("builtins:dict")
                .part_of("", [near.other(ENVIRON)])
                .await?;
            near.other(loader!("__dict__"))
                .put("", "_LAUNCH_ENVIRON", now)
                .await?;
        }
        Ok(())
    };
    near.other(LOCK).hold("", work).await
}

/// The variables that the program got from the one that started it.
async fn at_start(near: &Live<'_>) -> Step<Map<String, Value>> {
    Ok(table(&near.other(LAUNCH).field::<Value>("").await?))
}

/// A key for a service has only signs of ASCII. A copy from a document can have others.
pub(super) fn cleaned(name: &str, value: &str) -> String {
    let is_key = ["_API_KEY", "_TOKEN", "_SECRET", "_KEY"]
        .iter()
        .any(|end| name.ends_with(end));
    if is_key {
        value.chars().filter(char::is_ascii).collect()
    } else {
        value.to_owned()
    }
}

fn wrong_signs(value: &str, limit: usize) -> String {
    let mut seen: Vec<String> = Vec::new();
    for letter in value.chars().filter(|letter| !letter.is_ascii()) {
        let mut label = format!("U+{:04X}", u32::from(letter));
        if is_printable(letter) {
            label += &format!(" ({})", quoted(&letter.to_string()));
        }
        if !seen.contains(&label) {
            seen.push(label);
        }
        if seen.len() >= limit {
            break;
        }
    }
    seen.join(", ")
}

/// Writes a line for the person at the terminal.
pub(super) async fn say(near: &Live<'_>, line: &str) -> Step<()> {
    near.other("builtins:print")
        .call_named("", [line], json!({"file": near.other("sys:stderr")}))
        .await
}

pub(super) async fn clean_all(near: &Live<'_>) -> Step<()> {
    for (name, value) in environ(near).await? {
        let value = str_of(&value);
        let clean = cleaned(&name, &value);
        if clean == value {
            continue;
        }
        set_var(near, &name, &json!(clean)).await?;
        let warned = near.other(loader!("_WARNED_KEYS"));
        if warned.call("__contains__", [&name]).await? {
            continue;
        }
        warned.call::<()>("add", [&name]).await?;
        let count = value.chars().count() - clean.chars().count();
        let signs = wrong_signs(&value, 3);
        let signs = if signs.is_empty() {
            "non-printable".to_owned()
        } else {
            signs
        };
        let s = if count == 1 { "" } else { "s" };
        say(near, &format!("  Warning: {name} contained {count} non-ASCII character{s} ({signs}) — stripped so the key can be sent as an HTTP header.")).await?;
        say(near, "  This usually means the key was copy-pasted from a PDF, rich-text editor, or web page that substituted lookalike\n  Unicode glyphs for ASCII letters. If authentication fails (e.g. \"API key not valid\"), re-copy the key from the\n  provider's dashboard and run `hermes setup` (or edit the .env file in a plain-text editor).").await?;
    }
    Ok(())
}

async fn read(near: &Live<'_>, path: &Path) -> Step<Vec<Assignment>> {
    let raw = fs::read(path).map_err(|error| failed(&error, path))?;
    assignments(near, &decode(&raw, true, true)).await
}

/// The names that have a value.
fn given(rows: Map<String, Value>) -> impl Iterator<Item = (String, Value)> {
    rows.into_iter().filter(|(_, value)| !value.is_null())
}

/// How to read the files of a home.
#[derive(Default)]
pub(super) struct Ask<'a> {
    pub(super) with_managed: bool,
    pub(super) is_process: Option<bool>,
    pub(super) known: Option<Map<String, Value>>,
    pub(super) live_names: Option<Live<'a>>,
    pub(super) fill: Map<String, Value>,
    pub(super) overrides: Map<String, Value>,
}

type Layers = (Map<String, Value>, Map<String, Value>);

/// The variables of the home, and those of the administrator, with the values of the names in them.
pub(super) async fn layers(near: &Live<'_>, home: &Path, ask: Ask<'_>) -> Step<Layers> {
    let managed = match ask.with_managed {
        true => crate::settings::managed::folder(near).await?,
        false => None,
    };
    let own = if is_elsewhere(near, home).await? {
        None
    } else {
        Some(home.join(".env"))
    };
    if own.is_none() && managed.is_none() {
        return Ok(Layers::default());
    }
    let mut live = None;
    let mut known = match ask.known {
        Some(mut known) => {
            if let Some(names) = &ask.live_names {
                let mut now = locked_before_files(near).await?;
                let mut of_live = Map::new();
                for (name, value) in &now {
                    if names.call("", [name]).await? {
                        of_live.insert(name.clone(), value.clone());
                    }
                }
                let mut kept = Map::new();
                for (name, value) in known {
                    if !names.call::<bool>("", [&name]).await? {
                        kept.insert(name, value);
                    }
                }
                known = kept;
                known.extend(of_live);
                known.insert("HERMES_HOME".to_owned(), text(home).into());
                now.insert("HERMES_HOME".to_owned(), text(home).into());
                live = Some(now);
            }
            known
        }
        None => {
            let is_process = match ask.is_process {
                Some(is_process) => is_process,
                None => is_of_process(near, home).await?,
            };
            if is_process {
                locked_before_files(near).await?
            } else {
                let mut all = environ(near).await?;
                all.retain(|name, _| is_global(name));
                all.insert("HERMES_HOME".to_owned(), text(home).into());
                all
            }
        }
    };
    let names = ask.live_names.as_ref();
    let own = layer(near, own, &mut known, &mut live, names).await?;
    for (name, value) in ask.fill {
        let value_now = own.get(&name).map(str_of).unwrap_or_default();
        if cleaned(&name, &value_now).is_empty() {
            known.insert(name, value);
        }
    }
    known.extend(ask.overrides);
    let managed = managed.map(|folder| folder.join(".env"));
    Ok((
        own,
        layer(near, managed, &mut known, &mut live, names).await?,
    ))
}

async fn layer(
    near: &Live<'_>,
    file: Option<PathBuf>,
    known: &mut Map<String, Value>,
    live: &mut Option<Map<String, Value>>,
    names: Option<&Live<'_>>,
) -> Step<Map<String, Value>> {
    let Some(file) = file else {
        return Ok(Map::new());
    };
    let rows = match except(read(near, &file).await)? {
        Ok(rows) => rows,
        Err(_) => return Ok(Map::new()),
    };
    let all = match live {
        Some(live) => super::dotenv::resolve_live(&rows, known, live, names).await?,
        None => resolve(&rows, known, true),
    };
    let values: Map<String, Value> = given(all).collect();
    known.extend(values.clone());
    Ok(values)
}

async fn warn_of_launch(near: &Live<'_>, source: &str, name: &str) -> Step<()> {
    let home = key(near, &crate::helpers::homes::active(near).await?).await?;
    let mark = Tuple {
        items: (home, source, name),
    };
    let warned = near.other(loader!("_LAUNCH_ONLY_WARNED"));
    if !warned.call::<bool>("__contains__", [&mark]).await? {
        warned.call::<()>("add", [&mark]).await?;
        let line = "%s: ignoring launch-only key %s — only the launch environment may set it";
        log_warning(near, LOG, (line, source, name)).await?;
    }
    Ok(())
}

/// Puts one file into the environment.
async fn load_file(
    near: &Live<'_>,
    file: &Path,
    wins: bool,
    pass: Option<i64>,
    managed: bool,
) -> Step<()> {
    let rows = read(near, file).await?;
    let work = async {
        let pass = pass.unwrap_or_else(next_pass);
        let mut known = published(near).await?;
        let mut now = environ(near).await?;
        let found = resolve(&rows, &peel(now.clone(), &known, Some(pass)), wins);
        for (name, value) in given(found) {
            if !wins && now.contains_key(&name) {
                continue;
            }
            if is_of_launch(&name) {
                warn_of_launch(near, &format!("dotenv {}", text(file)), &name).await?;
                continue;
            }
            let current = now.get(&name).and_then(Value::as_str).map(str::to_owned);
            let record = known
                .get(&name)
                .filter(|row| Some(&row.items.1) == current.as_ref());
            if name == "HERMES_DASHBOARD_SESSION_TOKEN"
                && record.is_none()
                && current.as_ref().is_some_and(|it| !it.is_empty())
            {
                continue;
            }
            let before = record.map_or(current, |row| row.items.0.clone());
            if name == "PATH" {
                remember_path(near).await?;
            }
            set_var(near, &name, &value).await?;
            let value = str_of(&value);
            let row = Tuple {
                items: (before, value.clone(), pass),
            };
            near.other(PUBLISHED).put("", &name, &row).await?;
            if !value.trim_matches(is_space).is_empty() {
                drop_var(near, &format!("{BRIDGE}{name}")).await?;
            }
            now.insert(name.clone(), value.into());
            known.insert(name, row);
        }
        Ok(())
    };
    near.other(LOCK).hold("", work).await?;
    let names: BTreeSet<&String> = rows
        .iter()
        .map(|(name, _)| name)
        .filter(|name| !is_of_launch(name))
        .collect();
    let place = if managed { MANAGED } else { LOADED };
    near.other(place).call::<()>("update", [names]).await?;
    clean_all(near).await
}

async fn remember_path(near: &Live<'_>) -> Step<()> {
    if near
        .other("pm.environments:_inherited_path")
        .field::<Value>("")
        .await?
        .is_null()
    {
        let now = var(near, "PATH").await?.unwrap_or_default();
        near.other("pm.environments:__dict__")
            .put("", "_inherited_path", now)
            .await?;
    }
    Ok(())
}

async fn take_token(near: &Live<'_>) -> Step<()> {
    let token: Option<String> = near
        .other(ENVIRON)
        .call("pop", ("OSC7577_TOKEN", Value::Null))
        .await?;
    if let Some(token) = token {
        near.other("hermes_cli.terminal_notify:__dict__")
            .put("", "_claimed_osc7577_token", token)
            .await?;
    }
    Ok(())
}

/// Whether this program only repairs or updates Hermes. Then it asks no other store of secrets.
pub(super) async fn is_in_update(near: &Live<'_>) -> Step<bool> {
    let args: Vec<String> = near.other("sys:argv").field("").await?;
    Ok(args.get(1).is_some_and(|word| word == "update")
        || near
            .other("hermes_cli._early_recovery:_UPDATE_RETRY_RECOVERED")
            .field("")
            .await?)
}

fn backend_of(env: &Map<String, Value>) -> String {
    let name = env
        .get(BACKEND)
        .map(str_of)
        .unwrap_or_default()
        .trim_matches(is_space)
        .to_lowercase();
    if name.is_empty() {
        "file".to_owned()
    } else {
        name
    }
}

/// The environment as it will be after the files, without a change of it. The place of the settings comes from it.
async fn first_variables(
    near: &Live<'_>,
    home: Option<PathBuf>,
    project: Option<PathBuf>,
    is_far: Option<bool>,
) -> Step<Map<String, Value>> {
    let home = match home {
        Some(home) => home,
        None => of_routing(near).await?,
    };
    let mut env = environ(near).await?;
    let file = home.join(".env");
    let is_far = match is_far {
        Some(is_far) => is_far,
        None => is_elsewhere(near, &home).await?,
    };
    let has_token = env
        .get("OP_SERVICE_ACCOUNT_TOKEN")
        .is_some_and(|token| token != "");
    let mut layers = Vec::new();
    if !is_far {
        layers.push((file.clone(), true));
        if !has_token {
            layers.push((home.join(".op.env"), false));
        }
    }
    if let Some(project) = project {
        layers.push((project, is_far || !file.exists()));
    }
    if let Ok(Some(folder)) = except(crate::settings::managed::folder(near).await)? {
        layers.push((folder.join(".env"), true));
    }
    for (file, wins) in layers {
        let Ok(rows) = except(read(near, &file).await)? else {
            continue;
        };
        for (name, value) in given(resolve(&rows, &env, wins)) {
            if wins || !env.contains_key(&name) {
                env.insert(name, value);
            }
        }
    }
    Ok(env)
}

fn clean_line(line: &str) -> String {
    let raw = line.trim_end_matches(['\r', '\n']);
    let text = raw.trim_matches(is_space);
    let kept = if text.is_empty() || text.starts_with('#') {
        raw
    } else {
        text
    };
    format!("{kept}\n")
}

const WIDE: [&[u8]; 2] = [b"\xff\xfe\0\0", b"\0\0\xfe\xff"];

/// The new content of a file that has other marks or spaces than a file of Hermes. `None` is a good file, or one that
/// nobody can read.
fn repaired(raw: &[u8]) -> Option<String> {
    if WIDE.iter().any(|mark| raw.starts_with(mark)) {
        return None;
    }
    let is_wide = raw.starts_with(b"\xff\xfe") || raw.starts_with(b"\xfe\xff");
    let content = if is_wide {
        let (mark, body) = raw.split_first_chunk::<2>()?;
        let (pairs, []) = body.as_chunks::<2>() else {
            return None;
        };
        let unit = if mark == b"\xff\xfe" {
            u16::from_le_bytes
        } else {
            u16::from_be_bytes
        };
        char::decode_utf16(pairs.iter().map(|pair| unit(*pair)))
            .collect::<Result<String, _>>()
            .ok()?
    } else {
        String::from_utf8_lossy(raw.strip_prefix(b"\xef\xbb\xbf").unwrap_or(raw)).into_owned()
    };
    let content = content.replace("\r\n", "\n").replace('\r', "\n");
    if !is_wide && content.starts_with('\u{fffd}') {
        return None;
    }
    let new: String = content
        .split_inclusive('\n')
        .map(|line| clean_line(&line.replace('\0', "")))
        .collect();
    (is_wide || new != content).then_some(new)
}

async fn repair(near: &Live<'_>, file: &Path) -> Step<()> {
    let Ok(raw) = fs::read(file) else {
        return Ok(());
    };
    if WIDE.iter().any(|mark| raw.starts_with(mark)) {
        let warned = near.other(loader!("_WARNED_UTF32_PATHS"));
        let name = text(&real(file));
        if !warned.call::<bool>("__contains__", [&name]).await? {
            warned.call::<()>("add", [&name]).await?;
            let line = "Skipping .env sanitize for %s: UTF-32 BOM detected; leaving file untouched to avoid corruption";
            log_warning(near, LOG, (line, text(file))).await?;
        }
        return Ok(());
    }
    if let Some(new) = repaired(&raw) {
        // A file that cannot change stays as it is.
        except(put_new(near, file, ".env_", new.as_bytes()).await)?.ok();
    }
    Ok(())
}

/// Reads a file of the user. When the administrator chose the terminal, a file that nobody can read counts as empty.
async fn load_own(near: &Live<'_>, file: &Path, pass: i64, wins: bool) -> Step<bool> {
    let Err(error) = load_file(near, file, wins, Some(pass), false).await else {
        return Ok(true);
    };
    if !error.is("builtins:PermissionError")
        || near
            .function::<Value>("hermes_cli.managed_scope:pinned_terminal_backend", ())
            .await?
            .is_null()
    {
        return Err(error);
    }
    let warned = near.other(loader!("_WARNED_UNREADABLE_PATHS"));
    let name = text(file);
    if !warned.call::<bool>("__contains__", [&name]).await? {
        warned.call::<()>("add", [&name]).await?;
        let line = "Cannot read %s; managed scope pins terminal.backend, so it loads as absent";
        log_warning(near, LOG, (line, name)).await?;
    }
    Ok(false)
}

async fn load_managed(near: &Live<'_>, pass: Option<i64>) -> Step<()> {
    let Ok(Some(folder)) = except(crate::settings::managed::folder(near).await)? else {
        return Ok(());
    };
    let file = folder.join(".env");
    if !file.exists() {
        return Ok(());
    }
    repair(near, &file).await?;
    load_file(near, &file, true, pass, true).await
}

/// The variables of the terminal come from the settings, which can use the variables of the files.
async fn terminal(near: &Live<'_>, home: &Path, env: Option<Live<'_>>) -> Step<()> {
    let mut folder = None;
    if let Some(env) = &env {
        let modules = near.other("sys:modules");
        let run = modules.make("get", ["gateway.run"]).await?;
        let is_running = match run {
            Some(run) => run.make("_gateway_runner_ref", ()).await?.is_some(),
            None => false,
        };
        if !is_running {
            folder = env.call::<Option<String>>("get", ["TERMINAL_CWD"]).await?;
        }
    }
    let work = async {
        if real(home) != real(&of_routing(near).await?) {
            return Ok(false);
        }
        let staged = near.other("hermes_cli.config_env_refs:_STAGED_ENVIRON");
        let given = env
            .as_ref()
            .map_or_else(|| json!(near.other(ENVIRON)), |env| json!(env));
        let token = staged.part_of("set", [given]).await?;
        let apply = near.other("hermes_cli.config:apply_terminal_config_to_env");
        let done = apply.call_named::<Value>("", (), json!({"env": env})).await;
        staged.call::<Value>("reset", [token]).await?;
        done.map(|_| true)
    };
    if !except(work.await)?.unwrap_or(true) {
        return Ok(());
    }
    if let (Some(env), Some(folder)) = (&env, folder) {
        env.put("", "TERMINAL_CWD", folder).await?;
    }
    Ok(())
}

/// The first read of all files. It is `hermes_cli.env_loader:load_hermes_dotenv` of Hermes.
struct Start {
    home: Option<PathBuf>,
    project: Option<PathBuf>,
    with_sources: bool,
    is_far: Option<bool>,
}

impl Start {
    async fn load(self, near: &Live<'_>) -> Step<Vec<PathBuf>> {
        take_token(near).await?;
        if crate::settings::worker(near).await?.is_some() {
            return Ok(Vec::new());
        }
        remember_start(near).await?;
        let home = match &self.home {
            Some(home) => path(&text(home)),
            None => of_process(near).await?,
        };
        if self.is_for_other(near, &home).await? {
            return Ok(Vec::new());
        }
        let pass = next_pass();
        let is_far = match self.is_far {
            Some(is_far) => is_far,
            None => is_elsewhere(near, &home).await?,
        };
        let begin = near.other("hermes_cli.config_backend:bootstrap_deployment");
        let place = (sent(home.clone()), self.project.clone().map(sent));
        let named = json!({"home_elsewhere": is_far});
        begin.call_named::<Value>("", &place, named.clone()).await?;
        let mut loaded = Vec::new();
        self.load_files(near, &home, is_far, pass, &mut loaded)
            .await?;
        sources::restore(near, &home).await?;
        begin.call_named::<Value>("", &place, named.clone()).await?;
        let backend = near
            .other("hermes_cli.config_backend:get_config_backend")
            .part_of("", ())
            .await?;
        backend.call::<Value>("boot", [sent(home.clone())]).await?;
        if self.with_sources && !is_far && !is_in_update(near).await? {
            sources::apply(near, &home).await?;
        }
        load_managed(near, Some(pass)).await?;
        terminal(near, &home, None).await?;
        Ok(loaded)
    }

    /// A task of another profile must not change the environment of the program. It gets its secrets from its scope.
    async fn is_for_other(&self, near: &Live<'_>, home: &Path) -> Step<bool> {
        if !super::scope::is_multiplex(near).await? {
            return Ok(false);
        }
        let Some(task) = bound(near).await? else {
            return Ok(false);
        };
        let own = real(&of_routing(near).await?);
        if real(home) == own && real(&path(&task)) == own {
            return Ok(false);
        }
        let name = key(near, home).await?;
        let known = near.other(loader!("_SCOPED_SKIP_LOGGED"));
        if !known.call::<bool>("__contains__", [&name]).await? {
            known.call::<()>("add", [&name]).await?;
            let line = "multiplex: skipping process-global dotenv load for routed profile home %s (credentials resolve via the profile scope)";
            near.other(loader!("logger"))
                .call::<()>("debug", (line, text(home)))
                .await?;
        }
        if self.with_sources && !is_in_update(near).await? {
            sources::hydrate(near, home).await?;
        }
        Ok(true)
    }

    async fn load_files(
        &self,
        near: &Live<'_>,
        home: &Path,
        is_far: bool,
        pass: i64,
        loaded: &mut Vec<PathBuf>,
    ) -> Step<()> {
        let own = home.join(".env");
        let has_own = !is_far && own.exists();
        let project = self.project.as_deref().filter(|file| file.exists());
        if has_own {
            repair(near, &own).await?;
        }
        if let Some(project) = project {
            repair(near, project).await?;
        }
        if has_own && load_own(near, &own, pass, true).await? {
            loaded.push(own.clone());
            forget_missing(near, &own).await?;
        }
        let other = home.join(".op.env");
        if !is_far && other.exists() && word(near, "OP_SERVICE_ACCOUNT_TOKEN").await?.is_empty() {
            load_own(near, &other, pass, false).await?;
        }
        if let Some(project) = project {
            load_file(near, project, !has_own, Some(pass), false).await?;
            loaded.push(project.to_owned());
        }
        Ok(())
    }
}
