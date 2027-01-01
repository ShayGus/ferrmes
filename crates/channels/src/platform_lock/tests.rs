use std::process::{Command, Stdio};
use std::sync::atomic::AtomicUsize;

use super::*;
use crate::testing::{read_branded_json, read_json};

const TOKEN: &str = "123456:made-up";

fn manager(directory: &Path) -> PlatformLock {
    PlatformLock::read(&|key| {
        (key == "HERMES_GATEWAY_LOCK_DIR").then(|| directory.to_string_lossy().into_owned())
    })
}

#[test]
fn profile_characters_match_hermes_at_each_boundary() {
    let saved = read_branded_json::<Value>("support_answers.json");
    let slots = saved["profile_characters"].as_array().unwrap();
    assert_eq!(slots.len(), 8);
    for slot in slots {
        let prefix = slot["prefix"].as_str().unwrap();
        let suffix = slot["suffix"].as_str().unwrap();
        let allowed = slot["allowed"].as_str().unwrap();
        for c in '\0'..='\u{7f}' {
            let name = format!("{prefix}{c}{suffix}");
            assert_eq!(valid_profile(&name), allowed.contains(c), "{name:?}");
        }
    }
}

fn lock_answer(profiles: &LockProfiles, root: &Path, case: &Value) -> Value {
    let mut holder = json!({"pid":4242});
    if let Some(profile) = case.get("profile") {
        holder["profile"] = profile.clone();
    }
    if let Some(path) = case["home"].as_str() {
        holder["hermes_home"] = json!(root.join(path));
    }
    let path = profiles.owner_home(&holder);
    let label = profiles.owner(&holder, path.as_deref());
    let (message, _) = profiles.conflict(&holder, "Telegram bot token");
    json!([label, message])
}

#[test]
fn conflict_names_only_the_validated_profile_or_a_recognized_home() {
    let cases = read_json::<Value>("support_cases.json")["lock_profiles"].take();
    let answers = read_branded_json::<Value>("support_answers.json")["lock_profiles"].take();
    let cases = cases.as_array().unwrap();
    let answers = answers.as_array().unwrap();
    assert_eq!(cases.len(), 21);
    assert_eq!(cases.len(), answers.len());
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let home = root.join("site/profiles/red");
    let profiles = LockProfiles::new(Some(&home), Some(root), "-fixture");
    for (case, answer) in cases.iter().zip(answers) {
        assert_eq!(&lock_answer(&profiles, root, case), answer, "{case}");
    }
}

#[test]
#[ignore = "requires the test-kit Python and Hermes pin"]
fn generated_lock_owner_and_conflict_match_hermes() {
    use crate::testing::{Oracle, compare_generated};
    use proptest::prelude::*;

    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let launch = root.join("site/profiles/red");
    let profiles = LockProfiles::new(Some(&launch), Some(root), "-fixture");
    let character = prop_oneof![any::<char>(), (0u8..=127).prop_map(char::from)];
    let names = prop_oneof![
        "[a-z0-9_-]{0,80}",
        "[a-z0-9_-]{63,65}",
        ("[a-z0-9]{0,64}", character, "[a-z0-9_-]{0,16}")
            .prop_map(|(a, c, b)| format!("{a}{c}{b}")),
        "[a-z0-9_-]{0,65}".prop_map(|s| format!("\u{1c}{s}\u{a0}")),
    ];
    let homes = prop::sample::select(vec![
        None,
        Some("site/profiles/red"),
        Some("site/profiles/blue"),
        Some("site/profiles/wrong.name"),
        Some("site"),
        Some("other"),
    ]);
    let cases = (names, homes).prop_map(|(name, home)| {
        let mut case = json!({"profile":name});
        if let Some(path) = home {
            case["home"] = json!(path);
        }
        case
    });
    let oracle = Oracle::start("channel_support_oracle.py", &["hermes", "serve"]);
    compare_generated(cases, oracle, |case| lock_answer(&profiles, root, case));
}

