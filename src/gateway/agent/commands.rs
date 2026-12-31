//! What the commands of a turn find around them: their variables, and the settings of their chat.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    env,
    ffi::{OsStr, OsString},
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
};

use ferrmes_terminal_tool::{CommandRules, EnvMap, Host, SudoUser};
use ferrmes_tools::ToolContext;
use ferrmes_yaml::Yaml;
use serde_json::Value;

use super::permissions::{Asker, PLATFORM_OF_CHATS};
use crate::gateway::session::ChatApp;
use crate::gateway::{plugins::live_settings, privacy};

/// What Hermes puts into its own environment when its gateway starts, so that each command finds it there.
const OWN_VARIABLES: [(&str, &str); 5] = [
    ("_HERMES_GATEWAY", "1"),
    ("HERMES_QUIET", "1"),
    ("HERMES_EXEC_ASK", "1"),
    ("AI_AGENT", "hermes-agent"),
    ("HERMES_AGENT", "true"),
];

/// The gateway of Hermes adds these to its `PATH` in this order.
const SYSTEM_FOLDERS: [&str; 4] = ["/bin", "/sbin", "/usr/bin", "/usr/sbin"];

const ACTOR_ID: &str = "HERMES_SESSION_ACTOR_ID";
const ACTOR_NAME: &str = "HERMES_SESSION_ACTOR_NAME";

/// What the commands of one turn need to know about it.
pub(super) struct OfTurn {
    /// The settings at the start of the chat.
    pub(super) settings: Yaml,
    pub(super) variables: BTreeMap<String, Option<String>>,
    /// The text of a second person joined the turn, so its commands get no actor.
    pub(super) has_many_actors: Arc<AtomicBool>,
    /// The folder of the chat before each `cd`.
    pub(super) folder: Option<PathBuf>,
    pub(super) rules: Arc<dyn CommandRules>,
    /// Who answers a masked `sudo` password prompt in this turn.
    pub(super) sudo_user: SudoUser,
}

/// The turns that have tools now, by their ids.
#[derive(Clone, Default)]
pub(super) struct Turns(Arc<Mutex<HashMap<String, Arc<OfTurn>>>>);

/// Forgets a turn at its end.
pub(super) struct Known {
    turns: Turns,
    id: String,
}

impl Turns {
    pub(super) fn add(&self, id: String, turn: OfTurn) -> Known {
        self.known().insert(id.clone(), Arc::new(turn));
        Known {
            turns: self.clone(),
            id,
        }
    }

    fn known(&self) -> MutexGuard<'_, HashMap<String, Arc<OfTurn>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn of(&self, call: Option<&ToolContext>) -> Option<Arc<OfTurn>> {
        let id = call?.call_ids.turn_id.as_ref()?;
        self.known().get(id).cloned()
    }

    /// The folder that the person opened the chat of this call with.
    pub(super) fn folder(&self, call: Option<&ToolContext>) -> Option<PathBuf> {
        self.of(call)?.folder.clone()
    }

    /// The facts for one command.
    pub(super) fn host(&self, home: &Path, call: Option<&ToolContext>) -> Host {
        let live = live_settings();
        let settings = live.all(home);
        let variables = live.variables(home);
        let mut env: EnvMap = variables.all().collect();
        add_own_variables(&mut env, home, &settings);
        let mut host = Host::new(env, home.to_owned(), settings);
        host.raw_config = live
            .read(home)
            .map_or(Yaml::Null, |settings| (*settings).clone());
        host.secret_names = variables.names().map(str::to_owned).collect();
        host.plugin_secrets = plugin_secret_env(home);
        host.is_container = privacy::is_container(|name| env::var(name).ok());
        let program = env::current_exe().ok();
        host.program_dir = program.and_then(|program| Some(program.parent()?.to_owned()));
        let of_folder = home.to_owned();
        host.close_folder = Arc::new(move |folder| {
            privacy::close(&of_folder, folder, |name| env::var(name).ok());
        });
        if let Some(turn) = self.of(call) {
            host.config_of_start = turn.settings.clone();
            host.session_env.clone_from(&turn.variables);
            if turn.has_many_actors.load(Relaxed) {
                for name in [ACTOR_ID, ACTOR_NAME] {
                    host.session_env
                        .insert(name.to_owned(), Some(String::new()));
                }
            }
            host.rules = Some(Arc::clone(&turn.rules));
            host.sudo_user = turn.sudo_user.clone();
        }
        host
    }
}

