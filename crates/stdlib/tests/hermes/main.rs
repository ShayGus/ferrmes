//! Runs tests of Hermes with the functions that `test-kit/port.py` wrote. `test-kit/hermes_tests.py` gives the tests as
//! trees, in the file `HERMES_TESTS`. `HERMES_TEST` takes only the tests with this text in their names.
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

mod pytest;

use std::{collections::HashMap, env, fs, panic::AssertUnwindSafe, sync::Arc, time::Duration};

use ferrmes_base::rules::Rule;
use ferrmes_objects::{Args, Error, Names, Result, Val, World};
use ferrmes_stdlib::environ;
use futures_util::FutureExt;
use serde::Deserialize;
use serde_json::Value;

use run::{Scope, WORLD};

/// The helpers that Rust has by hand.
static RULES: &[&&[&[Rule]]] = &[
    &ferrmes_access::access::RULES,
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
    World::with_rules(names, rules, environ::get)
}

/// The names that `port.py` wrote, and the ones of pytest.
fn names() -> impl Iterator<Item = Names> {
    ferrmes_shared::names()
        .chain(ferrmes_background::NAMES.iter().copied().flatten().copied())
        .chain(ferrmes_boards::NAMES.iter().copied().flatten().copied())
        .chain(ferrmes_storage::names())
        .chain(ferrmes_talk::NAMES.iter().copied())
        .chain([pytest::NAMES])
}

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

/// The names of each file. A line that does not work, such as the import of a library, only leaves its names out.
#[derive(Default)]
struct Files(HashMap<String, Arc<Scope>>, Vec<String>);

impl Files {
    async fn scope(&mut self, file: &str, tests: &Tests) -> Arc<Scope> {
        if let Some(scope) = self.0.get(file) {
            return Arc::clone(scope);
        }
        let scope = Scope::new(None);
        scope.put("__file__", format!("{}/{file}", *run::HERMES).into());
        scope.put(
            "__name__",
            file.trim_end_matches(".py").replace('/', ".").into(),
        );
        for line in &tests.files[file] {
            if line["_"] == "ImportFrom"
                && let Some(module) = line["module"]
                    .as_str()
                    .filter(|name| name.starts_with("tests."))
            {
                let place = format!("{}.py", module.replace('.', "/"));
                if tests.files.contains_key(&place) {
                    let other = Box::pin(self.scope(&place, tests)).await;
                    for name in run::lines(&line["names"]) {
                        let name = name["name"].as_str().unwrap();
                        scope.put(name, other.get(name).unwrap_or_default());
                    }
                    continue;
                }
            }
            let done = AssertUnwindSafe(run::run_lines(std::slice::from_ref(line), &scope));
            let problem = match done.catch_unwind().await {
                Ok(Ok(())) => continue,
                Ok(Err(error)) => error.text(),
                Err(_) => "not in the runner".to_owned(),
            };
            self.1.push(format!("{file}:{}: {problem}", line["line"]));
        }
        self.0.insert(file.to_owned(), Arc::clone(&scope));
        scope
    }
}

async fn call(function: &Val, args: Vec<Val>) -> Result {
    let value = WORLD.call(function, "__call__", Args::new(args)).await?;
    WORLD.wait(value).await
}

async fn run_test(
    test: &Test,
    tests: &Tests,
    files: &mut Files,
    own: &HashMap<&str, Val>,
) -> Result<()> {
    let mut known: HashMap<String, Val> = own
        .iter()
        .map(|(name, value)| ((*name).to_owned(), value.clone()))
        .collect();
    let scope = files.scope(&test.file, tests).await;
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
        let scope = files.scope(&fixture.file, tests).await;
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
        if fixture.path.contains('.') {
            return Err(Error::new("test:NotInTheRunner", "a fixture of a class"));
        }
        let Some(function) = scope
            .get(&fixture.name)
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
    let function = match &test.class {
        Some(class) => {
            let class = scope.get(class).unwrap_or_default();
            let own = call(&class, Vec::new()).await?;
            WORLD.get(&own, &test.function).await?
        }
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
    let tests: Tests = serde_json::from_slice(&fs::read(file).unwrap()).unwrap();
    let only = env::var("HERMES_TEST").unwrap_or_default();
    let (mut count, mut bad) = (0, 0);
    let mut files = Files::default();
    for (name, _) in environ::all() {
        environ::set(&name, None);
    }
    for test in tests.tests.iter().filter(|test| test.name.contains(&only)) {
        count += 1;
        let folder = tempfile::Builder::new()
            .prefix("hermes-")
            .tempdir()
            .unwrap();
        let root = fs::canonicalize(folder.path()).unwrap();
        let place = |name: &str| root.join(name).to_string_lossy().into_owned();
        for name in ["home", "hermes_test/sessions", "hermes_test/cron", "t"] {
            fs::create_dir_all(place(name)).unwrap();
        }
        fs::create_dir_all(place("hermes_test/memories")).unwrap();
        fs::create_dir_all(place("hermes_test/skills")).unwrap();
        let home = place("home");
        for (name, value) in [
            ("HOME", &*home),
            ("PATH", "/usr/local/bin:/usr/bin:/bin"),
            ("TMPDIR", &place("t")),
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
        env::set_current_dir(&*run::HERMES).unwrap();
        let patch = Arc::new(pytest::MonkeyPatch::default());
        let output = pytest::Output::start(&WORLD).await;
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
        ]);
        let run = AssertUnwindSafe(run_test(test, &tests, &mut files, &own)).catch_unwind();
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
    for problem in &files.1 {
        println!("left out {problem}");
    }
    println!("{} of {count} tests of Hermes pass", count - bad);
    assert!(count > 0, "no tests");
    assert_eq!(bad, 0, "tests of Hermes fail");
}
