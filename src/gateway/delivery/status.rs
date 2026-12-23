//! Which status lines a chat gets, and the words of the line "still on it". It is all of
//! `gateway/run_status_filter.py` and all of `gateway/status_phrases.py` of Hermes.

use std::{
    fs,
    path::{Path, PathBuf},
};

use regex::Regex;
use serde_json::{Map, Value, json};

use super::{
    Result, caught,
    pattern::escape,
    python_text::{len, strip},
    values::{dictionary, is_true},
};
use crate::gateway::{
    files::resolve,
    rules::{
        Answer, Call, Rule,
        live::Live,
        values::{AnyText, Dict, HermesPath, to_text},
    },
};

const OVERFLOW: &str = "agent.conversation_compression:CONTEXT_OVERFLOW_BLOCKED_WARNING_TEMPLATE";
const REFILL: &str = "agent.context_compressor_refill:RAPID_REFILL_WARNING_TEMPLATE";
const HOME: &str = ":get_hermes_home()";
const DEFAULTS: &str = ":_DEFAULT_PHRASES";

pub(super) const RULES: &[Rule] = &[
    plain!(
        "gateway.run_status_filter:_status_template_to_regex",
        &[],
        |_call, template: String| {
            let texts: Vec<_> = FIELD.split(&template).map(escape).collect();
            texts.join(r"[\d,]+")
        }
    ),
    plain!(
        "gateway.run_status_filter:status_chat_type",
        &[".source.shared_session", ".source.chat_type"],
        |call| {
            let is_shared: Option<Value> = call.maybe(".source.shared_session").ok()?;
            if is_shared.is_some_and(|is_shared| is_true(&is_shared)) {
                json!("group")
            } else {
                call.maybe::<Value>(".source.chat_type").ok()?.into()
            }
        }
    ),
    plain!(
        "gateway.run_status_filter:is_terminal_failure_status",
        &[".message.__class__"],
        |call| {
            call.need::<Value>(".message.__class__")?["$class"]
                == "gateway.warning_notifications:TerminalFailureText"
        }
    ),
    plain!(
        "gateway.run_status_filter:hidden_outside_dm",
        &[".chat_type.value", OVERFLOW, REFILL],
        |call, message: String| {
            let kind: AnyText = match call.maybe(".chat_type.value").ok()? {
                Some(kind) => kind,
                None => call.get("chat_type")?,
            };
            let templates: [String; 2] = [call.need(OVERFLOW)?, call.need(REFILL)?];
            is_only_for_one(&kind.0) && templates.iter().any(|text| is_from(text, &message))
        }
    ),
    plain!(
        "gateway.status_phrases:_clean_phrase_list",
        &[],
        |_call, value: Value| usable(&value)?
    ),
    Rule::plain(
        "gateway.status_phrases:_merge_phrase_mapping",
        &[],
        |call| {
            let mut catalog = Catalog(call.get::<Dict>("catalog")?.0);
            let mode: Option<String> = call.get("inherited_mode")?;
            catalog.add(&call.get::<Dict>("section")?.0, mode.as_deref())?;
            Some(Answer::from(Value::Null).changes("catalog", catalog.0))
        },
    ),
    Rule::flow("gateway.status_phrases:_merge_phrase_file", &[], |call| {
        Box::pin(async move {
            let mut catalog = Catalog(call.get::<Dict>("catalog")?.0);
            let path: HermesPath = call.get("path")?;
            let mode: Option<String> = call.get("inherited_mode")?;
            let added = catalog.add_file(&call, &path.path, mode.as_deref()).await;
            Some(match added {
                Ok(()) => Answer::from(Value::Null).changes("catalog", catalog.0),
                Err(error) => Answer::raises(error),
            })
        })
    }),
    plain!(
        "gateway.status_phrases:_iter_phrase_files",
        &[],
        |_call, base_dir: HermesPath, raw_path: AnyText| {
            let files = files(&base_dir.path, &raw_path.0).into_iter();
            files.map(|path| HermesPath { path }).collect::<Vec<_>>()
        }
    ),
    Rule::flow("gateway.status_phrases:_merge_phrase_paths", &[], |call| {
        Box::pin(async move {
            let mut catalog = Catalog(call.get::<Dict>("catalog")?.0);
            let (paths, base): (Value, HermesPath) = (call.get("paths")?, call.get("base_dir")?);
            let mode: Option<String> = call.get("inherited_mode")?;
            let added = catalog
                .add_files(&call, &paths, &base.path, mode.as_deref())
                .await;
            Some(match added {
                Ok(()) => Answer::from(Value::Null).changes("catalog", catalog.0),
                Err(error) => Answer::raises(error),
            })
        })
    }),
    Rule::flow("gateway.status_phrases:_merge_phrase_config", &[], |call| {
        Box::pin(async move {
            let mut catalog = Catalog(call.get::<Dict>("catalog")?.0);
            let (section, base): (Value, HermesPath) =
                (call.get("section")?, call.get("base_dir")?);
            Some(
                match catalog.add_setting(&call, &section, &base.path).await {
                    Ok(()) => Answer::from(Value::Null).changes("catalog", catalog.0),
                    Err(error) => Answer::raises(error),
                },
            )
        })
    }),
    plain!(
        "gateway.status_phrases:_copy_catalog",
        &[],
        |_call, catalog: Dict| catalog.0
    ),
    flow!(
        "gateway.status_phrases:resolve_status_phrase_catalog",
        &[HOME, DEFAULTS],
        |call, user_config: Value, platform_key: Option<String>| async {
            let home: Option<HermesPath> = call.need(HOME);
            let home = home.map_or_else(PathBuf::new, |home| home.path);
            let defaults = Catalog(call.need::<Dict>(DEFAULTS).unwrap_or_default().0);
            catalog(call, defaults, &user_config, platform_key, &home).await
        }
    ),
    plain!(
        "gateway.status_phrases:classify_status_context",
        &[],
        |_call, kind: AnyText| surface(&kind.0)
    ),
    Rule::flow(
        "gateway.status_phrases:choose_status_phrase",
        &[DEFAULTS],
        |call| {
            Box::pin(async move {
                let defaults: Map<String, Value> = call.need(DEFAULTS)?;
                let catalog = call
                    .get::<Option<Dict>>("catalog")?
                    .map(|catalog| catalog.0);
                let catalog = catalog.filter(|catalog| !catalog.is_empty());
                let recent: Option<Vec<Value>> = call.get("recent")?;
                let phrases = catalog.as_ref().unwrap_or(&defaults);
                let known = |phrases: &Map<String, Value>, name: &str| {
                    phrases
                        .get(name)
                        .filter(|phrases| is_true(phrases))
                        .cloned()
                };
                let phrases = known(phrases, surface(&call.get::<AnyText>("kind")?.0))
                    .or_else(|| known(phrases, "generic"))
                    .or_else(|| known(&defaults, "generic"))?;
                let phrases: Vec<Value> = serde_json::from_value(phrases).ok()?;
                let mut new = phrases.clone();
                new.retain(|phrase| !recent.iter().flatten().any(|old| old == phrase));
                let choices = if new.is_empty() { phrases } else { new };
                let random = if is_true(&call.get("rng")?) {
                    Live::argument(&call, "rng")
                } else {
                    Live::name(&call, "gateway.status_phrases:_random")
                };
                let phrase: Value = match random.call("choice", json!([choices])).await {
                    Ok(phrase) => phrase,
                    Err(error) => return Some(Answer::raises(error)),
                };
                let answer = Answer::from(phrase.clone());
                let Some(mut recent) = recent else {
                    return Some(answer);
                };
                recent.push(phrase);
                let old = recent.len().saturating_sub(REMEMBERED);
                Some(answer.changes("recent", recent.split_off(old)))
            })
        },
    ),
];

