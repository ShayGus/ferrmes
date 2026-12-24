//! Lets the original Hermes tests call the private functions of the gateway.
//!
//! The test kit starts this test, and sends one line of JSON for each message of `rules/rules.py`. It is not in the
//! program. `test-kit/switch/hkit_bridge.py` is the other side.

use std::{
    env,
    io::{BufRead, BufReader, Write},
    os::unix::net::UnixStream,
    sync::Mutex,
};

use serde_json::{Value, json};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

use super::{
    delivery, pieces,
    rules::{Rules, Which, log, values::SECRET},
};

#[test]
#[ignore = "only the test kit can use it"]
fn answer_the_calls_of_a_hermes_test() {
    let path = env::var_os("HKIT_BRIDGE").expect("the test kit names its socket in HKIT_BRIDGE");
    let calls = UnixStream::connect(path).unwrap();
    let answers = Mutex::new(calls.try_clone().unwrap());
    let send = move |message: &Value| {
        let mut answers = answers.lock().unwrap();
        // The test can end before the answer.
        writeln!(answers, "{message}").ok();
    };
    tracing_subscriber::registry().with(log::layer()).init();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let _inside = runtime.enter();
    runtime.spawn_blocking(delivery::prepare);
    // The tests of the gateway use the helpers of Python, as the Python program does.
    let rules = if env::var_os("HKIT_HELPERS").is_some() {
        Rules::new(pieces::with_helpers(), send)
    } else {
        Rules::new(pieces::all(), send)
    };
    (rules.send)(&json!({"table": rules.table(Which::All), "secret": *SECRET}));
    for line in BufReader::new(calls).lines() {
        rules.receive(&line.unwrap());
    }
}
