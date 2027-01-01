//! Compare synthetic inputs with test-kit/email_oracle.py, run using
//! Hermes Agent v1.0.8 in a private home.

mod random;
mod wire;
use super::{
    address,
    identity::{self, Authentication},
};
use crate::testing::read_json;
use serde_json::{Value, json};

fn cases(section: &str) -> Vec<(Value, Value)> {
    let section = |file| {
        let mut data: Value = read_json(file);
        let Value::Array(items) = data[section].take() else {
            panic!("missing section {section}")
        };
        items
    };
    [
        ("email_cases.json", "email_answers.json"),
        ("email_regressions.json", "email_regression_answers.json"),
    ]
    .into_iter()
    .flat_map(|(cases, answers)| {
        let (inputs, answers) = (section(cases), section(answers));
        assert_eq!(inputs.len(), answers.len());
        inputs.into_iter().zip(answers)
    })
    .collect()
}

fn field(v: &Value) -> &str {
    v.as_str().unwrap()
}

#[test]
fn authentication_results() {
    for (case, expected) in cases("authentication") {
        let actual = identity::authenticate(field(&case[0]), case[1][0].as_str(), field(&case[2]));
        let passed = !matches!(actual, Authentication::Failed(_));
        assert_eq!(json!([passed, actual.reason()]), expected, "{case}");
    }
}

use std::{
    fs,
    path::Path,
    sync::{Arc, Mutex},
};

use super::{EmailChannel, EmailConfig, EmailSettings, decode};
use crate::{
    Channel, ChannelSettings, ChatKind, ConnectError, FileCache, Gateway, MessageEvent, Proxies,
    RawMessage,
    testing::{Log, Recorder},
};

const MAILBOX: &str = "me@example.test";

struct MailGateway {
    recorder: Recorder,
    callback: Option<Value>,
    asked: Mutex<Vec<Value>>,
    errors: Mutex<Vec<(usize, ConnectError)>>,
}

impl MailGateway {
    fn new(callback: Option<Value>) -> Self {
        Self {
            recorder: Recorder::new(&Value::Null, Proxies::default()),
            callback,
            asked: Mutex::default(),
            errors: Mutex::default(),
        }
    }
}

impl Gateway for MailGateway {
    fn handle_message(&self, event: MessageEvent) {
        self.recorder.handle_message(event);
    }
    fn settings(&self) -> ChannelSettings {
        self.recorder.settings()
    }
    fn await_typed_answer(&self, question_id: &str) {
        self.recorder.await_typed_answer(question_id);
    }
    fn is_sender_authorized(&self, user_id: &str, kind: ChatKind, chat_id: &str) -> Option<bool> {
        let decision = self.callback.as_ref()?;
        self.asked
            .lock()
            .unwrap()
            .push(json!([user_id, kind.as_str(), chat_id]));
        // In the Python harness the synthetic callback may return None.
        // BasePlatformAdapter logs a non-boolean return before converting it
        // to an absent verdict for the channel.
        if decision.is_null() {
            tracing::warn!(target: crate::channel::LOG,"[Email] Authorization check returned NoneType for user {user_id}; treating as unknown");
        }
        decision.as_bool()
    }
    fn notify_fatal_error(&self, error: ConnectError) {
        self.errors
            .lock()
            .unwrap()
            .push((self.recorder.events.lock().unwrap().len(), error));
    }
}

fn home() -> tempfile::TempDir {
    let home = tempfile::tempdir().unwrap();
    fs::write(
        home.path().join("log_hash_salt"),
        (0_u8..32).collect::<Vec<_>>(),
    )
    .unwrap();
    home
}

fn channel(root: &Path, env: Value, extra: EmailConfig, gateway: Arc<MailGateway>) -> EmailChannel {
    let settings = EmailSettings::read(move |name| env[name].as_str().map(str::to_owned), extra);
    EmailChannel::new(
        settings,
        gateway,
        super::EmailAccounts::default(),
        FileCache::new(root.to_path_buf(), None, None),
    )
}

fn extra(case: &Value) -> EmailConfig {
    case.get("extra").map_or_else(EmailConfig::default, |v| {
        serde_json::from_value(v.clone()).unwrap()
    })
}