impl Drop for Known {
    fn drop(&mut self) {
        self.turns.known().remove(&self.id);
    }
}

fn add_own_variables(env: &mut EnvMap, home: &Path, settings: &Yaml) {
    env.shift_remove(OsStr::new("HERMES_SERVE_HEADLESS"));
    let path = env.entry("PATH".into()).or_default();
    let known: Vec<_> = env::split_paths(path).collect();
    for folder in SYSTEM_FOLDERS {
        if !known.iter().any(|known| known.as_os_str() == folder) {
            path.push(":");
            path.push(folder);
        }
    }
    // The setting `terminal.cwd` goes before this value.
    let text = |env: &EnvMap, name: &str| {
        let text = env.get(OsStr::new(name));
        text.map_or_else(String::new, |text| text.to_string_lossy().into_owned())
    };
    if ["", ".", "auto", "cwd"].contains(&text(env, "TERMINAL_CWD").as_str()) {
        let folder = match text(env, "MESSAGING_CWD").trim() {
            "" => env::home_dir().map(PathBuf::into_os_string),
            folder => Some(folder.into()),
        };
        env.extend(folder.map(|folder| ("TERMINAL_CWD".into(), folder)));
    }
    for (name, value) in OWN_VARIABLES {
        env.entry(name.into()).or_insert_with(|| value.into());
    }
    let limit = |section: &str, name: &str, usual: &str| {
        let limit = settings.get(section).and_then(|section| section.get(name));
        OsString::from(limit.map_or_else(|| usual.to_owned(), Yaml::to_text))
    };
    let lease = limit("agent", "gateway_turn_lease_timeout", "5");
    env.insert("HERMES_TURN_LEASE_TIMEOUT".into(), lease);
    // Only here, the variable of the person goes before the setting.
    env.entry("HERMES_STARTUP_WATCHDOG_TIMEOUT_S".into())
        .or_insert_with(|| limit("gateway", "startup_watchdog_timeout_seconds", "300"));
    // `-p` can choose another home than the one that the variable names, and a command must work with the same.
    let named = env.get(OsStr::new("HERMES_HOME"));
    let is_same = |named: &OsString| {
        let [named, home] = [Path::new(named), home].map(|path| fs::canonicalize(path).ok());
        named.is_some() && named == home
    };
    let of_user = env
        .get(OsStr::new("HOME"))
        .map(|home| Path::new(home).join(".hermes"));
    let is_known = match named {
        Some(named) => is_same(named),
        None => of_user.is_some_and(|usual| usual == home),
    };
    if !is_known {
        env.insert("HERMES_HOME".into(), home.into());
    }
}

/// Upper-folded secret env names declared by installed plugins in `<home>/plugins` (`config_schema`
/// `type: secret` fields and non-platform `requires_env` secret/password entries).
///
/// Ported from Hermes v1.0.8 `terminal_backends/plugin_secret_env.py` (MIT, see `test-kit/HERMES-LICENSE`).
fn plugin_secret_env(home: &Path) -> BTreeSet<String> {
    let root = home.join("plugins");
    let mut names = BTreeSet::new();
    scan_plugin_dirs(&root, None, &mut names);
    names
}

fn is_skipped_plugin_dir(name: &str) -> bool {
    (name.starts_with("__") && name.ends_with("__"))
        || matches!(
            name,
            ".claude-plugin"
                | ".codex-plugin"
                | ".cursor-plugin"
                | ".devin-plugin"
                | ".kimi-plugin"
        )
        || name.starts_with(".install-")
        || name.starts_with(".update-")
}

fn parse_manifest_file(path: &Path, is_json: bool) -> Option<serde_json::Map<String, Value>> {
    let raw = fs::read_to_string(path).ok()?;
    let text = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
    let parsed = if is_json {
        serde_json::from_str::<Value>(text).ok()?
    } else {
        ferrmes_yaml::safe_load(text).ok()?.to_json()
    };
    match parsed {
        Value::Object(map) => Some(map),
        _ => None,
    }
}

