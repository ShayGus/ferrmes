//! Intent: ferrmes-1ca.2, the same plugins load as in Hermes v1.0.8, with the same errors and log lines. The homes are
//! in `cases.json`. `test-kit/plugin_loader_oracle.py` recorded what Hermes does with them, in `answers.json`.

#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first fault, and so do the functions that it uses"
)]

mod calls;
mod commands;
mod missing_names;
mod stops;

use std::{
    collections::BTreeMap,
    env,
    ffi::{CString, OsStr},
    fs,
    io::{self, Write},
    mem,
    os::unix::{
        ffi::OsStrExt,
        fs::{MetadataExt, PermissionsExt, symlink},
    },
    path::{Path, PathBuf},
    process::Command,
    sync::{LazyLock, Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};

use ferrmes_plugins::{
    Loader, LogLine, Places, PluginError, Plugins, Rules, Settings, Surroundings, Value as Given,
    project_plugins_notice,
};
use ferrmes_program_folder::{Programs, make};
use ferrmes_types::Wtf8;
use ferrmes_yaml::{Yaml, safe_load};
use pretty_assertions::assert_eq;
use pyo3::{
    prelude::*,
    types::{PyDict, PyList},
};
use serde_json::{Value, json};
use tempfile::TempDir;

/// The Python of this process, with the packages for plugins. Each home of the tests uses it, as the profiles will do.
/// One test at a time has it, because they share the log.
static LOADER: LazyLock<Mutex<Loader>> =
    LazyLock::new(|| Mutex::new(start_python(|line| LOG.lock().unwrap().push(line))));

/// The Python of this process, which has only one.
fn start_python(write_log: impl Fn(LogLine) + Send + Sync + 'static) -> Loader {
    // Rust never drops a static, so a temporary folder would stay after each run.
    let place = Path::new(env!("CARGO_TARGET_TMPDIR")).join("loader-program");
    let python = Path::new(env!("CARGO_MANIFEST_DIR")).join("../python-sys/python.sh");
    let output = Command::new(python)
        .args(["-I", "-c", "import sys; print(sys.executable)"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    // Python runs in this process, so its command and ferrmes are only files here.
    let python = PathBuf::from(str::from_utf8(&output.stdout).unwrap().trim_end());
    let programs = Programs {
        ferrmes: &python,
        python: &python,
    };
    let folder = make(&place, programs).unwrap();
    let surroundings = Surroundings {
        command: vec!["hermes".into()],
        home: None,
        log_level: 10,
        taken_commands: ["status", "config", "set-home", "reload-mcp"]
            .map(str::to_owned)
            .into(),
    };
    let rules = |home: &Path| RULES.lock().unwrap().as_ref().unwrap()(home);
    let (sender, receiver) = mpsc::channel();
    // Python takes the thread that starts it for its main thread, and hooks run there. When that one ends, a later thread can
    // get its number, and then Python takes it for the main thread too.
    thread::spawn(move || {
        let loader = Loader::start(&folder, surroundings, rules, write_log).unwrap();
        sender.send(loader.clone()).unwrap();
        loader.run_hooks(|_| {}).unwrap();
    });
    receiver.recv().unwrap()
}

type ReadRules = Box<dyn Fn(&Path) -> Rules + Send>;

/// What the loader gets when it asks for the rules of a home.
static RULES: Mutex<Option<ReadRules>> = Mutex::new(None);

/// Searches the plugins of a home again.
fn discover(
    loader: &Loader,
    home: &Path,
    places: &Places,
    settings: &Settings,
) -> Result<Plugins, PluginError> {
    let rules = Rules {
        places: places.clone(),
        settings: settings.clone(),
    };
    *RULES.lock().unwrap() = Some(Box::new(move |_| rules.clone()));
    let plugins = loader.plugins(home)?;
    plugins.discover(true)?;
    Ok(plugins)
}

/// The log of the process. A plugin writes to it from a thread of its own, so the log cannot belong to one thread.
static LOG: Mutex<Vec<LogLine>> = Mutex::new(Vec::new());

/// The lines since the last call, in the form that the script records: the level, the text and the logger, if it is not that
/// of the loader. Of an error below the text, the script records only the last line.
fn new_log() -> Value {
    let lines = mem::take(&mut *LOG.lock().unwrap());
    let lines = lines.into_iter().map(|line| {
        let texts = [Some(&*line.text), line.details.lines().next_back()];
        let text = texts.into_iter().flatten().collect::<Vec<_>>().join("\n");
        let mut parts = vec![line.level_name, text];
        if line.logger != "hermes_cli.plugins" {
            parts.push(line.logger);
        }
        json!(parts)
    });
    lines.collect()
}

/// Lets the plugins go on that took too long, and waits for their ends, which write the files `ends`. A home that goes away
/// before a plugin saw `go` leaves its thread here. That thread is one of the eight that the process can have, so another
/// test would miss it.
fn let_go_on(home: &Path, ends: &[&str]) {
    fs::write(home.join("go"), "").unwrap();
    let start = Instant::now();
    while !ends.iter().all(|end| home.join(end).exists()) {
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "the late plugin did not go on"
        );
        thread::sleep(Duration::from_millis(10));
    }
}

fn text(name: &str) -> String {
    let file = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/hermes")
        .join(name);
    fs::read_to_string(file).unwrap()
}

fn read(name: &str) -> Value {
    serde_json::from_str(&text(name)).unwrap()
}

/// What Hermes does. Where Hermes sends its user to `hermes pm repair`, ferrmes names a command that it has.
fn saved_answers() -> Value {
    const OF_HERMES: &str = "run hermes pm repair, then";
    let text = text("answers.json");
    assert!(text.contains(OF_HERMES));
    let text = text.replace(
        OF_HERMES,
        "install it again with hermes plugins install --force, then",
    );
    serde_json::from_str(&text).unwrap()
}

type Files = BTreeMap<String, String>;

fn write(folder: &Path, files: &Files) {
    for (path, text) in files {
        // `%FF` in a case is a byte that is no text.
        let bytes = path.split("%FF").collect::<Vec<_>>();
        let bytes: Vec<_> = bytes.iter().map(|part| part.as_bytes()).collect();
        let file = folder.join(OsStr::from_bytes(&bytes.join(&0xFF)));
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }
}

/// A home with these files, and the settings that a gateway would read from it.
fn home(files: &Files, safe_mode: Option<&str>) -> (TempDir, PathBuf, Settings) {
    let place = TempDir::new().unwrap();
    let home = place.path().canonicalize().unwrap().join("home");
    write(&home, files);
    let config = files
        .get("config.yaml")
        .map_or(Yaml::Null, |text| safe_load(text).unwrap());
    (place, home, Settings::new(plugins_of(&config), safe_mode))
}

fn plugins_of(config: &Yaml) -> Yaml {
    config.get("plugins").cloned().unwrap_or(Yaml::Null)
}

/// A program without built-in plugins, and no plugins of a project.
fn nowhere() -> Places {
    let folder = Path::new("/nowhere");
    Places::new(folder, None, None, folder)
}

/// Lets Python find the modules in a folder as long as this value lives.
struct Packages(PathBuf);

impl Packages {
    fn new(folder: PathBuf) -> Self {
        Self::change("append", &folder);
        Self(folder)
    }

    fn change(method: &str, folder: &Path) {
        Python::attach(|python| {
            let path = python.import("sys").unwrap().getattr("path").unwrap();
            path.call_method1(method, (folder.to_str().unwrap(),))
                .unwrap();
            let importlib = python.import("importlib").unwrap();
            importlib.call_method0("invalidate_caches").unwrap();
        });
    }
}

impl Drop for Packages {
    fn drop(&mut self) {
        Self::change("remove", &self.0);
    }
}

/// A text in the form that the script records.
fn plain(text: &Wtf8) -> Value {
    if let Ok(text) = text.as_str() {
        return json!(text);
    }
    let escaped: String = text
        .code_points()
        .map(|one| {
            one.to_char().map_or_else(
                || format!("\\u{:04x}", one.to_u32()),
                |character| character.to_string(),
            )
        })
        .collect();
    json!({ "escaped": escaped })
}

fn typed(value: &Given) -> Value {
    match value {
        Given::Text(text) => plain(text),
        Given::Other { class, text } => json!({"class": class, "text": plain(text)}),
    }
}

fn answer(case: &Value) -> Value {
    let files_of = |name| serde_json::from_value::<Option<Files>>(case[name].clone()).unwrap();
    let variable = |name| {
        let value = case["environment"][name].as_str();
        value.or_else(|| (name == "HERMES_SAFE_MODE").then(|| case["safe_mode"].as_str())?)
    };
    let (place, home, settings) = home(&files_of("files").unwrap(), variable("HERMES_SAFE_MODE"));
    let place = place.path().canonicalize().unwrap();
    // The first thing that a program of Hermes does.
    fs::create_dir_all(&home).unwrap();
    for (path, target) in files_of("links").into_iter().flatten() {
        symlink(target, home.join(path)).unwrap();
    }
    let mut bundled = variable("HERMES_BUNDLED_PLUGINS")
        .map(|path| path.replace("<place>", place.to_str().unwrap()));
    if let Some(files) = files_of("bundled") {
        let folder = place.join("bundled");
        write(&folder, &files);
        bundled.get_or_insert_with(|| folder.to_str().unwrap().to_owned());
    }
    let none = place.join("none");
    fs::create_dir(&none).unwrap();
    let bundled = bundled.map_or(none, PathBuf::from);
    let project = place.join("project");
    write(&project, &files_of("project").unwrap_or_default());
    let asked = variable("HERMES_ENABLE_PROJECT_PLUGINS");
    let places = Places::new(&place, Some(bundled.as_os_str()), asked, &project);
    let closed = case["closed"].as_str().map(|folder| home.join(folder));
    let close = |mode| {
        if let Some(folder) = &closed {
            fs::set_permissions(folder, fs::Permissions::from_mode(mode)).unwrap();
        }
    };
    let loader = LOADER.lock().unwrap();
    let packages = files_of("packages").map(|files| {
        let folder = place.join("packages");
        write(&folder, &files);
        Packages::new(folder)
    });
    new_log();
    close(0);
    let result = discover(&loader, &home, &places, &settings);
    close(0o700);
    drop(packages);
    if case["late"] == true {
        let_go_on(&home, &["done"]);
    }
    let log = new_log();
    drop(loader);
    let ran = fs::read_to_string(home.join("ran")).unwrap_or_default();
    let finish = |answer: Value| {
        let text = answer
            .to_string()
            .replace(home.to_str().unwrap(), "<home>")
            .replace(place.to_str().unwrap(), "<place>");
        serde_json::from_str(&without_homes(&text)).unwrap()
    };
    let plugins = match result {
        Ok(plugins) => plugins,
        Err(PluginError::Python(error)) => {
            let class = Python::attach(|python| error.get_type(python).name().unwrap().to_string());
            return finish(
                json!({"error": class, "log": log, "ran": ran.lines().collect::<Vec<_>>()}),
            );
        }
        Err(error) => unreachable!("{error}"),
    };
    let list = match plugins.list() {
        Ok(list) => list
            .into_iter()
            .map(|plugin| {
                json!({
                    "name": typed(&plugin.name),
                    "key": typed(&plugin.key),
                    "kind": plugin.kind,
                    "version": plugin.version,
                    "description": typed(&plugin.description),
                    "source": plugin.source.as_str(),
                    "enabled": plugin.enabled,
                    "tools": plugin.tools.len(),
                    "hooks": plugin.hooks.len(),
                    "middleware": plugin.middleware.len(),
                    "commands": plugin.commands.len(),
                    "error": plugin.error.as_deref().map(plain),
                })
            })
            .collect(),
        Err(PluginError::Python(error)) => json!(error.to_string()),
        Err(error) => unreachable!("{error}"),
    };
    let hooks = plugins.hooks().unwrap();
    let hooks: Vec<_> = hooks
        .iter()
        .map(|(name, count)| json!([typed(name), count]))
        .collect();
    finish(json!({
        "error": null,
        "plugins": list,
        "hooks": hooks,
        "log": log,
        "ran": ran.lines().collect::<Vec<_>>(),
    }))
}

/// Text of an answer without the parts that are not the same in each run.
fn with_places(answer: &Value, place: &Path) -> Value {
    let text = answer
        .to_string()
        .replace(place.to_str().unwrap(), "<place>");
    serde_json::from_str(&text).unwrap()
}

/// Follows the steps of one life in `lives.json`, as `record_life` of the script does.
fn live(steps: &Value) -> Value {
    let folder = TempDir::new().unwrap();
    let place = folder.path().canonicalize().unwrap();
    let start_of_plugins = include_str!("life.py").to_owned() + START_OF_PLUGINS;
    let loader = LOADER.lock().unwrap();
    let (heard, listener) = Python::attach(|python| {
        let shared = PyDict::new(python);
        let code = CString::new(&*start_of_plugins).unwrap();
        python.run(&code, Some(&shared), None).unwrap();
        let listener = shared.get_item("Listener").unwrap().unwrap().unbind();
        (PyList::empty(python).unbind(), listener)
    });
    let steps = steps.as_array().unwrap().iter().map(|step| {
        change_the_files(&place, step, &start_of_plugins);
        if let Some(home) = step["listen"].as_str() {
            listen(
                &place.join(home),
                &listener,
                &heard,
                step["listeners_fail"] == true,
            );
        }
        let bundled = place.join("bundled");
        let places = Places::new(&place, Some(bundled.as_os_str()), None, &place);
        let safe_mode = step["safe_mode"].as_str().map(str::to_owned);
        *RULES.lock().unwrap() = Some(Box::new(move |home| {
            let config = fs::read_to_string(home.join("config.yaml")).unwrap_or_default();
            Rules {
                places: places.clone(),
                settings: Settings::new(
                    plugins_of(&safe_load(&config).unwrap()),
                    safe_mode.as_deref(),
                ),
            }
        }));
        let mut answer = after_the_step(&loader, &place, step);
        answer["events"] = what_was_heard(&heard);
        answer
    });
    with_places(&steps.collect(), &place)
}

/// Stands after `life.py` before the code of each plugin. The script has the same functions for Hermes.
const START_OF_PLUGINS: &str = r"
def for_the_process(ctx, kind, key, release):
    ctx._add('for_the_process', kind, key, release, persistent=True)


def search_in(home):
    from ferrmes_library import HOME
    from hermes_cli.plugins import discover_plugins
    token = HOME.set(str(home))
    discover_plugins()
    HOME.reset(token)


";

fn change_the_files(place: &Path, step: &Value, start_of_plugins: &str) {
    let texts = |name: &str| -> BTreeMap<String, Option<String>> {
        serde_json::from_value(step[name].clone()).unwrap_or_default()
    };
    for path in step["remove"].as_array().into_iter().flatten() {
        fs::remove_dir_all(place.join(path.as_str().unwrap())).unwrap();
    }
    for (path, target) in texts("links") {
        let link = place.join(path);
        fs::remove_file(&link).ok();
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        if let Some(target) = target {
            symlink(place.join(target), link).unwrap();
        }
    }
    for (name, code) in texts("plugins") {
        let (home, key) = name.split_once('/').unwrap();
        let name = key.rsplit('/').next().unwrap();
        let files = [
            ("plugin.yaml".to_owned(), format!("name: {name}\n")),
            (
                "__init__.py".to_owned(),
                start_of_plugins.to_owned() + &code.unwrap(),
            ),
        ];
        write(&place.join(home).join("plugins").join(key), &files.into());
    }
    let files = texts("files").into_iter();
    write(
        place,
        &files.map(|(path, text)| (path, text.unwrap())).collect(),
    );
}

/// Searches or unloads the plugins, and shows what the home has then.
fn after_the_step(loader: &Loader, place: &Path, step: &Value) -> Value {
    let (action, home) = ["discover", "reload", "unload"]
        .into_iter()
        .find_map(|action| Some((action, place.join(step[action].as_str()?))))
        .unwrap();
    new_log();
    let plugins = loader.plugins(&home).unwrap();
    let result = match action {
        "unload" => plugins
            .unload(step["plugin"].as_str())
            .map(|result| json!(result)),
        _ => plugins.discover(action == "reload").map(|()| Value::Null),
    };
    if let Some(home) = step["goes_on"].as_str() {
        let_go_on(&place.join(home), &["done"]);
    }
    let (result, error) = match result {
        Ok(result) => (result, None),
        Err(PluginError::Python(error)) => (Value::Null, Some(text_of(&error))),
        Err(error) => unreachable!("{error}"),
    };
    let ran = fs::read_to_string(place.join("ran")).unwrap_or_default();
    fs::remove_file(place.join("ran")).ok();
    let list = plugins.list().unwrap();
    let list = list.iter().map(|one| {
        json!([
            one.key.to_string(),
            one.enabled,
            one.error.as_ref().map(ToString::to_string)
        ])
    });
    let hooks = plugins.hooks().unwrap();
    let hooks = hooks
        .iter()
        .map(|(name, count)| json!([name.to_string(), count]));
    json!({
        "error": error,
        "result": result,
        "plugins": list.collect::<Vec<_>>(),
        "hooks": hooks.collect::<Vec<_>>(),
        "log": new_log(),
        "ran": ran.lines().collect::<Vec<_>>(),
        "modules": modules_in(place),
    })
}

/// The class and the text of an error, as the script writes them.
fn text_of(error: &PyErr) -> String {
    Python::attach(|python| {
        let class = error.get_type(python).name().unwrap().to_string();
        format!("{class}: {}", error.value(python))
    })
}

/// Tells `heard` what the manager of a home loads from now on.
fn listen(home: &Path, listener: &Py<PyAny>, heard: &Py<PyList>, fails: bool) {
    Python::attach(|python| {
        let module = python.import("ferrmes_plugin_manager").unwrap();
        let function = module.getattr("get_plugin_manager").unwrap();
        let manager = module.call_method1("with_home", (home, function)).unwrap();
        for (method, event) in [
            ("on_plugin_loaded", "loaded"),
            ("on_plugins_reloaded", "reloaded"),
        ] {
            let listener = listener.call1(python, (event, heard, fails)).unwrap();
            manager.call_method1(method, (listener,)).unwrap();
        }
    });
}

fn what_was_heard(heard: &Py<PyList>) -> Value {
    Python::attach(|python| {
        let json = python.import("json").unwrap();
        let text = json.call_method1("dumps", (heard,)).unwrap();
        heard.call_method0(python, "clear").unwrap();
        serde_json::from_str(text.extract().unwrap()).unwrap()
    })
}

/// Without the part of the names of modules that comes from the path of the home. Hermes had a new process for each case.
/// Here another home can have the short name of a module already.
fn without_homes(text: &str) -> String {
    let mut parts = text.split("__home_");
    let first = parts.next().unwrap().to_owned();
    parts.fold(first, |text, part| text + &part[12..])
}

/// The modules of plugins in this folder.
fn modules_in(place: &Path) -> Vec<String> {
    let modules = Python::attach(|python| {
        let modules = python.import("sys").unwrap().getattr("modules").unwrap();
        let modules = modules.cast_into::<PyDict>().unwrap();
        let modules = modules.iter().filter_map(|(name, module)| {
            let file: PathBuf = module.getattr("__file__").ok()?.extract().ok()?;
            let name: String = name.extract().unwrap();
            let is_mine = name.starts_with("hermes_plugins.") && file.starts_with(place);
            is_mine.then(|| without_homes(&name))
        });
        modules.collect::<Vec<_>>()
    });
    let mut modules = modules;
    modules.sort();
    modules
}

/// Intent: ferrmes-1ca.2 and ferrmes-1ca.2.1. The plugins of a running gateway load again, unload and belong to their home
/// as in Hermes, also after a failure, and what listens hears the same.
#[test]
fn plugins_come_and_go_as_in_hermes() {
    let lives = read("lives.json");
    let answers = saved_answers();
    let lives = lives.as_object().unwrap();
    assert_eq!(lives.len(), answers["lives"].as_object().unwrap().len());
    for (name, steps) in lives {
        assert_eq!(live(steps), answers["lives"][name], "{name}");
    }
}

/// The caller of ferrmes gets an error in place of the plugins.
mod brand_oracle {
    include!("../../../../tests/common/mod.rs");
}

fn of_hermes(answer: &Value) -> Value {
    let mut answer = brand_oracle::apply_json(answer.clone());
    if answer["error"] != Value::Null {
        let answer = answer.as_object_mut().unwrap();
        answer.remove("plugins");
        answer.remove("hooks");
    }
    answer
}

#[test]
fn plugins_load_as_in_hermes() {
    let cases = read("cases.json");
    let answers = saved_answers();
    let cases = cases.as_object().unwrap();
    assert_eq!(cases.len(), answers["cases"].as_object().unwrap().len());
    for (name, case) in cases {
        assert_eq!(answer(case), of_hermes(&answers["cases"][name]), "{name}");
    }
}

/// Intent: `test_project_plugin_rce_bypass.py` of Hermes, only a word that turns something on lets the code of a project run.
#[test]
fn a_word_turns_the_plugins_of_a_project_on_as_in_hermes() {
    let mine = [(
        "plugins/mine/plugin.yaml".to_owned(),
        "name: mine".to_owned(),
    )]
    .into();
    let (place, home, _) = home(&mine, None);
    let project = place.path().join("project");
    write(&project.join(".hermes"), &mine);
    let settings = Settings::new(Yaml::Null, None);
    let loader = LOADER.lock().unwrap();
    let words = saved_answers()["words"].take();
    for answer in words.as_array().unwrap() {
        let places = Places::new(&home, None, answer[0].as_str(), &project);
        // The later copy of a plugin wins, so the last source is the one that Hermes takes.
        let plugins = discover(&loader, &home, &places, &settings).unwrap();
        let list = plugins.list().unwrap();
        let [plugin] = list.as_slice() else {
            unreachable!("{list:?}")
        };
        assert_eq!(
            json!(plugin.source.as_str()),
            *answer[1].as_array().unwrap().last().unwrap(),
            "{answer}"
        );
    }
}

/// Intent: `test_project_plugins_warning.py` of Hermes, a gateway says that it does not load the plugins of a project.
#[test]
fn a_gateway_names_the_plugins_of_a_project_as_in_hermes() {
    let folder = TempDir::new().unwrap();
    let place = folder.path().canonicalize().unwrap();
    let plugins = |folder: &str| place.join(folder).join(".hermes/plugins");
    for folder in [
        "full/.hermes/plugins/mine",
        "empty/.hermes/plugins",
        "file/.hermes",
        "closed/.hermes/plugins/mine",
    ] {
        fs::create_dir_all(place.join(folder)).unwrap();
    }
    fs::write(plugins("file"), "").unwrap();
    fs::set_permissions(plugins("closed"), fs::Permissions::from_mode(0o000)).unwrap();
    let notices = saved_answers()["notices"].take();
    let answers: Vec<_> = notices
        .as_array()
        .unwrap()
        .iter()
        .map(|answer| {
            let folder = answer[0].as_str().unwrap();
            let notice = project_plugins_notice(answer[1].as_str(), &place.join(folder));
            let notice = notice.map(|notice| {
                notice
                    .to_string()
                    .replace(place.to_str().unwrap(), "<place>")
            });
            json!([folder, answer[1], notice])
        })
        .collect();
    fs::set_permissions(plugins("closed"), fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(json!(answers), brand_oracle::apply_json(notices));
}

/// Intent: the plan for this part, "a failing plugin beside a good one". `logging` of Python ignores a stderr that fails, so
/// a line that is not possible in the log stops no plugin then. The cases have such lines before a good plugin.
#[test]
fn a_stderr_that_fails_does_not_stop_the_loader() {
    let (reader, stderr) = io::pipe().unwrap();
    drop(reader);
    let output = Command::new(env::current_exe().unwrap())
        .args(["--exact", "plugins_load_as_in_hermes", "--nocapture"])
        .stderr(stderr)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && text.contains("1 passed"),
        "{text}"
    );
}

/// Intent: the review of the plugin base, a system that gives no new thread. The plugin that needs one fails, and the search
/// goes on with the next one. The search at the start of the program has a thread too, and a later one finds the plugins.
#[test]
fn plugins_without_a_new_thread_fail_as_in_hermes() {
    // The limit is for the whole process, so the test has one of its own.
    const ALONE: &str = "FERRMES_TEST_NO_THREADS";
    if env::var_os(ALONE).is_some() {
        return compare_without_threads();
    }
    let output = Command::new(env::current_exe().unwrap())
        .args(["--exact", "plugins_without_a_new_thread_fail_as_in_hermes"])
        .env(ALONE, "1")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && text.contains("1 passed"),
        "{output:?}"
    );
}

fn compare_without_threads() {
    let limit = |count| {
        format!(
            "import resource\n_, most = resource.getrlimit(resource.RLIMIT_NPROC)\n\
             resource.setrlimit(resource.RLIMIT_NPROC, ({count}, most))\n"
        )
    };
    let config = "plugins: {enabled: [first, second, third]}\n";
    let mut files = Files::from([("config.yaml".to_owned(), config.to_owned())]);
    for (name, start) in [
        ("first", limit("0")),
        ("second", String::new()),
        ("third", String::new()),
    ] {
        let code = format!("{start}def register(ctx):\n    pass\n");
        files.insert(
            format!("plugins/{name}/plugin.yaml"),
            format!("name: {name}\n"),
        );
        files.insert(format!("plugins/{name}/__init__.py"), code);
    }
    let (folder, home, settings) = home(&files, None);
    if folder.path().metadata().unwrap().uid() == 0 {
        // Root has no limit.
        return;
    }
    let place = folder.path().canonicalize().unwrap();
    let none = place.join("none");
    fs::create_dir(&none).unwrap();
    let places = Places::new(&place, Some(none.as_os_str()), None, &place);
    let loader = LOADER.lock().unwrap();
    *RULES.lock().unwrap() = Some(Box::new(move |_| Rules {
        places: places.clone(),
        settings: settings.clone(),
    }));
    let plugins = loader.plugins(&home).unwrap();
    let run = |code| {
        let code = CString::new(code).unwrap();
        Python::attach(|python| python.run(&code, None, None)).unwrap();
    };
    new_log();
    run(limit("0"));
    loader.discover_in_background(&plugins);
    run(limit("most"));
    let search = new_log();
    plugins.discover(false).unwrap();
    let list = plugins.list().unwrap();
    let list = list.iter().map(|plugin| {
        let error = plugin.error.as_deref().map(plain);
        json!([typed(&plugin.key), plugin.enabled, error])
    });
    let found = json!({"search": search, "plugins": list.collect::<Vec<_>>(), "log": new_log()});
    let expected = &saved_answers()["no_threads"];
    assert_eq!(with_places(&found, &place), *expected);
}

/// Intent: `test_plugin_home_moved.py` of Hermes. No plugin runs for a profile whose name leads to another folder now.
#[test]
fn a_profile_that_moved_loads_as_in_hermes() {
    let folder = TempDir::new().unwrap();
    let place = folder.path().canonicalize().unwrap();
    let profiles = place.join("root/profiles");
    fs::create_dir_all(&profiles).unwrap();
    let ran = place.join("ran");
    let homes = [
        ("old", place.join("old")),
        ("other", place.join("other")),
        ("first", place.join("first")),
        ("second", place.join("second")),
        ("plain", profiles.join("plain")),
        ("here", place.join("here/.hermes")),
        ("there", place.join("there/.hermes")),
    ];
    for (name, home) in &homes {
        let code = format!(
            "from pathlib import Path\nfrom hermes_constants import get_hermes_home\n\n\ndef register(ctx):\n    \
             Path({ran:?}).write_text(str(get_hermes_home()))\n"
        );
        for (path, text) in plugin(name, &code) {
            let file = home.join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        }
    }
    let config = format!(
        "plugins: {{enabled: [{}]}}",
        homes.map(|(name, _)| name).join(", ")
    );
    let settings = Settings::new(plugins_of(&safe_load(&config).unwrap()), None);
    let mut answers = Vec::new();
    let mut load = |step: &str, home: &Path| {
        let result = discover(&LOADER.lock().unwrap(), home, &nowhere(), &settings);
        let answer = match result {
            Ok(plugins) => {
                let list = plugins.list().unwrap();
                let on = list.iter().filter(|plugin| plugin.enabled);
                json!(on.map(|plugin| plugin.name.to_string()).collect::<Vec<_>>())
            }
            Err(PluginError::Python(error)) => json!(error.to_string()),
            Err(error) => unreachable!("{error}"),
        };
        let home = fs::read_to_string(&ran).ok();
        if home.is_some() {
            fs::remove_file(&ran).unwrap();
        }
        answers.push(json!([step, answer, home]));
    };
    let link = profiles.join("ops");
    let lead_to = |name: &str| {
        if link.is_symlink() {
            fs::remove_file(&link).unwrap();
        }
        symlink(place.join(name), &link).unwrap();
    };

    lead_to("old");
    load("a link", &link);
    lead_to("other");
    load("the link leads to another home", &link);
    load("that other home", &place.join("other"));
    lead_to("old");
    load("the link leads back", &link);
    fs::rename(&link, profiles.join("ops2")).unwrap();
    load("the link has a new name", &link);
    fs::remove_file(profiles.join("ops2")).unwrap();
    load("the link is gone", &link);
    fs::rename(place.join("old"), place.join("older")).unwrap();
    load("the home is gone", &place.join("old"));
    load("a home that never was", &place.join("none-yet"));

    let (known, new) = (profiles.join("known"), profiles.join("new"));
    symlink(place.join("second"), &known).unwrap();
    load("another profile", &known);
    symlink(place.join("first"), &new).unwrap();
    load("a new link", &new);
    fs::remove_file(&new).unwrap();
    fs::remove_file(&known).unwrap();
    symlink(place.join("first"), &known).unwrap();
    load("the only link is the name of another profile", &new);

    let plain = profiles.join("plain");
    load("a folder", &plain);
    fs::rename(&plain, place.join("plain")).unwrap();
    symlink(place.join("other"), &plain).unwrap();
    load("a link in the place of the folder", &plain);

    let before = env::current_dir().unwrap();
    for folder in ["here", "there"] {
        env::set_current_dir(place.join(folder)).unwrap();
        load(
            &format!("a relative name from the folder {folder}"),
            Path::new(".hermes"),
        );
    }
    env::set_current_dir(before).unwrap();

    let answers = json!(answers)
        .to_string()
        .replace(place.to_str().unwrap(), "<place>")
        // The name of a class has its module in Rust.
        .replace("ferrmes_plugin_manager.PluginHomeMoved", "PluginHomeMoved");
    let answers: Value = serde_json::from_str(&answers).unwrap();
    assert_eq!(answers, saved_answers()["moves"]);
}

/// Ticket ferrmes-1ca.10.1: each profile loads only its own hooks, with its first event. The events of later tickets go
/// the same way, so this test sends some of them.
#[test]
fn each_profile_has_its_own_hooks() {
    let case = read("profile_hooks.json");
    let place = TempDir::new().unwrap();
    let place = place.path().canonicalize().unwrap();
    for (home, files) in case["homes"].as_object().unwrap() {
        let home = place.join(home);
        fs::create_dir(&home).unwrap();
        for (path, text) in files.as_object().unwrap() {
            let file = home.join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text.as_str().unwrap()).unwrap();
        }
    }
    for (name, home) in case["names"].as_object().unwrap() {
        symlink(place.join(home.as_str().unwrap()), place.join(name)).unwrap();
    }
    let loader = LOADER.lock().unwrap();
    let mut answers = Vec::new();
    for step in case["events"].as_array().unwrap() {
        let ran = place.join("ran");
        fs::write(&ran, "").unwrap();
        let home = place.join(step[0].as_str().unwrap());
        let context = step[2].as_object().unwrap();
        let sent = loader.send_to_hooks(&home, step[1].as_str().unwrap(), context);
        assert!(sent.unwrap());
        answers.push(
            fs::read_to_string(ran)
                .unwrap()
                .lines()
                .map(str::to_owned)
                .collect::<Vec<_>>(),
        );
    }
    assert_eq!(json!(answers), saved_answers()["hooks"]);
}

