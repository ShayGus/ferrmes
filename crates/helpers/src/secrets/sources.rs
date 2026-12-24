//! The secrets that another store has, for example a password manager. It is the second part of
//! `hermes_cli.env_loader`. The stores themselves are `agent.secret_sources`.
//!
//! The values go into the environment of the program, or only into the scope of one profile. For each home, the program
//! keeps what it got and what the environment had before.

use std::{collections::BTreeSet, path::Path};

use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::{
    elsewhere::is_elsewhere,
    env_files::{self, is_global},
    load::{BRIDGE, clean_all, cleaned, drop_var, environ, loader, names_in, policy, say, set_var},
};
use crate::{
    helpers::{
        env::var,
        homes::{key, of_routing},
        paths::{sent, text},
    },
    python::{is_space, is_true, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{AnyPath, Set, Tuple},
    },
    step::{Step, except},
};

const SOURCES: &str = loader!("_SECRET_SOURCES");
pub(super) const SUPPLIED: &str = loader!("_SOURCE_SUPPLIED_NAMES");
const RECORD: &str = loader!("_SECRET_SOURCE_RECORD_LOCK");
const VALUES: &str = loader!("_SECRET_SOURCE_VALUES_BY_HOME");
const RESTORE: &str = loader!("_SECRET_SOURCE_RESTORE_BY_HOME");
const WRITES: &str = loader!("_SECRET_SOURCE_WRITES_BY_HOME");
const SKIPPED: &str = loader!("_SKIPPED_SOURCE_VALUES_BY_HOME");
const CLAIMS: &str = loader!("_RELEASED_BRIDGE_CLAIMS_BY_HOME");
const APPLIED: &str = loader!("_APPLIED_HOMES");
const PUBLISH: &str = "agent.redact_secret_sources:publish_secret_source_values";

pub(super) const RULES: &[Rule] =
    &[
        flow!(
            loader!("get_secret_source"),
            |call, env_var: String| async move {
                Live::name(call, SOURCES)
                    .call::<Value>("get", [env_var])
                    .await
            }
        ),
        flow!(loader!("secret_source_names"), |call| async {
            let names = Live::name(call, SOURCES);
            names.function::<Value>("builtins:tuple", [&names]).await
        }),
        flow!(loader!("source_supplied_names"), |call| async {
            let items: Vec<_> = supplied(&Live::name(call, SOURCES))
                .await?
                .into_iter()
                .collect();
            Ok::<_, HermesError>(Tuple { items })
        })
        .alone(),
        flow!(
            loader!("get_secret_source_values"),
            |call, hermes_home: AnyPath| async move {
                let near = Live::name(call, VALUES);
                of_home(&near, VALUES, &key(&near, &hermes_home.0).await?).await
            }
        )
        .alone(),
        flow!(
            loader!("get_secret_source_record"),
            |call, hermes_home: AnyPath| async move {
                let (values, items) = record(&Live::name(call, VALUES), &hermes_home.0).await?;
                Ok::<_, HermesError>(Tuple {
                    items: (
                        values,
                        Set {
                            items,
                            is_frozen: true,
                        },
                    ),
                })
            }
        )
        .alone(),
        flow!(
            loader!("hydrate_profile_secret_sources"),
            |call, hermes_home: AnyPath| async move {
                hydrate(&Live::name(call, VALUES), &hermes_home.0).await
            }
        )
        .alone(),
        flow!(
            loader!("secret_sources_ready"),
            |call, hermes_home: AnyPath| async move {
                let near = Live::name(call, APPLIED);
                if is_applied(&near, &key(&near, &hermes_home.0).await?).await? {
                    return Ok(true);
                }
                let config = except(settings(&near, &hermes_home.0).await)?;
                Ok::<_, HermesError>(config.is_ok_and(|config| !is_true(&config)))
            }
        )
        .alone(),
        flow!(
            loader!("reset_secret_source_cache"),
            |call, hermes_home: Option<AnyPath>| async move {
                forget(
                    &Live::name(call, RECORD),
                    hermes_home.map(|it| it.0).as_deref(),
                )
                .await
            }
        )
        .alone(),
        flow!(
            loader!("format_secret_source_suffix"),
            |call, env_var: String| async move {
                let near = Live::name(call, SOURCES);
                let source: Option<String> = near.call("get", [env_var]).await?;
                let Some(source) = source.filter(|source| !source.is_empty()) else {
                    return Ok(String::new());
                };
                if source == "bitwarden" {
                    return Ok(" (from Bitwarden)".to_owned());
                }
                let label = async {
                    match near
                        .other("agent.secret_sources.registry:get_source")
                        .make("", [&source])
                        .await?
                    {
                        Some(known) => known.field::<Option<String>>("label").await,
                        None => Ok(None),
                    }
                };
                let label = except(label.await)?
                    .ok()
                    .flatten()
                    .filter(|label| !label.is_empty());
                Ok::<_, HermesError>(format!(" (from {})", label.unwrap_or(source)))
            }
        )
        .alone(),
        flow!(
            loader!("_load_secrets_config"),
            |call, home_path: AnyPath| async move {
                settings(&Live::name(call, VALUES), &home_path.0).await
            }
        )
        .alone(),
        flow!(
            loader!("_apply_external_secret_sources"),
            |call, home_path: AnyPath| async move {
                apply(&Live::name(call, VALUES), &home_path.0).await
            }
        )
        .alone(),
        flow!(
            loader!("_revoke_secret_source_writes"),
            |call, home_path: AnyPath| async move {
                let near = Live::name(call, VALUES);
                let keep = Keep::Python(Live::argument(call, "keep"));
                revoke(&near, &home_path.0, &keep).await
            }
        )
        .alone(),
        flow!(
            loader!("_remediation_hint"),
            |call, source_name: String, secrets_cfg: Value, scope: Option<String>| async move {
                let kind = Live::optional(call, "error_kind");
                hint(
                    &Live::name(call, VALUES),
                    &source_name,
                    &kind,
                    &secrets_cfg,
                    scope.as_deref(),
                )
                .await
            }
        )
        .alone(),
        flow!(loader!("_recorded_environ_writes"), |call| async {
            let mut rows = Vec::new();
            for (home, writes) in table(&Live::name(call, WRITES)).await? {
                for (name, write) in writes.as_object().into_iter().flatten() {
                    let Write {
                        items: (source, value, before),
                    } = write_of(write)?;
                    rows.push(Tuple {
                        items: (home.clone(), name.clone(), source, value, before),
                    });
                }
            }
            Ok::<_, HermesError>(rows)
        }),
    ];

