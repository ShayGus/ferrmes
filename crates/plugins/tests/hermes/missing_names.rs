//! Intent: ferrmes-1ca.23.1 and ferrmes-mma.20 point 5. Discovery warns about missing Hermes names but still loads the plugin.

use std::path::{Path, PathBuf};

use pyo3::prelude::*;

use super::{BTreeMap, LOADER, Places, Value, discover, fs, home, json, new_log, read, write};

type Finding = (PathBuf, usize, Option<String>, String);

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
    let code = format!(
        "{}{}",
        files["__init__.py"],
        concat!(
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
        )
    );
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
    let cannot_load = "If this runs while loading and the error escapes, the plugin will not load.";
    assert_eq!(
        lines[1..],
        [
            "__init__.py:17: Module name is computed; ferrmes cannot check it.".to_owned(),
            format!(
                "__init__.py:18: Hermes v1.0.8 does not have the module hermes_cli.calendar_api either. {cannot_load}"
            ),
            format!(
                "__init__.py:19, provider.py:5: ferrmes does not have hermes_cli.config.load_config of Hermes v1.0.8 yet. {cannot_load}"
            ),
            format!(
                "__init__.py:20: ferrmes does not have gateway.run.* of Hermes v1.0.8 yet. {cannot_load}"
            ),
            format!(
                "__init__.py:22: Hermes v1.0.8 does not have the name hermes_cli.config.no_calendar_helper either. {cannot_load}"
            ),
        ]
    );
    assert!(!staged.join("ran").exists());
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
    let warning = json!([
        "WARNING",
        concat!(
            "Plugin 'calendar': __init__.py:4: ferrmes does not have hermes_cli.config.load_config of Hermes v1.0.8 yet. ",
            "A try block can catch this failure; the plugin can load with reduced features."
        ),
    ]);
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
