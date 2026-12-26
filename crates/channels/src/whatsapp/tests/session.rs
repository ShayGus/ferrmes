use std::collections::BTreeSet;

use tempfile::tempdir;

use super::*;
use crate::{
    Channel as _,
    whatsapp::{
        identity, native,
        tests::{channel, read},
    },
};

#[test]
fn profile_directory_selection_is_local_and_custom_takes_priority() {
    let base = tempdir().unwrap();
    let home = base.path();
    let legacy = home.join("whatsapp/session");
    let fresh = home.join("platforms/whatsapp/session");
    assert_eq!(directory(home, None, None).unwrap(), fresh);
    fs::create_dir_all(&legacy).unwrap();
    assert_eq!(directory(home, None, None).unwrap(), fresh);
    fs::write(legacy.join("creds.json"), "{}").unwrap();
    assert_eq!(directory(home, None, None).unwrap(), legacy);
    assert_eq!(
        directory(home, Some("~/test/../second"), home.to_str()).unwrap(),
        home.join("second")
    );
}

#[test]
fn profile_ports_are_persisted_and_a_foreign_listener_is_never_displaced() {
    let base = tempdir().unwrap();
    let home = base.path().join("alice");
    let sibling = base.path().join("bob").join(PORT_FILE);
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(sibling.parent().unwrap()).unwrap();
    fs::write(&sibling, "3001").unwrap();
    assert_eq!(standalone_port(&home, None).unwrap(), 3000);
    let profile = read(&home, &json!({})).secondary();
    let first = bind(&profile).unwrap();
    let port = first.local_addr().unwrap().port();
    assert!((3002..4000).contains(&port));
    assert_eq!(standalone_port(&home, None).unwrap(), port);
    assert_eq!(standalone_port(&home, Some(&json!(4001))).unwrap(), 4001);
    assert!(matches!(
        bind(&profile),
        Err((
            None,
            ConnectError::Fatal {
                code: "whatsapp_bridge_conflict",
                is_retryable: false,
                ..
            }
        ))
    ));
    let primary = read(&home, &json!({"extra":{"bridge_port":port}}));
    assert!(matches!(
        bind(&primary),
        Err((Some(p),ConnectError::Fatal {
            code: "whatsapp_bridge_foreign_session",
            is_retryable: false,
            ..
        })) if p==port
    ));
    assert_eq!(first.local_addr().unwrap().port(), port);
    fs::write(home.join(PORT_FILE), "oops").unwrap();
    assert!(
        standalone_port(&home, None)
            .unwrap_err()
            .contains("not a port number")
    );
    assert!(bind(&read(&home, &json!({})).secondary()).is_err());
    assert!(standalone_port(&home, Some(&json!(65536))).is_err());
    assert!(standalone_port(&home, Some(&json!(0))).is_err());
    assert_eq!(fs::read_to_string(sibling).unwrap(), "3001");
}

