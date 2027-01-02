use std::{fs, path::Path};

use ferrmes_storage::{StorageProbe, Store, StoreOptions};
use proptest::prelude::*;
use serde_json::{Map, json};
use tokio::{
    io::{AsyncReadExt as _, AsyncWriteExt as _},
    net::{TcpListener, TcpStream},
    time::{Instant, timeout},
};

use super::*;
use crate::{
    ChannelSettings, MessageEvent, Proxies,
    testing::{Log, Oracle, Recorder, compare_generated, read_json},
};

struct Runtime {
    gateway: Recorder,
    case: Value,
    home: PathBuf,
    secondary: String,
    published: Mutex<Vec<Value>>,
}

impl Gateway for Runtime {
    fn handle_message(&self, _event: MessageEvent) {
        panic!("health probes cannot create messages");
    }

    fn await_typed_answer(&self, _: &str) {
        panic!("health probes cannot prompt");
    }

    fn settings(&self) -> ChannelSettings {
        self.gateway.settings()
    }
}

#[async_trait]
impl ApiRuntime for Runtime {
    fn gateway(&self) -> &dyn Gateway {
        self
    }

    async fn answer(&self, call: ApiCall) -> Response {
        panic!("health probes cannot use {:?}", call.route);
    }

    fn served_profile(&self, name: &str) -> Result<Option<ApiProfile>, String> {
        if self.case["outage"] == true {
            return Err("configuration offline".to_owned());
        }
        if name != "default"
            && !(self.case["multiplex"] == true && matches!(name, "alpha" | "empty"))
        {
            return Ok(None);
        }
        Ok(Some(ApiProfile {
            key: (name == "alpha").then(|| self.secondary.clone()),
            home: self.home.clone(),
            model: self.case["model"]
                .as_str()
                .unwrap_or("local-model")
                .to_owned(),
            config_unavailable: self.case["config_unavailable"] == true,
        }))
    }

    fn hermes_profile_exists(&self) -> bool {
        self.case["occupied"] == true
    }
    fn gateway_state_file(&self) -> PathBuf {
        self.home.join("gateway_state.json")
    }
    fn work(&self) -> ApiWork {
        let mut work = ApiWork {
            process_completions: 2,
            active_delegations: 3,
            ..ApiWork::default()
        };
        if self.case["metrics"] == true {
            work.structured_runs = 4;
            work.inflight_runs = 3;
            work.stored_runs = 6;
        }
        if let Some(tasks) = self.case["done"].as_array() {
            work.live_run_tasks = tasks.iter().filter(|done| **done == false).count();
            work.pending_requests = serde_json::from_value(self.case["pending"].clone()).unwrap();
            work.inflight_runs = serde_json::from_value(self.case["inflight"].clone()).unwrap();
        }
        work
    }
    fn publish_api_metrics(&self, metrics: Value) {
        self.published.lock().unwrap().push(metrics);
    }
}

fn settings(case: &Value) -> Value {
    let empty = Map::new();
    let extra = case["extra"].as_object().unwrap_or(&empty);
    let settings = ApiServerSettings::read(
        extra,
        |key| case["env"][key].as_str().map(str::to_owned),
        "default",
    );
    let configured = if case["enabled"] != false {
        Some(true)
    } else if extra.get("_enabled_explicit") == Some(&Value::Bool(true)) {
        Some(false)
    } else {
        None
    };
    let error = match settings.check() {
        Ok(()) => Value::Null,
        Err(ConnectError::Fatal {
            code,
            text,
            is_retryable,
        }) => json!([code, text, is_retryable]),
        Err(other) => panic!("{other}"),
    };
    json!({"host":settings.host,"port":settings.port,"key":settings.key,
        "model":settings.model,"origins":settings.origins,"enabled":settings.enabled(configured,false),
        "valid":error.is_null(),"error":error})
}

