use std::{fs, path::Path, time::Duration};

use axum::http::StatusCode;
use rustix::process::Signal;
use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt as _, AsyncWriteExt as _},
    net::{TcpStream, UnixStream},
    time::timeout,
};
use tokio_tungstenite::tungstenite;

use crate::{
    hermes::{CONFIG, cases},
    kit::{A_MOMENT, Client, Gateway, LAST_LINE, command, soon},
};

pub(crate) const QUIET_WINDOW: Duration = Duration::from_millis(250);
/// How long a stop waits for a client that does not close its connection, see `gateway/mod.rs`.
const TIME_TO_SAY_GOODBYE: Duration = Duration::from_secs(5);
const HOLDS_PYTHON: &str = r"
import ctypes, threading, time
from hermes_constants import get_hermes_home
home = get_hermes_home()
def block():
    while not (home / 'go').exists():
        time.sleep(0.02)
    (home / 'held').touch()
    ctypes.PyDLL(None).sleep(2)
def register(ctx):
    threading.Thread(target=block, daemon=True).start()
";

pub(crate) fn reference() -> Value {
    serde_json::from_str(include_str!(
        "../../crates/plugins/tests/hermes/python_runtime.json"
    ))
    .unwrap()
}

pub(crate) fn write(home: &Path, name: &str, text: &str) {
    let path = home.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

pub(crate) fn start(files: &[(&str, &str)]) -> Gateway {
    let folder = tempfile::tempdir().unwrap();
    let home = folder.path().join("home");
    write(
        &home,
        "config.yaml",
        &format!("{CONFIG}\nplugins: {{enabled: [sample]}}\n"),
    );
    for (name, text) in files {
        write(&home, name, text);
    }
    let process = command(&home).env("INVOCATION_ID", "test").spawn().unwrap();
    Gateway::of(folder, home, process)
}

fn start_plugin(python: &str) -> Gateway {
    start(&[
        (
            "plugins/sample/plugin.yaml",
            "name: sample\nversion: 1.0.0\n",
        ),
        ("plugins/sample/__init__.py", python),
    ])
}

pub(crate) async fn marker(gateway: &Gateway, name: &str) {
    soon(async {
        while !gateway.home().join(name).exists() {
            tokio::time::sleep(A_MOMENT).await;
        }
    })
    .await;
}

async fn http(origin: &str, path: &str) -> reqwest::Response {
    reqwest::Client::builder()
        .no_proxy()
        .build()
        .unwrap()
        .get(format!("{origin}{path}"))
        .send()
        .await
        .unwrap()
}

#[tokio::test]
async fn startup_hook_keeps_the_runtime_gate_closed() {
    let mut gateway = start(&[
        (
            "hooks/sample/HOOK.yaml",
            "name: sample\nevents: [gateway:startup]\n",
        ),
        (
            "hooks/sample/handler.py",
            r"
import asyncio
from hermes_constants import get_hermes_home
home = get_hermes_home()
async def handle(event, context):
    (home / 'handling').touch()
    while not (home / 'release').exists():
        await asyncio.sleep(0.02)
",
        ),
    ]);
    marker(&gateway, "handling").await;
    let identity = gateway.identity().await;
    let origin = identity["api_origin"].as_str().unwrap();
    let expected = &reference()["starting"];
    assert_eq!(identity["state"], expected["state"]);
    assert_eq!(identity["capabilities"], json!([]));
    for path in ["/api/status", "/api/ws", "/unknown"] {
        let response = http(origin, path).await;
        assert_eq!(response.status().as_u16(), expected["http_code"]);
        assert_eq!(
            serde_json::from_str::<Value>(&response.text().await.unwrap()).unwrap(),
            expected["http_body"]
        );
    }
    let ticket = gateway.control(&gateway.ticket_request().await).await;
    let ticket = ticket["result"]["ticket"].as_str().unwrap();
    assert!(matches!(Client::open(origin, Some(ticket), &[]).await,
        Err(tungstenite::Error::Http(response)) if response.status().as_u16() == expected["websocket_code"]));
    let mut contender = tokio::process::Command::from(command(gateway.home()));
    contender.env("INVOCATION_ID", "test").kill_on_drop(true);
    assert_eq!(
        soon(contender.status()).await.unwrap().code().unwrap(),
        expected["competitor_exit"]
    );
    assert_eq!(gateway.identity().await["pid"], identity["pid"]);
    write(gateway.home(), "release", "");
    gateway.wait_for_the_start().await;
    assert_eq!(gateway.identity().await["state"], "ready");
    Client::open(origin, Some(ticket), &[])
        .await
        .unwrap()
        .close()
        .await;
    gateway.send_signal(Signal::INT);
    assert!(gateway.wait().await.success());
}

/// Intent: ferrmes-1ca.10.2 and ferrmes-mma.39. A startup hook that blocks without awaiting holds up clients
/// until it returns or yields, matching Hermes's single event loop.
#[tokio::test]
async fn blocking_startup_hook_delays_clients_until_it_returns() {
    for (label, handler) in [
        (
            "sync",
            r"
import time
from hermes_constants import get_hermes_home
home = get_hermes_home()
def handle(event, context):
    (home / 'blocking').touch()
    while not (home / 'release').exists():
        time.sleep(0.02)
",
        ),
        (
            "async",
            r"
import asyncio, time
from hermes_constants import get_hermes_home
home = get_hermes_home()
async def handle(event, context):
    (home / 'blocking').touch()
    while not (home / 'release').exists():
        time.sleep(0.02)
    (home / 'awaiting').touch()
    while not (home / 'finish').exists():
        await asyncio.sleep(0.02)
",
        ),
    ] {
        // First hook yields with await so the test can read api_origin before the second hook blocks the loop.
        let mut gateway = start(&[
            (
                "hooks/01_origin/HOOK.yaml",
                "name: origin\nevents: [gateway:startup]\n",
            ),
            (
                "hooks/01_origin/handler.py",
                r"
import asyncio
from hermes_constants import get_hermes_home
home = get_hermes_home()
async def handle(event, context):
    (home / 'ready_for_origin').touch()
    while not (home / 'go_block').exists():
        await asyncio.sleep(0.02)
",
            ),
            (
                "hooks/02_block/HOOK.yaml",
                "name: block\nevents: [gateway:startup]\n",
            ),
            ("hooks/02_block/handler.py", handler),
        ]);
        marker(&gateway, "ready_for_origin").await;
        let identity = gateway.identity().await;
        let origin = identity["api_origin"].as_str().unwrap().to_owned();
        assert_eq!(identity["state"], "starting", "{label}");

        write(gateway.home(), "go_block", "");
        marker(&gateway, "blocking").await;
        {
            let ask = gateway.identity();
            let web = http(&origin, "/api/status");
            tokio::pin!(ask, web);
            let (control_delay, web_delay) = tokio::join!(
                timeout(QUIET_WINDOW, &mut ask),
                timeout(QUIET_WINDOW, &mut web),
            );
            assert!(
                control_delay.is_err(),
                "{label}: identify was not delayed during blocking startup hook"
            );
            assert!(
                web_delay.is_err(),
                "{label}: HTTP was not delayed during blocking startup hook"
            );
            write(gateway.home(), "release", "");
            let (id, response) = soon(async { tokio::join!(ask, web) }).await;
            assert!(id["pid"].is_number(), "{label}: {id}");
            if label == "async" {
                marker(&gateway, "awaiting").await;
                assert_eq!(id["state"], "starting", "{label}");
                assert_eq!(
                    response.status(),
                    StatusCode::SERVICE_UNAVAILABLE,
                    "{label}"
                );
                write(gateway.home(), "finish", "");
            }
        }
        gateway.wait_for_the_start().await;
        assert_eq!(gateway.identity().await["state"], "ready", "{label}");
        gateway.send_signal(Signal::INT);
        assert!(gateway.wait().await.success(), "{label}");
    }
}

/// Intent: ferrmes-1ca.10.2 and ferrmes-mma.39. A background hook task that blocks without awaiting holds up
/// open chats, control requests, and HTTP requests until it returns or yields, matching Hermes.
#[tokio::test]
async fn blocking_hook_task_delays_open_chat_and_clients() {
    let mut gateway = start(&[
        (
            "hooks/sample/HOOK.yaml",
            "name: sample\nevents: [gateway:startup]\n",
        ),
        (
            "hooks/sample/handler.py",
            r"
import asyncio, time
from hermes_constants import get_hermes_home
home = get_hermes_home()
async def background():
    while not (home / 'go').exists():
        await asyncio.sleep(0.02)
    (home / 'blocking').touch()
    while not (home / 'release').exists():
        time.sleep(0.02)
async def handle(event, context):
    asyncio.get_running_loop().create_task(background())
",
        ),
    ]);
    gateway.wait_for_the_start().await;
    let identity = gateway.identity().await;
    let origin = identity["api_origin"].as_str().unwrap().to_owned();
    let mut chat = gateway.connect().await;
    assert_eq!(
        chat.call("gateway.ping", json!({})).await["result"]["ok"],
        true
    );

    write(gateway.home(), "go", "");
    marker(&gateway, "blocking").await;
    {
        let ask = gateway.identity();
        let web = http(&origin, "/api/status");
        let rpc = chat.call("gateway.ping", json!({}));
        tokio::pin!(ask, web, rpc);
        let (control_delay, web_delay, chat_delay) = tokio::join!(
            timeout(QUIET_WINDOW, &mut ask),
            timeout(QUIET_WINDOW, &mut web),
            timeout(QUIET_WINDOW, &mut rpc),
        );
        assert!(
            control_delay.is_err(),
            "identify was not delayed by blocking hook task"
        );
        assert!(
            web_delay.is_err(),
            "HTTP was not delayed by blocking hook task"
        );
        assert!(
            chat_delay.is_err(),
            "gateway.ping was not delayed by blocking hook task"
        );
        write(gateway.home(), "release", "");
        let (id, response, ping) = soon(async { tokio::join!(ask, web, rpc) }).await;
        assert_eq!(id["state"], "ready");
        assert_ne!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(ping["result"]["ok"], true);
    }
    chat.close().await;
    gateway.send_signal(Signal::INT);
    assert!(gateway.wait().await.success());
}

#[tokio::test]
async fn hook_import_delays_control_until_discovery_resumes() {
    let mut gateway = start(&[
        (
            "hooks/sample/HOOK.yaml",
            "name: sample\nevents: [gateway:startup]\n",
        ),
        (
            "hooks/sample/handler.py",
            r"
import time
from hermes_constants import get_hermes_home
home = get_hermes_home()
(home / 'importing').touch()
while not (home / 'release').exists():
    time.sleep(0.02)
async def handle(event, context):
    pass
",
        ),
    ]);
    marker(&gateway, "importing").await;
    let expected = &reference()["hook_import"];
    {
        let identify = gateway.identity();
        tokio::pin!(identify);
        assert_eq!(
            timeout(QUIET_WINDOW, &mut identify).await.is_err(),
            expected["identify_delayed"]
        );
        write(gateway.home(), "release", "");
        assert_eq!(
            soon(identify).await["pid"].is_number(),
            expected["identify_after_release"]
        );
    }
    gateway.wait_for_the_start().await;
    gateway.send_signal(Signal::INT);
    assert_eq!(gateway.wait().await.code().unwrap(), expected["exit"]);
}

#[tokio::test]
async fn c_code_delays_each_client_without_dropping_requests() {
    let mut gateway = start_plugin(HOLDS_PYTHON);
    gateway.wait_for_the_start().await;
    let identity = gateway.identity().await;
    let origin = identity["api_origin"].as_str().unwrap();
    let mut chat = gateway.connect().await;
    write(gateway.home(), "go", "");
    marker(&gateway, "held").await;
    let control = json!({"protocol": 1, "verb": "identify"});
    {
        let ask = gateway.control(&control);
        let web = http(origin, "/api/status");
        let rpc = chat.call("gateway.ping", json!({}));
        tokio::pin!(ask, web, rpc);
        let (control_delay, web_delay, chat_delay) = tokio::join!(
            timeout(QUIET_WINDOW, &mut ask),
            timeout(QUIET_WINDOW, &mut web),
            timeout(QUIET_WINDOW, &mut rpc),
        );
        let delayed = &reference()["native_block"];
        assert_eq!(control_delay.is_err(), delayed["identify_delayed"]);
        assert_eq!(web_delay.is_err(), delayed["http_delayed"]);
        assert_eq!(chat_delay.is_err(), delayed["websocket_delayed"]);
        let (control, web, chat) = soon(async { tokio::join!(ask, web, rpc) }).await;
        assert_eq!(control["result"]["state"], "ready");
        assert_ne!(web.status(), StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(chat["result"]["ok"], true);
    }
    gateway.send_signal(Signal::INT);
    assert!(gateway.wait().await.success());
}

#[tokio::test]
async fn c_code_delays_sigterm_and_sigint_until_python_can_run() {
    let stopped_by = async |signal| {
        let mut gateway = start_plugin(HOLDS_PYTHON);
        gateway.wait_for_the_start().await;
        write(gateway.home(), "go", "");
        marker(&gateway, "held").await;
        gateway.send_signal(signal);
        assert!(timeout(QUIET_WINDOW, gateway.wait()).await.is_err());
        let log = fs::read_to_string(gateway.home().join("logs/gateway.log")).unwrap();
        assert!(!log.contains("Shutdown context:"), "{log}");
        gateway.wait().await.code().unwrap()
    };
    let (term, interrupt) = tokio::join!(stopped_by(Signal::TERM), stopped_by(Signal::INT));
    assert_eq!(term, reference()["native_block"]["sigterm_after_release"]);
    assert_eq!(
        interrupt,
        reference()["native_block"]["sigint_after_release"]
    );
}

/// The case of the part `holds` with this name, with the answer of Hermes, and a gateway with its plugin.
async fn start_hold(name: &str) -> (Value, Value, Gateway) {
    let cases = cases("holds", include_str!("hermes/holds.json"));
    let (case, answer) = cases
        .into_iter()
        .find(|(case, _)| case["name"] == name)
        .unwrap();
    let no_files = json!({});
    let files = case.get("files").unwrap_or(&no_files).as_object().unwrap();
    let files: Vec<_> = files
        .iter()
        .map(|(name, text)| (name.as_str(), text.as_str().unwrap()))
        .collect();
    let gateway = start(&files);
    gateway.wait_for_the_log(LAST_LINE).await;
    (case, answer, gateway)
}

/// A check of the finished plugin base found a gateway that did not answer while a plugin computed. The event loop of
/// Hermes gets a turn between two parts of that work, and a turn is enough to go on.
#[tokio::test]
async fn a_plugin_that_computes_stops_no_client_and_no_signal() {
    let (case, expected, mut gateway) = start_hold("a thread computes without a pause").await;
    let mut chat = gateway.connect().await;
    write(gateway.home(), "go", "");
    // The parts of its work that the plugin did. It counts them in shared memory, which takes no turn.
    let parts = || {
        let count = fs::read(gateway.home().join("steps")).unwrap();
        u64::from_le_bytes(count.try_into().unwrap())
    };
    soon(async {
        while parts() == 0 {
            tokio::time::sleep(A_MOMENT).await;
        }
    })
    .await;
    let before = parts();
    let mut pings = 0;
    for _ in 0..case["pings"].as_u64().unwrap() {
        let answer = chat.call("gateway.ping", json!({})).await;
        pings += u64::from(answer["result"]["ok"] == true);
    }
    assert_eq!(json!(pings), expected["pings"]);
    let turns = parts() - before;
    // Two for a ping, to read it and to answer. The rest is for a busy computer. A gateway that waits until nobody has
    // the lock takes about twenty.
    assert!(turns < 8 * pings, "{turns} turns for {pings} pings");
    let identity = gateway.identity().await;
    let origin = identity["api_origin"].as_str().unwrap();
    let status = http(origin, "/unknown").await.status();
    assert_eq!(status.as_u16(), expected["http_code"]);
    gateway.send_signal(Signal::TERM);
    assert_eq!(gateway.wait().await.code().unwrap(), expected["exit_code"]);
}

/// A check of the finished plugin base found a stop that waited five seconds for the rest of a request.
#[tokio::test]
async fn half_of_a_first_request_does_not_hold_up_the_stop() {
    let (case, expected, mut gateway) = start_hold("a client sent half of its first request").await;
    let identity = gateway.identity().await;
    let origin = identity["api_origin"].as_str().unwrap();
    let mut client = TcpStream::connect(origin.strip_prefix("http://").unwrap())
        .await
        .unwrap();
    let half = case["half_of_a_request"].as_str().unwrap();
    client.write_all(half.as_bytes()).await.unwrap();
    // A later connection has its answer, so the gateway has the one of `client` too.
    http(origin, "/unknown").await;
    gateway.send_signal(Signal::INT);
    let mut gets = String::new();
    soon(client.read_to_string(&mut gets)).await.unwrap();
    assert_eq!(gets, expected["gets"]);
    assert_eq!(gateway.wait().await.code().unwrap(), expected["exit_code"]);
    let log = fs::read_to_string(gateway.home().join("logs/gateway.log")).unwrap();
    let (_, took) = log.split_once("Gateway stopped (total teardown ").unwrap();
    let took: f64 = took.split_once("s)").unwrap().0.parse().unwrap();
    assert!(took < TIME_TO_SAY_GOODBYE.as_secs_f64(), "{took} s");
}

#[tokio::test]
async fn reload_waits_for_unload_without_blocking_chat_or_identify() {
    let expected = &reference()["unload"];
    tokio::join!(
        check_blocked_unload(Signal::TERM, &expected["SIGTERM"]),
        check_blocked_unload(Signal::INT, &expected["SIGINT"]),
    );
}

async fn check_blocked_unload(first_signal: Signal, expected: &Value) {
    let mut gateway = start_plugin(
        r"
import time
from hermes_constants import get_hermes_home
home = get_hermes_home()
def unload():
    (home / 'unloading').touch()
    while not (home / 'release').exists():
        time.sleep(0.02)
def register(ctx):
    ctx.on_unload(unload)
",
    );
    gateway.wait_for_the_start().await;
    let identity = gateway.identity().await;
    let origin = identity["api_origin"].as_str().unwrap();
    let mut chat = gateway.connect().await;
    let mut reload = UnixStream::connect(gateway.socket_path()).await.unwrap();
    reload
        .write_all(b"{\"protocol\":1,\"verb\":\"reload-plugins\"}\n")
        .await
        .unwrap();
    marker(&gateway, "unloading").await;
    assert_eq!(gateway.identity().await["state"], expected["identify"]);
    assert_eq!(
        chat.call("gateway.ping", json!({})).await["result"]["ok"],
        expected["ping_during"]
    );
    let status = http(origin, "/api/status");
    tokio::pin!(status);
    assert_eq!(
        timeout(QUIET_WINDOW, &mut status).await.is_err(),
        expected["http_pending"]
    );
    gateway.send_signal(first_signal);
    while !chat.next().await.is_null() {}
    assert_eq!(chat.close_code.unwrap(), expected["websocket_close"]);
    assert_eq!(
        gateway.process.try_wait().unwrap().is_none(),
        expected["alive_after_chat_closed"]
    );
    let stopped_status = soon(status).await;
    assert_eq!(
        stopped_status.status().as_u16(),
        expected["http_on_stop"][0]
    );
    assert_eq!(
        stopped_status.text().await.unwrap(),
        expected["http_on_stop"][1]
    );
    gateway.wait_for_the_log("Gateway stopped (").await;
    assert_eq!(
        gateway.home().join("gateway.pid").exists(),
        expected["pid_still_present"]
    );
    soon(async {
        while UnixStream::connect(gateway.socket_path()).await.is_ok() {
            tokio::time::sleep(A_MOMENT).await;
        }
    })
    .await;
    gateway.send_signal(Signal::INT);
    assert_eq!(
        timeout(QUIET_WINDOW, gateway.wait()).await.is_err(),
        expected["alive_after_second"]
    );
    assert!(timeout(QUIET_WINDOW, reload.read_u8()).await.is_err());
    write(gateway.home(), "release", "");
    let mut reply = Vec::new();
    soon(reload.read_to_end(&mut reply)).await.unwrap();
    let reply: Value = serde_json::from_slice(&reply).unwrap();
    assert_eq!(reply["ok"], expected["reload_after_release"]);
    assert_eq!(gateway.wait().await.code().unwrap(), expected["exit"]);
}

#[tokio::test]
async fn hooks_file_reports_the_hermes_storage_or_discovery_failure() {
    for managed in [false, true] {
        let folder = tempfile::tempdir().unwrap();
        let home = folder.path().join("home");
        write(&home, "config.yaml", CONFIG);
        write(&home, "hooks", "not a directory\n");
        for directory in ["cron", "sessions", "logs", "memories"] {
            fs::create_dir_all(home.join(directory)).unwrap();
        }
        let mut gateway = tokio::process::Command::from(command(&home));
        gateway
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        if managed {
            gateway.env("HERMES_MANAGED", "1");
        }
        let output = soon(gateway.kill_on_drop(true).output()).await.unwrap();
        let reference = reference();
        let expected = &reference["hooks_file"][if managed { "managed" } else { "regular" }];
        assert_eq!(output.status.code().unwrap(), expected["exit_code"]);
        let stdout = String::from_utf8(output.stdout).unwrap();
        assert!(stdout.contains("❖ ferrmes Gateway Starting..."), "{stdout}");
        let stderr = String::from_utf8(output.stderr)
            .unwrap()
            .replace(home.to_str().unwrap(), "HOME");
        assert!(
            stderr.contains("Traceback (most recent call last):"),
            "{stderr}"
        );
        assert!(
            stderr
                .lines()
                .any(|line| line == expected["diagnostic"].as_str().unwrap()),
            "{stderr}"
        );
        let expected_context =
            super::brand_oracle::apply_str(expected["context"].as_str().unwrap());
        assert!(stderr.contains(&expected_context), "{stderr}");
        assert!(!stderr.contains("concurrent/futures/_base.py"), "{stderr}");
        assert!(!home.join("gateway.pid").exists());
        assert_eq!(
            fs::read_to_string(home.join("hooks")).unwrap(),
            "not a directory\n"
        );
    }
}

/// Intent: ferrmes-1ca.23. Log redaction keeps verified Hermes v1.0.8 missing names (such as
/// `tools.fal_media_inputs.*` and `fal_key_is_configured`) readable while still redacting real or spoofed secrets.
#[tokio::test]
async fn missing_names_with_secret_like_prefixes_are_logged_in_full() {
    let mut gateway = start(&[
        ("plugins/fal_demo/plugin.yaml", "name: fal_demo\n"),
        (
            "plugins/fal_demo/__init__.py",
            concat!(
                "from tools.fal_media_inputs import prepare_media_inputs\n",
                "from tools.tool_backend_helpers import fal_key_is_configured\n",
                "def register(ctx):\n",
                "    pass\n",
            ),
        ),
        ("plugins/secret_demo/plugin.yaml", "name: secret_demo\n"),
        (
            "plugins/secret_demo/__init__.py",
            concat!(
                "def register(ctx):\n",
                "    raise RuntimeError(\n",
                "        'ferrmes does not have fal_spoofedsecret12345 of Hermes v1.0.8 yet. '\n",
                "        'key=fal_realsecret1234567890'\n",
                "    )\n",
            ),
        ),
        (
            "config.yaml",
            &format!("{CONFIG}plugins:\n  enabled: [fal_demo, secret_demo]\n"),
        ),
    ]);
    gateway.wait_for_the_start().await;
    gateway.send_signal(Signal::INT);
    assert!(gateway.wait().await.success());

    for log_name in ["agent.log", "errors.log"] {
        let content = fs::read_to_string(gateway.home().join("logs").join(log_name)).unwrap();
        assert!(
            content.contains(
                "ferrmes does not have tools.fal_media_inputs.prepare_media_inputs of Hermes v1.0.8 yet."
            ),
            "{log_name} did not keep tools.fal_media_inputs.prepare_media_inputs:\n{content}"
        );
        assert!(
            content.contains(
                "ferrmes does not have tools.tool_backend_helpers.fal_key_is_configured of Hermes v1.0.8 yet."
            ),
            "{log_name} did not keep tools.tool_backend_helpers.fal_key_is_configured:\n{content}"
        );
        assert!(
            !content.contains("tools.***.prepare_media_inputs"),
            "{log_name} redacted fal_media_inputs:\n{content}"
        );
        assert!(
            !content.contains("fal_ke...ured"),
            "{log_name} redacted fal_key_is_configured:\n{content}"
        );
        assert!(
            !content.contains("fal_spoofedsecret12345"),
            "{log_name} leaked spoofed secret:\n{content}"
        );
        assert!(
            !content.contains("fal_realsecret1234567890"),
            "{log_name} leaked real secret:\n{content}"
        );
    }
}
