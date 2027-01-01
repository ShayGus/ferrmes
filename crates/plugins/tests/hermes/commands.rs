//! Intent: ferrmes-1ca.14, a plugin registers slash commands for a chat as in Hermes v1.0.8. The steps are in `commands.json`,
//! and `test-kit/plugin_loader_oracle.py` recorded what Hermes does with them.

use ferrmes_plugins::CommandCall;
use pretty_assertions::assert_eq;

use super::*;

/// The names of `source` as the variables of a chat.
const OF_SOURCE: [(&str, &str); 11] = [
    ("PLATFORM", "platform"),
    ("CHAT_ID", "chat_id"),
    ("CHAT_TYPE", "chat_type"),
    ("CHAT_NAME", "chat_name"),
    ("THREAD_ID", "thread_id"),
    ("USER_ID", "user_id"),
    ("USER_NAME", "user_name"),
    ("SCOPE_ID", "scope_id"),
    ("MESSAGE_ID", "message_id"),
    ("ACTOR_ID", "user_id"),
    ("ACTOR_NAME", "user_name"),
];

fn call_of(name: &str, words: &str, source: &Value, session: &Value) -> CommandCall {
    let mut variables: BTreeMap<_, _> = OF_SOURCE
        .iter()
        .map(|(variable, field)| (*variable, source[field].as_str().unwrap_or_default()))
        .collect();
    variables.insert("KEY", session[0].as_str().unwrap());
    variables.insert("ID", session[1].as_str().unwrap());
    for unused in ["SOURCE", "USER_ID_ALT", "PROFILE", "PARENT_CHAT_ID"] {
        variables.insert(unused, "");
    }
    let variables = variables.into_iter();
    CommandCall {
        name: name.to_owned(),
        arguments: words.to_owned(),
        source: source.to_string(),
        variables: variables
            .map(|(name, value)| (format!("HERMES_SESSION_{name}"), value.to_owned()))
            .collect(),
    }
}

fn run(loader: &Loader, home: &Path, call: CommandCall) -> Result<Option<String>, PluginError> {
    let runtime = tokio::runtime::Builder::new_current_thread().build();
    runtime.unwrap().block_on(loader.run_command(home, call))
}

/// The rules of a home whose file with settings names the plugins.
fn read_rules_of_homes() {
    *RULES.lock().unwrap() = Some(Box::new(|home| {
        let config = fs::read_to_string(home.join("config.yaml")).unwrap();
        Rules {
            places: nowhere(),
            settings: Settings::new(plugins_of(&safe_load(&config).unwrap()), None),
        }
    }));
}

fn answer(loader: &Loader, place: &Path, step: &Value) -> Value {
    let home = place.join("home");
    let result = if let Some(name) = step["run"][0].as_str() {
        let words = step["run"][1].as_str().unwrap();
        let call = call_of(name, words, &step["source"], &step["session"]);
        run(loader, &home, call).map(|says| json!({ "says": says }))
    } else {
        let plugins = loader.plugins(&home).unwrap();
        match step["unload"].as_str() {
            Some(name) => drop(plugins.unload(Some(name)).unwrap()),
            None => plugins.discover(true).unwrap(),
        }
        loader.commands(&home).map(|commands| {
            let rows = commands.into_iter().map(|command| {
                json!([
                    command.name,
                    command.description,
                    command.args_hint,
                    command.runs_beside_turn
                ])
            });
            json!({ "commands": rows.collect::<Vec<_>>() })
        })
    };
    let mut answer = match result {
        Ok(answer) => answer,
        Err(PluginError::Python(error)) => json!({ "error": text_of(&error) }),
        Err(error) => unreachable!("{error}"),
    };
    let mut log = new_log();
    log.as_array_mut()
        .unwrap()
        .retain(|line| line[0] != "DEBUG");
    let ran = fs::read_to_string(place.join("ran")).unwrap_or_default();
    fs::remove_file(place.join("ran")).ok();
    let ran = json!(ran.lines().collect::<Vec<_>>());
    for (name, list) in [("log", log), ("ran", ran)] {
        if list != json!([]) {
            answer[name] = list;
        }
    }
    with_places(&answer, place)
}

#[test]
fn commands_are_registered_and_called_as_in_hermes() {
    let cases = read("commands.json");
    let answers = saved_answers();
    let cases = cases.as_object().unwrap();
    assert_eq!(cases.len(), answers["commands"].as_object().unwrap().len());
    let loader = LOADER.lock().unwrap();
    read_rules_of_homes();
    for (name, steps) in cases {
        let folder = TempDir::new().unwrap();
        let place = folder.path().canonicalize().unwrap();
        let expected = answers["commands"][name].as_array().unwrap();
        new_log();
        for (step, expected) in steps.as_array().unwrap().iter().zip(expected) {
            change_the_files(&place, step, include_str!("life.py"));
            let found = answer(&loader, &place, step);
            assert_eq!(found, *expected, "{name}: {step}");
        }
    }
}

const A_CHAT: &str = r#"{"platform": "telegram", "chat_id": "42", "chat_type": "dm"}"#;

/// A home with one plugin.
fn home_with(place: &Path, code: &str) -> PathBuf {
    let files = json!({
        "plugins": {"home/one": code},
        "files": {"home/config.yaml": "plugins: {enabled: [one]}"},
    });
    change_the_files(place, &files, include_str!("life.py"));
    read_rules_of_homes();
    place.join("home")
}

/// Intent: `/stop` and the end of a gateway of Hermes cancel a plugin command, and its `async` function sees that.
#[test]
fn a_dropped_call_cancels_the_function() {
    let code = "import asyncio\n\n\nasync def waits(raw):\n    say('begins')\n    try:\n        await asyncio.sleep(60)\n    \
                except asyncio.CancelledError:\n        say('cancelled')\n        raise\n\n\ndef register(ctx):\n    \
                ctx.register_command('waits', waits)\n";
    let folder = TempDir::new().unwrap();
    let place = folder.path().canonicalize().unwrap();
    let loader = LOADER.lock().unwrap();
    let home = home_with(&place, code);
    let call = call_of(
        "waits",
        "",
        &serde_json::from_str(A_CHAT).unwrap(),
        &json!(["key", ""]),
    );
    let says = |word: &str| {
        let start = Instant::now();
        while !fs::read_to_string(place.join("ran")).is_ok_and(|text| text.contains(word)) {
            assert!(start.elapsed() < Duration::from_secs(30), "no {word}");
            thread::sleep(Duration::from_millis(10));
        }
    };
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let running = {
        let (loader, home) = (loader.clone(), home);
        runtime.spawn(async move { loader.run_command(&home, call).await })
    };
    says("begins");
    running.abort();
    says("cancelled");
}

/// Intent: AGENTS.md, a failure is told. A plugin can unload between the message and its call.
#[test]
fn a_command_that_is_gone_is_an_error() {
    let folder = TempDir::new().unwrap();
    let place = folder.path().canonicalize().unwrap();
    let loader = LOADER.lock().unwrap();
    let home = home_with(&place, "def register(ctx):\n    pass\n");
    let call = call_of(
        "gone",
        "",
        &serde_json::from_str(A_CHAT).unwrap(),
        &json!(["key", ""]),
    );
    let Err(PluginError::Python(error)) = run(&loader, &home, call) else {
        unreachable!("the call of a command that nobody registered has an answer");
    };
    assert_eq!(
        text_of(&error),
        "LookupError: the plugin with /gone is gone"
    );
}