#[test]
fn settings_and_startup_guard_match_hermes() {
    let data: Value = read_json("api_server_cases.json");
    let expected: Value = read_json("api_server_answers.json");
    let answers: Vec<_> = data["settings"]
        .as_array()
        .unwrap()
        .iter()
        .map(settings)
        .collect();
    pretty_assertions::assert_eq!(json!(answers), expected["settings"]);
    let extra = data["listener"].as_object().unwrap();
    let settings = ApiServerSettings::read(
        extra,
        |key| (key == "API_SERVER_KEY").then(|| "sample-secondary-key".to_owned()),
        "alpha",
    );
    assert!(settings.enabled(None, false));
    assert!(!settings.enabled(None, true));
    assert!(!settings.enabled(Some(false), false));
    assert_eq!(settings.model, "alpha");
}

#[test]
#[ignore = "uses the pinned Python API server with synthetic configuration"]
fn generated_settings_match_hermes() {
    let oracle = Oracle::start("api_server_oracle.py", &["hermes", "serve"]);
    let key = prop_oneof![
        "[a-zA-Z0-9_ -]{0,38}",
        "[xX _-]{8,45}",
        "your_[a-z]{4,24}_here",
        "sk-x{1,30}"
    ];
    let strategy = (key, any::<i32>(), "[a-z0-9 _+-]{0,16}", "[a-z., ]{0,35}", any::<bool>())
        .prop_map(|(key,port,env_port,origins,enabled)| json!({
            "extra":{"key":"local-test-profile","port":port,"cors_origins":"https://test.local"},
            "env":{"API_SERVER_KEY":key,"API_SERVER_PORT":env_port,"API_SERVER_CORS_ORIGINS":origins},
            "enabled":enabled
        }));
    compare_generated(strategy, oracle, settings);
}

fn start_time() -> DateTime<Utc> {
    DateTime::from_timestamp(1_767_225_600, 250_000_000).unwrap()
}

#[tokio::test]
async fn concurrency_counts_pending_and_unfinished_tasks_except_our_own_slot() {
    let input: Value = read_json("api_server_cases.json");
    let expected: Value = read_json("api_server_answers.json");
    let mut actual = Vec::new();
    for case in input["limits"].as_array().unwrap() {
        let home = tempfile::tempdir().unwrap();
        let (server, runtime) = server(home.path(), &input, case);
        let reservation = if case["reservation"]["active"] == true {
            ApiReservation::Active
        } else {
            ApiReservation::None
        };
        let limited = if let Some(response) =
            server.front().concurrency_limited_response(reservation)
        {
            let (parts, body) = response.into_parts();
            let headers: Map<_, _> = parts
                .headers
                .iter()
                .map(|(k, v)| (k.as_str().to_owned(), json!(v.to_str().unwrap())))
                .collect();
            let body = axum::body::to_bytes(body, 1024).await.unwrap();
            json!({"status":parts.status.as_u16(), "headers":headers, "body":str::from_utf8(&body).unwrap()})
        } else {
            Value::Null
        };
        actual.push(json!({
            "work":runtime.work().active_agent_work_count(),
            "cap":server.state.settings.max_concurrent_runs,
            "limited":limited,
        }));
    }
    assert_eq!(json!(actual), expected["limits"]);
}

fn prepare(home: &Path, case: &Value) {
    if let Some(status) = case.get("runtime") {
        fs::write(home.join("gateway_state.json"), status.to_string()).unwrap();
    }
    if let Some(config) = case["config"].as_str() {
        fs::write(home.join("config.yaml"), config).unwrap();
    }
    let percent = case["disk"].as_f64().unwrap_or(47.0);
    fs::write(home.join("capacity"), format!("{:.0}", percent * 10.0)).unwrap();
    let db = home.join("state.db");
    let kind = case["db"].as_str();
    match kind {
        Some("empty") => fs::write(&db, []).unwrap(),
        Some("directory") => fs::create_dir(&db).unwrap(),
        Some("damaged" | "replaced") => {
            fs::write(&db, b"not a database at all".repeat(100)).unwrap();
        }
        Some("valid") | None => (),
        Some(other) => panic!("unknown state {other}"),
    }
    if kind == Some("replaced") {
        assert_eq!(Store::probe(&db), StorageProbe::Corrupt);
        fs::remove_file(&db).unwrap();
    }
    if matches!(kind, Some("valid" | "replaced")) {
        // A fresh file also exercises the latch. A normal Store refuses to
        // open this path again once the process observed structural damage.
        let healthy = home.join("new.db");
        Store::open(&healthy, StoreOptions::default())
            .unwrap()
            .close()
            .unwrap();
        fs::rename(healthy, db).unwrap();
    }
}

