//! Intent: ferrmes-1ca.3, ferrmes-1ca.3.1 and the settings of a plugin in ferrmes-1ca.12 and ferrmes-1ca.12.1. No hook of a
//! later step is fired yet. `calls.json` calls the plugins through [`Turn`], as those steps will do, and
//! `test-kit/plugin_loader_oracle.py` recorded what Hermes does with the same calls.

use std::{collections::HashMap, os::unix::fs::MetadataExt, sync::Arc};

use ferrmes_plugins::Turn;
use pretty_assertions::assert_eq;
use pyo3::types::{PyCFunction, PyTuple};

use super::*;

/// The variables that code in Python sees. `os.environ` itself would change them for the process, and another test starts
/// programs at the same time.
struct Variables {
    data: Py<PyDict>,
    before: Py<PyDict>,
}

impl Variables {
    fn new() -> Self {
        Python::attach(|python| {
            let environ = python.import("os").unwrap().getattr("environ").unwrap();
            let data = environ.getattr("_data").unwrap().cast_into::<PyDict>();
            let data = data.unwrap();
            let before = data.copy().unwrap().unbind();
            let data = data.unbind();
            Self { data, before }
        })
    }

    fn set(&self, name: &str, value: &str) {
        Python::attach(|python| {
            let data = self.data.bind(python);
            data.set_item(name.as_bytes(), value.as_bytes()).unwrap();
        });
    }
}

impl Drop for Variables {
    fn drop(&mut self) {
        Python::attach(|python| {
            let data = self.data.bind(python);
            data.clear();
            data.update(self.before.bind(python).as_mapping()).unwrap();
        });
    }
}

/// What the steps of one scenario share.
struct Scenario<'loader> {
    loader: &'loader Loader,
    place: PathBuf,
    /// The functions of `life.py` and `calls.py`.
    functions: Py<PyDict>,
    event_loop: Py<PyAny>,
    turns: HashMap<String, Arc<Turn>>,
    events: HashMap<String, Py<PyAny>>,
}

impl<'loader> Scenario<'loader> {
    fn new(loader: &'loader Loader, place: PathBuf, start_of_plugins: &str) -> Self {
        let code = CString::new(start_of_plugins).unwrap();
        let (functions, event_loop) = Python::attach(|python| {
            // Some files get the permissions that the user of the process wants.
            let os = python.import("os").unwrap();
            os.call_method1("umask", (0o022,)).unwrap();
            let functions = PyDict::new(python);
            let file = place.join("home/plugins/steps");
            functions.set_item("__file__", file).unwrap();
            python.run(&code, Some(&functions), None).unwrap();
            let asyncio = python.import("asyncio").unwrap();
            let event_loop = asyncio.call_method0("new_event_loop").unwrap();
            let values = PyDict::new(python);
            let run = event_loop.getattr("run_forever").unwrap();
            values.set_item("target", run).unwrap();
            values.set_item("daemon", true).unwrap();
            let threading = python.import("threading").unwrap();
            let thread = threading.call_method("Thread", (), Some(&values)).unwrap();
            thread.call_method0("start").unwrap();
            (functions.unbind(), event_loop.unbind())
        });
        Self {
            loader,
            place,
            functions,
            event_loop,
            turns: HashMap::new(),
            events: HashMap::new(),
        }
    }

    /// The answer has only what is there, as in the script.
    fn answer(&mut self, step: &Value) -> Value {
        let texts = |name: &str| {
            let list = step[name].as_array().into_iter().flatten();
            list.map(|text| self.place.join(text.as_str().unwrap()))
                .collect::<Vec<_>>()
        };
        let (closed, show) = (texts("closed"), texts("show"));
        let set_mode = |mode| {
            for folder in &closed {
                fs::set_permissions(folder, fs::Permissions::from_mode(mode)).unwrap();
            }
        };
        set_mode(0o500);
        let result = self.result(step);
        set_mode(0o700);
        let mut answer = match result {
            Ok(result) => json!({ "result": result }),
            Err(PluginError::Python(error)) => json!({ "error": text_of(&error) }),
            Err(error) => unreachable!("{error}"),
        };
        let ran = self.place.join("ran");
        let words = fs::read_to_string(&ran).unwrap_or_default();
        fs::remove_file(ran).ok();
        for (name, list) in [
            ("log", new_log()),
            ("ran", json!(words.lines().collect::<Vec<_>>())),
            ("files", json!(self.files_below(&show))),
        ] {
            if list != json!([]) {
                answer[name] = list;
            }
        }
        answer
    }

