//! The client talks only to the loopback listener. Prompts, headers,
//! delivery effects, replies and receipt files are the Hermes observations.

mod edge;

use async_trait::async_trait;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    ffi::OsString,
    fs, io,
    os::unix::fs::PermissionsExt as _,
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};
use tempfile::TempDir;

use crate::{
    Admission, Channel, ChannelSettings, ChatInfo, ConnectError, Connected, Gateway, MessageEvent,
    Platform, Proxies, RawMessage, Recipient, SendError, SendResult, Sent,
    testing::{Log, Recorder, read_branded_json, read_json},
    webhooks::{WebhookChannel, WebhookDelivery, WebhookProfile, WebhookRuntime, WebhookSettings},
};

#[derive(Default)]
struct Observations {
    events: Vec<Value>,
    effects: Vec<Value>,
    direct: Vec<bool>,
    step: Value,
    saved: Option<Result<(String, Value), String>>,
}

pub(super) struct Fixture {
    home: TempDir,
    case: Value,
    facts: Arc<Mutex<Observations>>,
    clock: Arc<Mutex<f64>>,
    started: tokio::sync::Notify,
    claimed: tokio::sync::Notify,
    admissions: Option<tokio::sync::Barrier>,
}

impl Fixture {
    pub(super) fn new(case: &Value) -> Self {
        let home = tempfile::tempdir().unwrap();
        for profile in case["profiles"].as_array().into_iter().flatten() {
            fs::create_dir_all(home.path().join("profiles").join(profile.as_str().unwrap()))
                .unwrap();
        }
        Self {
            home,
            case: case.clone(),
            facts: Arc::default(),
            clock: Arc::default(),
            started: tokio::sync::Notify::new(),
            claimed: tokio::sync::Notify::new(),
            admissions: (case["admit_together"] == true).then(|| tokio::sync::Barrier::new(2)),
        }
    }

    fn effects(&self, value: Value) {
        self.facts.lock().unwrap().effects.push(value);
    }

    fn script(&self, name: &str, text: &str) {
        let path = self.home.path().join(name);
        fs::write(&path, text).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }

    fn install(&self) {
        if let Some(plugins) = self.case["plugins"].as_object() {
            for (profile, mode) in plugins {
                let path = self.home.path().join("profiles").join(profile);
                fs::create_dir_all(path.join("plugins/dingtalk")).unwrap();
                fs::write(
                    path.join("config.yaml"),
                    format!("plugins:\n  {}: [dingtalk]\n", mode.as_str().unwrap()),
                )
                .unwrap();
            }
        }
        fs::create_dir(self.home.path().join("scripts")).unwrap();
        self.script(
            "scripts/transform.py",
            "import json,sys\nprint(json.dumps({'name': json.load(sys.stdin)['x']}))",
        );
        self.script("scripts/plain.sh", "printf 'hello world'");
        self.script("scripts/drop.sh", "printf '[SILENT]'");
        self.script("scripts/failure.sh", "exit 2");
        self.script("gh","#!/bin/sh\nprintf '%s\\0' gh \"$@\" > \"$0.files\"\nif test -f \"$0.fail\"; then printf 'failed' >&2;exit 1; fi\n");
        for (field, file) in [
            ("ledger", "webhook_replay_receipts.json"),
            ("subscriptions", "webhook_subscriptions.json"),
        ] {
            if let Some(data) = self.case.get(field) {
                replace(&self.home.path().join(file), data);
            }
        }
    }

    async fn start(self: &Arc<Self>) -> (WebhookChannel, String) {
        let mut extra = json!({"host":"127.0.0.1","port":0,"secret":"INSECURE_NO_AUTH"});
        if let Some(fields) = self.case["extra"].as_object() {
            for (k, v) in fields {
                extra[k] = v.clone();
            }
        }
        assert_eq!(extra["host"], "127.0.0.1");
        assert_eq!(extra["port"], 0);
        let settings =
            WebhookSettings::read(|_| None, self.home.path().to_owned(), Some(true), &extra)
                .unwrap();
        let mut channel = WebhookChannel::new(settings, self.clone());
        let adapter = Arc::get_mut(&mut channel.adapter).unwrap();
        let clock = Arc::clone(&self.clock);
        adapter.clock = Box::new(move || *clock.lock().unwrap());
        adapter.github = self.home.path().join("gh");
        let base = channel.connect(false).await.unwrap().listener_url.unwrap();
        assert!(base.starts_with("http://127.0.0.1:"));
        (channel, base)
    }