/// The source, the value that it gave, and the value that the environment had before.
type Write = Tuple<(String, String, Option<String>)>;

fn write_of(value: &Value) -> Step<Write> {
    serde_json::from_value(value.clone())
        .map_err(|error| HermesError::new("builtins:TypeError", error.to_string()))
}

async fn table(place: &Live<'_>) -> Step<Map<String, Value>> {
    Ok(super::dotenv::table(&place.field::<Value>("").await?))
}

async fn of_home(near: &Live<'_>, place: &str, home: &str) -> Step<Map<String, Value>> {
    let known: Value = near.other(place).call("get", (home, json!({}))).await?;
    Ok(super::dotenv::table(&known))
}

/// Keeps the rows of a home. A home without rows has no entry.
async fn keep_rows(
    near: &Live<'_>,
    place: &str,
    home: &str,
    rows: &Map<String, Value>,
) -> Step<()> {
    if rows.is_empty() {
        near.other(place)
            .call::<Value>("pop", (home, Value::Null))
            .await
            .map(drop)
    } else {
        near.other(place).put("", home, rows).await
    }
}

pub(super) async fn supplied(near: &Live<'_>) -> Step<BTreeSet<String>> {
    let mut names = names_in(&near.other(SOURCES)).await?;
    names.extend(names_in(&near.other(SUPPLIED)).await?);
    Ok(names)
}

/// What a source gave for a home, and the names whose value wins over the file of the home.
pub(super) async fn record(
    near: &Live<'_>,
    home: &Path,
) -> Step<(Map<String, Value>, Vec<String>)> {
    let home = key(near, home).await?;
    let work = async {
        let values = of_home(near, VALUES, &home).await?;
        let restore = of_home(near, RESTORE, &home).await?;
        let wins = restore
            .into_iter()
            .filter(|(name, value)| values.get(name) == Some(value));
        let wins = wins.map(|(name, _)| name).collect();
        Ok((values, wins))
    };
    near.other(RECORD).hold("", work).await
}

/// Puts back what a source gave, when a file took its place.
pub(super) async fn restore(near: &Live<'_>, home: &Path) -> Step<()> {
    if near.other(RESTORE).length().await? == 0 {
        return Ok(());
    }
    for (name, value) in of_home(near, RESTORE, &key(near, home).await?).await? {
        if var(near, &name).await?.as_deref() != value.as_str() {
            set_var(near, &name, &value).await?;
        }
    }
    Ok(())
}

async fn is_applied(near: &Live<'_>, home: &str) -> Step<bool> {
    near.other(RECORD)
        .hold("", near.other(APPLIED).call("__contains__", [home]))
        .await
}

