//! Replay the loopback transcripts recorded by test-kit/email_wire.py.
//! The server writes its recorded replies only after receiving the exact
//! command. An omitted command or an extra fetch fails the test.

use std::{
    path::Path,
    sync::{Arc, LazyLock},
    time::Duration,
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use openssl::{hash::MessageDigest, pkey::PKey, sign::Signer};
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use tokio::{
    io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader},
    net::TcpListener,
    time::timeout,
};
use tokio_util::task::AbortOnDropHandle;

use super::super::{
    EmailAccounts, EmailChannel, EmailSettings, pattern,
    smtp::hostname::TEST_CLIENT,
    transport::{Stream, TEST_ROOT},
};
use super::{MAILBOX, MailGateway, event_answer, extra, field, home};
use crate::{
    Channel, ConnectError, FileCache, Image, Notices, Recipient, SendResult,
    testing::{
        Log, read_branded_json, read_json,
        tls::{CERTIFICATE, SELF_SIGNED},
    },
};

const PASSWORD: &str = "test value";
const SENDER: &str = "sender@example.test";
type Transcript = Vec<Vec<(String, String)>>;

fn normalize(text: &str) -> String {
    static ID: LazyLock<regex::Regex> = LazyLock::new(|| pattern("<hermes-[a-f0-9]{12}@"));
    static BOUNDARY: LazyLock<regex::Regex> = LazyLock::new(|| pattern(r"={15}\d{19}=="));
    static DATE: LazyLock<regex::Regex> = LazyLock::new(|| {
        pattern(r"(?m)^Date: \w{3}, \d\d \w{3} \d{4} \d\d:\d\d:\d\d [+-]\d{4}\r$")
    });
    let text = ID.replace_all(text, "<hermes-ID@");
    let text = BOUNDARY.replace_all(&text, "<BOUNDARY>");
    DATE.replace_all(&text, "Date: DATE\r").into_owned()
}

fn check_credentials(command: &str, expected: &str, account: &str) -> bool {
    let credentials = match expected {
        "LOGIN <ACCOUNT> <PASSWORD>" => format!("LOGIN {account} \"{PASSWORD}\""),
        "AUTH PLAIN <CREDENTIALS>" => format!(
            "AUTH PLAIN {}",
            STANDARD.encode(format!("\0{account}\0{PASSWORD}"))
        ),
        "AUTH LOGIN <ACCOUNT>" => format!("AUTH LOGIN {}", STANDARD.encode(account)),
        "<PASSWORD>" => STANDARD.encode(PASSWORD),
        "<CHALLENGE RESPONSE>" => {
            let key = PKey::hmac(PASSWORD.as_bytes()).unwrap();
            let mut mac = Signer::new(MessageDigest::md5(), &key).unwrap();
            mac.update(b"synthetic nonce").unwrap();
            let digest = base16ct::lower::encode_string(&mac.sign_to_vec().unwrap());
            STANDARD.encode(format!("{account} {digest}"))
        }
        _ => return false,
    };
    assert!(command == credentials, "did not match {expected}");
    true
}

async fn check_data(reader: &mut BufReader<Stream>, expected: &str) {
    let mut text = String::new();
    loop {
        let mut line = String::new();
        assert_ne!(reader.read_line(&mut line).await.unwrap(), 0);
        if line == ".\r\n" {
            break;
        }
        text.push_str(&line);
    }
    let mail = normalize(&text);
    if let Some(digest) = expected.strip_prefix("SHA256 ") {
        // Normalize the approved standalone Subject branding ("ferrmes" -> "Hermes Agent",
        // ferrmes-mma.48) before verifying the recorded SHA-256 of the entire MIME payload.
        let mail_for_digest = mail
            .replacen(
                "Subject: Re: ferrmes\r\n",
                "Subject: Re: Hermes Agent\r\n",
                1,
            )
            .replacen("Subject: ferrmes\r\n", "Subject: Hermes Agent\r\n", 1);
        assert_eq!(
            base16ct::lower::encode_string(&Sha256::digest(mail_for_digest)),
            digest
        );
    } else {
        pretty_assertions::assert_eq!(mail, expected);
    }
}