static FIELD: std::sync::LazyLock<Regex> =
    std::sync::LazyLock::new(|| crate::gateway::python::pattern(r"\{[^{}]*\}"));

/// Whether a chat of this kind has more people. An unknown kind counts as a chat with one person.
fn is_only_for_one(kind: &str) -> bool {
    let kind = strip(kind).to_lowercase();
    !["dm", "private", "direct", ""].contains(&&*kind)
}

/// Whether Hermes made the message from this template, with any numbers and any reason.
/// It is `gateway.run_status_filter:_template_regex` of Hermes.
fn is_from(template: &str, message: &str) -> bool {
    const COUNT: &str = r"(?:0|[1-9][0-9]{0,2}(?:,[0-9]{3})*)";
    let mut source = r"\A".to_owned();
    let mut end = 0;
    for field in FIELD.find_iter(template) {
        let fits = match field.as_str() {
            "{reason}" => r"(?s:.)+?",
            "{tokens:,}" | "{threshold:,}" | "{strikes}" | "{floor:,}" | "{calls}" => COUNT,
            _ => continue,
        };
        source += &regex::escape(&template[end..field.start()]);
        source += fits;
        end = field.end();
    }
    source += &regex::escape(&template[end..]);
    source += r"\z";
    Regex::new(&source).is_ok_and(|pattern| pattern.is_match(message))
}

/// How many of the last phrases do not come again.
const REMEMBERED: usize = 6;
/// How many phrases of a person count for one kind.
const MOST_PHRASES: usize = 80;
const LONGEST_PHRASE: usize = 160;

/// The kind of phrase for an event of the gateway.
fn surface(kind: &str) -> &'static str {
    match &*strip(kind).to_lowercase() {
        "heartbeat" | "waiting" | "long_running" | "status" => "status",
        _ => "generic",
    }
}

/// The phrases of a list that are not too long, each one time. `None` is a value that only Python can write as text.
fn usable(phrases: &Value) -> Option<Vec<String>> {
    let mut usable = Vec::new();
    let phrases = phrases.as_array().map_or(&[][..], Vec::as_slice);
    for phrase in phrases.iter().take(MOST_PHRASES) {
        if !is_true(phrase) {
            continue;
        }
        let phrase = strip(&to_text(phrase)?).to_owned();
        if !phrase.is_empty() && len(&phrase) <= LONGEST_PHRASE && !usable.contains(&phrase) {
            usable.push(phrase);
        }
    }
    Some(usable)
}