/// The part `secrets` of the settings of a home.
async fn settings(near: &Live<'_>, home: &Path) -> Step<Value> {
    let secrets = |value: Value| {
        let part = value.get("secrets").cloned().unwrap_or_default();
        if is_true(&part) { part } else { json!({}) }
    };
    let file = sent(home.join("config.yaml"));
    if !near
        .function::<bool>("hermes_cli.config_backend:config_exists", [&file])
        .await?
    {
        return Ok(json!({}));
    }
    if home == of_routing(near).await? {
        let work = async {
            let own = crate::settings::path_of_config(near).await?;
            if own != home.join("config.yaml") {
                return Ok(None);
            }
            near.function::<Value>("hermes_cli.config:read_raw_config", ())
                .await
                .map(Some)
        };
        if let Ok(Some(value)) = except(work.await)? {
            return Ok(secrets(value));
        }
    }
    let read = near
        .function::<Value>("hermes_cli.config_backend:read_config_doc_readonly", [file])
        .await;
    Ok(except(read)?.map_or_else(|_| json!({}), secrets))
}

async fn publish(near: &Live<'_>, home: &Path, values: &Map<String, Value>) -> Step<()> {
    near.function::<Value>(PUBLISH, (sent(home.to_owned()), values))
        .await
        .map(drop)
}

/// What the stores answered.
struct Report<'a> {
    live: Live<'a>,
    sources: Vec<Live<'a>>,
}

struct Found {
    name: String,
    source: String,
    wins: bool,
}

impl<'a> Report<'a> {
    async fn of(live: Live<'a>) -> Step<Self> {
        let sources = live.part("sources").await?.items().await?;
        Ok(Self { live, sources })
    }

    async fn found(&self) -> Step<Vec<Found>> {
        let rows = self
            .live
            .part("provenance")
            .await?
            .part_of("items", ())
            .await?;
        let rows = rows.other("builtins:list").part_of("", [rows]).await?;
        let mut all = Vec::new();
        for row in rows.items().await? {
            let applied = row.part_of("__getitem__", [1]).await?;
            all.push(Found {
                name: row.value(0).await?,
                source: applied.field("source").await?,
                wins: applied.field("authoritative").await?,
            });
        }
        Ok(all)
    }

    /// The names that a store has, with those that it did not write because the environment had them already.
    /// It is `hermes_cli.env_loader:_record_supplied_names` of Hermes when `keep` is true.
    async fn supplied(&self, keep: bool) -> Step<BTreeSet<String>> {
        let mut names: BTreeSet<_> = self.found().await?.into_iter().map(|it| it.name).collect();
        for source in &self.sources {
            names.extend(source.field::<Vec<String>>("skipped_existing").await?);
        }
        if keep {
            self.live
                .other(SUPPLIED)
                .call::<()>("update", [&names])
                .await?;
        }
        Ok(names)
    }

    async fn failed(&self) -> Step<BTreeSet<String>> {
        let mut names = BTreeSet::new();
        for source in &self.sources {
            if !source.part("result").await?.field::<bool>("ok").await? {
                names.insert(source.field("name").await?);
            }
        }
        Ok(names)
    }

    /// A store must not give the name of the program that has the settings, or a secret for it.
    /// It is `hermes_cli.env_loader:_refuse_protected_env_from_sources` of Hermes.
    async fn refuse(
        &self,
        backend: &Live<'_>,
        before: &Map<String, Value>,
        env: &Live<'_>,
        routed: Option<&Path>,
    ) -> Step<()> {
        const BACKEND: &str = "HERMES_CONFIG_BACKEND";
        let protected: Vec<String> = {
            let names = backend.part_of("protected_env_names", ()).await?;
            backend.function("builtins:list", [names]).await?
        };
        let clash: Vec<_> = self
            .supplied(false)
            .await?
            .into_iter()
            .filter(|name| name == BACKEND || protected.contains(name))
            .collect();
        if clash.is_empty() {
            return Ok(());
        }
        for name in &clash {
            match before.get(name) {
                Some(value) => env.put("", name, value).await?,
                None => env
                    .call::<Value>("pop", (name, Value::Null))
                    .await
                    .map(drop)?,
            }
        }
        if protected.is_empty() {
            for name in &clash {
                self.live
                    .part("provenance")
                    .await?
                    .call::<Value>("pop", (name, Value::Null))
                    .await?;
                for source in &self.sources {
                    for list in ["applied", "skipped_existing"] {
                        let names = source.part(list).await?;
                        if names.is_one_of(&["builtins:list"]).await?
                            && names.call("__contains__", [name]).await?
                        {
                            names.call::<()>("remove", [name]).await?;
                        }
                    }
                }
            }
            return say(backend, &format!("  Secret sources: ignored {BACKEND} from a secrets: source (the config backend is chosen by .env or the process environment only).")).await;
        }
        let end = match routed {
            Some(home) => format!("Hermes does not serve profile home {} with it.", text(home)),
            None => "Hermes does not start with it.".to_owned(),
        };
        let name: String = backend.field("name").await?;
        let text = format!(
            "A secrets: source supplies {}, which the {} config backend uses to reach its config plane. That credential must come from auth.json or .env, never from a secret source; remove the mapping. {end}",
            clash.join(", "),
            crate::python::quoted(&name)
        );
        Err(HermesError::new(
            "hermes_cli.config_backend:ConfigBackendUnavailable",
            text,
        ))
    }
}

