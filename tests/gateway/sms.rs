//! Conversations by SMS. `test-kit/sms_talks_oracle.py` recorded them with a stand-in for Twilio, and here is the same one.

#[path = "../../crates/channels/src/testing/port.rs"]
pub mod port;
#[expect(dead_code, reason = "other tests use the certificate for localhost")]
#[path = "../../crates/channels/src/testing/tls.rs"]
mod tls;

use std::{
    collections::VecDeque,
    fs, io,
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU32, Ordering},
    },
};

use axum::{
    Json, Router,
    extract::State,
    http::{HeaderMap, StatusCode, Uri, header},
    serve::Listener,
};
use openssl::{base64, hash::MessageDigest, pkey::PKey, sign::Signer, x509::X509};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader},
    net::{TcpListener, TcpStream},
};
use tokio_native_tls::{TlsAcceptor, TlsStream};

use crate::talks::{self, Servers};

const HOST: &str = "api.twilio.com";
const ACCOUNT: &str = "AC0";
const TOKEN: &str = "made-up-token";
const NUMBER: &str = "+15550100";
const URL: &str = "https://agent.example.test/webhooks/twilio";

/// Twilio, behind a proxy that knows only this server.
struct Proxy {
    port: TcpListener,
    tls: TlsAcceptor,
}

impl Proxy {
    async fn open(&self, stream: TcpStream) -> Option<TlsStream<TcpStream>> {
        let mut stream = BufReader::new(stream);
        let (mut head, mut line) = (String::new(), String::new());
        while line != "\r\n" {
            line.clear();
            if stream.read_line(&mut line).await.ok()? == 0 {
                return None;
            }
            head.push_str(&line);
        }
        if !head.starts_with(&format!("CONNECT {HOST}:443 ")) {
            let refusal = b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\n\r\n";
            stream.write_all(refusal).await.ok()?;
            return None;
        }
        stream.write_all(b"HTTP/1.1 200 OK\r\n\r\n").await.ok()?;
        self.tls.accept(stream.into_inner()).await.ok()
    }
}

impl Listener for Proxy {
    type Io = TlsStream<TcpStream>;
    type Addr = ();

    async fn accept(&mut self) -> (Self::Io, ()) {
        loop {
            let (stream, _) = self.port.accept().await.unwrap();
            if let Some(stream) = self.open(stream).await {
                return (stream, ());
            }
        }
    }

    fn local_addr(&self) -> io::Result<()> {
        Ok(())
    }
}

#[derive(Default)]
struct Messages {
    /// The sender, the receiver, the text and the answer of Twilio.
    sent: Mutex<Vec<Value>>,
    /// The next answers to a message that begins with this text.
    fails: Mutex<Vec<(String, VecDeque<Value>)>>,
    last_id: AtomicU32,
}

impl Messages {
    fn next_id(&self) -> String {
        format!("SM{:032}", self.last_id.fetch_add(1, Ordering::Relaxed) + 1)
    }
}

async fn take(
    State(messages): State<Arc<Messages>>,
    uri: Uri,
    headers: HeaderMap,
    form: String,
) -> (StatusCode, Json<Value>) {
    let form = reqwest::Url::parse(&format!("https://{HOST}/?{form}")).unwrap();
    let field = |name: &str| {
        let mut fields = form.query_pairs();
        let found = fields.find_map(|(key, value)| (key == name).then(|| value.into_owned()));
        found.unwrap()
    };
    let (from, to, text) = (field("From"), field("To"), field("Body"));
    let failure = {
        let mut fails = messages.fails.lock().unwrap();
        let mut fails = fails.iter_mut();
        fails.find_map(|(start, answers)| text.starts_with(&*start).then(|| answers.pop_front())?)
    };
    let mut answer = failure.unwrap_or_else(|| json!([201, {"sid": messages.next_id()}]));
    let login = base64::encode_block(format!("{ACCOUNT}:{TOKEN}").as_bytes());
    let is_known = headers
        .get(header::AUTHORIZATION)
        .is_some_and(|given| given == &format!("Basic {login}"));
    if uri.path() != format!("/2010-04-01/Accounts/{ACCOUNT}/Messages.json") || !is_known {
        answer = json!([401, {"message": "Authenticate"}]);
    }
    let sent = json!([from, to, text, answer[0]]);
    messages.sent.lock().unwrap().push(sent);
    let status = u16::try_from(answer[0].as_u64().unwrap()).unwrap();
    let status = StatusCode::from_u16(status).unwrap();
    (status, Json(answer[1].take()))
}

