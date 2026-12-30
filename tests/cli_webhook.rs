//! Real command captures from test-kit/webhook_cli_oracle.py. No provider,
//! gateway or scheduler runs here. Requests and transfers use loopback peers.

#[path = "../crates/channels/src/testing/tls.rs"]
mod tls;

use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use hmac::{Hmac, KeyInit as _, Mac as _};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use sha2::Sha256;
mod common;
use common as brand_oracle;

use std::{
    collections::BTreeMap, fs, os::unix::fs::PermissionsExt as _, path::Path, time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt as _, AsyncReadExt as _, AsyncWriteExt as _, BufReader},
    net::{TcpListener, TcpStream},
    process::Command,
    task::JoinHandle,
    time::timeout,
};

const STORE: &str = "webhook_subscriptions.json";
const KEY: &str = "example-fixture-only";

#[derive(Deserialize)]
struct Capture {
    case: Case,
    answer: Value,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Certificate {
    SelfSigned,
    WrongIp,
}

#[derive(Deserialize)]
struct Case {
    args: Vec<String>,
    #[serde(default = "enabled")]
    config: Value,
    #[serde(default)]
    env: BTreeMap<String, String>,
    #[serde(default)]
    profiles: Vec<String>,
    #[serde(default)]
    alias: bool,
    #[serde(default)]
    jobs: Map<String, Value>,
    initial: Option<String>,
    dotenv: Option<String>,
    generate: Option<String>,
    reply: Option<(u16, String)>,
    redirects: Option<Vec<(u16, String)>>,
    certificate: Option<Certificate>,
}

fn enabled() -> Value {
    json!({"enabled":true})
}

// Serve every dial until the CLI exits, including any unexpected retries.
async fn capture_tls(mut command: Command, listener: TcpListener) -> (std::process::Output, u32) {
    let mut attempts = 0;
    let mut output = std::pin::pin!(command.output());
    loop {
        tokio::select! {
            connection = listener.accept() => {
                let (socket, _) = connection.unwrap();
                attempts += 1;
                assert!(tls::SELF_SIGNED.accept(socket).await.is_err());
            }
            result = &mut output => return (result.unwrap(), attempts),
        }
    }
}

impl Case {
    fn install(&self, profile: &Path, port: Option<u16>, ftp: u16) {
        fs::create_dir(profile).unwrap();
        let config = port.map_or_else(
            || self.config.clone(),
            |port| json!({"enabled":true,"extra":{"host":"127.0.0.1","port":port}}),
        );
        if !config.is_null() {
            let file = json!({"platforms":{"webhook":config}});
            fs::write(profile.join("config.yaml"), file.to_string()).unwrap();
        }
        if let Some(dotenv) = &self.dotenv {
            fs::write(
                profile.join(".env"),
                substitute(dotenv, port.unwrap_or_default(), ftp),
            )
            .unwrap();
        }
        for name in &self.profiles {
            let dir = profile.join("profiles").join(name);
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("config.yaml"), "{}").unwrap();
        }
        for (name, jobs) in &self.jobs {
            let cron = if name == "default" {
                profile.join("cron")
            } else {
                profile.join("profiles").join(name).join("cron")
            };
            fs::create_dir_all(&cron).unwrap();
            fs::write(cron.join("jobs.json"), json!({"jobs":jobs}).to_string()).unwrap();
        }
        if let Some(contents) = &self.initial {
            let file = profile.join(STORE);
            fs::write(&file, contents).unwrap();
            fs::set_permissions(file, fs::Permissions::from_mode(0o644)).unwrap();
        }
    }