fn scan_plugin_dirs(root: &Path, category: Option<&str>, out: &mut BTreeSet<String>) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    let mut children: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .filter(|e| {
            let name = e.file_name();
            let s = name.to_string_lossy();
            !is_skipped_plugin_dir(&s) && e.path().is_dir()
        })
        .map(|e| e.path())
        .collect();
    children.sort();
    for dir in children {
        let dir_name = dir
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let present: Vec<&str> = ["plugin.yaml", "plugin.yml", "plugin.json"]
            .into_iter()
            .filter(|name| dir.join(name).is_file())
            .collect();
        if let Some(&first) = present.first() {
            let is_json = Path::new(first)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("json"));
            if let Some(map) = parse_manifest_file(&dir.join(first), is_json) {
                let extra_schema = if present == ["plugin.yml", "plugin.json"] {
                    parse_manifest_file(&dir.join("plugin.json"), true)
                        .and_then(|json_map| portable_config_schema(&json_map).cloned())
                } else {
                    None
                };
                collect_manifest_secrets(
                    category,
                    &dir_name,
                    is_json,
                    &map,
                    extra_schema.as_ref(),
                    out,
                );
            }
        } else if category.is_none() {
            scan_plugin_dirs(&dir, Some(&dir_name), out);
        }
    }
}

fn is_python_truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
    }
}

fn portable_config_schema(
    map: &serde_json::Map<String, Value>,
) -> Option<&serde_json::Map<String, Value>> {
    map.get("extensions")
        .and_then(Value::as_object)
        .and_then(|ext| ext.get("com.nousresearch.hermes"))
        .and_then(Value::as_object)
        .and_then(|h| h.get("config_schema"))
        .or_else(|| map.get("config_schema"))
        .and_then(Value::as_object)
}

fn collect_schema_secrets(
    plugin_id: &str,
    schema: &serde_json::Map<String, Value>,
    out: &mut BTreeSet<String>,
) {
    for (key, spec) in schema {
        let Value::Object(spec) = spec else {
            continue;
        };
        let is_secret = spec.get("secret") == Some(&Value::Bool(true))
            || spec
                .get("type")
                .and_then(Value::as_str)
                .is_some_and(|t| t.eq_ignore_ascii_case("secret"));
        if is_secret {
            let declared = spec
                .get("env")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let env_name = match declared {
                Some(name) => name.to_uppercase(),
                None => clean_env_name(&format!("{plugin_id}_{key}")),
            };
            if !env_name.is_empty() {
                out.insert(env_name);
            }
        }
    }
}

fn collect_manifest_secrets(
    category: Option<&str>,
    dir_name: &str,
    is_json: bool,
    map: &serde_json::Map<String, Value>,
    editor_schema: Option<&serde_json::Map<String, Value>>,
    out: &mut BTreeSet<String>,
) {
    // Hermes discovery reads `name:` (not `key:`), falling back to the folder name.
    let manifest_name = map
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(dir_name);
    let plugin_id = match category {
        Some(prefix) => format!("{prefix}/{dir_name}"),
        None => manifest_name.to_owned(),
    };
    let schema = if is_json {
        portable_config_schema(map)
    } else {
        map.get("config_schema").and_then(Value::as_object)
    };
    if let Some(schema) = schema {
        collect_schema_secrets(&plugin_id, schema, out);
    }
    if let Some(extra) = editor_schema {
        collect_schema_secrets(&plugin_id, extra, out);
    }
    let is_platform = map
        .get("kind")
        .and_then(Value::as_str)
        .is_some_and(|k| k.trim().eq_ignore_ascii_case("platform"));
    if !is_platform && let Some(Value::Array(entries)) = map.get("requires_env") {
        for entry in entries {
            let Value::Object(meta) = entry else {
                continue;
            };
            let is_secret =
                is_python_truthy(meta.get("secret")) || is_python_truthy(meta.get("password"));
            if is_secret
                && let Some(name) = meta
                    .get("name")
                    .or_else(|| meta.get("env"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            {
                out.insert(name.to_uppercase());
            }
        }
    }
}

fn clean_env_name(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_underscore = false;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_uppercase());
            prev_underscore = false;
        } else if !prev_underscore && !out.is_empty() {
            out.push('_');
            prev_underscore = true;
        }
    }
    out.trim_matches('_').to_owned()
}