async fn ask<'a>(near: &Live<'a>, config: &Value, home: &Path, env: &Live<'_>) -> Step<Report<'a>> {
    let ask = near.other("agent.secret_sources.registry:apply_all");
    let named = json!({"environ": env});
    Report::of(
        ask.part_of_named("", (config, sent(home.to_owned())), named)
            .await?,
    )
    .await
}

/// The secrets of a profile that is not the one of the program. They do not go into the environment.
pub(super) async fn hydrate(near: &Live<'_>, home: &Path) -> Step<Map<String, Value>> {
    if crate::settings::worker(near).await?.is_some() {
        return Ok(Map::new());
    }
    let name = key(near, home).await?;
    if let Some(known) = loaded(near, &name).await? {
        return Ok(known);
    }
    let locks = near.other(loader!("_HYDRATE_HOME_LOCKS"));
    let own = async {
        let new = near.other("threading:RLock").part_of("", ()).await?;
        locks.part_of("setdefault", (&name, new)).await
    };
    let own = near.other(RECORD).hold("", own).await?;
    let work = async {
        // Another task can forget all secrets while this one asks for them.
        for _ in 0..3 {
            if let Some(values) = hydrate_once(near, home, &name).await? {
                return Ok(values);
            }
        }
        Ok(Map::new())
    };
    own.hold("", work).await
}

/// It is `hermes_cli.env_loader:_loaded_snapshot` of Hermes.
async fn loaded(near: &Live<'_>, home: &str) -> Step<Option<Map<String, Value>>> {
    let work = async {
        if near.other(APPLIED).call("__contains__", [home]).await? {
            of_home(near, VALUES, home).await.map(Some)
        } else {
            Ok(None)
        }
    };
    near.other(RECORD).hold("", work).await
}

/// How often the program forgot the secrets. It is `hermes_cli.env_loader:_generation` of Hermes.
async fn generation(near: &Live<'_>, home: &str) -> Step<(Value, Value)> {
    let all: Vec<Value> = near.other(loader!("_GLOBAL_GENERATION")).field("").await?;
    let own = near
        .other(loader!("_HOME_GENERATIONS"))
        .call("get", (home, 0))
        .await?;
    Ok((all.into_iter().next().unwrap_or_default(), own))
}

/// It is `hermes_cli.env_loader:_hydrate_profile_secret_sources` of Hermes. `None` is a value that is old already.
async fn hydrate_once(
    near: &Live<'_>,
    home: &Path,
    name: &str,
) -> Step<Option<Map<String, Value>>> {
    let nothing = || Ok(Some(Map::new()));
    if let Some(known) = loaded(near, name).await? {
        return Ok(Some(known));
    }
    let begin = async {
        near.other(VALUES)
            .call::<Value>("pop", (name, Value::Null))
            .await?;
        near.other(RESTORE)
            .call::<Value>("pop", (name, Value::Null))
            .await?;
        generation(near, name).await
    };
    let number = near.other(RECORD).hold("", begin).await?;
    let Ok(config) = except(settings(near, home).await)? else {
        return nothing();
    };
    if !is_true(&config) {
        publish(near, home, &Map::new()).await?;
        return nothing();
    }
    if is_elsewhere(near, home).await? {
        return nothing();
    }
    let work = async {
        let mut env = environ(near).await?;
        env.retain(|name, _| is_global(name));
        env.extend(env_files::load(near, &home.join(".env"), false).await?);
        let other = home.join(".op.env");
        if other.exists() {
            for (name, value) in env_files::load(near, &other, false).await? {
                env.entry(name).or_insert(value);
            }
        }
        env.insert("HERMES_HOME".to_owned(), text(home).into());
        let live = near.other("builtins:dict").part_of("", [&env]).await?;
        let report = ask(near, &config, home, &live).await?;
        Ok((env, live, report))
    };
    let Ok((before, env, report)) = except(work.await)? else {
        return nothing();
    };
    let backend = near
        .other("hermes_cli.config_backend:get_config_backend")
        .part_of("", ())
        .await?;
    let keep = async {
        if report.sources.is_empty() {
            publish(near, home, &Map::new()).await?;
            return nothing();
        }
        report.refuse(&backend, &before, &env, Some(home)).await?;
        report.supplied(true).await?;
        let (mut values, now) = (Map::new(), table(&env).await?);
        let found = report.found().await?;
        for row in &found {
            if let Some(value) = now.get(&row.name) {
                near.other(SOURCES).put("", &row.name, &row.source).await?;
                values.insert(row.name.clone(), value.clone());
            }
        }
        let is_whole = report.failed().await?.is_empty();
        let write = async {
            if generation(near, name).await? != number {
                return Ok(false);
            }
            near.other(VALUES).put("", name, &values).await?;
            near.other(RESTORE)
                .put("", name, over_file(&found, &values))
                .await?;
            if is_whole {
                near.other(APPLIED).call::<()>("add", [name]).await?;
            }
            Ok(true)
        };
        if !near.other(RECORD).hold("", write).await? {
            return Ok(None);
        }
        publish(near, home, &values).await?;
        Ok(Some(values))
    };
    near.other(loader!("_SECRET_SOURCE_CACHE_LOCK"))
        .hold("", keep)
        .await
}

