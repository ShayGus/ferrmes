//! Intent: ferrmes-1ca.2, the same plugins load as in Hermes v1.0.8, with the same errors and log lines. The homes are
//! in `cases.json`. `test-kit/plugin_loader_oracle.py` recorded what Hermes does with them, in `answers.json`.

#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first fault, and so do the functions that it uses"
)]

use std::{
    collections::BTreeMap,
    fs,
    io::{self, Write},
    mem,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
    sync::{LazyLock, Mutex},
    thread,
    time::Duration,
};

use ferrmes_plugin_library::REQUIREMENTS;
use ferrmes_plugins::{Loader, PluginError, Settings};
use ferrmes_yaml::{Yaml, safe_load};
use pretty_assertions::assert_eq;
use pyo3::{exceptions::PyKeyboardInterrupt, prelude::*};
use serde_json::{Value, json};
use tempfile::TempDir;

/// The Python of this process, with the packages for plugins. Each home of the tests uses it, as the profiles will do.
/// One test at a time has it, because they share the log.
static LOADER: LazyLock<Mutex<(Loader, TempDir)>> = LazyLock::new(|| {
    tracing_subscriber::fmt()
        .without_time()
        .with_ansi(false)
        .with_max_level(tracing::Level::INFO)
        .with_writer(|| Log)
        .init();
    let place = TempDir::new().unwrap();
    let environment = place.path().join("environment");
    let requirements = place.path().join("requirements.txt");
    fs::write(&requirements, REQUIREMENTS).unwrap();
    let uv = |arguments: &[&str]| {
        let output = Command::new("uv")
            .args(["--no-config", "--quiet"])
            .args(arguments)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
    };
    let environment = environment.to_str().unwrap();
    let python = format!("{environment}/bin/python");
    uv(&["venv", "--no-project", "--python", "3.14.6", environment]);
    uv(&[
        "pip",
        "install",
        "--python",
        &python,
        "--requirements",
        requirements.to_str().unwrap(),
    ]);
    let loader = Loader::start(Path::new(&python), &place.path().join("library")).unwrap();
    Mutex::new((loader, place))
});

/// The log of the process. A plugin writes to it from a thread of its own, so the log cannot belong to one thread.
static LOG: Mutex<Vec<u8>> = Mutex::new(Vec::new());

struct Log;