    fn process_effects(&self) {
        let path = self.home.path().join("gh.files");
        if path.exists() {
            let data = fs::read_to_string(&path).unwrap();
            fs::remove_file(path).unwrap();
            let command: Vec<_> = data.split_terminator('\0').collect();
            self.effects(json!(["gh", null, command]));
        }
    }

    fn ledger(&self) -> Value {
        let mut saved = json!({});
        let mut profiles = vec![("default", self.home.path().to_owned())];
        for value in self.case["profiles"].as_array().into_iter().flatten() {
            let name = value.as_str().unwrap();
            profiles.push((name, self.home.path().join("profiles").join(name)));
        }
        for (name, home) in profiles {
            let file = home.join("webhook_replay_receipts.json");
            if file.exists() {
                saved[name] = json!([
                    fs::read_to_string(&file).unwrap(),
                    file.metadata().unwrap().permissions().mode() & 0o777
                ]);
            }
        }
        saved
    }
}

impl Gateway for Fixture {
    fn handle_message(&self, _event: MessageEvent) {
        panic!("must report admission")
    }
    fn settings(&self) -> ChannelSettings {
        Recorder::new(&Value::Null, Proxies::default()).settings
    }
    fn await_typed_answer(&self, _id: &str) {
        unreachable!()
    }
}

#[async_trait]
impl WebhookRuntime for Fixture {
    async fn admit_webhook(&self, input: WebhookDelivery) -> Result<Admission, String> {
        if let Some(barrier) = &self.admissions {
            barrier.wait().await;
        }
        if self.case["durable"] == true {
            let frozen = input.snapshot_destination(self)?;
            self.facts.lock().unwrap().saved = Some(Ok((input.route_digest.clone()?, frozen)));
        }
        let event = input.event;
        assert_eq!(event.source.platform, Platform::Webhook);
        let RawMessage::Json(payload) = event.raw else {
            panic!("webhook payload must be represented as JSON")
        };
        let dest = input.destination.unwrap_or_else(|e| json!({"error":e}));
        let source = event.source;
        let mut facts = self.facts.lock().unwrap();
        facts.events.push(json!({"raw":payload,"id":event.message_id,"text":event.text,"type":event.kind.as_str(),"profile":input.profile,
            "chat_id":source.chat_id,"chat_type":source.chat_kind.as_str(),"chat_name":source.chat_name,"user_id":source.user_id,"user_name":source.user_name,
            "allow_control":event.allow_gateway_control,"targets":input.targets,"time":input.timestamp,"toolsets":input.toolsets,"previous":input.previous,
            "route_digest":input.route_digest.unwrap(),"delivery":dest}));
        match facts.step["admission"].as_str() {
            Some("retry") => Err("storage_unavailable".to_owned()),
            Some("broken") => Err("storage_unavailable: database is locked".to_owned()),
            Some("duplicate") => Ok(Admission::Duplicate),
            _ => Ok(Admission::Accepted),
        }
    }

    async fn retained_webhook(&self, _chat_id: &str) -> Option<Result<(String, Value), String>> {
        self.facts.lock().unwrap().saved.clone()
    }

    fn variables(&self) -> HashMap<String, String> {
        HashMap::new()
    }

    fn webhook_profile(&self, name: &str) -> WebhookProfile {
        if self.case["profiles"]
            .as_array()
            .is_some_and(|a| a.iter().any(|p| p == name))
        {
            WebhookProfile::Served(self.home.path().join("profiles").join(name))
        } else if self.case["profiles"].is_null() && name == "default" {
            WebhookProfile::Launch
        } else if name == "parked" {
            WebhookProfile::Parked
        } else {
            WebhookProfile::Unknown
        }
    }

