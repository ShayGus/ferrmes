//! The texts of a language that a home or a plugin adds. It is `agent.i18n_layers`.

use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
};

use serde_json::{Map, Value, json};

use super::is_exception;
use crate::{
    helpers::{
        folders::failed,
        paths::{sent, text},
    },
    pattern::{Pattern, group},
    python::strip,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{AnyPath, Set, Tuple},
    },
    settings::backend::{text_of, value_of},
    step::Step,
};
use ferrmes_access::access::dictionary::Dictionary;

macro_rules! layer {
    ($name:literal) => {
        concat!("agent.i18n_layers:", $name)
    };
}

pub(super) const CORE: &str = "core";
pub(super) const SURFACES: [&str; 3] = [CORE, "tui", "desktop"];
const LOCK: &str = layer!("_lock");
const LOG: &str = layer!("logger");
const PACKS: &str = layer!("_packs");
const PACK_CACHE: &str = layer!("_pack_cache");
const OVERLAY_CACHE: &str = layer!("_overlay_cache");
const FILES_CACHE: &str = layer!("_overlay_files_cache");

/// The texts of a language with their names.
pub(super) type Texts = Map<String, Value>;
/// A language and one of the programs with texts.
pub(super) type Pair = (String, String);

pub(super) const RULES: &[Rule] = &[
    plain!(
        layer!("normalize_language_id"),
        &[],
        |call, value: Value| { value.as_str().map_or_else(String::new, id_of) }
    )
    .alone(),
    plain!(layer!("is_language_id"), &[], |call, value: Value| {
        is_id(&value.as_str().map_or_else(String::new, id_of))
    })
    .alone(),
    plain!(
        layer!("non_text_leaves"),
        &[],
        |call, node: Value, prefix: String| {
            let mut found = Vec::new();
            add_no_texts(&node, &prefix, &mut found);
            found
        }
    )
    .alone(),
    flow!(
        layer!("parse_locale_file"),
        |call, path: AnyPath| async move { parse_file(&Live::name(call, LOCK), &path.0).await }
    )
    .alone(),
    flow!(
        layer!("load_locale_source"),
        |call, source: Value| async move {
            let near = Live::name(call, LOCK);
            let given = Live::argument(call, "source");
            if given.is_one_of(&["collections.abc:Mapping"]).await? {
                let mut texts = Texts::new();
                add_texts(&source, "", &mut texts);
                return Ok(texts);
            }
            if given.is_one_of(&["builtins:str", "pathlib:Path"]).await? {
                let path: AnyPath = near.function("pathlib:Path", [given]).await?;
                return parse_file(&near, &path.0).await;
            }
            let kind = near.other("builtins:type").part_of("", [given]).await?;
            let kind: String = kind.field("__name__").await?;
            let text =
                format!("locale source must be a mapping or a path to a YAML file, got {kind}");
            Err(HermesError::new("builtins:TypeError", text))
        }
    ),
    flow!(
        layer!("scan_locale_dir"),
        |call, directory: AnyPath| async move {
            let found = scan(&Live::name(call, LOCK), &directory.0).await?;
            let rows = found.into_iter().map(|(lang, surface, path)| Tuple {
                items: (lang, surface, sent(path)),
            });
            Ok::<_, HermesError>(rows.collect::<Vec<_>>())
        }
    )
    .alone(),
    flow!(
        layer!("pack_layer"),
        |call, lang: String, surface: String| async move {
            of_packs(&Live::name(call, LOCK), &lang, &surface).await
        }
    )
    .alone(),
    flow!(layer!("pack_surfaces"), |call| async {
        pairs_of_packs(&Live::name(call, LOCK)).await.map(as_set)
    })
    .alone(),
    flow!(layer!("pack_languages"), |call| async {
        let pairs = pairs_of_packs(&Live::name(call, LOCK)).await?;
        Ok::<_, HermesError>(languages(pairs))
    })
    .alone(),
    flow!(layer!("pack_info"), |call, lang: String| async move {
        about_pack(&Live::name(call, LOCK), &lang).await
    })
    .alone(),
    plain!(layer!("overlay_dir"), &[], |call, home: AnyPath| sent(
        home.0.join("locales")
    )),
    flow!(
        layer!("overlay_layer"),
        |call, home: AnyPath, lang: String, surface: String| async move {
            of_home(&Live::name(call, LOCK), &text(&home.0), &lang, &surface).await
        }
    )
    .alone(),
    flow!(
        layer!("overlay_surfaces"),
        |call, home: AnyPath| async move {
            let pairs = pairs_of_home(&Live::name(call, LOCK), &text(&home.0)).await?;
            Ok::<_, HermesError>(as_set(pairs))
        }
    )
    .alone(),
    flow!(
        layer!("overlay_languages"),
        |call, home: AnyPath| async move {
            let pairs = pairs_of_home(&Live::name(call, LOCK), &text(&home.0)).await?;
            Ok::<_, HermesError>(languages(pairs))
        }
    )
    .alone(),
    flow!(
        layer!("surface_catalog"),
        |call, home: AnyPath, lang: String, surface: String| async move {
            both(&Live::name(call, LOCK), &text(&home.0), &lang, &surface).await
        }
    )
    .alone(),
    flow!(
        layer!("layered_languages"),
        |call, home: AnyPath| async move {
            let near = Live::name(call, LOCK);
            Ok::<_, HermesError>(languages(pairs_of_both(&near, &text(&home.0)).await?))
        }
    )
    .alone(),
    flow!(layer!("clear_cache"), |call| async {
        clear(&Live::name(call, LOCK)).await
    })
    .alone(),
    flow!(layer!("registered_packs"), |call| async {
        let near = Live::name(call, LOCK);
        let packs = near.other("builtins:tuple");
        let packs = packs.part_of("", [near.other(PACKS)]);
        near.hold("", packs).await
    }),
];

