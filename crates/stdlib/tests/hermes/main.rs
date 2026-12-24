//! Runs tests of Hermes with the functions that `test-kit/port.py` wrote. `test-kit/hermes_tests.py` gives the tests as
//! trees, in the file `HERMES_TESTS`. `HERMES_TEST` takes only the tests with this text in their names. `HERMES_ASKED`
//! shows each question for Python with its answer.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    clippy::too_many_lines,
    clippy::print_stdout,
    reason = "this runs the tests of Hermes, and a test with other parts of Python must stop it"
)]

#[expect(dead_code, reason = "`tests/python` uses the other function")]
#[path = "../python/run.rs"]
mod run;

mod mock;
mod pytest;
mod python;

use std::{
    collections::HashMap,
    env, fs, mem,
    panic::AssertUnwindSafe,
    sync::{Arc, LazyLock},
    time::Duration,
};

use ferrmes_base::rules::{Rule, log};
use ferrmes_objects::{
    Args, Error, Form, Names, Native, Outside, Result, Val, World, is_method_of_data,
};
use ferrmes_stdlib::{environ, sys};
use futures_util::FutureExt;
use serde::Deserialize;
use serde_json::Value;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

use run::{Scope, WORLD};

/// All functions that Rust has by hand, as `src/gateway/pieces.rs` has them.
static RULES: &[&&[&[Rule]]] = &[
    &ferrmes_access::access::RULES,
    &ferrmes_apps::apps::a2a::RULES,
    &ferrmes_apps::apps::alone::RULES,
    &ferrmes_apps::apps::bluebubbles::RULES,
    &ferrmes_apps::apps::buzz::RULES,
    &ferrmes_apps::apps::discord::RULES,
    &ferrmes_apps::apps::email::RULES,
    &ferrmes_apps::apps::google_chat::RULES,
    &ferrmes_apps::apps::irc::RULES,
    &ferrmes_apps::apps::line::RULES,
    &ferrmes_apps::apps::matrix::RULES,
    &ferrmes_apps::apps::mattermost::RULES,
    &ferrmes_apps::apps::ntfy::RULES,
    &ferrmes_apps::apps::photon::RULES,
    &ferrmes_apps::apps::raft::RULES,
    &ferrmes_apps::apps::signal::RULES,
    &ferrmes_apps::apps::simplex::RULES,
    &ferrmes_apps::apps::slack::RULES,
    &ferrmes_apps::apps::sms::RULES,
    &ferrmes_apps::apps::teams::RULES,
    &ferrmes_apps::apps::telegram::RULES,
    &ferrmes_apps::apps::whatsapp::RULES,
    &ferrmes_apps::apps::whatsapp_cloud::RULES,
    &ferrmes_automation::automation::RULES,
    &ferrmes_busy::busy::RULES,
    &ferrmes_clients::clients::RULES,
    &ferrmes_commands::commands::RULES,
    &ferrmes_delivery::delivery::RULES,
    &ferrmes_life::life::RULES,
    &ferrmes_profiles::profiles::RULES,
    &ferrmes_relay::relay::RULES,
    &ferrmes_relay::relay::OF_ADAPTER,
    &ferrmes_turn::turn::RULES,
    &ferrmes_web::web::RULES,
    &ferrmes_turn::turn::OF_HELPERS,
    &ferrmes_profiles::profiles::PASSED_ON,
    &ferrmes_background::cron::RULES,
    &ferrmes_conversation::RULES,
    &ferrmes_helpers::helpers::RULES,
    &ferrmes_helpers::redact::RULES,
    &ferrmes_helpers::secrets::RULES,
    &ferrmes_helpers::settings::RULES,
    &ferrmes_helpers::start::RULES,
    &ferrmes_pm::RULES,
];

fn world(names: impl Iterator<Item = Names>) -> World {
    let rules = RULES.iter().copied().flat_map(|part| part.iter());
    let rules = rules.copied().flatten();
    let others = PARTS.iter().filter(|(part, _)| !is_here(part));
    let others = others.flat_map(|(_, lists)| lists.iter().copied().flatten());
    let others = others
        .filter(|(name, native)| matches!(native, Native::Code(_)) && is_never_left_out(name));
    World::without(
        is_left_out,
        names.flatten().chain(others),
        rules,
        environ::get,
    )
}