/// The values that win over the file. It is `hermes_cli.env_loader:_applied_over_dotenv` of Hermes.
fn over_file(found: &[Found], values: &Map<String, Value>) -> Map<String, Value> {
    let rows = found.iter().filter(|row| row.wins);
    rows.filter_map(|row| Some((row.name.clone(), values.get(&row.name)?.clone())))
        .collect()
}

async fn forget(near: &Live<'_>, home: Option<&Path>) -> Step<()> {
    let Some(home) = home else {
        near.other(SOURCES).call::<()>("clear", ()).await?;
        near.other(SUPPLIED).call::<()>("clear", ()).await?;
        let work = async {
            let number = near.other(loader!("_GLOBAL_GENERATION"));
            let now: i64 = number.value(0).await?;
            number.call::<()>("__setitem__", (0, now + 1)).await?;
            for place in [APPLIED, VALUES, RESTORE] {
                near.other(place).call::<()>("clear", ()).await?;
            }
            Ok(())
        };
        near.hold("", work).await?;
        for place in [WRITES, SKIPPED, CLAIMS] {
            near.other(place).call::<()>("clear", ()).await?;
        }
        return Ok(());
    };
    let home = key(near, home).await?;
    let work = async {
        let numbers = near.other(loader!("_HOME_GENERATIONS"));
        let now: i64 = numbers.call("get", (&home, 0)).await?;
        numbers.put("", &home, now + 1).await?;
        near.other(APPLIED).call::<()>("discard", [&home]).await?;
        near.other(VALUES)
            .call::<Value>("pop", (&home, Value::Null))
            .await?;
        near.other(RESTORE)
            .call::<Value>("pop", (&home, Value::Null))
            .await
            .map(drop)
    };
    near.hold("", work).await
}

/// Which writes of a source stay in the environment.
enum Keep<'a> {
    Nothing,
    /// Those of these sources.
    Sources(BTreeSet<String>),
    /// Those with one of these names, and all of these sources.
    Names(BTreeSet<String>, BTreeSet<String>),
    Python(Live<'a>),
}

impl Keep<'_> {
    async fn is_kept(&self, name: &str, source: &str) -> Step<bool> {
        Ok(match self {
            Self::Nothing => false,
            Self::Sources(sources) => sources.contains(source),
            Self::Names(names, sources) => names.contains(name) || sources.contains(source),
            Self::Python(keep) => keep.part_of("", (name, source)).await?.is_true().await?,
        })
    }
}

fn digest(value: Option<&str>) -> Option<String> {
    let bytes = Sha256::digest(value?);
    let digits: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    Some(format!("sha256:{digits}"))
}

/// Takes the values of a source out of the environment again.
async fn revoke(near: &Live<'_>, home: &Path, keep: &Keep<'_>) -> Step<()> {
    let name = key(near, home).await?;
    let writes = of_home(near, WRITES, &name).await?;
    let claims = of_home(near, CLAIMS, &name).await?;
    if let Some(policy) = policy(near).await? {
        let known: Map<String, Value> = policy.call("_launch_env_source_writes", [&name]).await?;
        for (variable, source) in known {
            if !keep.is_kept(&variable, &str_of(&source)).await? {
                policy
                    .call::<Value>("_revoke_launch_env_write", (&name, variable))
                    .await?;
            }
        }
    }
    if writes.is_empty() && claims.is_empty() {
        return Ok(());
    }
    let mut owned = names_in(&near.other(loader!("_MANAGED_DOTENV_KEYS"))).await?;
    if let Ok(own) = except(env_files::load(near, &home.join(".env"), false).await)? {
        owned.extend(own.into_iter().map(|(name, _)| name));
    }
    revoke_values(near, &name, writes, keep, &owned).await?;
    give_back_claims(near, &name, claims, keep, &owned).await
}

