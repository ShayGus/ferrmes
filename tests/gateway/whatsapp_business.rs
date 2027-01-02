//! Conversations in `WhatsApp` Business. `test-kit/whatsapp_business_talks_oracle.py` recorded them with a stand-in for
//! the Graph API of Meta, and here is the same one.

use std::{
    collections::{BTreeSet, HashMap, VecDeque},
    fs, io,
    path::Path,
    sync::{
        Arc, LazyLock, Mutex,
        atomic::{AtomicU32, Ordering},
    },
};

use axum::{
    Json, Router,
    body::Bytes,
    extract::State,
    http::{HeaderMap, Method, StatusCode, Uri, header},
    response::{IntoResponse as _, Response},
    serve::Listener,
};
use openssl::{hash::MessageDigest, pkey::PKey, sign::Signer, x509::X509};
use regex::{Regex, bytes};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader},
    net::{TcpListener, TcpStream},
};
use tokio_native_tls::{TlsAcceptor, TlsStream};

use crate::{
    port,
    talks::{self, Servers},
    tls,
};

const HOST: &str = "graph.facebook.com";
const PHONE: &str = "1000100";
const TOKEN: &str = "made-up-token";
const SECRET: &str = "made-up-secret";

/// The ids of the cards are random.
static CARD_IDS: LazyLock<[(Regex, &str); 2]> = LazyLock::new(|| {
    [
        (Regex::new(r#"\b(appr|cl):[^:\s'"]+:"#).unwrap(), "$1:ID:"),
        (
            Regex::new(r#"\bsc:(once|always|cancel):[^\s'"]+"#).unwrap(),
            "sc:$1:ID",
        ),
    ]
});

/// Meta, behind a proxy that knows only this server.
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
    /// The receiver, the kind, the text or the card, and the answer of Meta.
    sent: Mutex<Vec<Value>>,
    /// The `context` object sent with each outbound message (`None` when omitted).
    contexts: Mutex<Vec<Option<Value>>>,
    /// The messages that a typing sign marks as read.
    typing: Mutex<BTreeSet<String>>,
    /// The last card to each number.
    cards: Mutex<HashMap<String, Value>>,
    /// The next answers to a text that begins with this text.
    fails: Mutex<Vec<(String, VecDeque<Value>)>>,
    /// The files that people send, by their ids.
    media: Value,
    last_id: AtomicU32,
}

impl Messages {
    fn next_id(&self) -> u32 {
        self.last_id.fetch_add(1, Ordering::Relaxed) + 1
    }
}

async fn take(
    State(messages): State<Arc<Messages>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let is_owner = headers
        .get(header::AUTHORIZATION)
        .is_some_and(|given| given == &format!("Bearer {TOKEN}"));
    if method == Method::GET {
        let name = uri.path().rsplit('/').next().unwrap();
        let file = &messages.media[name];
        if !is_owner || file.is_null() {
            let unknown = json!({"error": {"message": "Unknown", "code": 100}});
            return (StatusCode::NOT_FOUND, Json(unknown)).into_response();
        }
        let mime = file["mime"].as_str().unwrap().to_owned();
        if uri.path().starts_with("/media/") {
            let bytes = base16ct::lower::decode_vec(file["hex"].as_str().unwrap()).unwrap();
            return ([(header::CONTENT_TYPE, mime)], bytes).into_response();
        }
        let url = format!("https://{HOST}/media/{name}");
        return Json(json!({"url": url, "mime_type": mime, "id": name})).into_response();
    }
    if uri.path() == format!("/v20.0/{PHONE}/media") {
        let field = |pattern: &str| {
            let found = bytes::Regex::new(pattern).unwrap().captures(&body).unwrap();
            String::from_utf8(found[1].to_vec()).unwrap()
        };
        let (name, kind) = (
            field(r#"filename="([^"]*)""#),
            field("name=\"type\"\r\n\r\n([^\r]*)"),
        );
        messages
            .sent
            .lock()
            .unwrap()
            .push(json!(["upload", kind, name, 200]));
        let id = format!("MEDIA{}", messages.next_id());
        return Json(json!({"id": id})).into_response();
    }
    let payload: Value = serde_json::from_slice(&body).unwrap();
    let (status, answer) = answer(&messages, &uri, is_owner, &payload);
    (status, Json(answer)).into_response()
}

/// The answer to a message of the agent.
fn answer(messages: &Messages, uri: &Uri, is_owner: bool, payload: &Value) -> (StatusCode, Value) {
    let is_known = uri.path() == format!("/v20.0/{PHONE}/messages") && is_owner;
    if payload["status"] == "read" {
        let id = payload["message_id"].as_str().unwrap().to_owned();
        messages.typing.lock().unwrap().insert(id);
        if !is_known {
            return (StatusCode::UNAUTHORIZED, json!({"error": {"code": 190}}));
        }
        return (StatusCode::OK, json!({"success": true}));
    }
    let kind = payload["type"].as_str().unwrap();
    let to = payload["to"].as_str().unwrap();
    let text = if kind == "text" {
        payload["text"]["body"].as_str().unwrap_or_default()
    } else {
        ""
    };
    // Each message takes a number, also one that Meta refuses.
    let id = format!("wamid.OUT{}", messages.next_id());
    let failure = {
        let mut fails = messages.fails.lock().unwrap();
        let mut fails = fails.iter_mut();
        fails.find_map(|(start, answers)| text.starts_with(&*start).then(|| answers.pop_front())?)
    };
    let mut answer: Value = failure.unwrap_or_else(|| json!([200, {"messages": [{"id": id}]}]));
    if !is_known {
        let refusal = json!({"error": {"message": "Invalid OAuth access token.", "code": 190}});
        answer = json!([401, refusal]);
    }
    if kind == "interactive" {
        let card = payload[kind].clone();
        messages.cards.lock().unwrap().insert(to.to_owned(), card);
    }
    let content = if kind == "text" {
        json!(text)
    } else {
        payload[kind].clone()
    };
    let sent = json!([to, kind, content, answer[0]]);
    messages.sent.lock().unwrap().push(sent);
    messages
        .contexts
        .lock()
        .unwrap()
        .push(payload.get("context").cloned());
    let status = u16::try_from(answer[0].as_u64().unwrap()).unwrap();
    let status = StatusCode::from_u16(status).unwrap();
    (status, answer[1].take())
}

/// Meta for one talk: it takes the messages of the agent, and brings messages to its web hook.
pub struct Meta {
    messages: Arc<Messages>,
    proxy: String,
    /// The file with the certificate.
    trust: String,
    /// The port of the web hook.
    port: u16,
}

impl Meta {
    /// What Meta says about a message of a person.
    fn message(&self, step: &Value, sender: &str) -> Value {
        let id = step["id"].as_str().map(str::to_owned);
        let id = id.unwrap_or_else(|| format!("wamid.IN{}", self.messages.next_id()));
        let mut message = json!({"from": sender, "id": id, "timestamp": "1767225600"});
        if let Some(file) = step["file"].as_object() {
            let mut file = file.clone();
            let kind = file.shift_remove("type").unwrap();
            let mime = &self.messages.media[file["id"].as_str().unwrap()]["mime"];
            let mime = if mime.is_null() {
                json!("text/plain")
            } else {
                mime.clone()
            };
            file.insert("mime_type".to_owned(), mime);
            message["type"] = kind.clone();
            message[kind.as_str().unwrap()] = Value::Object(file);
            return message;
        }
        let Some(tap) = step["tap"].as_u64() else {
            message["type"] = json!("text");
            message["text"] = json!({"body": step["text"]});
            return message;
        };
        let tap = usize::try_from(tap).unwrap();
        let card = self.messages.cards.lock().unwrap()[step["from"].as_str().unwrap()].clone();
        let (kind, chosen) = if card["type"] == "button" {
            ("button_reply", &card["action"]["buttons"][tap]["reply"])
        } else {
            ("list_reply", &card["action"]["sections"][0]["rows"][tap])
        };
        message["type"] = json!("interactive");
        let reply = json!({"id": chosen["id"], "title": chosen["title"]});
        message["interactive"] = json!({"type": kind, kind: reply});
        message
    }
}

impl Servers for Meta {
    const APP: &'static str = "whatsapp_cloud";
    const SENT: &'static str = "messages";

    async fn start(case: &Value, folder: &Path) -> Self {
        let (tls, certificate) = tls::self_signed(HOST);
        let certificate = X509::from_der(&certificate.to_der().unwrap()).unwrap();
        let trust = folder.join("meta.pem");
        fs::write(&trust, certificate.to_pem().unwrap()).unwrap();

        let fails = case["fails"].as_object().into_iter().flatten();
        let fails = fails.map(|(start, answers)| {
            let answers = answers.as_array().unwrap().iter().cloned();
            (start.clone(), answers.collect())
        });
        let messages = Arc::new(Messages {
            fails: Mutex::new(fails.collect()),
            media: case["media"].clone(),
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
            "WHATSAPP_CLOUD_PHONE_NUMBER_ID": PHONE,
            "WHATSAPP_CLOUD_ACCESS_TOKEN": TOKEN,
            "WHATSAPP_CLOUD_APP_SECRET": SECRET,
            "WHATSAPP_CLOUD_WEBHOOK_HOST": "127.0.0.1",
            "WHATSAPP_CLOUD_WEBHOOK_PORT": self.port.to_string(),
            "WHATSAPP_CLOUD_ALLOWED_USERS": "15550111",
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
        let sender = step["as"].as_str().unwrap_or(from);
        let value = json!({
            "messaging_product": "whatsapp",
            "metadata": {"display_phone_number": "15550100", "phone_number_id": PHONE},
            "contacts": [{"profile": {"name": "Ann"}, "wa_id": sender}],
            "messages": [self.message(step, sender)],
        });
        let change = json!({"field": "messages", "value": value});
        let body = json!({
            "object": "whatsapp_business_account",
            "entry": [{"id": "2000200", "changes": [change]}],
        });
        let body = body.to_string();
        let key = if step["signed"] == false {
            "another-secret"
        } else {
            SECRET
        };
        let key = PKey::hmac(key.as_bytes()).unwrap();
        let mut signer = Signer::new(MessageDigest::sha256(), &key).unwrap();
        signer.update(body.as_bytes()).unwrap();
        let signature = base16ct::lower::encode_string(&signer.sign_to_vec().unwrap());
        let port = self.port;
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        client
            .post(format!("http://127.0.0.1:{port}/whatsapp/webhook"))
            .header(header::CONTENT_TYPE, "application/json")
            .header("X-Hub-Signature-256", format!("sha256={signature}"))
            .body(body)
            .send()
            .await
            .unwrap();
    }

    fn sent(&self) -> Vec<Value> {
        self.messages.sent.lock().unwrap().clone()
    }

    fn sent_count(&self) -> usize {
        self.messages.sent.lock().unwrap().len()
    }

    fn more(&self, case: &Value) -> Value {
        if case["name"] == "a command asks for a yes" {
            // Slash-confirm replies on WhatsApp Business must not attach `context.message_id`.
            let sent = self.messages.sent.lock().unwrap();
            let contexts = self.messages.contexts.lock().unwrap();
            for (msg, ctx) in sent.iter().zip(contexts.iter()) {
                if let Some(body) = msg[2].as_str()
                    && (body.contains("/new cancelled") || body.contains("Session reset!"))
                {
                    assert_eq!(ctx, &None, "slash-confirm reply must omit context: {body}");
                }
            }
        }
        json!({"typing": *self.messages.typing.lock().unwrap()})
    }

    fn clean(&self, text: String) -> String {
        let mut text = text.replace(&self.port.to_string(), "PORT");
        for (pattern, put) in &*CARD_IDS {
            text = pattern.replace_all(&text, *put).into_owned();
        }
        text
    }
}

/// Each person gets the same messages and cards, the model the same texts, and the log the same warnings as in Hermes.
#[tokio::test(flavor = "multi_thread")]
async fn a_talk_in_whatsapp_business_goes_as_with_hermes() {
    talks::go_as_with_hermes::<Meta>(include_str!("hermes/whatsapp_business_talks.json"), 15).await;
}