/// The parts of Hermes that the gateway shares with the agent, as `src/gateway/live.rs` has them.
static PARTS: LazyLock<[(&str, Vec<Names>); 5]> = LazyLock::new(|| {
    let setup = ferrmes_boards::SETUP.iter().copied();
    [
        (
            "boards",
            ferrmes_boards::NAMES
                .concat()
                .into_iter()
                .chain(setup)
                .collect(),
        ),
        ("jobs", ferrmes_background::NAMES.concat()),
        ("shared", ferrmes_shared::names().collect()),
        ("storage", ferrmes_storage::names().collect()),
        ("talk", ferrmes_talk::NAMES.to_vec()),
    ]
});

/// `HERMES_PARTS` has the parts that run in Rust, with commas between them. The others run in Python, as in a gateway
/// with `FERRMES_PARTS`. Without the variable, Rust runs all of them.
fn is_here(part: &str) -> bool {
    static CHOSEN: LazyLock<Option<String>> = LazyLock::new(|| env::var("HERMES_PARTS").ok());
    let chosen = CHOSEN.as_deref();
    chosen.is_none_or(|chosen| chosen.split(',').any(|chosen| chosen == part))
}

fn is_never_left_out(name: &str) -> bool {
    name.contains("<locals>") || is_method_of_data(name)
}

fn is_left_out(name: &str) -> bool {
    static PART_OF: LazyLock<HashMap<&str, &str>> = LazyLock::new(|| {
        let names = PARTS.iter().flat_map(|(part, lists)| {
            let functions = lists.iter().copied().flatten();
            functions
                .filter(|(_, native)| matches!(native, Native::Code(_)))
                .filter_map(move |(name, _)| Some((name.split_once(':')?.0, *part)))
        });
        // Some modules of the timed jobs have only functions by hand, and one has only an object that both programs use.
        let by_hand = ferrmes_background::cron::RULES.iter().copied().flatten();
        let by_hand = by_hand.filter_map(|rule| Some(rule.name.split_once(':')?.0));
        let by_hand = by_hand.chain(["cron.scheduler_liveness"]);
        by_hand
            .map(|module| (module, "jobs"))
            .chain(names)
            .collect()
    });
    let module = name.split(':').next().unwrap_or_default();
    // These write YAML files that keep their comments. Only `ruamel.yaml` does that.
    ["hermes_yaml", "utils.files"].contains(&module)
        || PART_OF.get(module).is_some_and(|part| !is_here(part)) && !is_never_left_out(name)
}

/// The names that `port.py` wrote, and the ones of pytest.
fn names() -> impl Iterator<Item = Names> {
    let parts = PARTS.iter().filter(|(part, _)| is_here(part));
    [mock::NAMES, pytest::NAMES]
        .into_iter()
        .chain(ferrmes_agent::NAMES.iter().copied())
        .chain(parts.flat_map(|(_, lists)| lists.iter().copied()))
}

/// The home of the user, with a name that no test takes for its own folder.
const HOME: &str = "home-of-the-user";

#[derive(Deserialize)]
struct Tests {
    files: HashMap<String, Vec<Value>>,
    tests: Vec<Test>,
}

#[derive(Deserialize)]
struct Test {
    name: String,
    file: String,
    class: Option<String>,
    function: String,
    args: Vec<String>,
    fixtures: Vec<Fixture>,
    marks: Vec<String>,
    parameters: Vec<Parameter>,
}

#[derive(Deserialize)]
struct Fixture {
    name: String,
    file: String,
    path: String,
    args: Vec<String>,
    index: Option<usize>,
    #[serde(default)]
    values: Value,
}

#[derive(Deserialize)]
struct Parameter {
    names: Vec<String>,
    is_one: bool,
    values: Value,
    index: usize,
}