/// It is `hermes_cli.env_loader:_revoke_value_writes` of Hermes.
async fn revoke_values(
    near: &Live<'_>,
    home: &str,
    writes: Map<String, Value>,
    keep: &Keep<'_>,
    owned: &BTreeSet<String>,
) -> Step<()> {
    if writes.is_empty() {
        return Ok(());
    }
    let mut kept = Map::new();
    for (name, write) in writes {
        let Write {
            items: (source, value, before),
        } = write_of(&write)?;
        if keep.is_kept(&name, &source).await? {
            kept.insert(name, write);
            continue;
        }
        if !owned.contains(&name) && var(near, &name).await?.as_ref() == Some(&value) {
            match before {
                None => drop_var(near, &name).await?,
                Some(before) => set_var(near, &name, &before.into()).await?,
            }
        }
        let mut is_of_other = false;
        for (other, writes) in table(&near.other(WRITES)).await? {
            let known = writes.get(&name).map(write_of).transpose()?;
            is_of_other |= other != home && known.is_some_and(|known| known.items.0 == source);
        }
        let sources = near.other(SOURCES);
        if !is_of_other
            && sources
                .call::<Option<String>>("get", [&name])
                .await?
                .as_ref()
                == Some(&source)
        {
            sources.call::<Value>("pop", (&name, Value::Null)).await?;
        }
    }
    keep_rows(near, WRITES, home, &kept).await
}

/// A value that came from the settings has a mark again. It is `hermes_cli.env_loader:_restore_bridge_claims` of Hermes.
async fn give_back_claims(
    near: &Live<'_>,
    home: &str,
    claims: Map<String, Value>,
    keep: &Keep<'_>,
    owned: &BTreeSet<String>,
) -> Step<()> {
    let mut kept = Map::new();
    for (name, claim) in claims {
        let Ok(Tuple {
            items: (source, mark),
        }) = serde_json::from_value::<Tuple<(String, String)>>(claim.clone())
        else {
            continue;
        };
        if keep.is_kept(&name, &source).await? {
            kept.insert(name, claim);
        } else if !owned.contains(&name)
            && digest(var(near, &name).await?.as_deref()).as_ref() == Some(&mark)
        {
            set_var(near, &format!("{BRIDGE}{name}"), &mark.into()).await?;
        }
    }
    keep_rows(near, CLAIMS, home, &kept).await
}

/// Puts the secrets of the stores into the environment of the program, one time for each home.
pub(super) async fn apply(near: &Live<'_>, home: &Path) -> Step<()> {
    let name = key(near, home).await?;
    if near.other(APPLIED).call("__contains__", [&name]).await? {
        return Ok(());
    }
    let Ok(config) = except(settings(near, home).await)? else {
        return Ok(());
    };
    let parts = super::dotenv::table(&config);
    if !parts
        .values()
        .any(|part| part.get("enabled") == Some(&Value::Bool(true)))
    {
        revoke(near, home, &Keep::Nothing).await?;
        return show(near, &name, home, Map::new(), None).await;
    }
    let active = near.other("agent.secret_sources.registry:enabled_source_names");
    let active = async {
        let names = active.part_of("", (&config, sent(home.to_owned()))).await?;
        near.function::<Vec<String>>("builtins:list", [names]).await
    };
    match except(active.await)? {
        Ok(active) => revoke(near, home, &Keep::Sources(active.into_iter().collect())).await?,
        Err(error) if ["ImportError", "ModuleNotFoundError"].contains(&error.class_name()) => {
            return Ok(());
        }
        Err(_) => {}
    }
    let before = environ(near).await?;
    let is_captured = match policy(near).await? {
        Some(policy) => policy.call("_launch_env_captured", ()).await?,
        None => false,
    };
    let backend = near
        .other("hermes_cli.config_backend:get_config_backend")
        .part_of("", ())
        .await?;
    let staged = near.other("builtins:dict").part_of("", [&before]).await?;
    let Ok(report) = except(ask(near, &config, home, &staged).await)? else {
        return Ok(());
    };
    if report.sources.is_empty() {
        return show(near, &name, home, Map::new(), None).await;
    }
    report.refuse(&backend, &before, &staged, None).await?;
    let staged = table(&staged).await?;
    for (variable, value) in &staged {
        if before.get(variable) != Some(value) {
            set_var(near, variable, value).await?;
            drop_var(near, &format!("{BRIDGE}{variable}")).await?;
        }
    }
    near.other(APPLIED).call::<()>("add", [&name]).await?;
    let found = report.found().await?;
    if report.live.field("applied_any").await? {
        clean_all(near).await?;
        for row in &found {
            near.other(SOURCES).put("", &row.name, &row.source).await?;
        }
    }
    let supplied = report.supplied(true).await?;
    remember_claims(near, &name, &report, &supplied, &before).await?;
    let (mut values, now) = (Map::new(), environ(near).await?);
    for variable in &supplied {
        if let Some(value) = now.get(variable) {
            values.insert(variable.clone(), value.clone());
            drop_var(near, &format!("{BRIDGE}{variable}")).await?;
        }
    }
    let writes = Writes {
        home: &name,
        report: &report,
        supplied: &supplied,
        before: &before,
        staged: &staged,
        is_captured,
    };
    writes.remember(near).await?;
    let work = async {
        if !values.is_empty() {
            near.other(VALUES).put("", &name, &values).await?;
        }
        near.other(RESTORE)
            .put("", &name, over_file(&found, &values))
            .await
    };
    near.other(RECORD).hold("", work).await?;
    show(near, &name, home, values, Some(&report)).await?;
    tell(near, &report, &config, &name).await
}

