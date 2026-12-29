//! Intent: ferrmes-1ca.23.1 and ferrmes-mma.20 point 5. Discovery warns about missing Hermes names but still loads the plugin.

use std::path::{Path, PathBuf};

use pyo3::prelude::*;

use super::{
    BTreeMap, Files, LOADER, Packages, Places, Value, discover, fs, home, json, new_log, nowhere,
    read, text, write,
};

type Finding = (PathBuf, usize, Option<String>, String);

const CANNOT_LOAD: &str =
    "If this runs while loading and the error escapes, the plugin will not load.";
const CAUGHT: &str =
    "A try block can catch this failure; the plugin can load with reduced features.";

/// What the next version of the plugin has below the first one.
const NEXT_VERSION: &str = concat!(
    "    context.register_tool('calendar', None, None, LocalCalendar)\n",
    "    def late(context):\n",
    "        context.register_tool('local')\n",
    "def inspect_calendar(module):\n",
    "    return importlib.import_module(module)\n",
    "importlib.import_module('hermes_cli.calendar_api')\n",
    "from hermes_cli.config import load_config\n",
    "from gateway.run import *\n",
    "try:\n",
    "    from hermes_cli.config import no_calendar_helper\n",
    "except ModuleNotFoundError:\n",
    "    pass\n",
    "def unrelated(service):\n",
    "    service.register_tool('calendar')\n",
);

/// The findings, and the lines that a user sees of them.
fn check(source: &Path) -> (Vec<Finding>, Vec<String>) {
    let _python = LOADER.lock().unwrap();
    Python::attach(|python| {
        let module = python.import("ferrmes_missing_names")?;
        let findings = module
            .call_method1("check_missing_names", (source,))?
            .extract()?;
        let lines = module.call_method1("missing_names", (source,))?.extract()?;
        Ok::<_, PyErr>((findings, lines))
    })
    .unwrap()
}

#[test]
fn a_staged_plugin_is_checked_without_running_it() {
    let place = tempfile::tempdir().unwrap();
    let staged = place.path().join("plugins/browser/browser_use");
    let files = BTreeMap::from([
        (
            "__init__.py".into(),
            concat!(
                "from pathlib import Path\n",
                "from typing import TYPE_CHECKING as CHECK\n",
                "import importlib.util\n",
                "import requests, gateway.run\n",
                "from .provider import LocalCalendar\n",
                "from plugins.browser.browser_use.provider import BrowserUseBrowserProvider\n",
                "from hermes_cli.config import get_config_path\n",
                "if CHECK:\n",
                "    from run_agent import AIAgent\n",
                "Path(__file__).with_name('ran').touch()\n",
                "def register(context):\n",
                "    context.register_hook('pre_tool_call', LocalCalendar)\n",
            )
            .into(),
        ),
        (
            "provider.py".into(),
            "class LocalCalendar:\n    pass\nclass BrowserUseBrowserProvider(LocalCalendar):\n    pass\n".into(),
        ),
    ]);
    write(&staged, &files);
    assert_eq!(check(&staged), (vec![], vec![]));
    assert!(!staged.join("ran").exists());

    // Compare the next version before it replaces the installed one. No update command is needed for this contract.
    let code = format!("{}{}", files["__init__.py"], NEXT_VERSION);
    fs::write(staged.join("__init__.py"), code).unwrap();
    let provider = format!(
        "{}from hermes_cli.config import load_config\n",
        files["provider.py"]
    );
    fs::write(staged.join("provider.py"), provider).unwrap();
    let (found, lines) = check(&staged);
    let where_and_what: Vec<_> = found
        .iter()
        .map(|(file, line, name, _)| (file.as_path(), *line, name.as_deref()))
        .collect();
    let init = Path::new("__init__.py");
    assert_eq!(
        where_and_what,
        [
            (
                init,
                13,
                Some("hermes_cli.plugins_context.PluginContext.register_tool")
            ),
            (init, 17, None),
            (init, 18, Some("hermes_cli.calendar_api")),
            (init, 19, Some("hermes_cli.config.load_config")),
            (init, 20, Some("gateway.run.*")),
            (init, 22, Some("hermes_cli.config.no_calendar_helper")),
            (
                Path::new("provider.py"),
                5,
                Some("hermes_cli.config.load_config")
            ),
        ]
    );
    assert_eq!(
        lines[1..],
        [
            "__init__.py:17: Module name is computed; ferrmes cannot check it.".to_owned(),
            format!(
                "__init__.py:18: Hermes v1.0.8 does not have the module hermes_cli.calendar_api either. {CANNOT_LOAD}"
            ),
            format!(
                "__init__.py:19, provider.py:5: ferrmes does not have hermes_cli.config.load_config of Hermes v1.0.8 yet. {CANNOT_LOAD}"
            ),
            format!(
                "__init__.py:20: ferrmes does not have gateway.run.* of Hermes v1.0.8 yet. {CANNOT_LOAD}"
            ),
            format!(
                "__init__.py:22: Hermes v1.0.8 does not have the name hermes_cli.config.no_calendar_helper either. {CANNOT_LOAD}"
            ),
        ]
    );
    assert!(!staged.join("ran").exists());
}