    fn result(&mut self, step: &Value) -> Result<Value, PluginError> {
        let values = self.values(step);
        let (functions, event_loop) = (&self.functions, &self.event_loop);
        let home = self.place.join(step["in"].as_str().unwrap_or("home"));
        let a_turn = Arc::new(self.loader.turn(&home)?);
        let turn = match step["turn"].as_str() {
            None => &a_turn,
            Some(name) => {
                if let Some(earlier) = step["copy_of"].as_str() {
                    let copy = self.turns[earlier].copy()?;
                    self.turns.insert(name.to_owned(), Arc::new(copy));
                }
                self.turns.entry(name.to_owned()).or_insert(a_turn)
            }
        };
        let words = step["do"].as_array().unwrap();
        let (name, arguments) = words.split_first().unwrap();
        let name = name.as_str().unwrap();
        let hook = || arguments[0].as_str().unwrap();
        let answers = Python::attach(|python| -> Result<_, PluginError> {
            let (functions, values) = (functions.bind(python), values.bind(python));
            Ok(match name {
                "invoke_hook" => Ok(to_json(functions, turn.invoke_hook(hook(), values)?)),
                "ainvoke_hook" => {
                    Err(turn.ainvoke_hook(event_loop.bind(python), hook(), values)?)
                }
                "has_hook" => Ok(json!(turn.has_hook(hook())?)),
                "has_middleware" => Ok(json!(turn.has_middleware(hook())?)),
                "hook_unused_nowait" => Ok(json!(turn.hook_unused_nowait(hook())?)),
                _ => {
                    let function = functions.get_item(name)?.unwrap();
                    if name == "call_inside_a_call" {
                        values.set_item("invoke_hook", from_rust(python, turn)?)?;
                    }
                    let arguments = arguments.iter().map(|one| from_json(python, one));
                    let arguments = PyTuple::new(python, arguments.collect::<Vec<_>>())?;
                    Ok(to_json(
                        functions,
                        turn.call(&function, arguments, Some(values))?,
                    ))
                }
            })
        })?;
        answers.or_else(|future| {
            let runtime = tokio::runtime::Builder::new_current_thread().build();
            let answers = runtime.unwrap().block_on(future)?;
            Ok(Python::attach(|python| {
                to_json(functions.bind(python), answers)
            }))
        })
    }

    /// The values for the function. Each step that names an event gets the same object for it.
    fn values(&mut self, step: &Value) -> Py<PyDict> {
        Python::attach(|python| {
            let values = match &step["values"] {
                Value::Null => PyDict::new(python),
                values => from_json(python, values).cast_into().unwrap(),
            };
            if let Some(name) = step["event"].as_str() {
                let event = self.events.entry(name.to_owned()).or_insert_with(|| {
                    let types = python.import("types").unwrap();
                    let event = types.call_method0("SimpleNamespace").unwrap();
                    event.setattr("words", PyList::empty(python)).unwrap();
                    event.unbind()
                });
                values.set_item("event", &*event).unwrap();
            }
            values.unbind()
        })
    }

    /// The path and the permissions of each file, and of all that is in a folder. Of a file with settings also the text, and
    /// of another one the number of bytes.
    fn files_below(&self, paths: &[PathBuf]) -> Vec<Value> {
        fn below(path: &Path, found: &mut Vec<PathBuf>) {
            for file in fs::read_dir(path).unwrap() {
                let file = file.unwrap().path();
                if file.is_dir() && !file.is_symlink() {
                    below(&file, found);
                }
                found.push(file);
            }
        }
        let mut rows = Vec::new();
        for path in paths {
            let mut files = Vec::new();
            if path.is_dir() {
                below(path, &mut files);
            } else {
                files.push(path.clone());
            }
            files.sort();
            rows.extend(files.iter().map(|file| {
                let name = file.strip_prefix(&self.place).unwrap();
                let mode = format!("{:o}", file.symlink_metadata().unwrap().mode());
                let mut row = vec![json!(name), json!(mode)];
                if file.extension() == Some(OsStr::new("yaml")) {
                    row.push(json!(fs::read_to_string(file).unwrap()));
                } else if file.is_file() {
                    row.push(json!(file.metadata().unwrap().len()));
                }
                json!(row)
            }));
        }
        rows
    }
}

/// `invoke_hook` for a function that a call of this turn runs. A part of ferrmes calls the plugins again in this way.
fn from_rust<'py>(python: Python<'py>, turn: &Arc<Turn>) -> PyResult<Bound<'py, PyCFunction>> {
    let turn = Arc::clone(turn);
    let invoke_hook = move |arguments: &Bound<'_, PyTuple>, values: Option<&Bound<'_, PyDict>>| {
        let hook: String = arguments.get_item(0)?.extract()?;
        let answers = turn.invoke_hook(&hook, values.unwrap());
        let answers = answers.map_err(|error| match error {
            PluginError::Python(error) => error,
            error => unreachable!("{error}"),
        });
        Ok::<Vec<_>, PyErr>(answers?.into_iter().map(Bound::unbind).collect())
    };
    PyCFunction::new_closure(python, None, None, invoke_hook)
}

fn from_json<'py>(python: Python<'py>, value: &Value) -> Bound<'py, PyAny> {
    let json = python.import("json").unwrap();
    json.call_method1("loads", (value.to_string(),)).unwrap()
}