#[tokio::test]
async fn two_gateways_need_explicit_one_time_authority_to_replace_the_bot_owner() {
    let inputs = read_json::<Value>("telegram_cases.json")["lock"].take();
    let answers = read_branded_json::<Value>("telegram_answers.json")["lock"].take();
    let inputs = inputs.as_array().unwrap();
    let answers = answers.as_array().unwrap();
    assert_eq!(inputs.len(), 3);
    assert_eq!(inputs.len(), answers.len());
    // A child with a pipe we own represents the other holder. No signal
    // is delivered, and dropping our pipe makes it exit.
    let mut child = Command::new("cat")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let pid = child.id();
    for (step, expected) in inputs.iter().zip(answers) {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        let lock = manager(home);
        let lease = lock.acquire(Platform::Telegram, home, TOKEN).await.unwrap();
        let path = home.join(expected["path"].as_str().unwrap());
        let mut record = read_record(&path).unwrap();
        assert!(!record.to_string().contains(TOKEN));
        for (key, value) in expected["record"].as_object().unwrap() {
            assert_eq!(&record[key], value);
        }
        lease.release().await;
        assert!(!path.exists());
        record["pid"] = json!(pid);
        record["start_time"] = json!(process_stat(pid).unwrap().0);
        record["metadata"]["owner_kind"] = json!("process");
        record["profile"] = json!("blue");
        if step["same_home"] != true {
            record["hermes_home"] = json!(home.join("other"));
        }
        fs::write(&path, record.to_string()).unwrap();
        let calls = Arc::new(AtomicUsize::new(0));
        if step["replace"] == true {
            let count = calls.clone();
            lock.allow_takeover(Box::new(move |owner| {
                assert_eq!(owner.pid, pid);
                count.fetch_add(1, Ordering::SeqCst);
                true
            }));
        }
        let mut results = Vec::new();
        for _ in 0..2 {
            let Err(ConnectError::Fatal {
                code,
                text,
                is_retryable,
            }) = lock.acquire(Platform::Telegram, home, TOKEN).await
            else {
                panic!("expected conflict")
            };
            let text = text.replace(&format!("PID {pid}"), "PID 4242");
            results.push(json!([
                calls.load(Ordering::SeqCst),
                code,
                text,
                is_retryable
            ]));
        }
        assert_eq!(json!(results), expected["results"]);
        assert_eq!(read_record(&path).unwrap(), record);
    }
    drop(child.stdin.take());
    assert!(child.wait().unwrap().success());
}

#[tokio::test]
async fn dead_and_malformed_holders_are_recovered_but_only_our_file_is_released() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    let lock = manager(home);
    let reserve = || lock.acquire(Platform::WhatsApp, home, "mock-session");
    let first = reserve().await.unwrap();
    let path = first.0.clone().unwrap();
    let dead = json!({"pid":4_294_967_295_u32});
    fs::write(&path, dead.to_string()).unwrap();
    first.release().await;
    assert_eq!(read_record(&path).unwrap(), dead);
    let second = reserve().await.unwrap();
    assert_eq!(read_record(&path).unwrap()["pid"], process::id());
    second.release().await;
    fs::write(&path, b"broken").unwrap();
    reserve().await.unwrap().release().await;
    assert!(!path.exists());
}

#[test]
fn hermes_foreign_namespace_checks_the_runtime_owner() {
    let dir = tempfile::tempdir().unwrap();
    let mut record = json!({"pid":17,"scope":"telegram","hermes_home":"  ","pidns":"foreign"});
    crate::testing::Log::start();
    assert!(live(&record, 17));
    assert!(
        crate::testing::Log::lines()
            .iter()
            .any(|s| s.contains("PID 17 in another PID namespace (foreign)"))
    );
    record["hermes_home"] = json!(dir.path());
    assert!(!live(&record, 17));
    let path = dir.path().join("gateway.lock");
    fs::write(&path, record.to_string()).unwrap();
    let file = File::open(&path).unwrap();
    file.lock().unwrap();
    assert!(live(&record, 17));
    fs::write(&path, r#"{"pid":19,"pidns":"foreign"}"#).unwrap();
    assert!(!live(&record, 17));
}

#[test]
fn hermes_gateway_selectors_never_supply_the_action() {
    for selector in ["-p wiki", "--profile wiki", "-p=wiki", "--profile=wiki"] {
        for command in [
            "python -m hermes_cli.main",
            "hermes",
            "/bin/hermes_cli/main.py",
            "ferrmes",
        ] {
            for (tail, expected) in [
                ("", true),
                (" --accept-hooks run", true),
                (" status", false),
                (" run --help", false),
            ] {
                let args = format!("{command} gateway {selector}{tail}");
                assert_eq!(
                    gateway_command(args.replace(' ', "\0").as_bytes()),
                    expected,
                    "{args}"
                );
            }
        }
    }
    for (args, expected) in [
        ("hermes -p gateway status", false),
        ("hermes --profile gateway gateway run", true),
        ("python -m gateway.run", true),
        ("python /app/gateway/run.py", true),
        ("hermes-gateway", true),
        ("desktop-gateway.py", true),
    ] {
        assert_eq!(
            gateway_command(args.replace(' ', "\0").as_bytes()),
            expected
        );
    }
}

#[test]
fn same_home_conflict_shows_ferrmes_and_logs_hermes() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("ferrmes-home");
    fs::create_dir_all(&home).unwrap();
    let profiles = LockProfiles::new(Some(&home), None, "");
    let existing = json!({"pid": 9876, "hermes_home": home});
    let (shown, log, own) = profiles.conflict_with_log(&existing, "Telegram bot");
    assert!(own);
    assert_eq!(
        shown,
        "Telegram bot is still held by another process of this ferrmes home (PID 9876), usually the previous gateway shutting down; retrying until it is released."
    );
    assert_eq!(
        log,
        "Telegram bot is still held by another process of this Hermes home (PID 9876), usually the previous gateway shutting down; retrying until it is released."
    );
}