/// It is `agent.i18n_layers:normalize_language_id` for a text.
pub(super) fn id_of(name: &str) -> String {
    strip(name).to_lowercase().replace('_', "-")
}

fn is_id(name: &str) -> bool {
    static ID: Pattern = Pattern::new("^[a-z]{2,3}(-[a-z0-9]{2,8})*$", "");
    ID.is_in(name)
}

fn below(prefix: &str, key: &Value) -> String {
    let key = crate::python::str_of(key);
    if prefix.is_empty() {
        key
    } else {
        format!("{prefix}.{key}")
    }
}

/// Puts `{"a": {"b": "text"}}` into the list as `a.b`. It is `agent.i18n_layers:flatten` of Hermes.
pub(super) fn add_texts(node: &Value, prefix: &str, texts: &mut Texts) {
    if let Some(rows) = Dictionary::of(node) {
        for (key, value) in &rows.0 {
            add_texts(value, &below(prefix, key), texts);
        }
    } else if node.is_string() {
        texts.insert(prefix.to_owned(), node.clone());
    }
}

fn add_no_texts(node: &Value, prefix: &str, found: &mut Vec<String>) {
    if let Some(rows) = Dictionary::of(node) {
        for (key, value) in &rows.0 {
            add_no_texts(value, &below(prefix, key), found);
        }
    } else if !node.is_string() {
        found.push(if prefix.is_empty() { "<root>" } else { prefix }.to_owned());
    }
}

/// Reads the texts of a file.
pub(super) async fn parse_file(near: &Live<'_>, path: &Path) -> Step<Texts> {
    let bytes = fs::read(path).map_err(|error| failed(&error, path))?;
    let data = value_of(near, text_of(&bytes)?).await?;
    let mut texts = Texts::new();
    if data.is_null() {
        return Ok(texts);
    }
    if Dictionary::of(&data).is_none() {
        let kind = crate::python::class_name(&data);
        let text = format!("{}: top level must be a mapping, got {kind}", text(path));
        return Err(HermesError::new("builtins:ValueError", text));
    }
    add_texts(&data, "", &mut texts);
    Ok(texts)
}

/// The files with texts in a folder.
pub(super) async fn scan(near: &Live<'_>, folder: &Path) -> Step<Vec<(String, String, PathBuf)>> {
    static FILE: Pattern = Pattern::new(
        r"^([a-z]{2,3}(?:-[a-z0-9]{2,8})*)(?:\.([a-z]+))?\.ya?ml$",
        "",
    );
    if !folder.is_dir() {
        return Ok(Vec::new());
    }
    let names = || {
        let files = fs::read_dir(folder)?.map(|file| Ok(file?.path()));
        files.collect::<io::Result<Vec<_>>>()
    };
    let mut paths = names().map_err(|error| failed(&error, folder))?;
    paths.sort();
    let mut found = Vec::new();
    for path in paths {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let Some(parts) = FILE.fits_at(&name, 0).filter(|_| path.is_file()) else {
            continue;
        };
        let surface = group(&parts, 2).unwrap_or(CORE);
        if !SURFACES.contains(&surface) {
            let text = "Ignoring locale file %s: unknown surface %r (expected one of %s)";
            let args = (text, sent(path.clone()), surface, SURFACES.join(", "));
            near.other(LOG).call::<Value>("warning", args).await?;
            continue;
        }
        found.push((parts[1].to_owned(), surface.to_owned(), path.clone()));
    }
    Ok(found)
}

fn as_set(pairs: BTreeSet<Pair>) -> Set<Tuple<Pair>> {
    Set {
        items: pairs.into_iter().map(|items| Tuple { items }).collect(),
        is_frozen: true,
    }
}

fn languages(pairs: BTreeSet<Pair>) -> Set<String> {
    let names: BTreeSet<String> = pairs.into_iter().map(|(lang, _)| lang).collect();
    Set {
        items: names.into_iter().collect(),
        is_frozen: true,
    }
}

async fn packs<'a>(near: &Live<'a>) -> Step<Vec<Live<'a>>> {
    let list = near.other(PACKS);
    let mut packs = Vec::new();
    for at in 0..list.length().await? {
        packs.extend(list.item(at).await?);
    }
    Ok(packs)
}