fn to_json<'py>(functions: &Bound<'py, PyDict>, answer: impl IntoPyObject<'py>) -> Value {
    let plain = functions.get_item("plain").unwrap().unwrap();
    let answer = plain.call1((answer,)).unwrap();
    let json = functions.py().import("json").unwrap();
    let text = json.call_method1("dumps", (answer,)).unwrap();
    serde_json::from_str(text.extract().unwrap()).unwrap()
}

/// Follows the steps of one scenario, as `record_calls` of the script does.
fn call(loader: &Loader, steps: &Value) -> Value {
    let folder = TempDir::new().unwrap();
    let place = folder.path().canonicalize().unwrap();
    let variables = Variables::new();
    for (name, path) in [
        ("HOME", ""),
        ("HERMES_HOME", "root"),
        ("HERMES_MANAGED_DIR", "none"),
    ] {
        variables.set(name, place.join(path).to_str().unwrap());
    }
    let bundled = place.join("bundled");
    let places = Places::new(&place, Some(bundled.as_os_str()), None, &place);
    *RULES.lock().unwrap() = Some(Box::new(move |home| {
        let config = fs::read_to_string(home.join("config.yaml")).unwrap_or_default();
        // A file with a mistake has no settings here. `LiveSettings` of the gateway has the last good ones.
        let config = safe_load(&config).unwrap_or(Yaml::Null);
        Rules {
            places: places.clone(),
            settings: Settings::new(plugins_of(&config), None),
        }
    }));
    let start_of_plugins = [include_str!("life.py"), include_str!("calls.py")].concat();
    let mut scenario = Scenario::new(loader, place.clone(), &start_of_plugins);
    new_log();
    let steps = steps.as_array().unwrap().iter().map(|step| {
        change_the_files(&place, step, &start_of_plugins);
        for (name, value) in step["variables"].as_object().into_iter().flatten() {
            let value = value.as_str().unwrap();
            variables.set(name, &value.replace("<place>", place.to_str().unwrap()));
        }
        scenario.answer(step)
    });
    let answers = with_places(&steps.collect(), &place).to_string();
    // A copy of a file with a mistake has the time in its name, such as `20261228-210447`.
    let mut parts = answers.split(".corrupt.");
    let first = parts.next().unwrap().to_owned();
    let answers = parts.fold(first, |text, part| text + ".corrupt.TIME" + &part[15..]);
    serde_json::from_str(&answers).unwrap()
}

#[test]
fn hooks_middleware_and_settings_work_as_in_hermes() {
    let calls = read("calls.json");
    let answers = read("answers.json");
    let calls = calls.as_object().unwrap();
    assert_eq!(calls.len(), answers["calls"].as_object().unwrap().len());
    let loader = LOADER.lock().unwrap();
    for (name, steps) in calls {
        let found = call(&loader, steps);
        for ((step, found), answer) in steps
            .as_array()
            .unwrap()
            .iter()
            .zip(found.as_array().unwrap())
            .zip(answers["calls"][name].as_array().unwrap())
        {
            assert_eq!(found, answer, "{name}: {step}");
        }
    }
}

/// Intent: a gateway of Hermes stops an `async` function when nobody waits for its answer any more, and in ferrmes the threads
/// of the gateway never wait for Python. Here another thread holds Python while the call is dropped.
#[test]
fn a_dropped_call_does_not_wait_for_python() {
    let code = "async def waits():\n    say('begins')\n    try:\n        await asyncio.sleep(60)\n    except \
                asyncio.CancelledError:\n        say('cancelled')\n        raise\n\n\ndef register(ctx):\n    \
                ctx.register_hook('on_session_start', waits)\n";
    let folder = TempDir::new().unwrap();
    let place = folder.path().canonicalize().unwrap();
    let start_of_plugins = [include_str!("life.py"), include_str!("calls.py")].concat();
    let files = json!({
        "plugins": {"home/waiting": code},
        "files": {"home/config.yaml": "plugins: {enabled: [waiting]}"},
    });
    change_the_files(&place, &files, &start_of_plugins);
    let loader = LOADER.lock().unwrap();
    let settings = safe_load("{enabled: [waiting]}").unwrap();
    let rules = Rules {
        places: nowhere(),
        settings: Settings::new(settings, None),
    };
    *RULES.lock().unwrap() = Some(Box::new(move |_| rules.clone()));
    let scenario = Scenario::new(&loader, place.clone(), &start_of_plugins);
    let turn = loader.turn(&place.join("home")).unwrap();
    let call = Python::attach(|python| {
        let event_loop = scenario.event_loop.bind(python);
        turn.ainvoke_hook(event_loop, "on_session_start", &PyDict::new(python))
            .unwrap()
    });
    let says = |word: &str| {
        let start = Instant::now();
        while !fs::read_to_string(place.join("ran")).is_ok_and(|text| text.contains(word)) {
            assert!(start.elapsed() < Duration::from_secs(30), "no {word}");
            thread::sleep(Duration::from_millis(10));
        }
    };
    says("begins");
    Python::attach(|_| {
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            drop(call);
            sender.send(()).unwrap();
        });
        let time = Duration::from_secs(5);
        receiver.recv_timeout(time).unwrap();
    });
    says("cancelled");
}