async fn exchange(
    mut reader: BufReader<Stream>,
    commands: Vec<(String, String)>,
    imap: bool,
    account: &str,
) {
    for (idx, (expected, response)) in commands.iter().enumerate() {
        if expected == "<TLS>" {
            let result = SELF_SIGNED.accept(reader.into_inner()).await;
            if !response.is_empty() {
                // Python's symbolic alert names retain the historical TLS
                // version. OpenSSL's spelling of that prefix varies by release.
                let alert = match response.as_str() {
                    "TLSV1_ALERT_UNKNOWN_CA" => "alert unknown ca",
                    "SSLV3_ALERT_BAD_CERTIFICATE" => "alert bad certificate",
                    _ => panic!("unexpected TLS alert {response}"),
                };
                let error = result.unwrap_err().to_string();
                assert!(error.contains(alert), "expected {response}, got {error}");
                return;
            }
            reader = BufReader::new(Box::new(result.unwrap()));
            continue;
        }
        let mut tag = "";
        let mut line = String::new();
        if expected.starts_with("Content-Type:") || expected.starts_with("SHA256 ") {
            check_data(&mut reader, expected).await;
        } else if !expected.is_empty() {
            assert_ne!(
                reader.read_line(&mut line).await.unwrap(),
                0,
                "closed before {expected}"
            );
            let mut command = line.strip_suffix("\r\n").unwrap();
            if imap {
                (tag, command) = command.split_once(' ').unwrap();
            }
            if expected == "ehlo <CLIENT>" {
                assert_eq!(command, "ehlo peer.test");
            } else if !check_credentials(command, expected, account) {
                assert_eq!(
                    command,
                    expected_smtp_command(expected, &commands[idx + 1..])
                );
            }
        }
        let mut reply = response.replace("<TAG>", tag);
        if reply.contains("<OVERSIZE>") {
            reply = reply.replace("<OVERSIZE>", &"A".repeat(65537));
        }
        if reply.contains("<UIDS>") {
            let uids = (1..=2001)
                .map(|n| n.to_string())
                .collect::<Vec<_>>()
                .join(" ");
            reply = reply.replace("<UIDS>", &uids);
        }
        if reply.is_empty() {
            return;
        }
        reader.get_mut().write_all(reply.as_bytes()).await.unwrap();
        reader.get_mut().flush().await.unwrap();
    }
    let mut unexpected = String::new();
    match reader.read_line(&mut unexpected).await {
        Ok(0) => {}
        Err(e)
            if matches!(
                e.kind(),
                std::io::ErrorKind::UnexpectedEof | std::io::ErrorKind::ConnectionReset
            ) => {}
        _ => panic!("connection left open, or unexpected trailing command"),
    }
}

async fn serve(
    protocol: &str,
    step: &Value,
    account: &str,
) -> (u16, AbortOnDropHandle<TcpListener>) {
    let scripts: Transcript = serde_json::from_value(step[protocol].clone()).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let account = account.to_owned();
    let imap = protocol == "imap";
    let task = tokio::spawn(async move {
        for script in scripts {
            let (tcp, _) = listener.accept().await.unwrap();
            exchange(BufReader::new(Box::new(tcp)), script, imap, &account).await;
        }
        listener
    });
    (port, AbortOnDropHandle::new(task))
}

fn fatal(error: &ConnectError, port: u16) -> Value {
    let ConnectError::Fatal {
        code,
        text,
        is_retryable,
    } = error
    else {
        panic!("unexpected error {error}")
    };
    json!({"code":code,"text":text.replace(&format!(":{port} "),":PORT "),"retry":is_retryable})
}

fn sent(result: SendResult, root: &Path) -> Value {
    match result {
        Ok(result) => {
            json!({"ok":true,"id":normalize(&result.message_id.unwrap_or_default()),"error":""})
        }
        Err(error) => {
            json!({"ok":false,"id":"","error":error.text.replace(root.to_str().unwrap(),"<HOME>")})
        }
    }
}

async fn operate(
    account: &EmailChannel,
    step: &Value,
    env: Value,
    root: &Path,
    port: u16,
) -> Value {
    let action = field(&step["do"]);
    let mut to = Recipient::chat(step["to"].as_str().unwrap_or(SENDER));
    to.reply_to = step["reply"].as_str().map(str::to_owned);
    let repetitions = usize::try_from(step["repeat"].as_u64().unwrap_or(1)).unwrap();
    let text = step["text"]
        .as_str()
        .unwrap_or_default()
        .repeat(repetitions);
    let local = |path: &Value| field(path).replace("<HOME>", root.to_str().unwrap());
    let result = match action {
        "connect" => {
            return match account.connect(step["reconnect"] == true).await {
                Ok(_) => {
                    account.disconnect().await;
                    json!(true)
                }
                Err(error) => fatal(&error, port),
            };
        }
        "check" => {
            account.adapter.check_inbox().await;
            return Value::Null;
        }
        "send" => account.send(&to, &text).await,
        "image" => {
            account
                .send_image(&to, field(&step["url"]), Some(&text))
                .await
        }
        "document" => {
            account
                .send_document(
                    &to,
                    &local(&step["path"]),
                    step["name"].as_str(),
                    Some(&text),
                )
                .await
        }
        "images" => {
            let images = step["images"]
                .as_array()
                .unwrap()
                .iter()
                .map(|pair| Image {
                    url: local(&pair[0]),
                    caption: field(&pair[1]).to_owned(),
                })
                .collect::<Vec<_>>();
            account.send_images(&to, &images, Duration::ZERO).await
        }
        "standalone" => {
            let settings = move |key: &str| env[key].as_str().map(str::to_owned);
            return match EmailChannel::send_standalone(
                settings,
                extra(step),
                &to.chat_id,
                &text,
                Notices::in_language("en").unwrap(),
            )
            .await
            {
                Ok(_) => json!(true),
                Err(error) => json!(error.text),
            };
        }
        other => panic!("unrecognized operation {other}"),
    };
    sent(result, root)
}