/// The YAML files at a path below the folder. A path that leaves the folder has none.
fn files(base: &Path, path: &str) -> Vec<std::path::PathBuf> {
    let path = Path::new(strip(path));
    let leaves = path.is_absolute()
        || path.starts_with("~")
        || path.components().any(|part| part.as_os_str() == "..");
    if path.as_os_str().is_empty() || leaves {
        return Vec::new();
    }
    let is_yaml = |path: &Path| {
        let end = path.extension().and_then(|end| end.to_str());
        end.is_some_and(|end| ["yaml", "yml"].contains(&&*end.to_lowercase())) && path.is_file()
    };
    let base = resolve(base);
    let path = resolve(&base.join(path));
    if !path.starts_with(&base) {
        Vec::new()
    } else if is_yaml(&path) {
        vec![path]
    } else {
        let entries = fs::read_dir(&path).into_iter().flatten().flatten();
        let mut files: Vec<_> = entries.map(|entry| entry.path()).collect();
        files.retain(|path| is_yaml(path));
        files.sort();
        files
    }
}

/// The phrases for each kind: `status` and `generic`.
struct Catalog(Map<String, Value>);

impl Catalog {
    /// Adds the phrases of a section. The mode `replace` takes the old ones away.
    /// `None` is a value that only Python can write as text.
    fn add(&mut self, section: &Map<String, Value>, mode: Option<&str>) -> Option<()> {
        let own_mode = section.get("mode").filter(|mode| is_true(mode));
        let mode = match own_mode {
            Some(mode) => to_text(mode)?,
            None => mode.unwrap_or_default().to_owned(),
        };
        let does_replace = strip(&mode).to_lowercase() == "replace";
        let phrases = section.get("phrases").and_then(dictionary);
        for surface in ["status", "generic"] {
            let new = usable(
                phrases
                    .unwrap_or(section)
                    .get(surface)
                    .unwrap_or(&Value::Null),
            )?;
            if new.is_empty() {
                continue;
            }
            let old = self.0.get(surface).and_then(Value::as_array);
            let mut all = old.filter(|_| !does_replace).cloned().unwrap_or_default();
            all.extend(new.into_iter().map(Value::from));
            self.0.insert(surface.to_owned(), all.into());
        }
        Some(())
    }

    /// Adds the phrases of a file. A file that nobody can read has none.
    async fn add_file(&mut self, call: &Call, path: &Path, mode: Option<&str>) -> Result<()> {
        let Ok(text) = fs::read_to_string(path) else {
            return Ok(());
        };
        let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
        let yaml = Live::name(call, "gateway.status_phrases:yaml");
        let loaded = caught(yaml.call::<Value>("safe_load", json!([text])).await)?;
        if let Some(section) = loaded.ok().as_ref().and_then(dictionary) {
            self.add(section, mode);
        }
        Ok(())
    }

    /// `paths` is a path or a list of them, below the folder `base`.
    async fn add_files(
        &mut self,
        call: &Call,
        paths: &Value,
        base: &Path,
        mode: Option<&str>,
    ) -> Result<()> {
        let paths = match paths {
            Value::Null => &[][..],
            Value::Array(paths) => paths,
            path => std::slice::from_ref(path),
        };
        for path in paths.iter().filter(|path| is_true(path)) {
            for file in files(base, &to_text(path).unwrap_or_default()) {
                self.add_file(call, &file, mode).await?;
            }
        }
        Ok(())
    }

    /// Adds a section of the settings: first its files, then the phrases in it.
    async fn add_setting(&mut self, call: &Call, section: &Value, base: &Path) -> Result<()> {
        let Some(section) = dictionary(section) else {
            return Ok(());
        };
        let mode = section.get("mode").filter(|mode| is_true(mode));
        let mode = mode.and_then(to_text).unwrap_or_default();
        for key in ["path", "paths"] {
            let paths = section.get(key).unwrap_or(&Value::Null);
            self.add_files(call, paths, base, Some(&mode)).await?;
        }
        self.add(section, None);
        Ok(())
    }
}

/// The phrases of Hermes, then those in the home of the person, then those in the settings, and last those in the
/// settings of the chat app.
async fn catalog(
    call: &Call,
    mut catalog: Catalog,
    settings: &Value,
    platform: Option<String>,
    home: &Path,
) -> Result<Map<String, Value>> {
    let own_files = json!(["status_phrases.yaml", "status_phrases"]);
    catalog.add_files(call, &own_files, home, None).await?;
    let display = settings.get("display").and_then(dictionary);
    let platform = platform.filter(|name| !name.is_empty()).and_then(|name| {
        let platforms = display?.get("platforms").and_then(dictionary)?;
        platforms.get(&name).and_then(dictionary)
    });
    for section in display.into_iter().chain(platform) {
        for key in ["generic_status_phrases", "status_phrases"] {
            let setting = section.get(key).unwrap_or(&Value::Null);
            catalog.add_setting(call, setting, home).await?;
        }
    }
    Ok(catalog.0)
}