/// The message for a comment such as `# missing tools.registry.registry` behind a line of a plugin.
fn message(comment: &str) -> Option<String> {
    let whole = |name: &str| match name.strip_prefix("ctx.") {
        Some(name) => format!("hermes_cli.plugins_context.PluginContext.{name}"),
        None => name.to_owned(),
    };
    let missing = |name: &str, effect: &str| {
        let name = whole(name);
        Some(format!(
            "ferrmes does not have {name} of Hermes v1.0.8 yet. {effect}"
        ))
    };
    if comment == "computed" {
        return Some("Module name is computed; ferrmes cannot check it.".into());
    }
    if let Some(name) = comment.strip_prefix("missing ") {
        return missing(name, CANNOT_LOAD);
    }
    if let Some(name) = comment.strip_prefix("caught ") {
        return missing(name, CAUGHT);
    }
    let name = comment.strip_prefix("not in Hermes ")?;
    Some(format!(
        "Hermes v1.0.8 does not have the name {name} either. {CANNOT_LOAD}"
    ))
}

/// Intent: ferrmes-1ca.23, "The check names each missing name, and no name that the library has." The plugins are in
/// `missing_names_cases.txt`. A comment there stands behind each line with a message, and the other lines get none.
#[test]
fn each_use_of_a_missing_name_is_found_and_no_other_name() {
    let cases = text("missing_names_cases.txt");
    for case in cases.split("=== ").skip(1) {
        let (title, files) = case.split_once('\n').unwrap();
        let files: Files = files
            .split("--- ")
            .skip(1)
            .map(|file| file.split_once('\n').unwrap())
            .map(|(name, code)| (name.to_owned(), code.to_owned()))
            .collect();
        let mut expected = Vec::new();
        for (name, code) in &files {
            for (number, line) in (1..).zip(code.lines()) {
                if let Some((_, comment)) = line.split_once("  # ") {
                    let message = message(comment).expect(line);
                    expected.push((PathBuf::from(name), number, message));
                }
            }
        }
        let place = tempfile::tempdir().unwrap();
        let plugin = place.path().join("events");
        write(&plugin, &files);
        let mut found: Vec<_> = check(&plugin)
            .0
            .into_iter()
            .map(|(file, line, _, message)| (file, line, message))
            .collect();
        expected.sort();
        found.sort();
        assert_eq!(found, expected, "{title}");
    }
}

