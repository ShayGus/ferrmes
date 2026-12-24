//! The texts of Hermes in the language of the person. It is `agent.i18n` and `agent.i18n_languages`.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

use serde_json::{Map, Value, json};

use super::{
    is_exception,
    layers::{self, CORE, SURFACES, Texts, id_of, pairs_of_both},
    section,
};
use crate::{
    helpers::{
        env::{var, word},
        homes::active,
        paths::{sent, text},
    },
    python::is_true,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{AnyPath, Set, Tuple},
    },
    secrets::scope,
    settings::config::project,
    step::{Step, is_a},
};

macro_rules! i18n {
    ($name:literal) => {
        concat!("agent.i18n:", $name)
    };
}

const LOG: &str = i18n!("logger");
const FOLDER: &str = i18n!("_locales_dir");
const LOCK: &str = i18n!("_catalog_lock");
const CATALOGS: &str = i18n!("_catalog_cache");
const SUPPORTED: &str = i18n!("_supported_cache");
const DEFAULT: &str = "en";

pub(super) const RULES: &[Rule] = &[
    flow!(FOLDER, |call| async {
        own_folder(&Live::name(call, LOG)).await.map(sent)
    })
    .alone(),
    flow!(i18n!("_current_home"), |call| async {
        home(&Live::name(call, LOG)).await
    })
    .alone(),
    flow!(
        i18n!("supported_languages"),
        |call, home: Option<String>| async move {
            let near = Live::name(call, LOG);
            let home = given_home(&near, home).await?;
            Ok::<_, HermesError>(json!({"$tuple": supported(&near, &home).await?}))
        }
    )
    .alone(),
    flow!(
        i18n!("_bundled_surfaces"),
        |call, locales_dir: String| async move {
            let near = Live::name(call, LOG);
            let files = layers::scan(&near, Path::new(&locales_dir)).await?;
            let items = files.into_iter().map(|(lang, surface, _)| Tuple {
                items: (lang, surface),
            });
            Ok::<_, HermesError>(Set {
                items: items.collect::<Vec<_>>(),
                is_frozen: true,
            })
        }
    )
    .alone(),
    flow!(
        i18n!("language_surfaces"),
        |call, home: Option<String>| async move {
            let near = Live::name(call, LOG);
            let home = given_home(&near, home).await?;
            let surfaces = surfaces(&near, &home).await?.into_iter();
            let rows = surfaces.map(|(lang, list)| (lang, json!({"$tuple": list})));
            Ok::<_, HermesError>(rows.collect::<Map<_, _>>())
        }
    )
    .alone(),
    flow!(
        i18n!("resolve_language_id"),
        |call, value: Value, home: Option<String>| async move {
            let near = Live::name(call, LOG);
            resolve(&near, value.as_str(), home).await
        }
    )
    .alone(),
    flow!(
        i18n!("_normalize_lang"),
        |call, value: Value, home: Option<String>| async move {
            let near = Live::name(call, LOG);
            normalize(&near, value.as_str(), home).await
        }
    )
    .alone(),
    flow!(i18n!("_load_bundled"), |call, lang: String| async move {
        bundled(&Live::name(call, LOG), &lang).await
    })
    .alone(),
    flow!(
        i18n!("_load_catalog"),
        |call, lang: String, home: Option<String>| async move {
            let near = Live::name(call, LOG);
            let home = given_home(&near, home).await?;
            catalog(&near, &lang, &home).await
        }
    )
    .alone(),
    flow!(
        i18n!("surface_catalog"),
        |call, lang: Value, surface: String| async move {
            let near = Live::name(call, LOG);
            let lang = normalize(&near, lang.as_str(), None).await?;
            let mut merged = if surface == CORE {
                Texts::new()
            } else {
                bundled(&near, &format!("{lang}.{surface}")).await?
            };
            merged.extend(layers::both(&near, &home(&near).await?, &lang, &surface).await?);
            Ok::<_, HermesError>(merged)
        }
    )
    .alone(),
    flow!(
        i18n!("_config_language_cached"),
        |call, hermes_home: String| async move {
            let near = Live::name(call, LOG);
            match of_settings(&near, &hermes_home).await {
                Err(error) if is_exception(&near, &error).await? => {
                    let text = "Could not read display.language from config: %s";
                    near.call::<Value>("debug", (text, error)).await?;
                    Ok(None)
                }
                found => found,
            }
        }
    )
    .alone(),
    flow!(i18n!("reset_language_cache"), |call| async {
        let near = Live::name(call, LOG);
        for name in [i18n!("_config_language_cached"), i18n!("_bundled_surfaces")] {
            near.other(name).call::<Value>("cache_clear", ()).await?;
        }
        let work = async {
            near.other(CATALOGS).call::<Value>("clear", ()).await?;
            near.other(SUPPORTED).call::<Value>("clear", ()).await
        };
        near.other(LOCK).hold("", work).await?;
        layers::clear(&near).await
    })
    .alone(),
    flow!(
        i18n!("_resolve_language"),
        |call, home: String| async move { of_person(&Live::name(call, LOG), &home).await }
    )
    .alone(),
    flow!(i18n!("get_language"), |call| async {
        let near = Live::name(call, LOG);
        of_person(&near, &home(&near).await?).await
    })
    .alone(),
    flow!(i18n!("t"), |call,
                       key: String,
                       lang: Value,
                       format_kwargs: Value| async move {
        text_of(&Live::name(call, LOG), key, lang.as_str(), format_kwargs).await
    })
    .alone(),
    plain!(
        "agent.i18n_languages:describe_language",
        &[],
        |call, lang: String, pack: Option<Value>, overlay: bool, surfaces: Vec<String>| {
            describe(&lang, pack.as_ref(), overlay, &surfaces)
        }
    )
    .alone(),
    flow!("agent.i18n_languages:language_options", |call| async {
        let near = Live::name(call, LOG);
        let home = home(&near).await?;
        let own = layers::languages_of_home(&near, &home).await?;
        let surfaces = surfaces(&near, &home).await?;
        let mut options = Vec::new();
        for lang in supported(&near, &home).await? {
            let pack = layers::about_pack(&near, &lang).await?;
            let list = surfaces.get(&lang).cloned().unwrap_or_default();
            options.push(describe(&lang, pack.as_ref(), own.contains(&lang), &list));
        }
        Ok::<_, HermesError>(options)
    })
    .alone(),
];