/// Twilio for one talk: it takes the messages of the agent, and brings messages to its web hook.
pub struct Twilio {
    messages: Arc<Messages>,
    proxy: String,
    /// The file with the certificate.
    trust: String,
    /// The port of the web hook.
    port: u16,
}

impl Servers for Twilio {
    const APP: &'static str = "sms";
    const SENT: &'static str = "messages";

    async fn start(case: &Value, folder: &Path) -> Self {
        let (tls, certificate) = tls::self_signed(HOST);
        let certificate = X509::from_der(&certificate.to_der().unwrap()).unwrap();
        let trust = folder.join("twilio.pem");
        fs::write(&trust, certificate.to_pem().unwrap()).unwrap();

        let fails = case["fails"].as_object().into_iter().flatten();
        let fails = fails.map(|(start, answers)| {
            let answers = answers.as_array().unwrap().iter().cloned();
            (start.clone(), answers.collect())
        });
        let messages = Arc::new(Messages {
            fails: Mutex::new(fails.collect()),
            ..Messages::default()
        });
        let port = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let proxy = format!("http://{}", port.local_addr().unwrap());
        let router = Router::new()
            .fallback(take)
            .with_state(Arc::clone(&messages));
        tokio::spawn(async move { axum::serve(Proxy { port, tls }, router).await });
        Self {
            messages,
            proxy,
            trust: trust.to_str().unwrap().to_owned(),
            port: port::free_port(),
        }
    }

    fn variables(&self) -> Value {
        json!({
            "TWILIO_ACCOUNT_SID": ACCOUNT,
            "TWILIO_AUTH_TOKEN": TOKEN,
            "TWILIO_PHONE_NUMBER": NUMBER,
            "SMS_WEBHOOK_PORT": self.port.to_string(),
            "SMS_WEBHOOK_URL": URL,
            "SMS_ALLOWED_USERS": "+15550111",
        })
    }

    fn environment(&self) -> Vec<(&'static str, String)> {
        vec![
            ("HTTPS_PROXY", self.proxy.clone()),
            ("NO_PROXY", "127.0.0.1,localhost".to_owned()),
            ("SSL_CERT_FILE", self.trust.clone()),
        ]
    }

    async fn act(&self, step: &Value) {
        let Some(from) = step["from"].as_str() else {
            return;
        };
        let id = step["sid"].as_str().map(str::to_owned);
        let id = id.unwrap_or_else(|| self.messages.next_id());
        // Twilio signs the fields in the order of their names.
        let fields = [
            ("Body", step["text"].as_str().unwrap()),
            ("From", from),
            ("MessageSid", &id),
            ("To", NUMBER),
        ];
        let port = self.port;
        let url = format!("http://127.0.0.1:{port}/webhooks/twilio");
        let form = reqwest::Url::parse_with_params(&url, fields).unwrap();
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let mut request = client
            .post(url)
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(form.query().unwrap().to_owned());
        if step["signed"] != false {
            let key = PKey::hmac(TOKEN.as_bytes()).unwrap();
            let mut signer = Signer::new(MessageDigest::sha1(), &key).unwrap();
            signer.update(URL.as_bytes()).unwrap();
            for (name, value) in fields {
                signer.update(name.as_bytes()).unwrap();
                signer.update(value.as_bytes()).unwrap();
            }
            let signature = base64::encode_block(&signer.sign_to_vec().unwrap());
            request = request.header("X-Twilio-Signature", signature);
        }
        request.send().await.unwrap();
    }

    fn sent(&self) -> Vec<Value> {
        self.messages.sent.lock().unwrap().clone()
    }

    fn sent_count(&self) -> usize {
        self.messages.sent.lock().unwrap().len()
    }

    fn clean(&self, text: String) -> String {
        text.replace(&self.port.to_string(), "PORT")
    }
}

/// Each person gets the same messages, the model the same texts, and the log the same warnings as in Hermes.
#[tokio::test(flavor = "multi_thread")]
async fn a_talk_by_sms_goes_as_with_hermes() {
    talks::go_as_with_hermes::<Twilio>(include_str!("hermes/sms_talks.json"), 35).await;
}