    async fn forward_ingress(
        &self,
        profile: &str,
        tail: &str,
        _request: axum::extract::Request,
    ) -> axum::response::Response {
        use axum::response::IntoResponse as _;
        self.effects(json!(["forward", profile, tail]));
        axum::http::StatusCode::NO_CONTENT.into_response()
    }

    fn webhook_target(
        &self,
        name: &str,
        profile: Option<&str>,
    ) -> Result<Option<Arc<dyn Channel>>, String> {
        if self.case["connected"]
            .as_array()
            .is_some_and(|a| a.iter().any(|p| p == name))
        {
            Ok(Some(Arc::new(Target {
                facts: Arc::clone(&self.facts),
                profile: profile.map(str::to_owned),
                recorder: Recorder::new(&Value::Null, Proxies::default()),
            })))
        } else {
            Ok(None)
        }
    }
    fn target_allowed(
        &self,
        _platform: &str,
        _profile: Option<&str>,
        chat: &str,
        thread: Option<&str>,
    ) -> bool {
        chat != "blocked" && thread != Some("blocked")
    }
    fn home_chat(&self, _platform: &str, profile: Option<&str>) -> Option<String> {
        (self.case["home_chat"] == true).then(|| format!("home-{}", profile.unwrap_or("default")))
    }
    async fn mirror_webhook(
        &self,
        platform: &str,
        profile: Option<&str>,
        chat: &str,
        thread: Option<&str>,
        text: &str,
    ) -> bool {
        self.effects(json!(["mirror",profile,platform,chat,text,{"source_label":"webhook","role":"user","thread_id":thread}]));
        true
    }

    async fn send_webhook_target(
        &self,
        channel: &dyn Channel,
        to: &Recipient,
        text: &str,
        direct: bool,
    ) -> SendResult {
        self.facts.lock().unwrap().direct.push(direct);
        channel.send(to, text).await
    }

    async fn webhook_skill(
        &self,
        profile: Option<&str>,
        name: &str,
        prompt: &str,
    ) -> Result<Option<String>, String> {
        Ok((name == "triage").then(|| format!("{} /{name} {prompt}", profile.unwrap_or("None"))))
    }
    async fn run_webhook_job(
        &self,
        profile: Option<&str>,
        route: &str,
        job: &str,
        context: &str,
    ) -> Result<bool, String> {
        self.effects(json!(["cron", profile, route, job, context]));
        if self.case["hold"] == true {
            self.started.notify_one();
            self.claimed.notified().await;
        }
        Ok(self.facts.lock().unwrap().step["claimed"] != false)
    }
    fn script_environment(&self, home: &Path) -> io::Result<HashMap<OsString, OsString>> {
        Ok(HashMap::from([
            ("HOME".into(), home.into()),
            ("HERMES_HOME".into(), home.into()),
            ("TMPDIR".into(), home.into()),
            ("HERMES_DISABLE_LAZY_INSTALLS".into(), "1".into()),
            ("PATH".into(), "/usr/bin:/bin".into()),
            ("PYTHONDONTWRITEBYTECODE".into(), "1".into()),
        ]))
    }
    fn github_secret(&self, profile: &str, key: &str) -> Option<OsString> {
        (profile == "team" && key == "GH_TOKEN").then(|| OsString::from("fixture-only"))
    }
    fn redact_script_output(&self, text: &str) -> Result<String, String> {
        Ok(text.to_owned())
    }
}

struct Target {
    recorder: Recorder,
    profile: Option<String>,
    facts: Arc<Mutex<Observations>>,
}

#[async_trait]
impl Channel for Target {
    fn platform(&self) -> Platform {
        Platform::Telegram
    }
    fn gateway(&self) -> &dyn Gateway {
        &self.recorder
    }
    async fn connect(&self, _is_reconnect: bool) -> Result<Connected, ConnectError> {
        unreachable!()
    }
    async fn disconnect(&self) {
        unreachable!()
    }
    async fn chat_info(&self, _id: &str) -> ChatInfo {
        unreachable!()
    }
    async fn send(&self, to: &Recipient, content: &str) -> SendResult {
        let mut facts = self.facts.lock().unwrap();
        let metadata = to
            .thread_id
            .as_ref()
            .map(|thread| json!({"thread_id":thread}));
        facts
            .effects
            .push(json!(["send", self.profile, to.chat_id, content, metadata]));
        if facts.step["deliver"] == false {
            Err(SendError::new("not delivered"))
        } else {
            Ok(Sent::default())
        }
    }
}