/// Tells the person at the terminal what came from which store.
async fn tell(near: &Live<'_>, report: &Report<'_>, config: &Value, home: &str) -> Step<()> {
    for source in &report.sources {
        let label: String = source.field("label").await?;
        let result = source.part("result").await?;
        let count = source.part("applied").await?.length().await?;
        if count > 0 {
            let s = if count == 1 { "" } else { "s" };
            say(near, &format!("  {label}: applied {count} secret{s}")).await?;
        }
        if let Some(error) = result
            .field::<Option<String>>("error")
            .await?
            .filter(|text| !text.is_empty())
        {
            say(near, &format!("  {label}: {error}")).await?;
            let name: String = source.field("name").await?;
            let kind = result.child("error_kind").await?;
            let hint = hint(near, &name, &kind, config, Some(home)).await?;
            if !hint.is_empty() {
                say(near, &format!("  {label}: → {hint}")).await?;
            }
        }
        for warning in result.field::<Vec<String>>("warnings").await? {
            say(near, &format!("  {label}: {warning}")).await?;
        }
    }
    for conflict in report.live.field::<Vec<Value>>("conflicts").await? {
        say(near, &format!("  Secret sources: {}", str_of(&conflict))).await?;
    }
    Ok(())
}

/// A variable that had its value from the settings, and now has it from a store.
/// It is `hermes_cli.env_loader:_record_released_bridge_claims` of Hermes.
async fn remember_claims(
    near: &Live<'_>,
    home: &str,
    report: &Report<'_>,
    supplied: &BTreeSet<String>,
    before: &Map<String, Value>,
) -> Step<()> {
    let mut owner = Map::new();
    for source in &report.sources {
        let name: String = source.field("name").await?;
        for variable in source.field::<Vec<String>>("skipped_existing").await? {
            owner.insert(variable, name.clone().into());
        }
    }
    for row in report.found().await? {
        owner.insert(row.name, row.source.into());
    }
    let mut claims = of_home(near, CLAIMS, home).await?;
    for name in supplied {
        let mark = before
            .get(&format!("{BRIDGE}{name}"))
            .map(str_of)
            .unwrap_or_default();
        if let Some(source) = owner.get(name)
            && !mark.is_empty()
            && digest(before.get(name).and_then(Value::as_str)).as_ref() == Some(&mark)
        {
            claims.insert(
                name.clone(),
                json!(Tuple {
                    items: (source, mark)
                }),
            );
        }
    }
    keep_rows(near, CLAIMS, home, &claims).await
}