/// The names of a file of tests.
async fn file(name: &str) -> Arc<Scope> {
    let module = name.trim_end_matches(".py").replace('/', ".");
    run::source(Some(&module)).await.unwrap()
}

async fn call(function: &Val, args: Vec<Val>) -> Result {
    let value = WORLD.call(function, "__call__", Args::new(args)).await?;
    // Only a function with `async` runs on an event loop.
    let is_async = WORLD.get(function, "__is_async__").await;
    if !is_async.is_ok_and(|is_async| is_async.is_true()) {
        return WORLD.wait(value).await;
    }
    let run = WORLD.look_up("asyncio:run").await?;
    WORLD.call(&run, "__call__", Args::new([value])).await
}

async fn run_test(test: &Test, own: &HashMap<&str, Val>) -> Result<()> {
    let mut known: HashMap<String, Val> = own
        .iter()
        .map(|(name, value)| ((*name).to_owned(), value.clone()))
        .collect();
    let scope = file(&test.file).await;
    let own_class = match &test.class {
        Some(class) => {
            let class = scope.get(class).unwrap_or_default();
            Some(call(&class, Vec::new()).await?)
        }
        None => None,
    };
    for parameter in &test.parameters {
        let all = WORLD
            .items(&run::eval(&parameter.values, &scope).await?)
            .await?;
        let value = all[parameter.index].clone();
        let mut values = match value.as_object::<pytest::Param>() {
            Some(param) => param.0.clone(),
            None if parameter.is_one => vec![value],
            None => WORLD.items(&value).await?,
        };
        for name in parameter.names.iter().rev() {
            known.insert(name.clone(), values.pop().unwrap_or_default());
        }
    }
    let take = |known: &HashMap<String, Val>, names: &[String]| -> Result<Vec<Val>> {
        let missing = |name: &str| Error::new("test:NotInTheRunner", format!("no fixture {name}"));
        let find = |name: &String| known.get(name).cloned().ok_or_else(|| missing(name));
        names.iter().map(find).collect()
    };
    for fixture in &test.fixtures {
        let scope = file(&fixture.file).await;
        let param = match fixture.index {
            Some(index) => {
                let all = run::eval(&fixture.values, &scope).await?;
                WORLD.items(&all).await?[index].clone()
            }
            None => Val::None,
        };
        let marks = test.marks.clone();
        known.insert(
            "request".to_owned(),
            Val::object(pytest::Request { marks, param }),
        );
        let of_class = match (&own_class, fixture.path.split_once('.')) {
            (Some(own), Some((_, name))) => WORLD.get(own, name).await.ok(),
            _ => None,
        };
        let Some(function) = of_class
            .or_else(|| scope.get(&fixture.name))
            .or_else(|| scope.get(&fixture.path))
        else {
            return Err(Error::new(
                "test:NotInTheRunner",
                format!("no {}", fixture.name),
            ));
        };
        let value = call(&function, take(&known, &fixture.args)?).await?;
        known.insert(fixture.name.clone(), value);
    }
    let args = take(&known, &test.args)?;
    let function = match &own_class {
        Some(own) => WORLD.get(own, &test.function).await?,
        None => scope.get(&test.function).unwrap_or_default(),
    };
    call(&function, args).await.map(drop)
}