fn events(gateway: &MailGateway, root: &Path, port: u16) -> Value {
    let mut events: Vec<_> = gateway
        .recorder
        .events
        .lock()
        .unwrap()
        .drain(..)
        .map(|event| event_answer(&event, root))
        .collect();
    for (at, error) in gateway.errors.lock().unwrap().drain(..) {
        events.insert(at, json!({"fatal":fatal(&error,port)}));
    }
    Value::Array(events)
}

#[expect(
    clippy::too_many_lines,
    reason = "multi-step SMTP/IMAP wire replay harness"
)]
async fn replay(name: &str) {
    let cases = read_json::<Value>("email_wire.json");
    let case = cases["wire"]
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["name"] == name)
        .unwrap();
    let answers = read_branded_json::<Value>("email_protocol.json");
    let answers = answers[name].as_array().unwrap();
    let steps = case["steps"].as_array().unwrap();
    assert_eq!(answers.len(), steps.len());
    let home = home();
    let root = home.path();
    for (file, hex) in cases["files"].as_object().unwrap() {
        std::fs::write(
            root.join(file),
            base16ct::lower::decode_vec(field(hex)).unwrap(),
        )
        .unwrap();
    }
    let accounts = EmailAccounts::default();
    let gateway = Arc::new(MailGateway::new(None));
    let mut env = json!({
        "EMAIL_ADDRESS":MAILBOX,"EMAIL_PASSWORD":PASSWORD,"EMAIL_SMTP_HOST":"127.0.0.1",
        "EMAIL_IMAP_HOST":"127.0.0.1","EMAIL_IMAP_SECURITY":"plain","EMAIL_SMTP_SECURITY":"plain",
        "EMAIL_AUTHSERV_ID":"mx.test","EMAIL_ALLOWED_USERS":SENDER,
    });
    if let Some(overrides) = case["env"].as_object() {
        env.as_object_mut().unwrap().extend(overrides.clone());
    }
    let mut channel = None;
    for (i, (step, answer)) in steps.iter().zip(answers).enumerate() {
        if let Some(overrides) = step["env"].as_object() {
            env.as_object_mut().unwrap().extend(overrides.clone());
        }
        let (imap_port, imap) = serve("imap", answer, field(&env["EMAIL_ADDRESS"])).await;
        let (smtp_port, smtp) = serve("smtp", answer, field(&env["EMAIL_ADDRESS"])).await;
        env["EMAIL_IMAP_PORT"] = json!(imap_port.to_string());
        env["EMAIL_SMTP_PORT"] = json!(smtp_port.to_string());
        if channel.is_none() || step["new"] == true {
            let vars = env.clone();
            let settings = EmailSettings::read(
                move |name| vars[name].as_str().map(str::to_owned),
                extra(case),
            );
            channel = Some(EmailChannel::new(
                settings,
                gateway.clone(),
                accounts.clone(),
                FileCache::new(root.to_path_buf(), None, None),
            ));
        }
        let account = channel.as_mut().unwrap();
        let settings = &mut Arc::get_mut(&mut account.adapter).unwrap().settings;
        settings.imap.port = imap_port.to_string();
        settings.smtp.port = smtp_port.to_string();
        Log::start();
        let certificate = (case["trust_peer"] == true).then(|| CERTIFICATE.clone());
        let client = serde_json::from_value(step["client"].clone()).unwrap();
        let result = TEST_CLIENT
            .scope(
                client,
                TEST_ROOT.scope(
                    certificate,
                    operate(account, step, env.clone(), root, imap_port),
                ),
            )
            .await;
        let fail = |err: tokio::task::JoinError| panic!("peer failed in {name} at step {i}: {err}");
        let listeners = [
            imap.await.unwrap_or_else(fail),
            smtp.await.unwrap_or_else(fail),
        ];
        if step["imap"][0]["reject_certificate"] == true
            || step["smtp"][0]["reject_certificate"] == true
        {
            // Retain both sockets until the client returns so a second
            // attempt cannot hide behind a connection-refused error.
            for listener in listeners {
                let error = listener.into_std().unwrap().accept().unwrap_err();
                assert_eq!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock,
                    "{name} step {i}"
                );
            }
        }
        pretty_assertions::assert_eq!(result, answer["result"], "{name} step {i}");
        pretty_assertions::assert_eq!(
            events(&gateway, root, imap_port),
            answer["events"],
            "{name} step {i}"
        );
        let log: Vec<_> = Log::lines()
            .iter()
            .map(|line| normalize(&line.replace(root.to_str().unwrap(), "<HOME>")))
            .collect();
        pretty_assertions::assert_eq!(
            json!(log),
            brand_email_log(&answer["log"]),
            "{name} step {i}"
        );
    }
}