/// Intent: ferrmes-1ca.23, the check runs each time a plugin loads. An entry point can name any function of its package.
#[test]
fn a_python_package_is_checked_from_its_entry_point() {
    let config = "plugins: {enabled: [calendar, events]}".to_owned();
    let (place, home, settings) = home(&BTreeMap::from([("config.yaml".into(), config)]), None);
    let packages = [
        (
            "agenda-1.0.dist-info/METADATA",
            "Metadata-Version: 2.1\nName: agenda\nVersion: 1.0\n",
        ),
        (
            "agenda-1.0.dist-info/entry_points.txt",
            "[hermes_agent.plugins]\ncalendar = agenda.calendar.plugin:start\nevents = agenda_events\n",
        ),
        ("agenda/__init__.py", ""),
        ("agenda/calendar/__init__.py", ""),
        (
            "agenda/calendar/plugin.py",
            "def start(context):\n    context.register_tool('calendar', None, None, None)\n",
        ),
        (
            "agenda_events.py",
            "def register(ctx):\n    ctx.register_command('events', print)\n",
        ),
    ];
    let folder = place.path().join("packages");
    write(
        &folder,
        &packages
            .map(|(name, text)| (name.into(), text.into()))
            .into(),
    );
    let loader = LOADER.lock().unwrap();
    let packages = Packages::new(folder);
    new_log();
    discover(&loader, &home, &nowhere(), &settings).unwrap();
    drop(packages);
    let log = new_log();
    let warnings: Vec<_> = log
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|line| line[1].as_str()?.split_once(": ferrmes does not have "))
        .map(|(place, message)| (place, message.split(' ').next().unwrap()))
        .collect();
    assert_eq!(
        warnings,
        [
            (
                "Plugin 'calendar': calendar/plugin.py:2",
                "hermes_cli.plugins_context.PluginContext.register_tool"
            ),
            (
                "Failed to load plugin 'calendar'",
                "hermes_cli.plugins_context.PluginContext.register_tool"
            ),
            (
                "Plugin 'events': agenda_events.py:2",
                "hermes_cli.plugins_context.PluginContext.register_command"
            ),
            (
                "Failed to load plugin 'events'",
                "hermes_cli.plugins_context.PluginContext.register_command"
            ),
        ]
    );
}

#[test]
fn a_plugin_written_into_the_home_warns_on_each_load() {
    let case = read("missing_names_case.json");
    let files = serde_json::from_value(case["files"].clone()).unwrap();
    let hermes = read("missing_names_answer.json");
    let (place, home, settings) = home(&files, None);
    let root = place.path().canonicalize().unwrap();
    let none = root.join("none");
    let places = Places::new(&root, Some(none.as_os_str()), None, &root);
    let loader = LOADER.lock().unwrap();
    new_log();
    let plugins = discover(&loader, &home, &places, &settings).unwrap();
    let warning = format!(
        "Plugin 'calendar': __init__.py:4: ferrmes does not have hermes_cli.config.load_config of Hermes v1.0.8 yet. {CAUGHT}"
    );
    let warning = json!(["WARNING", warning]);
    for reload in [false, true] {
        if reload {
            plugins.discover(true).unwrap();
        }
        let entries = plugins.list().unwrap();
        let expected = &hermes["plugins"].as_array().unwrap()[0];
        assert_eq!(entries.len(), 1);
        assert_eq!(json!(entries[0].enabled), expected["enabled"]);
        assert_eq!(
            json!(entries[0].error.as_ref().map(ToString::to_string)),
            expected["error"]
        );
        let ran = fs::read_to_string(home.join("ran")).unwrap();
        assert_eq!(json!(ran.lines().collect::<Vec<_>>()), hermes["ran"]);
        fs::remove_file(home.join("ran")).unwrap();
        let log = new_log();
        let lines = log.as_array().unwrap();
        assert_eq!(
            lines.iter().filter(|line| **line == warning).count(),
            1,
            "{log}"
        );
        if !reload {
            let lines: Vec<_> = lines.iter().filter(|line| **line != warning).collect();
            let log = json!(lines)
                .to_string()
                .replace(home.to_str().unwrap(), "<home>")
                .replace(root.to_str().unwrap(), "<place>");
            assert_eq!(serde_json::from_str::<Value>(&log).unwrap(), hermes["log"]);
        }
    }
}
