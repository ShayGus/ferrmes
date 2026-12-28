//! Intent: a check of ferrmes-qbh found that a hook which never returns kept ferrmes alive after the end of its gateway. In
//! Hermes, a watchdog ends the process. `tests/gateway/plugins.rs` has the one for a gateway that still serves.

use std::{ffi::CString, fs::OpenOptions, process, sync::Arc};

use ferrmes_plugins::Watched;
use pretty_assertions::assert_eq;
use serde_json::Map;

use super::*;

/// The folder of the process that a test starts to see it end.
const PLACE: &str = "FERRMES_TEST_STOP";
/// `STOP_SECONDS` of the script.
const TIME: Duration = Duration::from_millis(500);

/// Writes each call to a file, because the process can end after it.
struct Steps(PathBuf);

impl Steps {
    fn add(&self, step: &str) {
        let mut file = OpenOptions::new();
        let file = file.create(true).append(true).open(self.0.join("steps"));
        writeln!(file.unwrap(), "{step}").unwrap();
    }
}

impl Watched for Steps {
    fn mark_exited(&self, exit_code: u8, reason: &str, memory_pressure: Option<&str>) {
        assert_eq!(memory_pressure, None);
        self.add(&format!("mark_exited {exit_code} {reason}"));
    }

    fn remove_process_file(&self) {
        self.add("remove_process_file");
    }

    fn drain_log(&self) {
        self.add("drain_log");
    }

    fn snapshot(&self) -> Map<String, Value> {
        Map::from_iter([("draining".to_owned(), json!(true))])
    }
}

/// Stops while a hook runs. The hook of the home ends when there is a file `go`, or never.
fn stop(place: &Path) {
    let log = place.join("log");
    let loader = start_python(move |line| {
        let line = json!([line.level_name, line.logger, line.text]);
        fs::write(&log, line.to_string()).unwrap();
    });
    let steps = Arc::new(Steps(place.to_owned()));
    loader.begin_the_stop(&steps, TIME, 7);
    let hooks = loader.clone();
    let home = place.join("home");
    thread::spawn(move || hooks.send_to_hooks(&home, "gateway:startup", &Map::new()));
    while !place.join("home/ran").exists() {
        thread::sleep(Duration::from_millis(1));
    }
    loader.end_the_stop();
    // The watchdog ends the process in this time, or it does not.
    thread::sleep(TIME + Duration::from_secs(1));
    process::exit(0);
}

fn answer(name: &str) -> Value {
    let place = TempDir::new().unwrap();
    let place = place.path().canonicalize().unwrap();
    let ends = if name == "in time" { "True" } else { "False" };
    let hook = format!(
        "import time\nfrom hermes_constants import get_hermes_home\n\n\ndef handle(event, context):\n    \
         (get_hermes_home() / 'ran').touch()\n    while not {ends}:\n        time.sleep(1)\n"
    );
    let hook = [
        ("HOOK.yaml", "name: holds\nevents: [gateway:startup]\n"),
        ("handler.py", &hook),
    ];
    let hook = hook.map(|(file, text)| (format!("home/hooks/holds/{file}"), text.to_owned()));
    write(&place, &hook.into());
    let child = Command::new(env::current_exe().unwrap())
        .args(["--exact", "stops::a_stop_has_its_time_as_in_hermes"])
        .env(PLACE, &place)
        .env("HERMES_HOME", place.join("home"))
        .output()
        .unwrap();
    let read = |file: &str| {
        let text = fs::read_to_string(place.join(file)).unwrap_or_default();
        text.replace(place.to_str().unwrap(), "<place>")
    };
    let json = |text: &str| serde_json::from_str::<Value>(text).ok();
    let record = read("home/logs/gateway-shutdown-watchdog.log");
    let record = record.lines().next().and_then(json);
    let mut record = record.unwrap_or_else(|| json!({}));
    let number = record.as_object_mut().unwrap().remove("pid");
    record.as_object_mut().unwrap().remove("fired_at");
    let number = format!("pid={}", number.unwrap_or_default());
    let stderr = String::from_utf8(child.stderr).unwrap();
    let stderr = stderr.lines().filter(|line| line.contains("pid="));
    let stderr = stderr.map(|line| line.replace(&number, "pid=<n>"));
    json!({
        "code": child.status.code(),
        "steps": read("steps").lines().collect::<Vec<_>>(),
        "log": json(&read("log")).into_iter().collect::<Vec<_>>(),
        "stderr": stderr.collect::<Vec<_>>(),
        "record": record,
    })
}

#[test]
fn a_stop_has_its_time_as_in_hermes() {
    if let Some(place) = env::var_os(PLACE) {
        stop(Path::new(&place));
    }
    for (name, expected) in read("answers.json")["stops"].as_object().unwrap() {
        assert_eq!(answer(name), *expected, "{name}");
    }
}

/// Intent: the same finding. When the gateway stops while its watchdog works, the watchdog ends the process only after it
/// wrote that down, or when nobody can say if it did. The codes are those of the tests of Hermes for these moments.
#[test]
fn a_stop_in_the_last_moment_ends_as_in_hermes() {
    let _loader = LOADER.lock().unwrap();
    let code = CString::new(include_str!("last_moment.py")).unwrap();
    new_log();
    for (moment, codes, lines) in [
        ("during the last question", vec![], 0),
        ("while the worker writes the end down", vec![75], 1),
        ("while the worker decides", vec![75], 1),
    ] {
        let found: (Vec<u8>, bool) = Python::attach(|python| {
            let module =
                PyModule::from_code(python, &code, c"last_moment.py", c"last_moment").unwrap();
            let found = module.call_method1("exits", (moment,)).unwrap();
            found.extract().unwrap()
        });
        assert_eq!(found, (codes, true), "{moment}");
        assert_eq!(new_log().as_array().unwrap().len(), lines, "{moment}");
    }
}