fn server(home: &Path, input: &Value, case: &Value) -> (ApiServer, Arc<Runtime>) {
    prepare(home, case);
    let runtime = Arc::new(Runtime {
        gateway: Recorder::new(&Value::Null, Proxies::default()),
        home: home.to_owned(),
        case: case.clone(),
        secondary: input["secondary_key"].as_str().unwrap().to_owned(),
        published: Mutex::default(),
    });
    let mut settings =
        ApiServerSettings::read(input["listener"].as_object().unwrap(), |_| None, "default")
            .with_gateway_config(&case["config"]);
    if case["wildcard"] == true {
        settings.origins = vec!["*".to_owned()];
    }
    let mut server = ApiServer::new(settings, runtime.clone());
    let state = Arc::get_mut(&mut server.state).unwrap();
    state.now = start_time;
    state.pid = 1234;
    state.disk = |home| {
        let used = fs::read_to_string(home.join("capacity"))?.parse().unwrap();
        Ok(readiness::Disk {
            total: 1000,
            used,
            free: 1000 - used,
        })
    };
    (server, runtime)
}

async fn request(base: &str, case: &Value) -> Value {
    let address = base.strip_prefix("http://").unwrap();
    let mut stream = TcpStream::connect(address).await.unwrap();
    let method = case["method"].as_str().unwrap();
    let path = case["path"].as_str().unwrap();
    let mut head = format!("{method} {path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n");
    if let Some(headers) = case["headers"].as_object() {
        for (name, value) in headers {
            use std::fmt::Write as _;
            write!(head, "{name}: {}\r\n", value.as_str().unwrap()).unwrap();
        }
    }
    head.push_str("\r\n");
    Log::start();
    stream.write_all(head.as_bytes()).await.unwrap();
    let mut bytes = Vec::new();
    timeout(Duration::from_secs(5), stream.read_to_end(&mut bytes))
        .await
        .unwrap()
        .unwrap();
    let raw = str::from_utf8(&bytes).unwrap();
    let (headers, body) = raw.split_once("\r\n\r\n").unwrap();
    let mut lines = headers.split("\r\n");
    let status = lines
        .next()
        .unwrap()
        .split_ascii_whitespace()
        .nth(1)
        .unwrap()
        .parse::<u16>()
        .unwrap();
    let headers = lines
        .map(|line| line.split_once(": ").unwrap())
        .filter(|(name, _)| !matches!(*name, "server" | "date" | "connection"))
        .map(|(name, value)| (name.to_lowercase(), Value::from(value)))
        .collect::<Map<_, _>>();
    let log = Log::lines();
    let warnings: Vec<_> = log
        .iter()
        .filter_map(|v| v.strip_prefix("WARNING gateway.platforms.api_server: "))
        .collect();
    json!({"status":status,"headers":headers,"body":body,"warnings":warnings})
}

#[tokio::test]
async fn http_responses_and_readiness_match_the_running_hermes_server() {
    let data: Value = read_json("api_server_cases.json");
    let expected: Value = read_json("api_server_answers.json");
    let cases = data["requests"].as_array().unwrap();
    let replies = expected["requests"].as_array().unwrap();
    assert_eq!(cases.len(), replies.len());
    // The recorded requests use fresh profiles on a single running adapter.
    // Its workload and clock persist when the next request changes profile.
    let mut work_started = false;
    let mut next_day = false;
    for (i, (case, want)) in cases.iter().zip(replies).enumerate() {
        let home = tempfile::tempdir().unwrap();
        work_started |= case["metrics"] == true;
        next_day |= case["next_day"] == true;
        let mut profile = case.clone();
        profile["metrics"] = json!(work_started);
        let (mut api, _runtime) = server(home.path(), &data, &profile);
        if work_started {
            for n in 1..=25 {
                api.front().record_run(n, Duration::from_millis(n));
            }
        }
        if next_day {
            Arc::get_mut(&mut api.state).unwrap().now = || start_time() + chrono::Duration::days(1);
        }
        let url = api.connect(false).await.unwrap().listener_url.unwrap();
        let got = request(&url, case).await;
        api.disconnect().await;
        pretty_assertions::assert_eq!(&got, want, "request {i}: {case}");
        if !case["db"].is_string() {
            assert!(!home.path().join("state.db").exists());
        }
    }
}