/// Intent: the plan for this part, "a failing plugin beside a good one". The name of a hook can have code of the plugin,
/// which Python runs while it registers, compares, removes or forgets the hook. Such code cannot stop the loader, and a hook that comes when
/// the time is over is not kept.
#[test]
fn the_name_of_a_hook_cannot_stop_the_loader() {
    let code = |free_looks: u8, end: &str| {
        format!(
            "import time\nfrom hermes_constants import get_hermes_home\n\n\nclass Slow(str):\n    free_looks = \
             {free_looks}\n\n    def __hash__(self):\n        self.free_looks -= 1\n        end = \
             time.monotonic() + 30\n        while self.free_looks < 0 and not self.go.exists() and \
             time.monotonic() < end:\n            time.sleep(0.01)\n        return \
             super().__hash__()\n\n\ndef register(ctx):\n    name = Slow('post_tool_call')\n    name.go = \
             get_hermes_home() / 'go'\n    ctx.register_hook(name, print)\n    {end}\n"
        )
    };
    let late = code(0, "(get_hermes_home() / 'done').touch()");
    let mut files: BTreeMap<_, _> = plugin("a_late", &late).into();
    files.extend(plugin("b_registers", &code(2, "pass")));
    files.extend(plugin("c_fails", &code(2, "raise ValueError('broken')")));
    let good = "def register(ctx):\n    ctx.register_hook('post_tool_call', print)\n";
    files.extend(plugin("d_good", good));
    // The comparison of `Last` removes it and adds another hook, so the loader looks at the hooks again. The end of `Last`
    // waits, and it comes when the loader drops its first list of the hooks.
    let ends = "import time\nfrom hermes_constants import get_hermes_home\n\n\nclass Last:\n    def \
                __hash__(self):\n        return hash('a_hook')\n\n    def __eq__(self, other):\n        \
                self.handles.pop().dispose()\n        self.ctx.register_hook('post_tool_call', print)\n        \
                return False\n\n    def __del__(self):\n        end = time.monotonic() + 30\n        while not \
                self.go.exists() and time.monotonic() < end:\n            time.sleep(0.01)\n\n\ndef \
                register(ctx):\n    last = Last()\n    last.ctx, last.go, last.handles = ctx, \
                get_hermes_home() / 'go', []\n    last.handles.append(ctx.register_hook(last, print))\n    del \
                last\n    ctx.register_hook('a_hook', print)\n    (get_hermes_home() / 'e_done').touch()\n";
    files.extend(plugin("e_ends", ends));
    // `Watch` sees each look at the hooks. At the second one, nothing may keep `Gone` any more.
    let watches = "import weakref\n\n\nclass Gone:\n    def __hash__(self):\n        return hash('a_hook')\n\n    def \
                   __eq__(self, other):\n        self.handles.pop().dispose()\n        return False\n\n\nclass \
                   Watch(Gone):\n    __hash__ = Gone.__hash__\n\n    def __eq__(self, other):\n        \
                   self.looks.append(self.gone() is None)\n        return False\n\n\ndef register(ctx):\n    gone, \
                   watch = Gone(), Watch()\n    gone.handles = [ctx.register_hook(gone, print)]\n    watch.gone, \
                   watch.looks = weakref.ref(gone), []\n    del gone\n    name = ctx.register_hook(watch, print)\n    \
                   watch.looks.clear()\n    ctx.register_hook('a_hook', print).dispose()\n    name.dispose()\n    \
                   assert watch.looks == [False, True], watch.looks\n";
    files.extend(plugin("f_watches", watches));
    files.insert(
        "config.yaml".into(),
        "plugins: {enabled: [a_late, b_registers, c_fails, d_good, e_ends, f_watches], load_timeout_seconds: 2}"
            .into(),
    );
    let (_place, home, settings) = home(&files, None);
    let loader = LOADER.lock().unwrap();
    let start = Instant::now();
    let plugins = discover(&loader, &home, &nowhere(), &settings).unwrap();
    // A name that stops the loader does so for 30 seconds.
    assert!(start.elapsed() < Duration::from_secs(20));
    let list = plugins.list().unwrap();
    let errors: Vec<_> = list
        .iter()
        .map(|plugin| plugin.error.as_ref().map(ToString::to_string))
        .collect();
    let late = "load timed out after 2s (import + register() never returned)";
    let errors: Vec<_> = errors.iter().map(Option::as_deref).collect();
    assert_eq!(
        errors,
        [Some(late), None, Some("broken"), None, Some(late), None]
    );
    let_go_on(&home, &["done", "e_done"]);
    let hooks = [(Given::Text("post_tool_call".into()), 2)];
    assert_eq!(plugins.hooks().unwrap(), hooks);
}