fn expected_smtp_command(expected: &str, rest: &[(String, String)]) -> String {
    // Only messages whose upcoming MIME payload uses the rebranded default subject
    // ("Hermes Agent" -> "ferrmes", ferrmes-mma.48) — or SMTP error/SHA256 steps that send
    // the default subject — expect exactly size - 5.
    let upcoming: Vec<&str> = rest
        .iter()
        .take_while(|(cmd, _)| !cmd.starts_with("mail from:") && cmd != "quit")
        .map(|(cmd, _)| cmd.as_str())
        .collect();
    let has_any_subject = upcoming.iter().any(|cmd| cmd.contains("Subject: "));
    let uses_default_subject = if has_any_subject {
        upcoming.iter().any(|cmd| {
            cmd.contains("Subject: Hermes Agent\n")
                || cmd.contains("Subject: Hermes Agent\r\n")
                || cmd.contains("Subject: Re: Hermes Agent\n")
                || cmd.contains("Subject: Re: Hermes Agent\r\n")
                || cmd.contains("Subject: ferrmes\n")
                || cmd.contains("Subject: ferrmes\r\n")
                || cmd.contains("Subject: Re: ferrmes\n")
                || cmd.contains("Subject: Re: ferrmes\r\n")
        })
    } else {
        matches!(
            expected,
            "mail from:<me@example.test> size=452"
                | "mail from:<me@example.test> size=456"
                | "mail from:<me@example.test> size=485"
                | "mail from:<me@example.test> size=92404"
        )
    };
    if uses_default_subject
        && let Some((prefix, num)) = expected
            .strip_prefix("mail from:")
            .and_then(|tail| tail.rsplit_once(" size="))
        && let Ok(size) = num.parse::<usize>()
    {
        let delta = "Hermes Agent".len() - "ferrmes".len();
        format!("mail from:{prefix} size={}", size - delta)
    } else {
        expected.to_owned()
    }
}

fn brand_email_log(entries: &Value) -> Value {
    Value::Array(
        entries
            .as_array()
            .unwrap()
            .iter()
            .map(|entry| {
                entry.as_str().map_or_else(
                    || entry.clone(),
                    |s| {
                        Value::String(
                            s.replace(", subject: Re: Hermes Agent", ", subject: Re: ferrmes")
                                .replace(", subject: Hermes Agent", ", subject: ferrmes"),
                        )
                    },
                )
            })
            .collect(),
    )
}

macro_rules! scenarios {
    ($($name:ident),+ $(,)?)=>{$(
        #[tokio::test]
        async fn $name() {
            timeout(Duration::from_secs(15),replay(stringify!($name))).await.unwrap();
        }
    )+}
}

scenarios!(
    imap_id_and_threads,
    preflight,
    partial_failure,
    trim,
    bad_login,
    invalid_settings,
    temporary_and_sustained_auth_failures,
    smtp_methods,
    starttls,
    implicit_tls,
    imap_no_starttls,
    smtp_no_starttls,
    reply_and_files,
    smtp_errors,
    standalone_missing,
    smtp_recipients,
    smtp_sender_display_name,
    imap_untrusted_tls,
    smtp_untrusted_tls,
    imap_untrusted_starttls,
    smtp_untrusted_starttls,
    mail_certificate_ip_mismatch,
    mail_certificate_hostname_mismatch,
    mail_trusted_certificate,
    smtp_client_name,
    smtp_starttls_client_name,
    imap_inline_capabilities,
    imap_missing_capabilities,
    imap_starttls_refused,
    imap_bye_greeting,
    smtp_client_unicode,
    smtp_starttls_unicode,
    imap_legacy_inline,
    imap_invalid_inline,
    imap_legacy_capabilities,
    imap_unversioned_capabilities,
    imap_loose_lines,
);