    fn record_file(&self, path: &Path, stdout: &mut String) -> Value {
        let mut contents = fs::read_to_string(path).unwrap();
        let mode = fs::metadata(path).unwrap().permissions().mode() & 0o777;
        if matches!(self.args[0].as_str(), "subscribe" | "add")
            && let Ok(data) = serde_json::from_str::<Map<String, Value>>(&contents)
        {
            if let Some(name) = &self.generate {
                let secret = data[name]["secret"].as_str().unwrap();
                assert_eq!(secret.len(), 43);
                assert!(
                    secret
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
                );
                assert!(!stdout.contains(secret));
                let mask = format!("{}...{}", &secret[..4], &secret[39..]);
                assert!(stdout.contains(&mask));
                *stdout = stdout.replace(&mask, "<MASK>");
                contents = contents.replace(secret, "<GENERATED>");
            }
            for route in data.values() {
                if let Some(stamp) = route["created_at"].as_str() {
                    assert_eq!(stamp.len(), 20);
                    let created = stamp.parse::<DateTime<Utc>>().unwrap();
                    assert_eq!(
                        created.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
                        stamp
                    );
                    assert!(created.timestamp().abs_diff(Utc::now().timestamp()) < 60);
                    contents = contents.replace(stamp, "<TIME>");
                }
            }
        }
        json!({"mode":mode,"contents":contents})
    }

    async fn run(&self, followed: usize, sessions: Option<Vec<Session>>) -> Value {
        let home = tempfile::tempdir().unwrap();
        let profile = home.path().join("profile");
        let ftp = match sessions {
            Some(sessions) => Some(FtpPeer::start(sessions).await),
            None => None,
        };
        let ftp_port = ftp.as_ref().map_or(0, |peer| peer.port);
        let tls = if self.certificate.is_some() {
            Some(TcpListener::bind(("127.0.0.1", 0)).await.unwrap())
        } else {
            None
        };
        let tls_port = tls.as_ref().map_or(0, |s| s.local_addr().unwrap().port());
        let server = if let Some((status, response)) = &self.reply {
            Some(
                Peer::start(
                    *status,
                    response.clone(),
                    self.redirects.clone().unwrap_or_default(),
                    followed,
                    ftp_port,
                    tls_port,
                )
                .await,
            )
        } else {
            None
        };
        self.install(&profile, server.as_ref().map(|peer| peer.port), ftp_port);
        let alias = home.path().join(".hermes/custom");
        if self.alias {
            fs::create_dir(home.path().join(".hermes")).unwrap();
            std::os::unix::fs::symlink(&profile, &alias).unwrap();
        }
        let port = server.as_ref().map_or(0, |peer| peer.port);
        let variables = self
            .env
            .iter()
            .map(|(k, v)| (k, substitute(v, port, ftp_port)));
        let mut command = Command::new(env!("CARGO_BIN_EXE_ferrmes"));
        command
            .kill_on_drop(true)
            .env_clear()
            .env("HOME", home.path())
            .env("HERMES_HOME", if self.alias { &alias } else { &profile })
            .env("TMPDIR", home.path())
            .env("HERMES_DISABLE_LAZY_INSTALLS", "1")
            .env("COLUMNS", "80")
            .env("LANG", "C.UTF-8")
            .env("TOKIO_WORKER_THREADS", "1")
            .env("NO_PROXY", "*")
            .envs(variables)
            .current_dir(home.path())
            .arg("webhook")
            .args(&self.args);
        let (output, attempts) = if let Some(listener) = tls {
            if matches!(self.certificate, Some(Certificate::WrongIp)) {
                let certificate =
                    openssl::x509::X509::from_der(&tls::CERTIFICATE.to_der().unwrap()).unwrap();
                let trust = home.path().join("local-ca.pem");
                fs::write(&trust, certificate.to_pem().unwrap()).unwrap();
                command.env("SSL_CERT_FILE", trust);
            }
            capture_tls(command, listener).await
        } else {
            (command.output().await.unwrap(), 0)
        };
        if let Some(ftp) = ftp {
            ftp.finish().await;
        }
        let mut stdout = String::from_utf8(output.stdout).unwrap();
        let stderr = String::from_utf8(output.stderr).unwrap();
        let mut answer = json!({"exit":output.status.code(),"stderr":stderr});
        if self.certificate.is_some() {
            answer["handshakes"] = json!(attempts);
        }
        if let Some(server) = server {
            stdout = stdout.replace(&format!(":{}/", server.port), ":<PORT>/");
            answer["request"] = self.requests(server, &stdout, &stderr).await;
        }
        let file = profile.join(STORE);
        if file.is_file() {
            answer["file"] = self.record_file(&file, &mut stdout);
        }
        answer["stdout"] = Value::String(stdout);
        answer
    }