fn replace(path: &Path, value: &Value) {
    if value.is_null() {
        if path.exists() {
            fs::remove_file(path).unwrap();
        }
        return;
    }
    let text = value
        .as_str()
        .map_or_else(|| crate::wire_json::ascii(value), str::to_owned);
    let temp = path.with_extension("temp");
    fs::write(&temp, text).unwrap();
    let mode = if path.ends_with("webhook_replay_receipts.json") {
        0o664
    } else {
        0o600
    };
    fs::set_permissions(&temp, fs::Permissions::from_mode(mode)).unwrap();
    fs::rename(temp, path).unwrap();
}

async fn request(client: &reqwest::Client, base: &str, step: &Value) -> Value {
    let path = step["path"].as_str().unwrap_or("/webhooks/r");
    let method = step["method"].as_str().unwrap_or("POST").parse().unwrap();
    let mut request = client.request(method, format!("{base}{path}"));
    request = request.header("X-Request-ID", step["id"].as_str().unwrap_or("sample"));
    if let Some(headers) = step["headers"].as_object() {
        for (key, value) in headers {
            request = request.header(
                key,
                reqwest::header::HeaderValue::from_bytes(value.as_str().unwrap().as_bytes())
                    .unwrap(),
            );
        }
    }
    let bytes = if let Some(hex) = step["hex"].as_str() {
        base16ct::lower::decode_vec(hex).unwrap()
    } else {
        step["body"].as_str().unwrap_or("{}").as_bytes().to_vec()
    };
    if step["chunked"] == true {
        let frame = hyper::body::Frame::data(axum::body::Bytes::from(bytes));
        let frames = futures_util::stream::iter([Ok::<_, std::io::Error>(frame)]);
        request = request.body(reqwest::Body::wrap(http_body_util::StreamBody::new(frames)));
    } else {
        request = request.body(bytes);
    }
    let response = request.send().await.unwrap();
    let status = response.status().as_u16();
    let content = response.headers()["Content-Type"]
        .to_str()
        .unwrap()
        .to_owned();
    let allowed = response
        .headers()
        .get("Allow")
        .map(|v| v.to_str().unwrap().to_owned());
    json!([status, content, allowed, response.text().await.unwrap()])
}

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap()
}

async fn settle(channel: &WebhookChannel) {
    channel.adapter.work.close();
    tokio::time::timeout(Duration::from_secs(5), channel.adapter.work.wait())
        .await
        .unwrap();
    channel.adapter.work.reopen();
}

async fn scenario(name: &str) {
    let inputs: Value = read_json("webhook_wire.json");
    let expected: Value = read_branded_json("webhook_protocol.json");
    let case = &inputs["wire"][name];
    let fixture = Arc::new(Fixture::new(case));
    fixture.install();
    *fixture.clock.lock().unwrap() = inputs["time"].as_f64().unwrap();
    let home = fixture.home.path();
    Log::start();
    let (mut channel, mut base) = fixture.start().await;
    let client = client();
    let mut http = Vec::new();
    let mut sent = Vec::new();
    for step in case["steps"].as_array().unwrap() {
        if step["restart"] == true {
            channel.disconnect().await;
            settle(&channel).await;
            (channel, base) = fixture.start().await;
            continue;
        }
        if let Some(contents) = step.get("subscriptions") {
            replace(&home.join("webhook_subscriptions.json"), contents);
            continue;
        }
        if let Some(content) = step["send"].as_str() {
            let chat = step["chat"].as_str().map_or_else(
                || {
                    fixture.facts.lock().unwrap().events.last().unwrap()["chat_id"]
                        .as_str()
                        .unwrap()
                        .to_owned()
                },
                str::to_owned,
            );
            let result = channel.send(&Recipient::chat(chat), content).await;
            sent.push(json!([result.is_ok(), result.err().map(|e| e.text)]));
            continue;
        }
        *fixture.clock.lock().unwrap() += step["advance"].as_f64().unwrap_or_default();
        fixture.facts.lock().unwrap().step = step.clone();
        if step["deliver"] == false {
            fs::write(home.join("gh.fail"), "fail").unwrap();
        }
        let answer = request(&client, &base, step).await;
        assert_eq!(
            answer,
            expected[name]["http"][http.len()],
            "response on {name} step {step}"
        );
        http.push(answer);
        fixture.process_effects();
        if step["settle"] == true {
            settle(&channel).await;
        }
    }
    channel.disconnect().await;
    settle(&channel).await;
    let facts = fixture.facts.lock().unwrap();
    let received = json!({"http":http,"sent":sent,"events":facts.events,"effects":facts.effects,"ledger":fixture.ledger(),"log":super::lines(home)});
    pretty_assertions::assert_eq!(received, expected[name], "scenario {name}");
}