/// Gives the values to the code that hides secrets in the log.
/// It is `hermes_cli.env_loader:_publish_live_source_values` of Hermes.
async fn show(
    near: &Live<'_>,
    home: &str,
    path: &Path,
    values: Map<String, Value>,
    report: Option<&Report<'_>>,
) -> Step<()> {
    let failed = match report {
        Some(report) => report.failed().await?,
        None => BTreeSet::new(),
    };
    let mut new = Vec::new();
    for source in report.into_iter().flat_map(|report| &report.sources) {
        let owner: String = source.field("name").await?;
        for name in source.field::<Vec<String>>("skipped_existing").await? {
            if let Some(value) = values.get(&name) {
                new.push((owner.clone(), name, value.clone()));
            }
        }
    }
    let work = async {
        let now = environ(near).await?;
        let mut skipped: Vec<(String, String, Value)> = Vec::new();
        if let Some(before) = near.other(SKIPPED).make("pop", (home, Value::Null)).await? {
            let rows = before.part_of("items", ()).await?;
            for row in near
                .other("builtins:list")
                .part_of("", [rows])
                .await?
                .items()
                .await?
            {
                let Tuple {
                    items: (source, name),
                } = row.value::<Tuple<(String, String)>>(0).await?;
                let value: Value = row.value(1).await?;
                if failed.contains(&source) && now.get(&name) == Some(&value) {
                    skipped.push((source, name, value));
                }
            }
        }
        for row in new {
            skipped.retain(|known| (&known.0, &known.1) != (&row.0, &row.1));
            skipped.push(row);
        }
        if !skipped.is_empty() {
            let rows = near.other("builtins:dict").part_of("", ()).await?;
            for (source, name, value) in &skipped {
                rows.call::<()>(
                    "__setitem__",
                    (
                        Tuple {
                            items: (source, name),
                        },
                        value,
                    ),
                )
                .await?;
            }
            near.other(SKIPPED).put("", home, rows).await?;
        }
        let mut live = Map::new();
        for (name, write) in of_home(near, WRITES, home).await? {
            let value = write_of(&write)?.items.1.into();
            if now.get(&name) == Some(&value) {
                live.insert(name, value);
            }
        }
        live.extend(skipped.into_iter().map(|(_, name, value)| (name, value)));
        live.extend(values);
        publish(near, path, &live).await
    };
    near.other(loader!("_DOTENV_LOCK")).hold("", work).await
}

/// What a store wrote into the environment. It is `hermes_cli.env_loader:_record_secret_source_writes` of Hermes.
struct Writes<'a> {
    home: &'a str,
    report: &'a Report<'a>,
    supplied: &'a BTreeSet<String>,
    before: &'a Map<String, Value>,
    staged: &'a Map<String, Value>,
    is_captured: bool,
}

impl Writes<'_> {
    async fn remember(&self, near: &Live<'_>) -> Step<()> {
        let previous = of_home(near, WRITES, self.home).await?;
        let found = self.report.found().await?;
        let names: BTreeSet<_> = found.iter().map(|row| row.name.clone()).collect();
        let kept = names.union(self.supplied).cloned().collect();
        revoke(
            near,
            Path::new(self.home),
            &Keep::Names(kept, self.report.failed().await?),
        )
        .await?;
        let now = environ(near).await?;
        let mut writes = Map::new();
        for (name, write) in of_home(near, WRITES, self.home).await? {
            if !names.contains(&name)
                && now.get(&name).and_then(Value::as_str) == Some(&write_of(&write)?.items.1)
            {
                writes.insert(name, write);
            }
        }
        let mut held = Vec::new();
        for row in found.iter().filter(|row| now.contains_key(&row.name)) {
            let before = self.before.get(&row.name).map(str_of);
            let earlier = previous.get(&row.name).map(write_of).transpose()?;
            let first = match earlier {
                Some(earlier) if Some(&earlier.items.1) == before.as_ref() => earlier.items.2,
                _ => before,
            };
            let value = self.staged.get(&row.name).map(str_of).unwrap_or_default();
            let value = cleaned(&row.name, &value);
            let is_held = now.get(&row.name).and_then(Value::as_str) == Some(&value);
            let write = Tuple {
                items: (row.source.clone(), value, first),
            };
            writes.insert(row.name.clone(), json!(write));
            if is_held {
                held.push((&row.name, write));
            }
        }
        keep_rows(near, WRITES, self.home, &writes).await?;
        let Some(policy) = policy(near).await? else {
            return Ok(());
        };
        for (
            name,
            Tuple {
                items: (source, value, before),
            },
        ) in held
        {
            let args = (self.home, name, source, value, before);
            let named = json!({"adopt": !self.is_captured});
            policy
                .call_named::<Value>("_track_launch_env_write", args, named)
                .await?;
        }
        Ok(())
    }
}

/// What the person can do about an error of a store.
async fn hint(
    near: &Live<'_>,
    name: &str,
    kind: &Option<Live<'_>>,
    config: &Value,
    home: Option<&str>,
) -> Step<String> {
    let work = async {
        let find = near.other("agent.secret_sources.registry:get_source");
        let Some(source) = find.make_named("", [name], json!({"scope": home})).await? else {
            return Ok(String::new());
        };
        let own = config
            .get(name)
            .filter(|own| own.is_object())
            .cloned()
            .unwrap_or_else(|| json!({}));
        let text: Value = source.call("remediation", (kind, own)).await?;
        let text = if is_true(&text) {
            str_of(&text)
        } else {
            String::new()
        };
        Ok(text.trim_matches(is_space).to_owned())
    };
    Ok(except(work.await)?.unwrap_or_default())
}