    async fn requests(&self, server: Peer, stdout: &str, stderr: &str) -> Value {
        let mut requests = timeout(Duration::from_secs(3), server.task)
            .await
            .unwrap_or_else(|_| {
                panic!(
                    "missing loopback request for {:?}: {stdout} {stderr}",
                    self.args
                )
            })
            .unwrap()
            .into_iter();
        let mut first = requests.next().unwrap();
        let original = first.headers.clone();
        first.verify(self);
        let mut captured = json!({"path":first.path,"headers":first.headers,"body":first.body});
        if self.redirects.is_some() {
            let mut redirects = Vec::new();
            for mut request in requests {
                for (name, value) in &mut request.headers {
                    if let Some(verified) = first.headers.get(name)
                        && Some(verified) != original.get(name)
                    {
                        assert_eq!(Some(&*value), original.get(name));
                        value.clone_from(verified);
                    }
                }
                redirects.push(json!({"path":request.path,"method":request.method,"headers":request.headers,"body":request.body}));
            }
            captured["redirects"] = Value::Array(redirects);
        }
        captured
    }
}

fn substitute(value: &str, port: u16, ftp: u16) -> String {
    value
        .replace("<PORT>", &port.to_string())
        .replace("<FTP>", &ftp.to_string())
        .replace("<LOGIN>", "sample:synthetic%20fixture")
}

type Session = Vec<(String, String)>;

struct FtpPeer {
    port: u16,
    task: JoinHandle<TcpListener>,
}

impl FtpPeer {
    async fn start(sessions: Vec<Session>) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let task = tokio::spawn(async move {
            for session in sessions {
                let (socket, _) = listener.accept().await.unwrap();
                Self::verify(socket, port, session).await;
            }
            listener
        });
        Self { port, task }
    }

    async fn finish(self) {
        let listener = timeout(Duration::from_secs(3), self.task)
            .await
            .expect("missing FTP session")
            .unwrap()
            .into_std()
            .unwrap();
        // The child has exited. No extra connections may be queued, even
        // when Hermes used a proxy or refused a redirect before connecting.
        assert_eq!(
            listener.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
    }

    async fn verify(socket: TcpStream, port: u16, session: Session) {
        let mut control = BufReader::new(socket);
        let mut data = None;
        for (index, (direction, line)) in session.into_iter().enumerate() {
            match direction.as_str() {
                "client" => {
                    let mut actual = String::new();
                    control.read_line(&mut actual).await.unwrap();
                    let expected = match line.as_str() {
                        "PASS <ANONYMOUS>" => "PASS anonymous@".to_owned(),
                        "PASS <CHECKED>" => "PASS synthetic fixture".to_owned(),
                        _ => line.replace("<FTP>", &port.to_string()),
                    };
                    // Never include a password in a failed assertion.
                    assert!(
                        actual == format!("{expected}\r\n"),
                        "FTP command at step {index}"
                    );
                }
                "server" if line.contains("<DATA>") => {
                    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
                    let [high, low] = listener.local_addr().unwrap().port().to_be_bytes();
                    let response = line.replace("<DATA>", &format!("{high},{low}"));
                    control
                        .write_all(format!("{response}\r\n").as_bytes())
                        .await
                        .unwrap();
                    let (socket, _) = listener.accept().await.unwrap();
                    assert!(data.replace(socket).is_none());
                }
                "server" => {
                    control
                        .write_all(format!("{line}\r\n").as_bytes())
                        .await
                        .unwrap();
                    if line.starts_with(['4', '5']) {
                        data = None;
                    }
                }
                "data" => {
                    let mut socket = data.take().unwrap();
                    socket
                        .write_all(&base16ct::lower::decode_vec(line).unwrap())
                        .await
                        .unwrap();
                    socket.shutdown().await.unwrap();
                }
                _ => panic!("invalid FTP recording"),
            }
        }
        assert_eq!(
            control.read(&mut [0; 1]).await.unwrap(),
            0,
            "unexpected FTP command"
        );
    }
}