/// The texts that plugins have for a language.
async fn of_packs(near: &Live<'_>, lang: &str, surface: &str) -> Step<Texts> {
    let key = json!({"$tuple": [lang, surface]});
    let cache = near.other(PACK_CACHE);
    let work = async {
        if let Some(known) = cache.call::<Option<Texts>>("get", [&key]).await? {
            return Ok(known);
        }
        let mut merged = Texts::new();
        for pack in packs(near).await? {
            if pack.field::<String>("lang").await? == lang
                && pack.field::<String>("surface").await? == surface
            {
                merged.extend(pack.field::<Texts>("messages").await?);
            }
        }
        cache.put("", &key, &merged).await?;
        Ok(merged)
    };
    near.other(LOCK).hold("", work).await
}

async fn pairs_of_packs(near: &Live<'_>) -> Step<BTreeSet<Pair>> {
    let work = async {
        let mut pairs = BTreeSet::new();
        for pack in packs(near).await? {
            pairs.insert((pack.field("lang").await?, pack.field("surface").await?));
        }
        Ok(pairs)
    };
    near.other(LOCK).hold("", work).await
}

/// How a plugin names its language. The last plugin wins.
pub(super) async fn about_pack(near: &Live<'_>, lang: &str) -> Step<Option<Value>> {
    let work = async {
        let mut about: Option<(Option<String>, bool, Option<bool>, Value)> = None;
        for pack in packs(near).await? {
            if pack.field::<String>("lang").await? != lang {
                continue;
            }
            let endonym: Option<String> = pack.field("endonym").await?;
            let rtl: bool = pack.field("rtl").await?;
            let (name, _, known, _) = about.unwrap_or_default();
            let known = if endonym.is_some() { Some(rtl) } else { known };
            let name = endonym.filter(|name| !name.is_empty()).or(name);
            about = Some((name, rtl, known, pack.field("source").await?));
        }
        Ok(about.map(|(endonym, last, rtl, source)| {
            json!({"endonym": endonym, "rtl": rtl.unwrap_or(last), "source": source})
        }))
    };
    near.other(LOCK).hold("", work).await
}

/// The texts that the home of a profile has for a language.
pub(super) async fn of_home(near: &Live<'_>, home: &str, lang: &str, surface: &str) -> Step<Texts> {
    let key = json!({"$tuple": [home, lang, surface]});
    let (cache, lock) = (near.other(OVERLAY_CACHE), near.other(LOCK));
    let known = cache.call::<Option<Texts>>("get", [&key]);
    if let Some(known) = lock.hold("", known).await? {
        return Ok(known);
    }
    let name = if surface == CORE {
        format!("{lang}.yaml")
    } else {
        format!("{lang}.{surface}.yaml")
    };
    let path = Path::new(home).join("locales").join(name);
    let mut texts = Texts::new();
    if path.is_file() {
        match parse_file(near, &path).await {
            Ok(found) => texts = found,
            Err(error) if is_exception(near, &error).await? => {
                let args = ("Failed to load i18n overlay %s: %s", sent(path), error);
                near.other(LOG).call::<Value>("warning", args).await?;
            }
            Err(error) => return Err(error),
        }
    }
    lock.hold("", cache.put("", &key, &texts)).await?;
    Ok(texts)
}

async fn pairs_of_home(near: &Live<'_>, home: &str) -> Step<BTreeSet<Pair>> {
    let (cache, lock) = (near.other(FILES_CACHE), near.other(LOCK));
    let known = cache.call::<Option<Set<Pair>>>("get", [home]);
    if let Some(known) = lock.hold("", known).await? {
        return Ok(known.items.into_iter().collect());
    }
    let files = scan(near, &Path::new(home).join("locales")).await?;
    let pairs = files.into_iter().map(|(lang, surface, _)| (lang, surface));
    let pairs: BTreeSet<Pair> = pairs.collect();
    let set = as_set(pairs.clone());
    lock.hold("", cache.put("", home, set)).await?;
    Ok(pairs)
}

pub(super) async fn pairs_of_both(near: &Live<'_>, home: &str) -> Step<BTreeSet<Pair>> {
    let mut pairs = pairs_of_home(near, home).await?;
    pairs.extend(pairs_of_packs(near).await?);
    Ok(pairs)
}

/// The languages that a home adds.
pub(super) async fn languages_of_home(near: &Live<'_>, home: &str) -> Step<BTreeSet<String>> {
    let pairs = pairs_of_home(near, home).await?;
    Ok(pairs.into_iter().map(|(lang, _)| lang).collect())
}

/// The texts of the home with those of the plugins over them.
pub(super) async fn both(near: &Live<'_>, home: &str, lang: &str, surface: &str) -> Step<Texts> {
    let mut merged = of_home(near, home, lang, surface).await?;
    merged.extend(of_packs(near, lang, surface).await?);
    Ok(merged)
}

pub(super) async fn clear(near: &Live<'_>) -> Step<()> {
    let work = async {
        for cache in [PACK_CACHE, OVERLAY_CACHE, FILES_CACHE] {
            near.other(cache).call::<Value>("clear", ()).await?;
        }
        Ok(())
    };
    near.other(LOCK).hold("", work).await
}