#[test]
fn profile_settings() {
    let home = home();
    for (case, expected) in cases("settings") {
        let env = &case["env"];
        Log::start();
        let account = channel(
            home.path(),
            env.clone(),
            extra(&case),
            Arc::new(MailGateway::new(None)),
        );
        let s = &account.adapter.settings;
        assert_eq!(
            s.password,
            env["EMAIL_PASSWORD"].as_str().unwrap_or_default()
        );
        assert_eq!(
            s.home_address().as_deref(),
            env["EMAIL_HOME_ADDRESS"].as_str()
        );
        let actual = json!({
            "address":s.address, "imap_host":s.imap.host, "smtp_host":s.smtp.host,
            "imap_port":s.imap.port.parse::<i64>().unwrap(),"smtp_port":s.smtp.port.parse::<i64>().unwrap(),
            "imap_security":s.imap.security.as_str(),"smtp_security":s.smtp.security.as_str(),
            "imap_tls_verify":s.imap.verify,"smtp_tls_verify":s.smtp.verify,
            "poll_interval":s.interval.as_secs(),"authserv_id":s.pin,"require_authenticated_sender":s.require_auth,
            "skip_attachments":s.skip_attachments,"answer_unknown":s.answer_unknown,"allow_all":s.allow_all(),
            "requirements":EmailSettings::requirements_met(|key|env[key].as_str().map(str::to_owned)), "log":Log::lines(),
        });
        pretty_assertions::assert_eq!(actual, expected, "{case}");
    }
}

#[test]
fn sender_addresses() {
    for (case, expected) in cases("identity") {
        assert_eq!(
            address::of_sender(field(&case)).unwrap_or_default(),
            expected,
            "{case}"
        );
    }
}

#[test]
fn text_charsets() {
    for (case, expected) in cases("decode") {
        let data = base16ct::lower::decode_vec(field(&case[0])).unwrap();
        assert_eq!(decode::text(&data, case[1].as_str()), expected, "{case}");
    }
}

#[test]
fn header_words() {
    for (case, expected) in cases("header") {
        assert_eq!(decode::header(field(&case)), expected, "{case}");
    }
}

#[tokio::test]
async fn sender_policy() {
    let home = home();
    for (case, expected) in cases("policy") {
        let gateway = Arc::new(MailGateway::new(Some(case["decision"].clone())));
        let mut env = case["env"].clone();
        env["EMAIL_ADDRESS"] = json!(MAILBOX);
        let account = channel(home.path(), env, extra(&case), gateway.clone());
        Log::start();
        let auth = match field(&case["auth"]) {
            "dmarc=pass" => Authentication::Dmarc,
            reason => Authentication::Failed(reason.to_owned()),
        };
        let accepted = account.adapter.accepts(field(&case["sender"]), &auth).await;
        let actual =
            json!({"accepted":accepted,"asked": *gateway.asked.lock().unwrap(),"log":Log::lines()});
        pretty_assertions::assert_eq!(actual, expected, "{}", case["name"]);
    }
}

fn event_answer(event: &MessageEvent, root: &Path) -> Value {
    let random = super::pattern("_[0-9a-f]{12}([._])");
    let attachments:Vec<_>=event.attachments.iter().map(|attachment| {
        let path = attachment.path.strip_prefix(root).unwrap().to_str().unwrap();
        json!({"path":random.replace(path,"_RANDOM$1"), "hex":base16ct::lower::encode_string(&fs::read(&attachment.path).unwrap()),"type":attachment.media_type})
    }).collect();
    let source = &event.source;
    assert_eq!(event.raw, RawMessage::None);
    json!({
        "text":event.text,"kind":event.kind.as_str(),"message_id":event.message_id,
        "chat":source.chat_id,"chat_kind":source.chat_kind.as_str(),"chat_name":source.chat_name,
        "sender":source.user_id,"name":source.user_name,"bot":source.is_bot,
        "source_id":source.message_id,"reply_to":event.reply_to.as_ref().and_then(|reply|reply.message_id.as_deref()),
        "attachments":attachments,
    })
}