/// The names of the chat for its commands. An empty one hides the variable of a chat around this gateway.
///
/// Hermes: `set_session_vars` in `gateway/session_context.py`.
pub(in crate::gateway) fn of_chat(
    chat: &str,
    part: &str,
    asker: &Asker,
) -> BTreeMap<String, Option<String>> {
    let app = asker.chat_app.as_deref();
    let of_app = |field: fn(&ChatApp) -> &str| app.map_or("", field);
    let named = [
        ("HERMES_SESSION_ID", part),
        ("HERMES_SESSION_KEY", &asker.route),
        (
            "HERMES_SESSION_CHAT_ID",
            app.map_or(chat, |app| &app.chat_id),
        ),
        (
            "HERMES_SESSION_CHAT_TYPE",
            app.map_or("dm", |app| &app.chat_type),
        ),
        (
            "HERMES_SESSION_PLATFORM",
            app.map_or(PLATFORM_OF_CHATS, |app| &app.platform),
        ),
        ("HERMES_SESSION_CHAT_NAME", of_app(|app| &app.chat_name)),
        ("HERMES_SESSION_MESSAGE_ID", of_app(|app| &app.message_id)),
        ("HERMES_SESSION_USER_NAME", of_app(|app| &app.user_name)),
        (ACTOR_NAME, of_app(|app| &app.actor_name)),
        (
            "HERMES_SESSION_THREAD_ID",
            of_app(|app| app.thread_id.as_deref().unwrap_or_default()),
        ),
        (
            "HERMES_SESSION_USER_ID",
            app.map_or(&asker.person, |app| &app.user_id),
        ),
        (ACTOR_ID, &asker.person),
    ];
    let empty = [
        "HERMES_CRON_SESSION",
        "HERMES_SESSION_PARENT_CHAT_ID",
        "HERMES_SESSION_PROFILE",
        "HERMES_SESSION_SCOPE_ID",
        "HERMES_SESSION_SOURCE",
        "HERMES_SESSION_USER_ID_ALT",
        "HERMES_UI_SESSION_ID",
    ];
    let all = named.into_iter().chain(empty.map(|name| (name, "")));
    all.map(|(name, value)| (name.to_owned(), Some(value.to_owned())))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_secret_env_handles_category_portable_json_underscore_and_truthy_requires_env() {
        let dir = tempfile::tempdir().unwrap();
        let plugins = dir.path().join("plugins");

        // 1. Category folder: <category>/<folder> -> IMAGE_GEN_FAL_API_KEY
        let cat = plugins.join("image_gen").join("fal");
        fs::create_dir_all(&cat).unwrap();
        fs::write(
            cat.join("plugin.yaml"),
            "name: fal\nconfig_schema:\n  api_key:\n    type: secret\n",
        )
        .unwrap();

        // 2. Portable plugin.json with extensions.com.nousresearch.hermes.config_schema
        let portable = plugins.join("portable_one");
        fs::create_dir_all(&portable).unwrap();
        fs::write(
            portable.join("plugin.json"),
            r#"{"name":"portable_one","extensions":{"com.nousresearch.hermes":{"config_schema":{"token":{"type":"secret"}}}}}"#,
        )
        .unwrap();

        // 3. Underscore-prefixed plugin folder is NOT skipped (only __dunder__ and dot dirs)
        let under = plugins.join("_custom");
        fs::create_dir_all(&under).unwrap();
        fs::write(
            under.join("plugin.yaml"),
            "name: _custom\nconfig_schema:\n  key:\n    type: secret\n    env: CUSTOM_UNDER_KEY\n",
        )
        .unwrap();

        // 4. requires_env accepts any Python-truthy value for secret / password
        let req = plugins.join("req_truthy");
        fs::create_dir_all(&req).unwrap();
        fs::write(
            req.join("plugin.yaml"),
            "name: req_truthy\nrequires_env:\n  - name: TRUTHY_STR_SECRET\n    secret: \"yes\"\n  - name: TRUTHY_NUM_PASS\n    password: 1\n  - name: FALSE_SECRET\n    secret: false\n",
        )
        .unwrap();

        let names = plugin_secret_env(dir.path());
        assert!(names.contains("IMAGE_GEN_FAL_API_KEY"), "got {names:?}");
        assert!(names.contains("PORTABLE_ONE_TOKEN"), "got {names:?}");
        assert!(names.contains("CUSTOM_UNDER_KEY"), "got {names:?}");
        assert!(names.contains("TRUTHY_STR_SECRET"), "got {names:?}");
        assert!(names.contains("TRUTHY_NUM_PASS"), "got {names:?}");
        assert!(!names.contains("FALSE_SECRET"), "got {names:?}");
    }

    #[test]
    fn plugin_secret_env_dot_dir_ignores_key_bom_json_first_manifest_and_platform_kind() {
        let dir = tempfile::tempdir().unwrap();
        let plugins = dir.path().join("plugins");

        // 1. Dot-prefixed plugin dir (not foreign harness / staging) must be scanned.
        let dot = plugins.join(".dotplugin");
        fs::create_dir_all(&dot).unwrap();
        fs::write(
            dot.join("plugin.yaml"),
            "name: a\nconfig_schema:\n  api_key:\n    type: secret\n",
        )
        .unwrap();

        // 2. `key:` in manifest must be ignored in favor of `name:`.
        let keyed = plugins.join("keyed");
        fs::create_dir_all(&keyed).unwrap();
        fs::write(
            keyed.join("plugin.yaml"),
            "key: wrong_key\nname: mine\nconfig_schema:\n  api_key:\n    type: secret\n",
        )
        .unwrap();

        // 3. UTF-8 BOM in plugin.json must still be parsed.
        let bom = plugins.join("bom_json");
        fs::create_dir_all(&bom).unwrap();
        fs::write(
            bom.join("plugin.json"),
            "\u{feff}{\"name\":\"bom_json\",\"extensions\":{\"com.nousresearch.hermes\":{\"config_schema\":{\"tok\":{\"type\":\"secret\"}}}}}",
        )
        .unwrap();

        // 4. First manifest wins (plugin.yaml over plugin.json), except plugin.yml + plugin.json merges editor schema.
        let both_yaml = plugins.join("both_yaml");
        fs::create_dir_all(&both_yaml).unwrap();
        fs::write(
            both_yaml.join("plugin.yaml"),
            "name: both_yaml\nconfig_schema:\n  first:\n    type: secret\n",
        )
        .unwrap();
        fs::write(
            both_yaml.join("plugin.json"),
            r#"{"name":"both_yaml","extensions":{"com.nousresearch.hermes":{"config_schema":{"ignored":{"type":"secret"}}}}}"#,
        )
        .unwrap();

        let yml_and_json = plugins.join("yml_and_json");
        fs::create_dir_all(&yml_and_json).unwrap();
        fs::write(
            yml_and_json.join("plugin.yml"),
            "name: yml_and_json\nconfig_schema:\n  from_yml:\n    type: secret\n",
        )
        .unwrap();
        fs::write(
            yml_and_json.join("plugin.json"),
            r#"{"name":"yml_and_json","extensions":{"com.nousresearch.hermes":{"config_schema":{"from_json":{"type":"secret"}}}}}"#,
        )
        .unwrap();

        // 5. Trimmed and lower-cased `kind: " Platform "` skips requires_env.
        let plat = plugins.join("plat_upper");
        fs::create_dir_all(&plat).unwrap();
        fs::write(
            plat.join("plugin.yaml"),
            "name: plat_upper\nkind: \" Platform \"\nrequires_env:\n  - name: PLAT_SKIP_SECRET\n    secret: true\n",
        )
        .unwrap();

        // 6. Foreign harness and staging dirs are still skipped.
        for skipped in [
            ".devin-plugin",
            ".kimi-plugin",
            ".install-tmp",
            ".update-tmp",
        ] {
            let d = plugins.join(skipped);
            fs::create_dir_all(&d).unwrap();
            fs::write(
                d.join("plugin.yaml"),
                "name: skipped\nconfig_schema:\n  bad:\n    type: secret\n",
            )
            .unwrap();
        }

        let names = plugin_secret_env(dir.path());
        assert!(names.contains("A_API_KEY"), "dot plugin missing: {names:?}");
        assert!(
            names.contains("MINE_API_KEY") && !names.contains("WRONG_KEY_API_KEY"),
            "key: must be ignored in favor of name:: {names:?}"
        );
        assert!(
            names.contains("BOM_JSON_TOK"),
            "BOM plugin.json missing: {names:?}"
        );
        assert!(
            names.contains("BOTH_YAML_FIRST") && !names.contains("BOTH_YAML_IGNORED"),
            "plugin.yaml must win over plugin.json: {names:?}"
        );
        assert!(
            names.contains("YML_AND_JSON_FROM_YML") && names.contains("YML_AND_JSON_FROM_JSON"),
            "plugin.yml + plugin.json must include editor schema: {names:?}"
        );
        assert!(
            !names.contains("PLAT_SKIP_SECRET"),
            "Platform kind must skip requires_env: {names:?}"
        );
        assert!(
            !names.contains("SKIPPED_BAD"),
            "foreign harness / staging dirs must be skipped: {names:?}"
        );
    }
}