#[cfg(unix)]
#[test]
fn pairing_and_gateway_tighten_login_files_and_rotate_only_oversized_logs() {
    use std::os::unix::fs::PermissionsExt as _;
    let base = tempdir().unwrap();
    let settings = read(base.path(), &json!({}));
    let dir = &settings.session;
    let log = dir.with_file_name("bridge.log");
    let backup = dir.with_file_name("bridge.log.1");
    fs::create_dir_all(dir).unwrap();
    fs::set_permissions(dir, fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(&log, "earlier run\n").unwrap();
    fs::set_permissions(&log, fs::Permissions::from_mode(0o644)).unwrap();
    let mode = |file: &Path| fs::metadata(file).unwrap().permissions().mode() & 0o777;
    prepare(dir, true).unwrap();
    assert_eq!(mode(dir), 0o700);
    assert_eq!(mode(&dir.join(DATABASE)), 0o600);
    let files = Files::open(&settings, 3001, true).unwrap();
    record_account(
        dir,
        "15550000001:4@s.whatsapp.net",
        "Example",
        &json!({"details":"fixture"}),
    )
    .unwrap();
    record_mapping(dir, "15550000001", "90001").unwrap();
    assert_eq!(mode(&log), 0o600);
    for name in [
        "creds.json",
        DATABASE,
        "lid-mapping-15550000001.json",
        "lid-mapping-90001_reverse.json",
        TOKEN_FILE,
        "bridge.pid",
        "bridge.env-fingerprint",
    ] {
        assert_eq!(mode(&dir.join(name)), 0o600, "{name}");
    }
    let token = fs::read_to_string(dir.join(TOKEN_FILE)).unwrap();
    assert_eq!(files.token, token);
    assert_eq!(BASE64_URL_SAFE_NO_PAD.decode(&token).unwrap().len(), 32);
    let pid = fs::read_to_string(dir.join("bridge.pid")).unwrap();
    assert_eq!(pid.lines().next().unwrap(), std::process::id().to_string());
    if Path::new("/proc/self/stat").exists() {
        assert!(pid.lines().nth(1).unwrap().parse::<u64>().unwrap() > 0);
        assert_eq!(pid.lines().nth(2), Some("3001"));
    }
    writeln!(&*files.log, "this run").unwrap();
    assert_eq!(fs::read_to_string(&log).unwrap(), "earlier run\nthis run\n");
    assert!(!backup.exists());
    files.log.set_len(LOG_LIMIT + 1).unwrap();
    drop(files);
    assert!(!dir.join("bridge.pid").exists());
    let next = Files::open(&settings, 3001, true).unwrap();
    assert_ne!(next.token, token);
    assert_eq!(fs::metadata(&log).unwrap().len(), 0);
    assert_eq!(fs::metadata(&backup).unwrap().len(), LOG_LIMIT + 1);
    assert_eq!(mode(&backup), 0o600);
}

#[cfg(unix)]
#[test]
fn managed_session_keeps_shared_permissions() {
    use std::os::unix::fs::PermissionsExt as _;
    let base = tempdir().unwrap();
    let settings = read(base.path(), &json!({"variables":{"HERMES_MANAGED":"true"}}));
    assert!(!private(&settings));
    let dir = &settings.session;
    fs::create_dir_all(dir).unwrap();
    fs::set_permissions(dir, fs::Permissions::from_mode(0o755)).unwrap();
    let log = dir.with_file_name("bridge.log");
    fs::write(&log, "").unwrap();
    fs::set_permissions(&log, fs::Permissions::from_mode(0o664)).unwrap();
    let _files = Files::start(&settings, 3001).unwrap();
    assert_eq!(
        fs::metadata(dir).unwrap().permissions().mode() & 0o777,
        0o755
    );
    assert_eq!(
        fs::metadata(log).unwrap().permissions().mode() & 0o777,
        0o664
    );
}

#[tokio::test]
async fn linked_store_is_required_and_identity_files_round_trip() {
    let base = tempdir().unwrap();
    let dir = base.path().join("platforms/whatsapp/session");
    let profile = channel(base.path(), &json!({}));
    assert!(matches!(
        profile.connect(false).await,
        Err(ConnectError::Fatal {
            code: "whatsapp_not_paired",
            is_retryable: false,
            ..
        })
    ));
    assert!(!dir.exists());
    fs::create_dir_all(&dir).unwrap();
    let account = json!({"details":"fixture"});
    record_account(&dir, "15550000001:4@s.whatsapp.net", "Example", &account).unwrap();
    assert!(!paired(&dir));
    let credentials: Value =
        serde_json::from_slice(&fs::read(dir.join("creds.json")).unwrap()).unwrap();
    assert_eq!(
        credentials,
        json!({"me":{"id":"15550000001:4@s.whatsapp.net","name":"Example"},"account":account})
    );
    record_mapping(&dir, "15550000001", "90001").unwrap();
    assert!(record_mapping(&dir, "../other", "90001").is_err());
    let ids = BTreeSet::from(["15550000001".to_owned(), "90001".to_owned()]);
    for peer in ["15550000001@s.whatsapp.net", "90001:2@lid"] {
        assert_eq!(identity::aliases(&dir, peer).await, ids);
    }
    prepare(&dir, true).unwrap();
    for _ in 0..2 {
        let store = native::open(&dir).await.unwrap();
        assert!(!native::linked(&store).await.unwrap());
    }
    assert!(paired(&dir));
    // A compatibility file beside a fresh database cannot authorize startup.
    let mut cfg = read(base.path(), &json!({}));
    cfg.port = 0;
    let profile = crate::whatsapp::WhatsAppChannel::new(
        cfg,
        std::sync::Arc::new(crate::testing::Recorder::new(
            &Value::Null,
            crate::Proxies::default(),
        )),
    );
    assert!(matches!(
        profile.connect(false).await,
        Err(ConnectError::Fatal {
            code: "whatsapp_not_paired",
            ..
        })
    ));
    assert!(!dir.join("bridge.pid").exists());
}

#[tokio::test]
async fn rotation_keeps_the_session_reserved_even_when_startup_is_cancelled() {
    use crate::whatsapp::reservation::Reservation;
    use tokio::time::{Duration, timeout};

    let base = tempdir().unwrap();
    let mut settings = read(base.path(), &json!({}));
    settings.port = 0;
    let dir = &settings.session;
    prepare(dir, true).unwrap();
    // Pause the blocking worker before it can open any client. Nothing in
    // this synthetic database can authenticate a device.
    fs::write(dir.join(DATABASE), b"unlinked").unwrap();
    record_account(dir, "15550000001:4@s.whatsapp.net", "Example", &json!({})).unwrap();
    let token_lock = append(&dir.join(".bridge-token.lock"), true).unwrap();
    token_lock.lock().unwrap();
    let gateway = std::sync::Arc::new(crate::testing::Recorder::new(
        &Value::Null,
        crate::Proxies::default(),
    ));
    let profile = crate::whatsapp::WhatsAppChannel::new(settings.clone(), gateway);
    let start = tokio::spawn(async move { profile.connect(false).await });
    let log = dir.with_file_name("bridge.log");
    timeout(Duration::from_secs(10), async {
        while !tokio::fs::try_exists(&log).await.unwrap() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    start.abort();
    assert!(start.await.unwrap_err().is_cancelled());
    assert!(matches!(
        Reservation::acquire(&settings).await,
        Err(ConnectError::Fatal {
            code: "whatsapp-session_lock",
            ..
        })
    ));
    assert!(!dir.join(TOKEN_FILE).exists());
    token_lock.unlock().unwrap();
    let lease = timeout(Duration::from_secs(10), async {
        loop {
            if let Ok(lease) = Reservation::acquire(&settings).await {
                break lease;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert!(dir.join(TOKEN_FILE).exists());
    assert!(!dir.join("bridge.pid").exists());
    lease.release().await;
}

#[test]
fn hermes_profile_fingerprint_and_pin_are_scoped() {
    let base = tempdir().unwrap();
    let home = base.path();
    let settings = read(home, &json!({}));
    assert_eq!(
        settings.bridge_identity(["images".into(), "audio".into(), "documents".into()]),
        "56675cfe228d20f8"
    );
    let expected = settings.fingerprint().unwrap();
    assert_eq!(expected.len(), 16);
    assert!(expected.bytes().all(|b| b.is_ascii_hexdigit()));
    for case in [
        json!({"extra":{"send_read_receipts":true}}),
        json!({"extra":{"web_version":"2.3000.42"}}),
        json!({"extra":{"reply_prefix":""}}),
        json!({"extra":{"dm_policy":"open"}}),
        json!({"extra":{"group_policy":"allowlist","group_allow_from":["123@g.us"]}}),
        json!({"variables":{"WHATSAPP_ALLOWED_USERS":"15550000001"}}),
        json!({"variables":{"WHATSAPP_SEND_TIMEOUT_MS":"1200"}}),
        json!({"variables":{"WHATSAPP_MODE":"bot"}}),
    ] {
        assert_ne!(read(home, &case).fingerprint().unwrap(), expected, "{case}");
    }
    for (left, right) in [
        (
            json!({"extra":{"web_version":"02.3000.12"}}),
            json!({"extra":{"web_version":"2.3000.12"}}),
        ),
        (
            json!({"variables":{"WHATSAPP_REPLY_PREFIX":"a\\nb"}}),
            json!({"variables":{"WHATSAPP_REPLY_PREFIX":"a\nb"}}),
        ),
        (json!({"variables":{"WHATSAPP_MODE":"custom"}}), json!({})),
        (
            json!({"extra":{"reply_prefix":settings.bridge_prefix}}),
            json!({}),
        ),
    ] {
        assert_ne!(
            read(home, &left).fingerprint().unwrap(),
            read(home, &right).fingerprint().unwrap()
        );
    }
    let inherited = read(
        home,
        &json!({"variables":{"WHATSAPP_WEB_VERSION":"2.3000.1","OTHER_SECRET":"synthetic"}}),
    );
    assert!(inherited.version.is_none());
    assert_eq!(inherited.fingerprint().unwrap(), expected);
    let pin = read(home, &json!({"extra":{"web_version":"2.3000.12"}}));
    assert_eq!(pin.version.map(|(_, v)| v), Some([2, 3000, 12]));
    fs::create_dir_all(&settings.session).unwrap();
    let creds = settings.session.join("creds.json");
    fs::write(&creds, "existing account").unwrap();
    for invalid in [
        json!("2.3000"),
        json!("٢.٣٠٠٠.١٢٣"),
        json!("2.3000.4294967296"),
        json!([2.3, 1, 0]),
        json!([2, 3000, true]),
    ] {
        let extra = json!({"web_version":invalid});
        assert!(matches!(
            WhatsAppSettings::read(home.to_owned(), extra.as_object().unwrap(), |_| None),
            Err(ConnectError::Fatal {
                code: "whatsapp_web_version_invalid",
                is_retryable: false,
                ..
            })
        ));
        assert_eq!(fs::read_to_string(&creds).unwrap(), "existing account");
    }
    let files = Files::start(&settings, 3001).unwrap();
    let token = files.token.clone();
    drop(files);
    assert_eq!(
        fs::read_to_string(settings.session.join("bridge.env-fingerprint")).unwrap(),
        expected
    );
    assert_ne!(
        crate::whatsapp::bridge::answer(&token, b"a"),
        crate::whatsapp::bridge::answer(&token, b"b")
    );
    assert_ne!(
        crate::whatsapp::bridge::answer(&token, b"a"),
        crate::whatsapp::bridge::answer("other", b"a")
    );
}

#[tokio::test]
async fn hermes_secondary_allocates_before_pairing_and_never_probes_an_unowned_port() {
    let base = tempdir().unwrap();
    let home = base.path().join("alice");
    fs::create_dir(&home).unwrap();
    let settings = read(&home, &json!({})).secondary();
    let channel = crate::WhatsAppChannel::new(
        settings.clone(),
        std::sync::Arc::new(crate::testing::Recorder::new(
            &Value::Null,
            crate::Proxies::default(),
        )),
    );
    assert!(matches!(
        channel.connect(false).await,
        Err(ConnectError::Fatal {
            code: "whatsapp_not_paired",
            ..
        })
    ));
    assert!(recorded_port(&home).unwrap().is_some());
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    fs::write(home.join(PORT_FILE), port.to_string()).unwrap();
    listener.set_nonblocking(true).unwrap();
    let dir = &settings.session;
    fs::create_dir_all(dir).unwrap();
    fs::write(dir.join(TOKEN_FILE), "synthetic").unwrap();
    for paired in [false, true] {
        if paired {
            fs::write(dir.join(DATABASE), b"synthetic").unwrap();
            fs::write(dir.join("creds.json"), r#"{"me":{"id":"test"}}"#).unwrap();
        }
        fs::write(dir.join("bridge.pid"), pid(port - 1)).unwrap();
        assert!(matches!(
            channel.connect(false).await,
            Err(ConnectError::Fatal {
                code: "whatsapp_bridge_conflict",
                ..
            })
        ));
        assert_eq!(
            listener.accept().unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
    }
}