struct Peer {
    port: u16,
    task: JoinHandle<Vec<Request>>,
}

impl Peer {
    async fn start(
        status: u16,
        reply: String,
        redirects: Vec<(u16, String)>,
        followed: usize,
        ftp: u16,
        tls: u16,
    ) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let task = tokio::spawn(async move {
            let mut replies = vec![];
            for index in 0..=followed {
                let (socket, _) = listener.accept().await.unwrap();
                let mut reader = BufReader::new(socket);
                let request = Request::read(&mut reader, port, ftp).await;
                if index == 0 {
                    assert_eq!(request.method, "POST");
                } else {
                    assert!(matches!(request.method.as_str(), "GET" | "CONNECT"));
                }
                replies.push(request);
                let (code, location, text) = if let Some((code, value)) = redirects.get(index) {
                    let value = substitute(value, port, ftp).replace("<TLS>", &tls.to_string());
                    if value.contains("://") {
                        let target = reqwest::Url::parse(&value).unwrap();
                        assert_eq!(target.host_str(), Some("127.0.0.1"));
                        let expected = match target.scheme() {
                            "ftp" => ftp,
                            "https" if tls != 0 => tls,
                            _ => port,
                        };
                        assert_ne!(expected, 0);
                        assert_eq!(target.port(), Some(expected));
                    } else {
                        assert!(!value.starts_with("//"));
                    }
                    (*code, format!("Location: {value}\r\n"), "redirect response")
                } else {
                    (status, String::new(), reply.as_str())
                };
                let code = StatusCode::from_u16(code).unwrap();
                let data = format!(
                    "HTTP/1.1 {code}\r\n{location}Content-Length: {}\r\nConnection: close\r\n\r\n{text}",
                    text.len()
                );
                reader.write_all(data.as_bytes()).await.unwrap();
            }
            replies
        });
        Self { port, task }
    }
}

struct Request {
    method: String,
    path: String,
    headers: BTreeMap<String, String>,
    body: String,
}

impl Request {
    async fn read(reader: &mut BufReader<TcpStream>, port: u16, ftp: u16) -> Self {
        let mut line = String::new();
        reader.read_line(&mut line).await.unwrap();
        let (verb, path) = line.split_once(' ').unwrap();
        let method = verb.to_owned();
        let path = path.strip_suffix(" HTTP/1.1\r\n").unwrap();
        let path = if method == "CONNECT" {
            assert_eq!(path, format!("127.0.0.1:{port}"));
            "127.0.0.1:<PORT>".to_owned()
        } else {
            path.replace(&format!(":{port}/"), ":<PORT>/")
                .replace(&format!(":{ftp}/"), ":<FTP>/")
        };
        let mut headers = BTreeMap::new();
        loop {
            line.clear();
            assert_ne!(reader.read_line(&mut line).await.unwrap(), 0);
            if line == "\r\n" {
                break;
            }
            let (key, value) = line.trim_end().split_once(':').unwrap();
            assert!(
                headers
                    .insert(key.to_ascii_lowercase(), value.trim_start().to_owned())
                    .is_none()
            );
        }
        let target = if path.starts_with("ftp://") {
            ftp
        } else {
            port
        };
        assert_eq!(
            headers.remove("host").unwrap(),
            format!("127.0.0.1:{target}")
        );
        let length = if method == "POST" {
            headers
                .remove("content-length")
                .unwrap()
                .parse::<usize>()
                .unwrap()
        } else {
            assert!(
                !headers.contains_key("content-length") && !headers.contains_key("content-type")
            );
            0
        };
        let mut bytes = vec![0; length];
        reader.read_exact(&mut bytes).await.unwrap();
        Self {
            method,
            path,
            headers,
            body: String::from_utf8(bytes).unwrap(),
        }
    }