impl Write for Log {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        LOG.lock().unwrap().write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// The lines of the loader since the last call, in the form that the script records.
fn new_log() -> Value {
    let text = String::from_utf8(mem::take(&mut *LOG.lock().unwrap())).unwrap();
    let mut lines: Vec<[String; 2]> = Vec::new();
    for line in text.lines() {
        let start = line.trim_start().split_once(" hermes_cli.plugins: ");
        match (start, lines.last_mut()) {
            (Some((level, line)), _) => {
                lines.push([level.replace("WARN", "WARNING"), line.to_owned()]);
            }
            (None, Some([_, before])) => {
                before.push('\n');
                before.push_str(line);
            }
            (None, None) => unreachable!("{line}"),
        }
    }
    json!(lines)
}

fn read(name: &str) -> Value {
    let file = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/hermes")
        .join(name);
    serde_json::from_str(&fs::read_to_string(file).unwrap()).unwrap()
}

/// A home with these files, and the settings that a gateway would read from it.
fn home(files: &BTreeMap<String, String>, safe_mode: Option<&str>) -> (TempDir, PathBuf, Settings) {
    let place = TempDir::new().unwrap();
    let home = place.path().canonicalize().unwrap().join("home");
    for (path, text) in files {
        let file = home.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }
    let config = files
        .get("config.yaml")
        .map_or(Yaml::Null, |text| safe_load(text).unwrap());
    (place, home, Settings::new(&config, safe_mode))
}

fn answer(case: &Value) -> Value {
    let files = serde_json::from_value(case["files"].clone()).unwrap();
    let (_place, home, settings) = home(&files, case["safe_mode"].as_str());
    let closed = case["closed"].as_str().map(|folder| home.join(folder));
    let close = |mode| {
        if let Some(folder) = &closed {
            fs::set_permissions(folder, fs::Permissions::from_mode(mode)).unwrap();
        }
    };
    let loader = LOADER.lock().unwrap();
    new_log();
    close(0);
    let result = loader.0.discover(&home, &settings);
    close(0o700);
    if case["late"] == true {
        fs::write(home.join("go"), "").unwrap();
        while !home.join("done").exists() {
            thread::sleep(Duration::from_millis(10));
        }
    }
    let log = new_log();
    drop(loader);
    let ran = fs::read_to_string(home.join("ran")).unwrap_or_default();
    let plugins = match result {
        Ok(plugins) => plugins,
        Err(PluginError::Python(error)) => {
            let is_stop =
                Python::attach(|python| error.is_instance_of::<PyKeyboardInterrupt>(python));
            assert!(is_stop, "{error}");
            return json!({"error": "KeyboardInterrupt", "log": log, "ran": ran.lines().collect::<Vec<_>>()});
        }
        Err(error) => unreachable!("{error}"),
    };
    let list: Vec<_> = plugins
        .list()
        .map(|plugin| {
            json!({
                "name": plugin.name,
                "key": plugin.key,
                "kind": plugin.kind,
                "version": plugin.version,
                "description": plugin.description,
                "enabled": plugin.enabled,
                "hooks": plugin.hooks.len(),
                "error": plugin.error,
            })
        })
        .collect();
    let answer = json!({
        "error": null,
        "plugins": list,
        "hooks": plugins.hooks().unwrap(),
        "log": log,
        "ran": ran.lines().collect::<Vec<_>>(),
    });
    let text = answer.to_string().replace(home.to_str().unwrap(), "<home>");
    serde_json::from_str(&text).unwrap()
}

/// The answer of Hermes without the values that this part of the loader does not have. All fixtures leave them empty.
fn of_hermes(answer: &Value) -> Value {
    let mut answer = answer.clone();
    for plugin in answer["plugins"].as_array_mut().unwrap() {
        let plugin = plugin.as_object_mut().unwrap();
        for name in ["tools", "middleware", "commands"] {
            assert_eq!(plugin.remove(name), Some(json!(0)));
        }
        assert_eq!(plugin.remove("source"), Some(json!("user")));
    }
    if answer["error"] == "KeyboardInterrupt" {
        // The caller of ferrmes gets the error in place of the plugins.
        let answer = answer.as_object_mut().unwrap();
        answer.remove("plugins");
        answer.remove("hooks");
    }
    answer
}

#[test]
fn plugins_load_as_in_hermes() {
    let cases = read("cases.json");
    let answers = read("answers.json");
    let cases = cases.as_object().unwrap();
    assert_eq!(cases.len(), answers["cases"].as_object().unwrap().len());
    for (name, case) in cases {
        assert_eq!(answer(case), of_hermes(&answers["cases"][name]), "{name}");
    }
}

fn plugin(name: &str, code: &str) -> [(String, String); 2] {
    [
        (
            format!("plugins/{name}/plugin.yaml"),
            format!("name: {name}\n"),
        ),
        (format!("plugins/{name}/__init__.py"), code.to_owned()),
    ]
}

/// Intent: the plan for this part. What ferrmes does not have yet gives a clear error, and never a wrong answer.
#[test]
fn a_missing_part_of_hermes_stops_the_plugin_with_its_name() {
    let names = read("answers.json")["context"].clone();
    let names: Vec<String> = serde_json::from_value(names).unwrap();
    let code = format!(
        "from ferrmes_library import MissingName\n\n\ndef register(ctx):\n    missing = []\n    for name in \
         {names:?}:\n        try:\n            getattr(ctx, name)\n        except MissingName as error:\n            \
         assert f'PluginContext.{{name}} of Hermes v1.0.8' in str(error)\n            missing.append(name)\n    \
         assert len(missing) == {}, missing\n    ctx.register_tool\n",
        // Here are `plugin_id`, `has_plugin` and `register_hook`.
        names.len() - 3
    );
    let mut files: BTreeMap<_, _> = plugin("tools", &code).into();
    // Without a kind, Hermes takes a plugin with the word `register_memory_provider` for one of memory.
    files.insert(
        "plugins/tools/plugin.yaml".into(),
        "name: tools\nkind: standalone\n".into(),
    );
    files.extend(plugin("language", "def register(ctx):\n    pass\n"));
    files.insert(
        "plugins/language/plugin.yaml".into(),
        "name: language\nprovides_locales: [de]\n".into(),
    );
    files.insert(
        "config.yaml".into(),
        "plugins: {enabled: [tools, language]}".into(),
    );
    let errors = |files: &BTreeMap<_, _>| {
        let (_place, home, settings) = home(files, None);
        let plugins = LOADER.lock().unwrap().0.discover(&home, &settings).unwrap();
        plugins
            .list()
            .map(|plugin| plugin.error.clone().unwrap())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        errors(&files),
        [
            "ferrmes does not have hermes_cli.plugins_context.PluginContext.register_locale_dir of Hermes v1.0.8 yet.",
            "ferrmes does not have hermes_cli.plugins_context.PluginContext.register_tool of Hermes v1.0.8 yet.",
        ]
    );
    files.insert(
        "config.yaml".into(),
        "plugins: {enabled: [tools, language], isolation: host}".into(),
    );
    assert_eq!(
        errors(&files),
        ["ferrmes does not have plugins.isolation: host of Hermes v1.0.8 yet"; 2]
    );
}

/// Intent: `test_force_reload_of_one_profile_does_not_orphan_another` of Hermes, and `_directory_module_name`: two homes
/// with a plugin of the same name keep their own code and data in one Python.
#[test]
fn two_homes_have_their_own_plugin_of_the_same_name() {
    let load = |word: &str| {
        let code = format!(
            "from hermes_constants import get_hermes_home\n\nWORD = {word:?}\n\n\ndef register(ctx):\n    \
             (get_hermes_home() / 'word').write_text(f'{{WORD}} {{__name__}}')\n"
        );
        let mut files: BTreeMap<_, _> = plugin("same", &code).into();
        files.insert("config.yaml".into(), "plugins: {enabled: [same]}".into());
        let (place, home, settings) = home(&files, None);
        LOADER.lock().unwrap().0.discover(&home, &settings).unwrap();
        let word = fs::read_to_string(home.join("word")).unwrap();
        (place, word)
    };
    let (_one, one) = load("one");
    let (_other, other) = load("other");
    assert_eq!(one, "one hermes_plugins.same");
    let (word, name) = other.split_once(' ').unwrap();
    assert_eq!(word, "other");
    assert!(name.starts_with("hermes_plugins.same__home_"), "{name}");
    let words = Python::attach(|python| {
        let modules = python.import("sys").unwrap().getattr("modules").unwrap();
        ["hermes_plugins.same", name].map(|name| {
            let module = modules.get_item(name).unwrap();
            module.getattr("WORD").unwrap().extract::<String>().unwrap()
        })
    });
    assert_eq!(words, ["one", "other"]);
}