async fn message_answer(case: &Value, root: &Path) -> Value {
    let gateway = Arc::new(MailGateway::new(None));
    let config = EmailConfig {
        skip_attachments: case["skip"] == true,
        ..EmailConfig::default()
    };
    let env = json!({"EMAIL_ADDRESS":MAILBOX,"EMAIL_ALLOW_ALL_USERS":"true","EMAIL_AUTHSERV_ID":"mx.test"});
    let account = channel(root, env, config, gateway.clone());
    let raw = match case["hex"].as_str() {
        Some(hex) => base16ct::lower::decode_vec(hex).unwrap(),
        None => field(&case["mail"]).as_bytes().to_vec(),
    };
    Log::start();
    let mut parsed = Value::Null;
    let mut chat = Value::Null;
    if let Some(mail) = account.adapter.parse(&raw).unwrap() {
        let m = &mail.metadata;
        parsed = json!({
            "sender_addr":m.address,"sender_name":m.name,"subject":m.subject,"message_id":m.id,
            "in_reply_to":m.reply,"sender_authenticated":!matches!(m.auth,Authentication::Failed(_)),
            "auth_reason":m.auth.reason(),"body":mail.body,
        });
        let address = m.address.clone();
        account.adapter.dispatch(mail).await;
        let info = account.chat_info(&address).await;
        chat = json!({"name":info.name,"type":info.kind.as_str(),"chat_id":address,"subject":info.subject});
    }
    let events: Vec<_> = gateway
        .recorder
        .events
        .lock()
        .unwrap()
        .iter()
        .map(|event| event_answer(event, root))
        .collect();
    json!({"parsed":parsed,"events":events,"chat":chat,"log":Log::lines()})
}

// Compare every field with the original recording. The handful of
// differences must match the reviewed before/after pair *and* its path.
fn changes(path: &str, original: &Value, current: &Value, out: &mut Value) {
    if original == current {
        return;
    }
    match (original, current) {
        (Value::Array(left), Value::Array(right)) if left.len() == right.len() => {
            for (i, (left, right)) in left.iter().zip(right).enumerate() {
                changes(&format!("{path}/{i}"), left, right, out);
            }
        }
        (Value::Object(left), Value::Object(right)) if left.keys().eq(right.keys()) => {
            for (key, value) in left {
                changes(&format!("{path}/{key}"), value, &right[key], out);
            }
        }
        _ => out[path] = json!([original, current]),
    }
}

#[tokio::test]
async fn incoming_messages() {
    let home = home();
    let mut decisions = read_json::<Value>("email_decisions.json");
    for (case, expected) in cases("messages") {
        let actual = message_answer(&case, home.path()).await;
        let name = field(&case["name"]);
        if let Some(approved) = decisions.as_object_mut().unwrap().remove(name) {
            assert!(matches!(
                field(&approved["decision"]),
                "ferrmes-7hd" | "ferrmes-zb1"
            ));
            let mut delta = json!({});
            changes("", &expected, &actual, &mut delta);
            pretty_assertions::assert_eq!(delta, approved["changes"], "{name}");
        } else {
            pretty_assertions::assert_eq!(actual, expected, "{name}");
        }
    }
    assert_eq!(decisions, json!({}));
}

#[test]
fn hermes_wrapped_base64_preserves_encoded_replacement_character() {
    let wire=b"Content-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: base64\r\n\r\nYWJj\r\n77 +9\r\n";
    assert_eq!(super::parts::Part::parse(wire, "text/plain").text(), "abc�");
}

#[test]
fn appended_plain_lines_preserve_content_and_ending() {
    use super::parts::Part;
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    // ferrmes-zb1. Cover every amount of base64 padding, optional empty
    // lines and common signatures that are themselves mostly base64 digits.
    for text in ["hello\r\n", "plain", "word", "קצר"] {
        let encoded = STANDARD.encode(text);
        for footer in [
            "-- \r\nsignature\r\n",
            "____\r\nfooter\r\n",
            "Sent by phone\r\n",
            "a b\r\n",
            "ab c\r\n",
            "abc d\r\n",
            "abcd e\r\n",
            "https://example.test/u\r\n",
            "תודה ולהתראות\r\n",
        ] {
            for gap in ["", "\r\n"] {
                let wire = format!(
                    "Content-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: base64\r\n\r\n{encoded}\r\n{gap}{footer}"
                );
                let part = Part::parse(wire.as_bytes(), "text/plain");
                let join = if text.ends_with('\n') { "" } else { "\n" };
                assert_eq!(part.text(), format!("{text}{join}{footer}"));
            }
        }
    }
}