/// The folder with the texts that Hermes comes with.
async fn own_folder(near: &Live<'_>) -> Step<PathBuf> {
    let given = word(near, "HERMES_BUNDLED_LOCALES").await?;
    if !given.is_empty() {
        let path = crate::helpers::paths::path(&given);
        if path.is_dir() {
            return Ok(path);
        }
        let text = "HERMES_BUNDLED_LOCALES points to a non-directory path (%s); falling back to bundled/source locale resolution";
        near.other(LOG)
            .call::<Value>("warning", (text, given))
            .await?;
    }
    Ok(project(near).await?.join("locales"))
}

async fn folder(near: &Live<'_>) -> Step<PathBuf> {
    let folder: AnyPath = near.other(FOLDER).call("", ()).await?;
    Ok(folder.0)
}

async fn home(near: &Live<'_>) -> Step<String> {
    Ok(text(&active(near).await?))
}

async fn given_home(near: &Live<'_>, given: Option<String>) -> Step<String> {
    match given.filter(|home| !home.is_empty()) {
        Some(given) => Ok(given),
        None => home(near).await,
    }
}

/// The languages that this home can show, English first.
async fn supported(near: &Live<'_>, home: &str) -> Step<Vec<String>> {
    let (cache, lock) = (near.other(SUPPORTED), near.other(LOCK));
    let known = cache.call::<Option<Tuple<Vec<String>>>>("get", [home]);
    if let Some(known) = lock.hold("", known).await? {
        return Ok(known.items);
    }
    let own: Tuple<Vec<String>> = near.other(i18n!("SUPPORTED_LANGUAGES")).field("").await?;
    let added = pairs_of_both(near, home).await?;
    let mut all: BTreeSet<String> = own.items.into_iter().collect();
    all.extend(added.into_iter().map(|(lang, _)| lang));
    all.remove(DEFAULT);
    let mut list = vec![DEFAULT.to_owned()];
    list.extend(all);
    lock.hold("", cache.put("", home, json!({"$tuple": list})))
        .await?;
    Ok(list)
}