/// Intent: the plan for this part, "loads only enabled plugins". The plugin that the settings let in is the one that loads,
/// also when its file changes between two looks: this file has another name after the first reader.
#[test]
fn the_settings_judge_the_manifest_that_loads() {
    let code = "def register(ctx):\n    raise ValueError(ctx.manifest.name)\n";
    let mut files: BTreeMap<_, _> = plugin("changes", code).into();
    files.insert("config.yaml".into(), "plugins: {enabled: [second]}".into());
    let (_place, home, settings) = home(&files, None);
    let file = home.join("plugins/changes/plugin.yaml");
    let next = home.join("next.yaml");
    fs::write(&next, "name: second\n").unwrap();
    fs::remove_file(&file).unwrap();
    assert!(
        Command::new("mkfifo")
            .arg(&file)
            .status()
            .unwrap()
            .success()
    );
    thread::spawn(move || {
        // It waits here for the first reader.
        let mut pipe = fs::File::create(&file).unwrap();
        fs::rename(&next, &file).unwrap();
        pipe.write_all(b"name: first\n").unwrap();
    });
    let loader = LOADER.lock().unwrap();
    let plugins = discover(&loader, &home, &nowhere(), &settings).unwrap();
    let list = plugins.list().unwrap();
    let found: Vec<_> = list
        .iter()
        .map(|plugin| {
            (
                plugin.name.to_string(),
                plugin.error.as_ref().unwrap().to_string(),
            )
        })
        .collect();
    let error = "not enabled in config (run `hermes plugins enable first` to activate)";
    assert_eq!(found, [("first".to_owned(), error.to_owned())]);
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
    let names = saved_answers()["context"].clone();
    let names: Vec<String> = serde_json::from_value(names).unwrap();
    let works = [
        "_abandon_load",
        "_load_abandoned",
        "_segments",
        "get_config",
        "has_capability",
        "has_plugin",
        "inventory",
        "manifest",
        "on_unload",
        "plugin_id",
        "profile_name",
        "register_command",
        "register_hook",
        "register_middleware",
        "set_config",
    ];
    let code = format!(
        "from ferrmes_library import MissingName\n\n\ndef register(ctx):\n    works = []\n    for name in \
         {names:?}:\n        try:\n            getattr(ctx, name, None)\n            works.append(name)\n        \
         except MissingName as error:\n            assert f'PluginContext.{{name}} of Hermes v1.0.8' in \
         str(error)\n    assert works == {works:?}, works\n    ctx.register_tool\n",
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
        let plugins = discover(&LOADER.lock().unwrap(), &home, &nowhere(), &settings).unwrap();
        let list = plugins.list().unwrap();
        let errors = list
            .iter()
            .map(|plugin| plugin.error.as_ref().unwrap().to_string());
        errors.collect::<Vec<_>>()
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

/// Intent: the plan for this part, "a name that needs a later step keeps the error `MissingName`". Hermes adds the skills and
/// the MCP servers of a package for it, and the tools of a built-in platform before the platform runs.
#[test]
fn what_hermes_registers_for_a_plugin_is_missing_with_its_name() {
    let text = |path: &str, text: &str| (path.to_owned(), text.to_owned());
    let package = |name: &str| {
        let schema = "https://agent-plugins.org/schemas/1.0.0/plugin.schema.json";
        let file = json!({"$schema": schema, "name": name});
        text(&format!("plugins/{name}/plugin.json"), &file.to_string())
    };
    let servers = json!({
        "$schema": "https://agent-plugins.org/schemas/1.0.0/mcp.schema.json",
        "mcpServers": {"near": {"type": "stdio", "command": "python"}},
    });
    let files = [
        text("config.yaml", "plugins: {enabled: [server, skill]}"),
        package("server"),
        text("plugins/server/mcp.json", &servers.to_string()),
        package("skill"),
        text(
            "plugins/skill/skills/one/SKILL.md",
            "---\nname: one\ndescription: A skill\n---\nText\n",
        ),
    ];
    let platform = [
        text(
            "platforms/chat/plugin.yaml",
            "name: chat-platform\nkind: platform\nprovides_tools: [send, read]\n",
        ),
        text("platforms/chat/__init__.py", ""),
        text(
            "platforms/chat/tools.py",
            "def register_tools(ctx):\n    ctx.register_tool('send')\n",
        ),
    ];
    let (place, home, settings) = home(&files.into(), None);
    let bundled = place.path().join("bundled");
    write(&bundled, &platform.into());
    let places = Places::new(&home, Some(bundled.as_os_str()), None, &home);
    let loader = LOADER.lock().unwrap();
    new_log();
    let plugins = discover(&loader, &home, &places, &settings).unwrap();
    let missing =
        |name: &str| format!("ferrmes does not have hermes_cli.{name} of Hermes v1.0.8 yet.");
    let tool = missing("plugins_context.PluginContext.register_tool");
    let server = missing("plugins.PluginManager.get_portable_mcp_servers");
    let skill = missing("plugins_context.PluginContext.register_skill");
    let list = plugins.list().unwrap();
    let list: Vec<_> = list
        .iter()
        .map(|plugin| {
            let error = plugin.error.as_ref().map(ToString::to_string);
            (plugin.key.to_string(), plugin.enabled, error)
        })
        .collect();
    assert_eq!(
        list,
        [
            ("platforms/chat".to_owned(), true, None),
            ("server".to_owned(), false, Some(server.clone())),
            ("skill".to_owned(), false, Some(skill.clone())),
        ]
    );
    let platform = format!(
        "Plugin 'platforms/chat': client-tool pre-registration failed before registering any of its 2 declared \
         tool(s) ({tool}). The remainder will be missing from CLI/TUI sessions."
    );
    let mut log = new_log();
    let lines = log.as_array_mut().unwrap();
    lines.retain(|line| line[0] != "DEBUG");
    assert_eq!(
        log,
        json!([
            ["WARNING", platform],
            [
                "WARNING",
                format!("Agent Plugin 'server' disabled: {server}")
            ],
            ["WARNING", format!("Agent Plugin 'skill' disabled: {skill}")],
            ["INFO", "Plugin discovery complete: 3 found, 1 enabled"],
        ])
    );
}

/// Intent: the plan for the plugin base: the rights of a plugin wait for another yes of the owner. A right in the settings
/// gives an error, and not the answer "no". Here the home has no `config.yaml`, because the right can come from the
/// administrator or from a good copy. `tests/gateway/plugins.rs` has the right in each of these places.
#[test]
fn a_right_in_the_settings_stops_the_question_for_it() {
    let code = "def register(ctx):\n    ctx.has_capability('tools.override')\n";
    let error = "ferrmes does not have hermes_cli.plugins_context.PluginContext.has_capability of Hermes v1.0.8 yet. \
                 The settings give this plugin a right, and ferrmes has no rights of plugins.";
    let (_place, home, _) = home(&plugin("one", code).into(), None);
    for (entry, is_a_right) in [
        ("{granted_capabilities: [tools.override]}", true),
        ("{granted_capabilities: [' tools.override ']}", true),
        ("{granted_capabilities: [another]}", false),
        ("{granted_capabilities: tools.override}", false),
        // The older form of the same right.
        ("{allow_tool_override: true}", true),
        ("{allow_tool_override: false}", false),
    ] {
        let config = format!("plugins: {{enabled: [one], entries: {{one: {entry}}}}}");
        let settings = Settings::new(plugins_of(&safe_load(&config).unwrap()), None);
        let plugins = discover(&LOADER.lock().unwrap(), &home, &nowhere(), &settings).unwrap();
        let found = plugins.list().unwrap()[0]
            .error
            .as_ref()
            .map(ToString::to_string);
        assert_eq!(found, is_a_right.then(|| error.to_owned()), "{entry}");
    }
}

/// Intent: `test_force_reload_of_one_profile_does_not_orphan_another` of Hermes, and `_directory_module_name`: two homes
/// with a plugin of the same name keep their own code and data in one Python.
#[test]
fn two_homes_have_their_own_plugin_of_the_same_name() {
    // The first home of a process gets the short name, so no other test can have this plugin.
    const NAME: &str = "in_two_homes";
    let load = |word: &str| {
        let code = format!(
            "from hermes_constants import get_hermes_home\n\nWORD = {word:?}\n\n\ndef register(ctx):\n    \
             (get_hermes_home() / 'word').write_text(f'{{WORD}} {{__name__}}')\n"
        );
        let mut files: BTreeMap<_, _> = plugin(NAME, &code).into();
        files.insert(
            "config.yaml".into(),
            format!("plugins: {{enabled: [{NAME}]}}"),
        );
        let (place, home, settings) = home(&files, None);
        discover(&LOADER.lock().unwrap(), &home, &nowhere(), &settings).unwrap();
        let word = fs::read_to_string(home.join("word")).unwrap();
        (place, word)
    };
    let (_one, one) = load("one");
    let (_other, other) = load("other");
    let short = format!("hermes_plugins.{NAME}");
    assert_eq!(one, format!("one {short}"));
    let (word, name) = other.split_once(' ').unwrap();
    assert_eq!(word, "other");
    assert!(name.starts_with(&format!("{short}__home_")), "{name}");
    let words = Python::attach(|python| {
        let modules = python.import("sys").unwrap().getattr("modules").unwrap();
        [&short, name].map(|name| {
            let module = modules.get_item(name).unwrap();
            module.getattr("WORD").unwrap().extract::<String>().unwrap()
        })
    });
    assert_eq!(words, ["one", "other"]);
}