#[tokio::test]
async fn smtp_fallback_keeps_the_security_mode() {
    let captures = read_branded_json::<Value>("email_protocol.json");
    let root = home();
    for (name, mode) in [("starttls", "starttls"), ("implicit_tls", "tls")] {
        // Close the connected socket before its greeting. The second,
        // IPv4-only session must negotiate the same TLS and authentication.
        let early = if mode == "tls" {
            json!([["<TLS>", ""], ["", ""]])
        } else {
            json!([["", ""]])
        };
        let transcript = json!({"smtp":[early,captures[name][0]["smtp"][0]]});
        let (port, peer) = serve("smtp", &transcript, MAILBOX).await;
        let account = super::channel(
            root.path(),
            json!({
                "EMAIL_ADDRESS":MAILBOX, "EMAIL_PASSWORD":PASSWORD,
                "EMAIL_SMTP_HOST":"127.0.0.1","EMAIL_SMTP_PORT":port.to_string(),
                "EMAIL_SMTP_SECURITY":mode,"EMAIL_SMTP_TLS_VERIFY":"false",
            }),
            super::EmailConfig::default(),
            Arc::new(MailGateway::new(None)),
        );
        timeout(Duration::from_secs(10), account.adapter.probe_smtp())
            .await
            .unwrap()
            .unwrap();
        peer.await.unwrap();
    }
}

#[tokio::test]
async fn a_failed_certificate_is_not_retried() {
    let root = home();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let account = super::channel(
        root.path(),
        json!({
            "EMAIL_ADDRESS":MAILBOX, "EMAIL_PASSWORD":PASSWORD,
            "EMAIL_SMTP_HOST":"127.0.0.1","EMAIL_SMTP_PORT":port.to_string(),"EMAIL_SMTP_SECURITY":"tls",
        }),
        super::EmailConfig::default(),
        Arc::new(MailGateway::new(None)),
    );
    let test = async {
        let server = async {
            let (socket, _) = listener.accept().await.unwrap();
            assert!(SELF_SIGNED.accept(socket).await.is_err());
        };
        let (result, ()) = tokio::join!(account.adapter.probe_smtp(), server);
        let error = result.unwrap_err();
        assert!(matches!(
            error,
            ConnectError::Fatal {
                code: "email_smtp_connect_error",
                is_retryable: true,
                ..
            }
        ));
    };
    // A second socket would leave the client waiting for another handshake.
    timeout(Duration::from_secs(10), test).await.unwrap();
}

#[tokio::test]
async fn disconnect_cancels_an_immediate_poll_waiting_for_the_server() {
    use tokio::io::AsyncReadExt as _;
    let root = home();
    let answers = read_branded_json::<Value>("email_protocol.json");
    let startup = &answers["imap_id_and_threads"][0];
    let (smtp_port, smtp) = serve("smtp", startup, MAILBOX).await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let imap_port = listener.local_addr().unwrap().port();
    let account = super::channel(
        root.path(),
        json!({
            "EMAIL_ADDRESS":MAILBOX,"EMAIL_PASSWORD":PASSWORD,
            "EMAIL_SMTP_HOST":"127.0.0.1","EMAIL_SMTP_PORT":smtp_port.to_string(),
            "EMAIL_IMAP_HOST":"127.0.0.1","EMAIL_IMAP_PORT":imap_port.to_string(),
            "EMAIL_IMAP_SECURITY":"plain","EMAIL_SMTP_SECURITY":"plain","EMAIL_AUTHSERV_ID":"mx.test",
            "EMAIL_POLL_INTERVAL":"60",
        }),
        super::EmailConfig::default(),
        Arc::new(MailGateway::new(None)),
    );
    let script = serde_json::from_value(startup["imap"][0].clone()).unwrap();
    let test = async {
        let server = async {
            let (tcp, _) = listener.accept().await.unwrap();
            exchange(BufReader::new(Box::new(tcp)), script, true, MAILBOX).await;
            let (pending, _) = listener.accept().await.unwrap();
            pending
        };
        let (opened, mut pending) = tokio::join!(account.connect(false), server);
        opened.unwrap();
        smtp.await.unwrap();
        account.disconnect().await;
        assert_eq!(pending.read(&mut [0; 1]).await.unwrap(), 0);
    };
    timeout(Duration::from_secs(10), test).await.unwrap();
}