#[tokio::test(flavor = "multi_thread")]
async fn the_tests_of_hermes_pass() {
    let Some(file) = env::var("HERMES_TESTS")
        .ok()
        .filter(|file| !file.is_empty())
    else {
        println!("HERMES_TESTS has no file");
        return;
    };
    let mut tests: Tests = serde_json::from_slice(&fs::read(file).unwrap()).unwrap();
    // As in the gateway: Hermes gets the lines that a rule writes.
    tracing_subscriber::registry().with(log::layer()).init();
    let python = Arc::new(python::Python::new());
    WORLD.connect(Arc::clone(&python) as _);
    // The gateway has this package before anything else.
    let import = Args::new(["gateway".into()]);
    python
        .ask(
            None,
            "importlib:import_module",
            Some(import),
            Form::Value,
            &WORLD,
        )
        .await
        .unwrap();
    sys::set("executable", python::PYTHON.into());
    run::SOURCES.set(mem::take(&mut tests.files)).ok();
    let only = env::var("HERMES_TEST").unwrap_or_default();
    let (mut count, mut bad) = (0, 0);
    for (name, _) in environ::all() {
        environ::set(&name, None);
    }
    // Python remembers this folder, so it is the same one for all tests.
    let files = tempfile::tempdir().unwrap();
    let files = files.path().to_string_lossy().into_owned();
    for test in tests.tests.iter().filter(|test| test.name.contains(&only)) {
        count += 1;
        let folder = tempfile::Builder::new()
            .prefix("hermes-")
            .tempdir()
            .unwrap();
        let root = fs::canonicalize(folder.path()).unwrap();
        let place = |name: &str| root.join(name).to_string_lossy().into_owned();
        for name in [HOME, "hermes_test/sessions", "hermes_test/cron"] {
            fs::create_dir_all(place(name)).unwrap();
        }
        fs::create_dir_all(place("hermes_test/memories")).unwrap();
        fs::create_dir_all(place("hermes_test/skills")).unwrap();
        let home = place(HOME);
        for (name, value) in [
            ("HOME", &*home),
            ("PATH", "/usr/local/bin:/usr/bin:/bin"),
            ("TMPDIR", &*files),
            ("TZ", "UTC"),
            ("LANG", "C.UTF-8"),
            ("PYTHONHASHSEED", "0"),
            ("HERMES_HONCHO_HOST", "hermes"),
            ("HERMES_HOME", &place("hermes_test")),
            ("HERMES_GATEWAY_LOCK_DIR", &place("gateway-locks")),
            ("HERMES_TEST_ISOLATION", &place("hermes_test")),
        ] {
            environ::set(name, Some(value));
        }
        env::set_current_dir(run::HERMES).unwrap();
        let patch = Arc::new(pytest::MonkeyPatch::default());
        let output = pytest::Output::start(&WORLD).await;
        let log = Arc::new(mock::Caplog::default());
        log.start(&WORLD).await.unwrap();
        let path = WORLD.look_up("pathlib:Path").await.unwrap();
        let own = HashMap::from([
            (
                "tmp_path",
                call(&path, vec![place("").trim_end_matches('/').into()])
                    .await
                    .unwrap(),
            ),
            ("monkeypatch", Val::Object(Arc::clone(&patch) as _)),
            ("capsys", Val::object(output)),
            ("caplog", Val::Object(Arc::clone(&log) as _)),
        ]);
        let run = AssertUnwindSafe(run_test(test, &own)).catch_unwind();
        let result = match tokio::time::timeout(Duration::from_secs(60), run).await {
            Err(_) => Some("it does not end".to_owned()),
            Ok(Err(panic)) => {
                let text = panic.downcast_ref::<String>().cloned();
                let text =
                    text.or_else(|| panic.downcast_ref::<&str>().map(|&text| text.to_owned()));
                Some(format!("not in the runner: {}", text.unwrap_or_default()))
            }
            Ok(Ok(Err(error))) if error.class() == "_pytest.outcomes:Skipped" => None,
            Ok(Ok(Err(error))) => Some(format!("{}: {}", error.class(), error.text())),
            Ok(Ok(Ok(()))) => None,
        };
        patch.undo().await;
        log.end(&WORLD).await.unwrap();
        pytest::Output::end();
        for (name, _) in environ::all() {
            environ::set(&name, None);
        }
        match result {
            Some(text) => {
                bad += 1;
                println!("FAILED {}\n    {}", test.name, text.replace('\n', "\n    "));
            }
            None => println!("ok {}", test.name),
        }
    }
    for problem in &*run::LEFT_OUT.lock().unwrap() {
        println!("left out {problem}");
    }
    for (name, count) in &*python::ASKED.lock().unwrap() {
        println!("asked Python {count} times for {name}");
    }
    println!("{} of {count} tests of Hermes pass", count - bad);
    assert!(count > 0, "no tests");
    assert_eq!(bad, 0, "tests of Hermes fail");
}