macro_rules! compare{
    ($($name:ident),+ $(,)?)=>{$(
        #[tokio::test]
        async fn $name(){scenario(stringify!($name)).await;}
    )+}
}
compare!(
    health,
    admission,
    json_forms,
    maximum,
    decompression,
    signatures,
    pinned,
    standard_key,
    rate,
    filter,
    event_membership,
    filter_error,
    dynamic,
    profiles,
    direct,
    unavailable,
    malformed,
    blocked,
    no_home,
    disconnected,
    comment,
    cron,
    coalesce,
    batch,
    unclaimed,
    mcp,
    script,
    profile_skills,
    profile_cron,
    moved_platforms,
    two_routes,
    release_group,
    cross_route_batch
);

#[tokio::test]
async fn hermes_plain_script_output_keeps_provider_veto() {
    let fixture = Fixture::new(&json!({}));
    let home = fixture.home.path();
    fs::create_dir_all(home.join("scripts")).unwrap();
    fixture.script("scripts/report.sh", "echo ok");
    for key in ["[SILENT]", "__hermes_ignore__"] {
        let mut payload = json!({key:true});
        assert!(
            !crate::webhooks::script::run(
                &fixture,
                home,
                Duration::from_secs(5),
                &json!("report.sh"),
                &mut payload
            )
            .await
        );
    }
}

#[tokio::test]
async fn hermes_filter_uses_first_accessible_bash_interpreter() {
    if let Some(root) = std::env::var_os("FERRMES_TEST_INTERPRETER_ROOT") {
        let fixture = Fixture::new(&json!({}));
        let home = std::path::PathBuf::from(root);
        for name in ["report.sh", "report.bash"] {
            let mut payload = json!({});
            assert!(
                crate::webhooks::script::run(
                    &fixture,
                    &home,
                    Duration::from_secs(5),
                    &json!(name),
                    &mut payload
                )
                .await
            );
            assert_eq!(payload, json!({"interpreter":"selected"}));
        }
        return;
    }
    let fixture = Fixture::new(&json!({}));
    let home = fixture.home.path();
    fs::create_dir(home.join("scripts")).unwrap();
    fs::create_dir(home.join("blocked")).unwrap();
    fixture.script("scripts/report.sh", "exit 99");
    fixture.script("scripts/report.bash", "exit 99");
    fixture.script("blocked/bash", "#!/bin/sh\nexit 98\n");
    let mode = if rustix::process::getuid().is_root() {
        0o600
    } else {
        0o601
    };
    fs::set_permissions(home.join("blocked/bash"), fs::Permissions::from_mode(mode)).unwrap();
    fixture.script(
        "bash",
        "#!/bin/sh\n: > ran\nprintf '{\"interpreter\":\"selected\"}'\n",
    );
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .arg("hermes_filter_uses_first_accessible_bash_interpreter")
        .env("FERRMES_TEST_INTERPRETER_ROOT", home)
        .env(
            "PATH",
            std::env::join_paths([home.join("blocked"), home.to_owned()]).unwrap(),
        )
        .status()
        .unwrap();
    assert!(status.success());
    assert!(home.join("scripts/ran").is_file());
}