#[tokio::test]
async fn hermes_scoped_process_reservations_require_live_owners() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    let lock = manager(home);
    let reserve = || lock.acquire(Platform::WhatsApp, home, "mock-session");
    let first = reserve().await.unwrap();
    let path = first.0.clone().unwrap();
    first.release().await;
    let mut child = Command::new("cat").stdin(Stdio::piped()).spawn().unwrap();
    let pid = child.id();
    let start = process_stat(pid).unwrap().0;
    let process_owner = json!({"owner_kind":"process"});
    for (time, metadata, reserved) in [
        (Some(start), process_owner.clone(), true),
        (None, process_owner.clone(), true),
        (Some(start + 1000), process_owner, false),
        (Some(start), json!({}), false),
        (Some(start), json!(["process"]), false),
    ] {
        let record = json!({"pid":pid,"start_time":time,"metadata":metadata});
        fs::write(&path, record.to_string()).unwrap();
        let result = reserve().await;
        if reserved {
            assert!(matches!(result, Err(ConnectError::Fatal { .. })));
            assert_eq!(read_record(&path).unwrap(), record);
        } else {
            let lease = result.unwrap();
            assert_eq!(read_record(&path).unwrap()["pid"], std::process::id());
            lease.release().await;
        }
    }
    drop(child.stdin.take());
    assert!(child.wait().unwrap().success());
}

#[test]
fn hermes_inline_gateway_is_owned_by_the_launcher_only() {
    use base64::{Engine as _, prelude::BASE64_STANDARD};
    let payload = "import os, site, sys; sys.argv[0]='hermes'; site.addsitedir(os.environ['HERMES_SITE']); from hermes_cli.main import main; sys.exit(main())";
    let script = "import os, re, sys\nfrom hermes_cli.main import main\nsys.exit(main())\n";
    let encoded = format!(
        "import base64; exec(base64.b64decode('{}'))",
        BASE64_STANDARD.encode(script)
    );
    let store = "import os, sys, runpy; sys.path.insert(0, '/opt/app'); runpy.run_module('hermes_cli.main', run_name='__main__', alter_sys=True)";
    for source in [payload, script, &encoded, store] {
        let cmd = format!("python\0-P\0-c\0{source}\0-p\0work\0gateway\0run");
        assert!(gateway_command(cmd.as_bytes()));
        assert!(!gateway_command(
            cmd.replace("gateway\0run", "gateway\0status").as_bytes()
        ));
        assert!(!gateway_command(
            format!("python\0-X\0utf8\0-c\0import os, sys, time\x001234\0{cmd}").as_bytes()
        ));
    }
    assert!(gateway_command(b"python\0-I\0-c\0import sys, runpy; sys.path.insert(0, '/app'); sys.argv = ['main.py', 'gateway', 'run']; runpy.run_module('hermes_cli.main', run_name='__main__', alter_sys=True)"));
    assert!(!gateway_command(
        b"python\0-c\0print(1)\0python\0-m\0hermes_cli.main\0gateway\0run"
    ));
}

#[test]
fn hermes_scoped_lock_creation_and_refresh_preserve_file_contract() {
    use std::os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _};
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("lock");
    let sample = File::options()
        .create_new(true)
        .write(true)
        .mode(0o777)
        .open(temp.path().join("sample"))
        .unwrap();
    let pid = process::id();
    let record = json!({"pid":pid,"profile":"é"});
    assert!(try_acquire(&path, &record).unwrap().is_none());
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        format!(r#"{{"pid": {pid}, "profile": "\u00e9"}}"#)
    );
    assert_eq!(
        fs::metadata(&path).unwrap().permissions(),
        sample.metadata().unwrap().permissions()
    );
    fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
    assert!(try_acquire(&path, &record).unwrap().is_none());
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        format!(r#"{{"pid":{pid},"profile":"é"}}"#)
    );
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o640
    );
}

#[test]
fn competing_starters_only_replace_stale_owner_once() {
    let temp = tempfile::tempdir().unwrap();
    let path = &temp.path().join("lock");
    fs::write(path, b"broken").unwrap();
    let mut child = Command::new("cat").stdin(Stdio::piped()).spawn().unwrap();
    let pid = child.id();
    let barrier = &std::sync::Barrier::new(8);
    let winners = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..8)
            .map(|i| {
                scope.spawn(move || {
                    let record = json!({"pid":pid,"metadata":{"owner_kind":"process"},"index":i});
                    barrier.wait();
                    try_acquire(path, &record).unwrap().is_none()
                })
            })
            .collect();
        workers
            .into_iter()
            .map(|w| w.join().unwrap())
            .filter(|won| *won)
            .count()
    });
    drop(child.stdin.take());
    child.wait().unwrap();
    assert_eq!(winners, 1);
}