#[tokio::test(start_paused = true)]
async fn port_in_use_is_fatal_after_the_fifth_bind() {
    let mut input: Value = read_json("api_server_cases.json");
    let held = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = held.local_addr().unwrap().port();
    input["listener"]["port"] = Value::from(port);
    let dir = tempfile::tempdir().unwrap();
    let (server, runtime) = server(dir.path(), &input, &Value::Null);
    let start = Instant::now();
    let ConnectError::Fatal {
        code,
        text,
        is_retryable,
    } = server.connect(false).await.unwrap_err()
    else {
        panic!()
    };
    assert_eq!(start.elapsed(), Duration::from_secs(2));
    assert_eq!(code, "api_server_port_in_use");
    assert!(text.contains(&port.to_string()));
    assert!(!is_retryable);
    assert!(runtime.published.lock().unwrap().is_empty());
    drop(held);
    server.connect(true).await.unwrap();
    server.disconnect().await;
}

#[tokio::test(start_paused = true)]
async fn metrics_heartbeat_stops_and_the_port_is_released() {
    let input: Value = read_json("api_server_cases.json");
    let expected: Value = read_json("api_server_answers.json");
    let dir = tempfile::tempdir().unwrap();
    let (server, runtime) = server(dir.path(), &input, &Value::Null);
    let url = server.connect(false).await.unwrap().listener_url.unwrap();
    assert_eq!(server.platform(), Platform::ApiServer);
    let info = server.chat_info("any").await;
    assert_eq!(
        json!({"name":info.name,"type":info.kind.as_str(),"host":info.host,"port":info.port}),
        expected["info"]
    );
    let error = server
        .send(&Recipient::chat("example"), "text")
        .await
        .unwrap_err();
    assert_eq!(json!([false, error.text]), expected["send"]);
    tokio::task::yield_now().await;
    let count = || runtime.published.lock().unwrap().len();
    assert_eq!(count(), 2);
    tokio::time::advance(HEARTBEAT).await;
    tokio::task::yield_now().await;
    assert_eq!(count(), 3);
    server.disconnect().await;
    tokio::time::advance(HEARTBEAT).await;
    assert_eq!(count(), 3);
    let _bound = TcpListener::bind(url.strip_prefix("http://").unwrap())
        .await
        .unwrap();
}

#[tokio::test]
async fn bind_addresses_and_failed_lookups_match_hermes() {
    let data: Value = read_json("api_server_cases.json");
    let expected: Value = read_json("api_server_answers.json");
    let mut got = Vec::new();
    for case in data["addresses"].as_array().unwrap() {
        let host = case["host"].as_str().unwrap();
        let answers = async {
            let addresses = case["addresses"]
                .as_array()
                .ok_or_else(|| std::io::Error::other("no such host"))?;
            Ok(addresses
                .iter()
                .map(|text| std::net::SocketAddr::new(text.as_str().unwrap().parse().unwrap(), 0))
                .collect())
        };
        got.push(network_accessible(host, answers).await);
    }
    assert_eq!(json!(got), expected["addresses"]);
}

#[tokio::test]
async fn refusing_an_invalid_key_precedes_any_attempt_to_listen() {
    let mut input: Value = read_json("api_server_cases.json");
    let expected: Value = read_json("api_server_answers.json");
    let home = tempfile::tempdir().unwrap();
    input["listener"]["key"] = Value::from("");
    input["listener"]["port"] = Value::from(-1);
    let (api, runtime) = server(home.path(), &input, &Value::Null);
    let ConnectError::Fatal {
        code,
        text,
        is_retryable,
    } = api.connect(false).await.unwrap_err()
    else {
        panic!()
    };
    assert_eq!(
        json!([code, text, is_retryable]),
        expected["settings"][0]["error"]
    );
    assert!(runtime.published.lock().unwrap().is_empty());
    api.disconnect().await;
}