    fn verify(&mut self, case: &Case) {
        let routes: Value = serde_json::from_str(case.initial.as_ref().unwrap()).unwrap();
        let kind = routes["r"]["signature"].as_str();
        if kind == Some("gitlab") {
            let token = self.headers.get_mut("x-gitlab-token").unwrap();
            assert_eq!(token, KEY);
            *token = "<VERIFIED>".into();
        } else {
            let mut mac = Hmac::<Sha256>::new_from_slice(KEY.as_bytes()).unwrap();
            let (name, prefix) = match kind {
                Some("linear") => ("linear-signature", ""),
                Some("github") => ("x-hub-signature-256", "sha256="),
                _ => {
                    let stamp = self.headers.get_mut("x-webhook-timestamp").unwrap();
                    assert!(
                        stamp
                            .parse::<i64>()
                            .unwrap()
                            .abs_diff(Utc::now().timestamp())
                            < 60
                    );
                    mac.update(stamp.as_bytes());
                    mac.update(b".");
                    *stamp = "<TIME>".into();
                    ("x-webhook-signature-v2", "")
                }
            };
            mac.update(self.body.as_bytes());
            let hex = base16ct::lower::encode_string(&mac.finalize().into_bytes());
            let actual = self.headers.get_mut(name).unwrap();
            assert_eq!(*actual, format!("{prefix}{hex}"));
            *actual = format!("{prefix}<VERIFIED>");
        }
        if case.args[0] == "test"
            && !case
                .args
                .iter()
                .any(|s| s == "--payload" || s.starts_with("--payload="))
        {
            let payload: Value = serde_json::from_str(&self.body).unwrap();
            let token = payload["id"].as_str().unwrap();
            assert_eq!(token.len(), 16);
            assert!(
                token
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            );
            self.body = self.body.replace(token, "<ID>");
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Group {
    Usage,
    Lifecycle,
    Profiles,
    Post,
    Transport,
    Ftp,
}

impl Capture {
    fn group(&self, name: &str) -> Group {
        if self.answer["exit"] == 2 || name.starts_with("help") || name == "usage" {
            Group::Usage
        } else if name.starts_with("ftp_") {
            Group::Ftp
        } else if name.starts_with("proxy_") || name.starts_with("redirect_") {
            Group::Transport
        } else if self.case.reply.is_some() {
            Group::Post
        } else if !self.case.jobs.is_empty()
            || self.case.args.iter().any(|s| s == "--route-profile")
        {
            Group::Profiles
        } else {
            Group::Lifecycle
        }
    }
}

async fn compare(group: Group, count: usize) {
    let captures: BTreeMap<String, Capture> =
        serde_json::from_str(include_str!("../crates/channels/hermes/webhook_cli.json")).unwrap();
    assert_eq!(captures.len(), 151);
    let mut checked = 0;
    for (name, mut record) in captures {
        if record.group(&name) == group {
            let followed = record.answer["request"]["redirects"]
                .as_array()
                .map_or(0, Vec::len);
            let sessions = record
                .answer
                .as_object_mut()
                .unwrap()
                .remove("ftp")
                .map(|steps| serde_json::from_value(steps).unwrap());
            assert_eq!(sessions.is_some(), group == Group::Ftp);
            // The first session in the timeout case ends at TYPE. Its peer
            // waits for EOF as the real client reaches its 10s deadline.
            let limit = if name == "ftp_retry_timeout" { 30 } else { 20 };
            let result = timeout(
                Duration::from_secs(limit),
                record.case.run(followed, sessions),
            )
            .await
            .unwrap_or_else(|_| panic!("command {name} timed out"));
            assert_eq!(result, brand_oracle::apply_json(record.answer), "{name}");
            checked += 1;
        }
    }
    assert_eq!(checked, count);
}

#[tokio::test]
async fn webhook_usage_and_errors() {
    compare(Group::Usage, 30).await;
}

#[tokio::test]
async fn webhook_subscription_lifecycle() {
    compare(Group::Lifecycle, 33).await;
}

#[tokio::test]
async fn webhook_profiles_and_cron() {
    compare(Group::Profiles, 18).await;
}

#[tokio::test]
async fn webhook_signed_tests_and_batches() {
    compare(Group::Post, 15).await;
}

#[tokio::test]
async fn webhook_proxies_and_redirects() {
    compare(Group::Transport, 18).await;
}

#[tokio::test]
async fn webhook_ftp_redirects() {
    compare(Group::Ftp, 37).await;
}