/// The programs that have texts in each language.
async fn surfaces(near: &Live<'_>, home: &str) -> Step<BTreeMap<String, Vec<&'static str>>> {
    let folder = text(&folder(near).await?);
    let bundled = near.other(i18n!("_bundled_surfaces"));
    let mut pairs: BTreeSet<layers::Pair> = bundled
        .call::<Set<_>>("", [folder])
        .await?
        .items
        .into_iter()
        .collect();
    for (lang, surface) in pairs_of_both(near, home).await? {
        if !layers::both(near, home, &lang, &surface).await?.is_empty() {
            pairs.insert((lang, surface));
        }
    }
    let mut found: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    for (lang, _) in &pairs {
        found.entry(lang.clone()).or_default();
    }
    for (lang, list) in &mut found {
        let has = |surface: &&str| pairs.contains(&(lang.clone(), (**surface).to_owned()));
        *list = SURFACES.into_iter().filter(has).collect();
    }
    Ok(found)
}

/// The language that a person means with a name such as `Deutsch` or `de_AT`.
async fn resolve(
    near: &Live<'_>,
    name: Option<&str>,
    home: Option<String>,
) -> Step<Option<String>> {
    let key = name.map_or_else(String::new, id_of);
    if key.is_empty() {
        return Ok(None);
    }
    let home = given_home(near, home).await?;
    let supported = supported(near, &home).await?;
    if supported.contains(&key) {
        return Ok(Some(key));
    }
    let names = near.other(i18n!("_LANGUAGE_ALIASES"));
    let other: Option<String> = names.call("get", [&key]).await?;
    let base = key.split('-').next().map(str::to_owned);
    let mut names = other.into_iter().chain(base);
    Ok(names.find(|name| supported.contains(name)))
}

async fn normalize(near: &Live<'_>, name: Option<&str>, home: Option<String>) -> Step<String> {
    let found = resolve(near, name, home).await?;
    Ok(found.unwrap_or_else(|| DEFAULT.to_owned()))
}

/// The texts that Hermes comes with.
async fn bundled(near: &Live<'_>, lang: &str) -> Step<Texts> {
    let path = folder(near).await?.join(format!("{lang}.yaml"));
    let log = near.other(LOG);
    if !path.is_file() {
        let args = ("i18n catalog missing for %s at %s", lang, sent(path));
        log.call::<Value>("debug", args).await?;
        return Ok(Texts::new());
    }
    match layers::parse_file(near, &path).await {
        Err(error) if is_exception(near, &error).await? => {
            let args = ("Failed to load i18n catalog %s: %s", sent(path), error);
            log.call::<Value>("warning", args).await?;
            Ok(Texts::new())
        }
        texts => texts,
    }
}

/// Puts the texts of a language into the memory of the module, and gives their place there.
async fn keep_catalog(near: &Live<'_>, lang: &str, home: &str) -> Step<()> {
    let key = json!({"$tuple": [home, lang]});
    let (cache, lock) = (near.other(CATALOGS), near.other(LOCK));
    let has = cache.call::<bool>("__contains__", [&key]);
    if lock.hold("", has).await? {
        return Ok(());
    }
    let mut merged = bundled(near, lang).await?;
    merged.extend(layers::both(near, home, lang, CORE).await?);
    lock.hold("", cache.put("", &key, merged)).await
}

async fn catalog(near: &Live<'_>, lang: &str, home: &str) -> Step<Value> {
    keep_catalog(near, lang, home).await?;
    let key = json!({"$tuple": [home, lang]});
    near.other(CATALOGS).call("__getitem__", [key]).await
}

/// One text, without reading the others.
async fn one(near: &Live<'_>, lang: &str, home: &str, key: &str) -> Step<Option<String>> {
    keep_catalog(near, lang, home).await?;
    let place = json!({"$tuple": [home, lang]});
    let texts = near.other(CATALOGS).part_of("__getitem__", [place]).await?;
    texts.call("get", [key]).await
}

async fn of_settings(near: &Live<'_>, home: &str) -> Step<Option<String>> {
    let display = section(near, "display").await?;
    let language = display.map_or(Value::Null, |display| display.value("language"));
    if !is_true(&language) {
        return Ok(None);
    }
    let home = Some(home.to_owned());
    normalize(near, language.as_str(), home).await.map(Some)
}

/// The language of the person: from the environment, or from the settings.
async fn of_person(near: &Live<'_>, home: &str) -> Step<String> {
    const NAME: &str = "HERMES_LANGUAGE";
    let given = match scope::get(near, NAME).await {
        Err(error) if is_a(near, &error, &["agent.secret_scope:UnscopedSecretError"]).await? => {
            var(near, NAME).await?.map(Value::from)
        }
        given => given?,
    };
    if let Some(given) = given.filter(is_true) {
        return normalize(near, given.as_str(), Some(home.to_owned())).await;
    }
    let cached = near.other(i18n!("_config_language_cached"));
    let language: Option<String> = cached.call("", [home]).await?;
    let language = language.filter(|language| !language.is_empty());
    Ok(language.unwrap_or_else(|| DEFAULT.to_owned()))
}

/// A text in the language of the person, with the values in it.
async fn text_of(near: &Live<'_>, key: String, lang: Option<&str>, values: Value) -> Step<String> {
    let home = home(near).await?;
    let language = match lang.filter(|lang| !lang.is_empty()) {
        Some(lang) => normalize(near, Some(lang), Some(home.clone())).await?,
        None => of_person(near, &home).await?,
    };
    let mut value = one(near, &language, &home, &key).await?;
    if value.is_none() && language != DEFAULT {
        value = one(near, DEFAULT, &home, &key).await?;
    }
    let log = near.other(LOG);
    let value = match value {
        Some(value) => value,
        None => {
            let args = ("i18n miss: key=%r lang=%r", &key, &language);
            log.call::<Value>("debug", args).await?;
            key.clone()
        }
    };
    if !is_true(&values) {
        return Ok(value);
    }
    let format = near.other("builtins:str.format");
    match format
        .call_named::<String>("", [&value], values.clone())
        .await
    {
        Err(error)
            if is_a(
                near,
                &error,
                &[
                    "builtins:KeyError",
                    "builtins:IndexError",
                    "builtins:ValueError",
                ],
            )
            .await? =>
        {
            let text = "i18n format failed for key=%r lang=%r kwargs=%r: %s";
            log.call::<Value>("warning", (text, key, language, values, error))
                .await?;
            Ok(value)
        }
        text => text,
    }
}

/// How a list of languages shows one of them.
fn describe(lang: &str, pack: Option<&Value>, is_own: bool, surfaces: &[impl AsRef<str>]) -> Value {
    const NAMES: [(&str, &str); 17] = [
        ("af", "Afrikaans"),
        ("ar", "العربية"),
        ("de", "Deutsch"),
        ("en", "English"),
        ("es", "Español"),
        ("fr", "Français"),
        ("ga", "Gaeilge"),
        ("hu", "Magyar"),
        ("it", "Italiano"),
        ("ja", "日本語"),
        ("ko", "한국어"),
        ("pt", "Português"),
        ("ru", "Русский"),
        ("tr", "Türkçe"),
        ("uk", "Українська"),
        ("zh", "简体中文"),
        ("zh-hant", "繁體中文"),
    ];
    let known = NAMES.iter().find(|(id, _)| *id == lang);
    let of_pack = |field: &str| {
        let value = pack.and_then(|pack| pack.get(field));
        value.filter(|value| is_true(value)).cloned()
    };
    let (endonym, rtl) = match known {
        Some((id, name)) => (json!(name), *id == "ar"),
        None => (
            of_pack("endonym").unwrap_or_else(|| lang.into()),
            of_pack("rtl").is_some(),
        ),
    };
    let source = match pack {
        Some(_) => {
            of_pack("source").map_or_else(|| "plugin".to_owned(), |it| crate::python::str_of(&it))
        }
        None if is_own && known.is_none() => "overlay".to_owned(),
        None => "bundled".to_owned(),
    };
    let surfaces: Vec<&str> = surfaces.iter().map(AsRef::as_ref).collect();
    json!({"id": lang, "endonym": endonym, "rtl": rtl, "source": source, "surfaces": surfaces})
}
